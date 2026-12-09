use std::sync::Arc;

use quantulum_rs::{
    AnnotatedQuantity, Entity, Quantity, QuantulumParser, Registry, RegistryBuilder, Unit,
    extract_measurements, parse, parse_with_metadata, slice_char_span,
};

fn assert_all_available_spans_slice(input: &str, aq: &AnnotatedQuantity) {
    let q = &aq.quantity;
    if let Some((s, e)) = q.span {
        let sliced = slice_char_span(input, (s, e)).expect("valid quantity span");
        assert_eq!(q.surface.as_deref(), Some(sliced), "input={input:?}");
    }
    if let Some((ns, ne)) = aq.numeric_span() {
        let sliced = slice_char_span(input, (ns, ne)).expect("valid numeric_span");
        assert_eq!(aq.numeric_surface(), Some(sliced), "input={input:?}");
    }
    if let Some((us, ue)) = aq.unit_span() {
        let sliced = slice_char_span(input, (us, ue)).expect("valid unit_span");
        assert_eq!(aq.raw_unit(), Some(sliced), "input={input:?}");
    }
    let meta = aq.source_metadata();
    assert_eq!(meta.numeric_spans.len(), meta.numeric_surfaces.len());
    for (&sp, surf) in meta.numeric_spans.iter().zip(&meta.numeric_surfaces) {
        let sliced = slice_char_span(input, sp).expect("valid numeric component span");
        assert_eq!(sliced, surf.as_str(), "input={input:?}");
    }
    assert_eq!(meta.unit_spans.len(), meta.raw_units.len());
    for (&sp, surf) in meta.unit_spans.iter().zip(&meta.raw_units) {
        let sliced = slice_char_span(input, sp).expect("valid unit component span");
        assert_eq!(sliced, surf.as_str(), "input={input:?}");
    }
    for (sp, surf) in meta.numeric_components() {
        let sliced = slice_char_span(input, sp).expect("valid numeric component");
        assert_eq!(sliced, surf, "input={input:?}");
    }
    for (sp, surf) in meta.unit_components() {
        let sliced = slice_char_span(input, sp).expect("valid unit component");
        assert_eq!(sliced, surf, "input={input:?}");
    }
}

#[test]
fn stage_12_1_downstream_quantity_struct_literal_compatibility() {
    // Verify downstream struct literal construction with the original 6 public fields compiles
    // unchanged and matches `parse()` / `parse_with_metadata()` quantities.
    let parsed = parse("150 km/h").unwrap();
    let ann = parse_with_metadata("150 km/h").unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(ann.len(), 1);

    let constructed = Quantity {
        value: parsed[0].value,
        unit: parsed[0].unit.clone(),
        surface: parsed[0].surface.clone(),
        span: parsed[0].span,
        uncertainty: parsed[0].uncertainty,
        lang: parsed[0].lang.clone(),
    };
    assert_eq!(constructed, parsed[0]);
    assert_eq!(constructed, ann[0].quantity);

    let modified = constructed.with_vals(Some(200.0), None, None, None, None, None);
    assert_eq!(modified.value, 200.0);
    assert_eq!(modified.unit, parsed[0].unit);
    assert_eq!(modified.surface.as_deref(), Some("150 km/h"));
}

#[test]
fn stage_12_contiguous_numeric_and_unit_metadata() {
    for (input, exp_num, exp_num_span, exp_unit, exp_unit_span) in [
        ("150 km/h", "150", (0, 3), "km/h", (4, 8)),
        ("10kg", "10", (0, 2), "kg", (2, 4)),
        ("$250", "250", (1, 4), "$", (0, 1)),
        ("€1,500", "1,500", (1, 6), "€", (0, 1)),
        ("42.5 kilometres", "42.5", (0, 4), "kilometres", (5, 15)),
        (
            "one and one half miles",
            "one and one half",
            (0, 16),
            "miles",
            (17, 22),
        ),
        ("10^-12 barns", "10^-12", (0, 6), "barns", (7, 12)),
        ("0.25 W/(m*k)", "0.25", (0, 4), "W/(m*k)", (5, 12)),
        ("5 ± 0.2 kg", "5 ± 0.2", (0, 7), "kg", (8, 10)),
        ("10 000 dollars", "10 000", (0, 6), "dollars", (7, 14)),
    ] {
        let res = parse_with_metadata(input).unwrap();
        assert_eq!(res.len(), 1, "input={input:?}");
        let aq = &res[0];
        assert_eq!(aq.numeric_surface(), Some(exp_num), "input={input:?}");
        assert_eq!(aq.numeric_span(), Some(exp_num_span), "input={input:?}");
        assert_eq!(aq.raw_unit(), Some(exp_unit), "input={input:?}");
        assert_eq!(aq.unit_span(), Some(exp_unit_span), "input={input:?}");
        // Single contiguous fragments must not duplicate strings into multi-part vectors
        assert!(aq.source_metadata().numeric_spans.is_empty());
        assert!(aq.source_metadata().numeric_surfaces.is_empty());
        assert!(aq.source_metadata().unit_spans.is_empty());
        assert!(aq.source_metadata().raw_units.is_empty());
        assert_eq!(
            aq.source_metadata().numeric_components(),
            vec![(exp_num_span, exp_num)]
        );
        assert_eq!(
            aq.source_metadata().unit_components(),
            vec![(exp_unit_span, exp_unit)]
        );
        assert_all_available_spans_slice(input, aq);
    }
}

#[test]
fn stage_12_ranges_and_non_contiguous_fragments() {
    // "1 to 2 million" is parsed by numbers.rs as a single contiguous numeric range expression
    let r1_in = "1 to 2 million dollars";
    let r1 = parse_with_metadata(r1_in).unwrap();
    assert_eq!(r1.len(), 1);
    assert_eq!(r1[0].numeric_span(), Some((0, 14)));
    assert_eq!(r1[0].numeric_surface(), Some("1 to 2 million"));
    assert_eq!(r1[0].raw_unit(), Some("dollars"));
    assert_eq!(r1[0].unit_span(), Some((15, 22)));
    assert_all_available_spans_slice(r1_in, &r1[0]);

    let r2_in = "between 1 and 2 million dollars";
    let r2 = parse_with_metadata(r2_in).unwrap();
    assert_eq!(r2.len(), 1);
    assert_eq!(r2[0].numeric_span(), None);
    assert_eq!(r2[0].numeric_surface(), None);
    assert_eq!(r2[0].raw_unit(), Some("dollars"));
    assert_eq!(r2[0].unit_span(), Some((24, 31)));
    let m2 = r2[0].source_metadata();
    assert_eq!(m2.numeric_spans, vec![(8, 9), (14, 23)]);
    assert_eq!(m2.numeric_surfaces, vec!["1", "2 million"]);
    assert!(m2.unit_spans.is_empty());
    assert!(m2.raw_units.is_empty());
    assert_all_available_spans_slice(r2_in, &r2[0]);

    let r3_in = "2in-100in";
    let r3 = parse_with_metadata(r3_in).unwrap();
    assert_eq!(r3.len(), 1);
    assert_eq!(r3[0].numeric_span(), None);
    assert_eq!(r3[0].numeric_surface(), None);
    assert_eq!(r3[0].raw_unit(), Some("in"));
    assert_eq!(r3[0].unit_span(), Some((7, 9)));
    let m3 = r3[0].source_metadata();
    assert_eq!(m3.numeric_spans, vec![(0, 1), (4, 7)]);
    assert_eq!(m3.unit_spans, vec![(1, 3), (7, 9)]);
    assert_all_available_spans_slice(r3_in, &r3[0]);

    // Prefix + suffix currency around a number is non-contiguous
    let split_in = "$5/kg";
    let split = parse_with_metadata(split_in).unwrap();
    assert_eq!(split.len(), 1);
    assert_eq!(split[0].numeric_surface(), Some("5"));
    assert_eq!(split[0].numeric_span(), Some((1, 2)));
    assert_eq!(split[0].unit_span(), None);
    assert_eq!(split[0].raw_unit(), None);
    let ms = split[0].source_metadata();
    assert_eq!(ms.unit_spans, vec![(0, 1), (3, 5)]);
    assert_eq!(ms.raw_units, vec!["$", "kg"]);
    assert_all_available_spans_slice(split_in, &split[0]);
}

#[test]
fn stage_12_absent_inherited_synthetic_and_pruned_metadata() {
    // Dimensionless (absent unit)
    let dim_in = "Count is 42 today and 1990s";
    let dim = parse_with_metadata(dim_in).unwrap();
    assert_eq!(dim.len(), 2);
    for aq in &dim {
        assert_eq!(aq.raw_unit(), None);
        assert_eq!(aq.unit_span(), None);
        assert_all_available_spans_slice(dim_in, aq);
    }

    // Inherited unit in coordinated quantities
    let coord_in = "10 and 20 kg";
    let coord = parse_with_metadata(coord_in).unwrap();
    assert_eq!(coord.len(), 2);
    assert_eq!(coord[0].quantity.unit.name, "kilogram");
    assert_eq!(coord[0].numeric_surface(), Some("10"));
    assert_eq!(coord[0].numeric_span(), Some((0, 2)));
    assert_eq!(coord[0].raw_unit(), Some("kg"));
    assert_eq!(coord[0].unit_span(), Some((10, 12)));
    assert!(coord[0].source_metadata().unit_inherited);
    assert!(!coord[1].source_metadata().unit_inherited);
    assert_all_available_spans_slice(coord_in, &coord[0]);
    assert_all_available_spans_slice(coord_in, &coord[1]);

    // Synthetic unit ("absolute 20" -> kelvin)
    let syn_in = "absolute 20";
    let syn = parse_with_metadata(syn_in).unwrap();
    assert_eq!(syn.len(), 1);
    assert_eq!(syn[0].quantity.unit.name, "kelvin");
    assert_eq!(syn[0].numeric_surface(), Some("20"));
    assert_eq!(syn[0].numeric_span(), Some((9, 11)));
    assert_eq!(syn[0].raw_unit(), None);
    assert_eq!(syn[0].unit_span(), None);
    assert!(syn[0].source_metadata().unit_synthetic);
    assert_all_available_spans_slice(syn_in, &syn[0]);

    // Accounting currency with magnitude suffix ("($42.5M)")
    let acct_in = "Loss of ($42.5M) reported";
    let acct = parse_with_metadata(acct_in).unwrap();
    assert_eq!(acct.len(), 1);
    assert!((acct[0].quantity.value - (-42_500_000.0)).abs() < 1e-6);
    assert_eq!(acct[0].numeric_surface(), Some("42.5"));
    assert_eq!(acct[0].raw_unit(), Some("$"));
    assert_eq!(acct[0].unit_span(), Some((9, 10)));
    assert_all_available_spans_slice(acct_in, &acct[0]);

    // Pruned trailing preposition ("in") must truncate unit_span as well
    let pruned_in = "5 m in London";
    let pruned = parse_with_metadata(pruned_in).unwrap();
    assert_eq!(pruned.len(), 1);
    assert_eq!(pruned[0].quantity.unit.name, "metre");
    assert_eq!(pruned[0].raw_unit(), Some("m"));
    assert_eq!(pruned[0].unit_span(), Some((2, 3)));
    assert_all_available_spans_slice(pruned_in, &pruned[0]);

    // Magnitude suffix before unit ("5k miles" -> "miles")
    let mag_in = "5k miles";
    let mag = parse_with_metadata(mag_in).unwrap();
    assert_eq!(mag.len(), 1);
    assert!((mag[0].quantity.value - 5000.0).abs() < 1e-12);
    assert_eq!(mag[0].numeric_surface(), Some("5"));
    assert_eq!(mag[0].numeric_span(), Some((0, 1)));
    assert_eq!(mag[0].raw_unit(), Some("miles"));
    assert_eq!(mag[0].unit_span(), Some((3, 8)));
    assert!(mag[0].source_metadata().unit_spans.is_empty());
    assert_all_available_spans_slice(mag_in, &mag[0]);

    // Fuzz regression: intervening quantity between "between" and "1 and 2 million dollars"
    let between_in = "between a r 1 and 2 million dollars";
    let between = parse_with_metadata(between_in).unwrap();
    let mut prev_end = 0;
    for aq in &between {
        let (s, e) = aq.quantity.span.unwrap();
        assert!(
            s >= prev_end,
            "overlapping spans: prev_end={prev_end}, s={s}"
        );
        prev_end = e;
        assert_all_available_spans_slice(between_in, aq);
    }
}

#[test]
fn stage_12_unicode_multi_quantity_custom_and_malformed() {
    let uni_in = "Café 🚀 costs €1,500 and weighs 10² m² or 5 × 10^-3 kg.";
    let uni = parse_with_metadata(uni_in).unwrap();
    assert_eq!(uni.len(), 3);
    assert_eq!(uni[0].raw_unit(), Some("€"));
    assert_eq!(uni[1].raw_unit(), Some("m²"));
    assert_eq!(uni[2].raw_unit(), Some("kg"));
    for aq in &uni {
        assert_all_available_spans_slice(uni_in, aq);
    }

    // Custom units + parse_many / parse_many_with_metadata
    let reg = RegistryBuilder::new("en_US")
        .with_custom_entities_json(r#"{"widgetness": {"dimensions": [], "URI": null}}"#)
        .with_custom_units_json(
            r#"{"widget": {"surfaces": ["widget", "widgets"], "symbols": ["wg"], "entity": "widgetness"}}"#,
        )
        .build()
        .unwrap();
    let parser = QuantulumParser::from_registry(Arc::new(reg));
    let custom_in = "Shipped 7 widgets today";
    let custom = parser.parse_with_metadata(custom_in).unwrap();
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].raw_unit(), Some("widgets"));
    assert_eq!(custom[0].numeric_surface(), Some("7"));
    assert_all_available_spans_slice(custom_in, &custom[0]);

    let batch = parser
        .parse_many_with_metadata(&["7 widgets", "10 kg"])
        .unwrap();
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0][0].raw_unit(), Some("widgets"));
    assert_eq!(batch[1][0].raw_unit(), Some("kg"));
    assert_eq!(
        parser.parse_many(&["7 widgets", "10 kg"]).unwrap()[0][0],
        batch[0][0].quantity
    );

    // Malformed / incomplete parenthesized expressions
    for bad in ["0.25 W/(m*k", "0.25 W/()", "10 xyz"] {
        let res = parse_with_metadata(bad).unwrap();
        assert_eq!(res.len(), 1, "bad={bad:?}");
        assert_all_available_spans_slice(bad, &res[0]);
    }

    let _ = (
        Entity::new("x", vec![], None),
        Unit::new("y", Entity::new("x", vec![], None)),
    );
}

#[test]
fn stage_12_1_extract_measurements_unit_span_regression() {
    let reg = Registry::shared_en_us().unwrap();
    for (input, expected) in [
        ("$250", Some((0, 1))),
        ("150 km/h", Some((4, 8))),
        ("0.25 W/(m*k)", Some((5, 12))),
        ("42", None),
        ("$5/kg", None),
    ] {
        let cands = extract_measurements(input, &reg).unwrap();
        assert_eq!(cands.len(), 1, "input={input:?}");
        assert_eq!(cands[0].unit_span, expected, "input={input:?}");
    }
}

#[test]
fn stage_12_json_compat_and_equality_semantics() {
    let q = parse("150 km/h").unwrap().into_iter().next().unwrap();
    let aq = parse_with_metadata("150 km/h")
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(q, aq.quantity);

    // Default Quantity JSON omits extended metadata for upstream compatibility
    let default_json = q.to_json(false, false).unwrap();
    assert!(!default_json.contains("raw_unit"));
    assert!(!default_json.contains("source_metadata"));

    let nested_default = q.to_json(true, true).unwrap();
    assert!(!nested_default.contains("source_metadata"));

    // Legacy JSON without source_metadata deserializes cleanly into both Quantity and AnnotatedQuantity
    let legacy_deser = Quantity::from_json(&nested_default).unwrap();
    assert_eq!(legacy_deser, q);
    let legacy_ann = AnnotatedQuantity::from_json(&nested_default).unwrap();
    assert_eq!(legacy_ann.quantity, q);
    assert_eq!(legacy_ann.raw_unit(), None);

    // AnnotatedQuantity JSON preserves SourceMetadata across round-trip
    let ext_json = aq.to_json(true, true).unwrap();
    assert!(ext_json.contains("\"raw_unit\":\"km/h\""));
    assert!(ext_json.contains("\"source_metadata\""));
    let ext_deser = AnnotatedQuantity::from_json(&ext_json).unwrap();
    assert_eq!(ext_deser, aq);
    assert_eq!(ext_deser.raw_unit(), Some("km/h"));
    assert_eq!(ext_deser.numeric_surface(), Some("150"));
    assert_eq!(ext_deser.numeric_span(), Some((0, 3)));
    assert_eq!(ext_deser.unit_span(), Some((4, 8)));

    // Legacy Quantity::from_json still parses extended JSON cleanly
    let q_from_ext = Quantity::from_json(&ext_json).unwrap();
    assert_eq!(q_from_ext, q);
}
