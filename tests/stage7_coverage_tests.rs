//! Stage 7 targeted edge-case, error-path, and branch coverage tests.

use std::sync::Arc;

use quantulum_rs::{
    CommonWords, ContextDataset, ContextDatasetLimits, Disambiguator, Entity,
    HeuristicDisambiguator, OffsetMapBuilder, Quantity, QuantulumError, QuantulumParser, Registry,
    RegistryBuilder, RegistryLimits, Unit, UnitScanner, clean_text, extract_numeric_candidates,
    pluralize_en_us,
};

#[test]
fn normalize_offset_map_error_branches() {
    let text = "αβ"; // 4 UTF-8 bytes, 2 chars
    let mut builder = OffsetMapBuilder::new(text);
    builder.push_unchanged_char(0, 'α');
    builder.push_unchanged_char(1, 'β');
    let (_, map) = builder.finish();

    // start > end
    assert!(matches!(
        map.norm_byte_span_to_norm_char_span((3, 1)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    // end > norm_byte_len
    assert!(matches!(
        map.norm_byte_span_to_norm_char_span((0, 99)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    // non-UTF-8 char boundary
    assert!(matches!(
        map.norm_byte_span_to_norm_char_span((1, 2)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    assert!(matches!(
        map.norm_byte_span_to_norm_char_span((0, 3)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    // orig char span invalid
    assert!(matches!(
        map.slice_orig(text, (2, 1)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    assert!(matches!(
        map.slice_orig(text, (0, 5)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    // empty norm_to_orig handling
    let (cleaned, cmap) = clean_text("  ");
    assert_eq!(cleaned, "  ");
    assert_eq!(cmap.norm_char_len(), 2);
}

#[test]
fn numbers_spellout_digits_fractions_and_overflow_fallback() {
    // Exercise all digit words and fraction denominators
    let c1 = extract_numeric_candidates(
        "zero point one two three four seven eight nine. one third. one fifth. one sixth. one seventh. one eighth. one ninth.",
    );
    assert!(c1.iter().any(|c| (c.value - 0.1234789).abs() < 1e-9));
    assert!(c1.iter().any(|c| (c.value - 1.0 / 3.0).abs() < 1e-9));
    assert!(c1.iter().any(|c| (c.value - 0.2).abs() < 1e-9));
    assert!(c1.iter().any(|c| (c.value - 1.0 / 6.0).abs() < 1e-9));
    assert!(c1.iter().any(|c| (c.value - 1.0 / 7.0).abs() < 1e-9));
    assert!(c1.iter().any(|c| (c.value - 0.125).abs() < 1e-9));
    assert!(c1.iter().any(|c| (c.value - 1.0 / 9.0).abs() < 1e-9));

    // >38 digits after "point" hits i128 rational capacity and is cleanly skipped without panicking
    let long_dec = "one point ".to_string() + &"nine ".repeat(45);
    assert!(extract_numeric_candidates(&long_dec).is_empty());

    // Large repeated scales exercise ExactOrFloat::mul float fallback cleanly
    let huge = extract_numeric_candidates("nine trillion trillion trillion trillion");
    assert!(!huge.is_empty());
    assert!(huge.iter().all(|c| c.value.is_finite()));

    // Division by zero is rejected safely
    let div0 = extract_numeric_candidates("5/0 m");
    assert_eq!(div0.len(), 0);
}

#[test]
fn unit_scanner_squared_cubed_hyphen_and_power_bounds() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    let sq = scanner.scan_after_number("10 m squared", 0, 2, &reg.units);
    assert_eq!(sq.parts.len(), 1);
    assert_eq!(sq.parts[0].power, 2);

    let cu = scanner.scan_after_number("10 cm cubed", 0, 2, &reg.units);
    assert_eq!(cu.parts.len(), 1);
    assert_eq!(cu.parts[0].power, 3);

    let hy = scanner.scan_after_number("10-kg load", 0, 2, &reg.units);
    assert_eq!(hy.parts.len(), 1);
    assert_eq!(hy.parts[0].unit_surface, "kg");

    let excessive = scanner.scan_after_number("10 m^99", 0, 2, &reg.units);
    assert_eq!(excessive.parts.len(), 1);
    assert_eq!(excessive.parts[0].power, 1);

    assert!(UnitScanner::lookup_candidates(&reg.units, "nonexistent_unit_xyz").is_empty());
}

struct CustomFirstDisambiguator;
impl Disambiguator for CustomFirstDisambiguator {
    fn choose_unit(
        &self,
        _surface: &str,
        _text: &str,
        candidates: &[Arc<Unit>],
        _span: Option<(usize, usize)>,
    ) -> usize {
        candidates.len().saturating_sub(1)
    }
    fn choose_entity(
        &self,
        _text: &str,
        candidates: &[Arc<Entity>],
        _span: Option<(usize, usize)>,
    ) -> usize {
        candidates.len().saturating_sub(1)
    }
}

#[test]
fn parser_builder_disambiguator_debug_and_window_methods() {
    let ds = ContextDataset::empty();
    assert!(ds.is_empty());

    let reg = Registry::shared_en_us().unwrap();
    let heur = HeuristicDisambiguator::new();
    let mut e1 = Entity::new("temperature", vec![], None);
    let mut e2 = Entity::new("capacitance", vec![], None);
    let u1 = Arc::new(Unit::new("degree fahrenheit", e1.clone()));
    let u2 = Arc::new(Unit::new("farad", e2.clone()));
    e1.name = "temperature".into();
    e2.name = "capacitance".into();
    // Direct unwindowed choose_unit / choose_entity calls
    assert_eq!(
        heur.choose_unit("F", "capacitor bank", &[u1, u2], Some((0, 1))),
        1
    );
    assert_eq!(
        heur.choose_entity("thermal oven", &[Arc::new(e2), Arc::new(e1)], None),
        1
    );

    let cw = CommonWords::from_words(["by", "time"]);
    assert!(cw.contains("BY"));
    assert!(!cw.is_empty());

    let parser = QuantulumParser::builder()
        .registry(Arc::clone(&reg))
        .common_words(cw)
        .disambiguator(Arc::new(CustomFirstDisambiguator))
        .build()
        .unwrap();

    assert!(format!("{parser:?}").contains("QuantulumParser"));
    assert_eq!(parser.registry().lang, "en_US");
    let out = parser.parse("5 kg").unwrap();
    assert_eq!(out.len(), 1);
    let _ = parser.parse("20 kt").unwrap();
}

#[test]
fn postprocess_quote_and_range_edge_guards() {
    let parser = QuantulumParser::new().unwrap();
    // Clause-internal "between ... is ... and ..." must not merge as a range
    let clause = parser
        .parse("Between them is 5 kg and 6 kg on the tray.")
        .unwrap();
    assert_eq!(clause.len(), 2);

    // Hyphenated "in-between 5 and 6 m" must not treat "in-between" as "between"
    let hyph = parser.parse("in-between 5 and 6 m").unwrap();
    assert_eq!(hyph.len(), 2);

    // Quoted measurement artifact handling
    let q = parser.parse("He shouted \"5 inches\" loud").unwrap();
    assert_eq!(q.len(), 1);
}

#[test]
fn registry_limits_pluralize_and_json_errors() {
    assert_eq!(pluralize_en_us(""), "");
    assert_eq!(pluralize_en_us("inch"), "inches");
    assert_eq!(pluralize_en_us("henry"), "henries");
    assert_eq!(pluralize_en_us("metre"), "metres");

    // Duplicate JSON keys rejected cleanly
    let dup = RegistryBuilder::new("en_US")
        .use_general_entities(false)
        .use_language_entities(false)
        .use_general_units(false)
        .use_language_units(false)
        .with_custom_entities_json(r#"{"a":{"dimensions":[]},"a":{"dimensions":[]}}"#)
        .build();
    assert!(dup.is_err());

    // Limit errors triggered
    let lim_bytes = RegistryBuilder::new("en_US")
        .with_custom_entities_json(r#"{"foo":{"dimensions":[]}}"#)
        .with_limits(RegistryLimits {
            max_json_bytes: 4,
            ..RegistryLimits::default()
        })
        .build();
    assert!(matches!(
        lim_bytes,
        Err(QuantulumError::ResourceLimitExceeded { .. })
    ));

    let lim_ctx = ContextDataset::from_json_with_limits(
        r#"[{"unit":"a","text":"b"},{"unit":"c","text":"d"}]"#,
        ContextDatasetLimits {
            max_entries: 1,
            ..ContextDatasetLimits::default()
        },
    );
    assert!(matches!(
        lim_ctx,
        Err(QuantulumError::ResourceLimitExceeded { .. })
    ));
}

#[test]
fn serialization_non_finite_uncertainty_and_spoken_currency() {
    let parser = QuantulumParser::new().unwrap();
    let gbp = parser.parse("£1.00 and -2.50 GBP").unwrap();
    assert_eq!(gbp.len(), 2);
    assert!(gbp[0].to_spoken().contains("pound"));
    assert!(gbp[1].to_spoken().starts_with("minus "));

    let mut q = Quantity::new(10.0, gbp[0].unit.clone());
    q.uncertainty = Some(f64::NAN);
    assert!(matches!(
        q.to_json(false, false),
        Err(QuantulumError::NonFiniteFloat {
            field: "uncertainty",
            ..
        })
    ));
}

#[test]
fn stage_7_1_inline_boundary_and_builder_regression_tests() {
    // Boundary: measurement at char offset 0 and ending at total_chars
    let inline0 = quantulum_rs::inline_parse("5 kg").unwrap();
    assert_eq!(inline0, "5 kg {five kilograms}");
    let expand0 = quantulum_rs::inline_parse_and_expand("5 kg").unwrap();
    assert_eq!(expand0, "five kilograms");

    // Custom registry + CommonWords + Disambiguator must all take effect in QuantulumParserBuilder
    let custom_reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(
                r#"{"blarg":{"surfaces":["blarg"],"symbols":["blg"],"entity":"length","dimensions":[]}}"#,
            )
            .build()
            .unwrap(),
    );
    let parser = QuantulumParser::builder()
        .registry(custom_reg)
        .common_words(CommonWords::from_words(["by"]))
        .disambiguator(Arc::new(CustomFirstDisambiguator))
        .build()
        .unwrap();

    // Verify custom registry unit is active
    let custom_out = parser.parse("7 blg").unwrap();
    assert_eq!(custom_out.len(), 1);
    assert_eq!(custom_out[0].unit.name, "blarg");

    // Verify CustomFirstDisambiguator (which picks last candidate via choose_unit/choose_entity)
    // overrides default HeuristicDisambiguator on multi-unit ("20 kt") and multi-entity ("5.5 kg/cm³")
    let heur_default = QuantulumParser::new().unwrap();
    let kt_default = heur_default.parse("20 kt").unwrap();
    let kt_custom = parser.parse("20 kt").unwrap();
    assert_ne!(kt_default[0].unit.name, kt_custom[0].unit.name);

    let conc_default = heur_default.parse("5.5 kg/cm³").unwrap();
    let conc_custom = parser.parse("5.5 kg/cm³").unwrap();
    assert_ne!(
        conc_default[0].unit.entity.name,
        conc_custom[0].unit.entity.name
    );

    // Ambiguous single unit with non-1 power ("10 C^2") preserves power in reconciled unit
    let c_sq = heur_default.parse("electric charge 10 C^2").unwrap();
    assert_eq!(c_sq.len(), 1);
    assert_eq!(c_sq[0].unit.name, "square coulomb");
}

#[test]
fn stage_7_1_context_limits_exact_boundaries_and_domain_cues() {
    // Exact boundary: json_str.len() == max_json_bytes and entries.len() == max_entries must succeed
    let ds_json = r#"[{"unit":"farad","text":"capacitor"}]"#;
    let exact_ok = ContextDataset::from_json_with_limits(
        ds_json,
        ContextDatasetLimits {
            max_json_bytes: ds_json.len(),
            max_entries: 1,
            max_tokens_per_entry: 8,
        },
    );
    assert!(exact_ok.is_ok());

    // DocumentTokens::window_words(None) returns up to 96 tokens (WINDOW_RADIUS_TOKENS * 2)
    let many_words = (0..120)
        .map(|i| format!("w{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let dt = quantulum_rs::DocumentTokens::new(&many_words);
    assert_eq!(dt.window_words(None).len(), 96);
    assert!(dt.window_words(Some((250, 255))).len() >= 96);

    // Domain cues disambiguate ambiguous units across entities
    let p = QuantulumParser::new().unwrap();
    assert_eq!(
        p.parse("The ship sailed at 20 kt.").unwrap()[0].unit.name,
        "knot"
    );
    assert_eq!(
        p.parse("The inductor has 10 H.").unwrap()[0]
            .unit
            .entity
            .name,
        "inductance"
    );
    assert_eq!(
        p.parse("The rail voltage is 12 V.").unwrap()[0]
            .unit
            .entity
            .name,
        "electric potential"
    );
    assert_eq!(
        p.parse("Rock density is 5.5 kg/cm³.").unwrap()[0]
            .unit
            .entity
            .name,
        "density"
    );
    assert_eq!(
        p.parse("Brine concentration is 5.5 kg/cm³.").unwrap()[0]
            .unit
            .entity
            .name,
        "concentration"
    );
}

#[test]
fn stage_7_2_numbers_vulgar_fractions_superscripts_and_extreme_midpoints() {
    let fracs = [
        ("¼", 0.25),
        ("½", 0.5),
        ("¾", 0.75),
        ("⅐", 1.0 / 7.0),
        ("⅑", 1.0 / 9.0),
        ("⅒", 0.1),
        ("⅓", 1.0 / 3.0),
        ("⅔", 2.0 / 3.0),
        ("⅕", 0.2),
        ("⅖", 0.4),
        ("⅗", 0.6),
        ("⅘", 0.8),
        ("⅙", 1.0 / 6.0),
        ("⅚", 5.0 / 6.0),
        ("⅛", 0.125),
        ("⅜", 0.375),
        ("⅝", 0.625),
        ("⅞", 0.875),
    ];
    for (sym, expected) in fracs {
        let c = extract_numeric_candidates(&format!("{sym} cup"));
        assert_eq!(c.len(), 1, "fraction {sym}");
        assert!((c[0].value - expected).abs() < 1e-12, "fraction {sym}");
    }

    // All superscript digits & signs in base^exp
    for (s, exp) in [
        ("2⁰", 1.0),
        ("2¹", 2.0),
        ("2²", 4.0),
        ("2⁵", 32.0),
        ("2⁶", 64.0),
        ("2⁷", 128.0),
        ("2⁸", 256.0),
        ("2⁹", 512.0),
        ("10⁺²", 100.0),
    ] {
        let c = extract_numeric_candidates(s);
        assert_eq!(c.len(), 1, "superscript {s}");
        assert!((c[0].value - exp).abs() < 1e-9, "superscript {s}");
    }

    // Mixed fraction, fourth/quarter, and negative-to-positive extreme finite range
    let mixed = extract_numeric_candidates("2 3/4 m and one quarter kg");
    assert!((mixed[0].value - 2.75).abs() < 1e-12);
    assert!((mixed[1].value - 0.25).abs() < 1e-12);

    let p = QuantulumParser::new().unwrap();
    let extreme = p.parse("-1e308 to 1e308 m").unwrap();
    assert_eq!(extreme.len(), 1);
    assert!(extreme[0].value.is_finite());
    assert_eq!(extreme[0].uncertainty, Some(1e308));
}

#[test]
fn stage_7_2_unit_scanner_exponents_operators_and_prefix_boundaries() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    // Word-attached currency prefix must not match
    let attached = scanner.scan_after_number("abc$5", 4, 5, &reg.units);
    assert!(attached.prefix.is_none());

    // Partial "squaredx" / "cubedx" must not match as squared/cubed
    let sqx = scanner.scan_after_number("10 m squaredx", 0, 2, &reg.units);
    assert_eq!(sqx.parts[0].power, 1);
    let cux = scanner.scan_after_number("10 m cubedx", 0, 2, &reg.units);
    assert_eq!(cux.parts[0].power, 1);

    // Unit superscript exponents 0..9 and negative sign
    for (expr, pow) in [
        ("5 m⁰", 0),
        ("5 m¹", 1),
        ("5 m⁴", 4),
        ("5 m⁵", 5),
        ("5 m⁶", 6),
        ("5 m⁷", 7),
        ("5 m⁸", 8),
        ("5 m⁹", 9),
        ("5 m⁻²", -2),
    ] {
        let res = scanner.scan_after_number(expr, 0, 1, &reg.units);
        assert_eq!(res.parts.len(), 1, "expr {expr}");
        assert_eq!(res.parts[0].power, pow, "expr {expr}");
    }

    // Inconsistent multiplication operators stop compound scan
    let mixed_ops = scanner.scan_after_number("5 m*kg·s", 0, 1, &reg.units);
    assert_eq!(mixed_ops.parts.len(), 2);
}

#[test]
fn stage_7_2_postprocess_common_words_uncertainty_and_wrappers() {
    let cw_txt = "# comment\n\nby\n";
    let cw = CommonWords::from_txt_with_limits(
        cw_txt,
        quantulum_rs::CommonWordsLimits {
            max_bytes: cw_txt.len(),
            max_words: 1,
        },
    )
    .unwrap();
    assert!(cw.contains("by"));
    assert!(!cw.contains("absent"));
    assert!(CommonWords::empty().is_empty());

    let reg = Registry::shared_en_us().unwrap();
    let raw = quantulum_rs::extract_measurements("$4.2 +/- 0.1B", &reg).unwrap();
    let post = quantulum_rs::postprocess_measurements("$4.2 +/- 0.1B", raw, &reg, &cw).unwrap();
    assert_eq!(post.len(), 1);
    assert!((post[0].value - 4.2e9).abs() < 1e3);
    assert!((post[0].uncertainty.unwrap() - 0.1e9).abs() < 1e2);

    let raw2 = quantulum_rs::extract_measurements("5 10 m", &reg).unwrap();
    let rec = quantulum_rs::reconcile_consecutive_quantities("5 10 m", raw2);
    assert_eq!(rec.len(), 2);
    assert_eq!(rec[0].unit_candidates[0].name, "dimensionless");
}

#[test]
fn stage_7_2_disambiguate_dataset_normalization_and_lexical_ties() {
    // ContextDataset normalized by total_chars: unequal lengths distinguish count/total_chars
    let ds_json = r#"[
        {"unit": "farad", "text": "capacitor"},
        {"unit": "degree fahrenheit", "text": "oven bake roast preheat thermometer temperature thermal"},
        {"unit": "concentration", "text": "saline"},
        {"unit": "density", "text": "granite basalt limestone sandstone marble slate"}
    ]"#;
    let ds = Arc::new(ContextDataset::from_json(ds_json).unwrap());
    let parser = QuantulumParser::builder()
        .context_dataset(ds)
        .build()
        .unwrap();

    // Both "capacitor" and "oven" match 1 token, but "farad" has shorter total_chars -> higher score
    let f_out = parser.parse("capacitor oven 12 F").unwrap();
    assert_eq!(f_out[0].unit.name, "farad");

    // Entity disambiguation via ContextDataset ("saline" -> concentration over density)
    let c_out = parser.parse("saline granite 5.5 kg/cm³").unwrap();
    assert_eq!(c_out[0].unit.entity.name, "concentration");
}
