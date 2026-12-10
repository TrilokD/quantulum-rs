//! Stage 5 end-to-end parser & contextual disambiguation tests.

use std::sync::Arc;

use serde_json::Value;

use quantulum_rs::{
    ContextDataset, ContextDatasetLimits, Disambiguator, Entity, HeuristicDisambiguator,
    QuantulumError, QuantulumParser, RegistryBuilder, Unit, UnitPreferences, parse,
};

const DISAMBIG_BASELINE_JSON: &str = include_str!("fixtures/disambiguation_baseline.json");

fn load_baseline() -> Value {
    serde_json::from_str(DISAMBIG_BASELINE_JSON).expect("disambiguation_baseline.json valid")
}

#[test]
fn unambiguous_end_to_end_cases_match_upstream_0_11_0() {
    let baseline = load_baseline();
    for case in baseline["cases"].as_array().unwrap() {
        let cat = case["category"].as_str().unwrap();
        if !cat.starts_with("unambig_") {
            continue;
        }
        let input = case["input"].as_str().unwrap();
        let expected = case["expected_heuristic"].as_array().unwrap();
        let actual = parse(input).expect("parse succeeds");

        assert_eq!(actual.len(), expected.len(), "count mismatch for {input:?}");
        for (act, exp) in actual.iter().zip(expected.iter()) {
            assert!((act.value - exp["value"].as_f64().unwrap()).abs() < 1e-12);
            assert_eq!(act.unit.name, exp["unit"].as_str().unwrap());
            assert_eq!(act.unit.entity.name, exp["entity"].as_str().unwrap());
            assert_eq!(act.surface.as_deref(), exp["surface"].as_str());
            let exp_span = (
                exp["span"][0].as_u64().unwrap() as usize,
                exp["span"][1].as_u64().unwrap() as usize,
            );
            assert_eq!(act.span, Some(exp_span));
        }
    }
}

#[test]
fn default_rust_heuristic_disambiguates_semantic_contexts() {
    // Currency vs mass
    let mass = parse("The package weighs 20 pounds.").unwrap();
    assert_eq!(mass[0].unit.name, "pound-mass");
    assert_eq!(mass[0].unit.entity.name, "mass");

    let curr = parse("The ticket costs 20 pounds.").unwrap();
    assert_eq!(curr[0].unit.name, "pound sterling");
    assert_eq!(curr[0].unit.entity.name, "currency");

    // Angle vs temperature / charge ("C" is ambiguous: centavo, coulomb, degree Celsius)
    let ang = parse("Rotate the shaft by 10 degrees.").unwrap();
    assert_eq!(ang[0].unit.name, "degree angle");
    assert_eq!(ang[0].unit.entity.name, "angle");

    let temp = parse("The temperature increased by 25 C.").unwrap();
    assert_eq!(temp[0].unit.name, "degree Celsius");
    assert_eq!(temp[0].unit.entity.name, "temperature");

    let charge = parse("The battery electric charge is 25 C.").unwrap();
    assert_eq!(charge[0].unit.name, "coulomb");
    assert_eq!(charge[0].unit.entity.name, "charge");

    // Multiple ambiguous quantities in one document with separated ±48-token local windows
    let filler = "word ".repeat(60);
    let multi_text = format!("The package weighs 20 pounds. {filler}The ticket costs 20 pounds.");
    let multi = parse(&multi_text).unwrap();
    assert_eq!(multi.len(), 2);
    assert_eq!(multi[0].unit.name, "pound-mass");
    assert_eq!(multi[1].unit.name, "pound sterling");

    // Entity disambiguation on unnamed compound unit (density vs concentration)
    let dens = parse("The density of this rock is 5.5 kg/cm³").unwrap();
    assert_eq!(dens[0].unit.entity.name, "density");

    let conc = parse("The salt concentration of this brine is 5.5 kg/cm³").unwrap();
    assert_eq!(conc[0].unit.entity.name, "concentration");
}

#[test]
fn zero_score_and_tie_breaking_fallback_are_deterministic() {
    let h = HeuristicDisambiguator::new();
    let e1 = Entity::new("e1", vec![], None);
    let e2 = Entity::new("e2", vec![], None);
    let u_b = Arc::new(Unit::new("beta", e1));
    let u_a = Arc::new(Unit::new("alpha", e2));
    // Intentionally pass unsorted slice [beta, alpha] to verify deterministic name tie-break
    let cands = vec![u_b, u_a];

    // Zero-score context -> alphabetically first ("alpha", index 1)
    assert_eq!(
        h.choose_unit("x", "no relevant context 5 x", &cands, Some((20, 23))),
        1
    );

    // Context-free ambiguous symbol in full parser
    let r1 = parse("20 kt").unwrap();
    let r2 = parse("20 kt").unwrap();
    assert_eq!(r1, r2);
}

#[test]
fn external_context_dataset_drives_disambiguation_and_validates_limits() {
    let ds_json = r#"[
        {"unit": "minute of arc", "text": "The telescope resolved a binary star separated by 12 minutes of arc."},
        {"unit": "minute", "text": "Boil the pasta in salted water for 8 minutes until tender."}
    ]"#;
    let ds = Arc::new(ContextDataset::from_json(ds_json).unwrap());
    let parser = QuantulumParser::builder()
        .context_dataset(ds)
        .build()
        .unwrap();

    let arc = parser.parse("The telescope observed 15 minutes.").unwrap();
    assert_eq!(arc[0].unit.name, "minute of arc");

    let time = parser.parse("Boil the pasta for 15 minutes.").unwrap();
    assert_eq!(time[0].unit.name, "minute");

    // Invalid JSON
    assert!(matches!(
        ContextDataset::from_json("{not valid json"),
        Err(QuantulumError::Json(_))
    ));

    // Oversized JSON
    let tiny_limits = ContextDatasetLimits {
        max_json_bytes: 16,
        ..ContextDatasetLimits::default()
    };
    assert!(matches!(
        ContextDataset::from_json_with_limits(ds_json, tiny_limits),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "context dataset JSON bytes",
            ..
        })
    ));

    // Too many entries
    let entry_limits = ContextDatasetLimits {
        max_entries: 1,
        ..ContextDatasetLimits::default()
    };
    assert!(matches!(
        ContextDataset::from_json_with_limits(ds_json, entry_limits),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "context dataset entries",
            ..
        })
    ));
}

#[test]
fn custom_registry_parser_and_unicode_context() {
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(
                r#"{"smoot": {"entity": "length", "surfaces": ["smoot"], "symbols": ["smt"]}}"#,
            )
            .build()
            .unwrap(),
    );
    let parser = QuantulumParser::from_registry(reg);
    let res = parser
        .parse("🚀 The bridge costs €5 and spans 364.4 smoots.")
        .unwrap();
    assert_eq!(res.len(), 2);
    assert_eq!(res[0].unit.name, "euro");
    assert_eq!(res[1].unit.name, "smoot");
    assert_eq!(res[1].surface.as_deref(), Some("364.4 smoots"));
}

#[test]
fn context_dataset_tie_breaking_count_lexical_and_preferences() {
    // 1. rel == best_rel && count > best_count (both have rel = 1.0, higher raw count wins)
    let ds_count = Arc::new(
        ContextDataset::from_json(
            r#"[
                {"unit": "minute of arc", "text": "alpha"},
                {"unit": "foot", "text": "alpha beta"}
            ]"#,
        )
        .unwrap(),
    );
    let parser_count = QuantulumParser::builder()
        .context_dataset(ds_count)
        .build()
        .unwrap();
    let res = parser_count.parse("alpha beta 2'").unwrap();
    assert_eq!(res[0].unit.name, "foot");

    // Reverse: minute of arc has count=2, foot has count=1
    let ds_count_rev = Arc::new(
        ContextDataset::from_json(
            r#"[
                {"unit": "minute of arc", "text": "alpha beta"},
                {"unit": "foot", "text": "alpha"}
            ]"#,
        )
        .unwrap(),
    );
    let parser_count_rev = QuantulumParser::builder()
        .context_dataset(ds_count_rev)
        .build()
        .unwrap();
    let res_rev = parser_count_rev.parse("alpha beta 2'").unwrap();
    assert_eq!(res_rev[0].unit.name, "minute of arc");

    // 2. rel == best_rel && count == best_count && lex > best_lex
    let ds_zero = Arc::new(
        ContextDataset::from_json(
            r#"[
                {"unit": "minute of arc", "text": "unusedcue"},
                {"unit": "foot", "text": "unusedcue"}
            ]"#,
        )
        .unwrap(),
    );
    let parser_lex = QuantulumParser::builder()
        .context_dataset(ds_zero)
        .build()
        .unwrap();
    let res_lex = parser_lex.parse("The cable length is 2' long.").unwrap();
    assert_eq!(res_lex[0].unit.name, "foot");

    // 2b. Higher dataset rel beats higher lexical score (guards rel == best_rel check)
    let ds_rel_beats_lex = Arc::new(
        ContextDataset::from_json(
            r#"[
                {"unit": "minute of arc", "text": "telescope"},
                {"unit": "foot", "text": "unusedcue"}
            ]"#,
        )
        .unwrap(),
    );
    let parser_rel_beats_lex = QuantulumParser::builder()
        .context_dataset(ds_rel_beats_lex)
        .build()
        .unwrap();
    let res_rel_beats_lex = parser_rel_beats_lex
        .parse("telescope cable length is 2' long.")
        .unwrap();
    assert_eq!(res_rel_beats_lex[0].unit.name, "minute of arc");

    // 2c. Equal rel (1.0) with higher dataset count beats higher lexical score (guards count == best_count check)
    let ds_count_beats_lex = Arc::new(
        ContextDataset::from_json(
            r#"[
                {"unit": "minute of arc", "text": "alpha beta"},
                {"unit": "foot", "text": "alpha"}
            ]"#,
        )
        .unwrap(),
    );
    let parser_count_beats_lex = QuantulumParser::builder()
        .context_dataset(ds_count_beats_lex)
        .build()
        .unwrap();
    let res_count_beats_lex = parser_count_beats_lex
        .parse("alpha beta cable length is 2' long.")
        .unwrap();
    assert_eq!(res_count_beats_lex[0].unit.name, "minute of arc");

    // 3. rel == best_rel && count == best_count && lex == best_lex && pref_is_better
    let ds_tie = Arc::new(
        ContextDataset::from_json(
            r#"[
                {"unit": "minute of arc", "text": "alpha"},
                {"unit": "foot", "text": "alpha"}
            ]"#,
        )
        .unwrap(),
    );
    let mut prefs_arc = UnitPreferences::new();
    prefs_arc
        .prefer_for_surface("'", &["minute of arc", "foot"])
        .unwrap();
    let parser_pref_arc = QuantulumParser::builder()
        .context_dataset(Arc::clone(&ds_tie))
        .unit_preferences(prefs_arc)
        .build()
        .unwrap();
    assert_eq!(
        parser_pref_arc.parse("alpha 2'").unwrap()[0].unit.name,
        "minute of arc"
    );

    let mut prefs_foot = UnitPreferences::new();
    prefs_foot
        .prefer_for_surface("'", &["foot", "minute of arc"])
        .unwrap();
    let parser_pref_foot = QuantulumParser::builder()
        .context_dataset(ds_tie)
        .unit_preferences(prefs_foot)
        .build()
        .unwrap();
    assert_eq!(
        parser_pref_foot.parse("alpha 2'").unwrap()[0].unit.name,
        "foot"
    );
}
