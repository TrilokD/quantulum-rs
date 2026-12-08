//! Stage 5 end-to-end parser & contextual disambiguation tests.

use std::sync::Arc;

use serde_json::Value;

use quantulum_rs::{
    ContextDataset, ContextDatasetLimits, Disambiguator, Entity, HeuristicDisambiguator,
    QuantulumError, QuantulumParser, RegistryBuilder, Unit, parse,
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
