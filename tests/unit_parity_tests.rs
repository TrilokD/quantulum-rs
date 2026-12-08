//! Stage 3 differential tests against Python `quantulum3 0.11.0` (`tests/fixtures/unit_baseline.json`).

use serde_json::Value;

use quantulum_rs::{Registry, RegistryBuilder, extract_measurements};

const UNIT_BASELINE_JSON: &str = include_str!("fixtures/unit_baseline.json");

fn load_unit_baseline() -> Value {
    serde_json::from_str(UNIT_BASELINE_JSON).expect("unit_baseline.json is valid JSON")
}

#[test]
fn unit_extraction_matches_upstream_0_11_0_within_stage3_scope() {
    let baseline = load_unit_baseline();
    let reg = Registry::shared_en_us().unwrap();

    for case in baseline["cases"].as_array().unwrap() {
        let category = case["category"].as_str().unwrap();
        let input = case["input"].as_str().unwrap();
        let expected_items = case["expected"].as_array().unwrap();

        let actual = extract_measurements(input, &reg).expect("extract_measurements succeeds");

        // Intentional GH #212 defect correction: upstream 0.11.0 is nondeterministic on "-34 cm / kg"
        // (returning "-34 cm" under some PYTHONHASHSEED values), whereas quantulum-rs deterministically
        // returns "-34 cm / kg" (verified in gh_212_compound_unit_is_deterministic).
        if input == "-34 cm / kg" {
            assert_eq!(actual.len(), 1);
            assert_eq!(actual[0].surface, "-34 cm / kg");
            assert_eq!(actual[0].unit_candidates[0].name, "centimetre per kilogram");
            continue;
        }

        // Intentional Stage 3 dimensional-combination improvement: upstream 0.11.0 does not
        // combine repeated bases in "9.8 m/s/s" (returning "metre per second per second" / "unknown"),
        // whereas quantulum-rs combines second^-1 * second^-1 -> second^-2 ("metre per square second" / "acceleration").
        if input == "9.8 m/s/s" {
            assert_eq!(actual.len(), 1);
            assert_eq!(actual[0].surface, "9.8 m/s/s");
            assert_eq!(actual[0].unit_candidates[0].name, "metre per square second");
            assert_eq!(actual[0].entity_candidates[0].name, "acceleration");
            continue;
        }

        assert_eq!(
            actual.len(),
            expected_items.len(),
            "count mismatch for [{category}] {input:?}: actual={actual:?}"
        );

        for (act, exp) in actual.iter().zip(expected_items.iter()) {
            let exp_val = exp["value"].as_f64().unwrap();
            assert!(
                (act.value - exp_val).abs() < 1e-12,
                "value mismatch for [{category}] {input:?}: {} vs {}",
                act.value,
                exp_val
            );
            assert_eq!(
                act.surface,
                exp["surface"].as_str().unwrap(),
                "surface mismatch for [{category}] {input:?}"
            );
            let exp_span = (
                exp["span"][0].as_u64().unwrap() as usize,
                exp["span"][1].as_u64().unwrap() as usize,
            );
            assert_eq!(
                act.span, exp_span,
                "span mismatch for [{category}] {input:?}"
            );

            let exp_unit = exp["unit"].as_str().unwrap();
            let exp_entity = exp["entity"].as_str().unwrap();

            let unit_names: Vec<&str> = act
                .unit_candidates
                .iter()
                .map(|u| u.name.as_str())
                .collect();
            let entity_names: Vec<&str> = act
                .entity_candidates
                .iter()
                .map(|e| e.name.as_str())
                .collect();

            if category == "ambiguous" {
                // Stage 3 preserves all ambiguous candidates without premature disambiguation
                assert!(
                    unit_names.contains(&exp_unit),
                    "ambiguous unit candidates {unit_names:?} missing {exp_unit:?} for {input:?}"
                );
                assert!(
                    entity_names.contains(&exp_entity),
                    "ambiguous entity candidates {entity_names:?} missing {exp_entity:?} for {input:?}"
                );
            } else if act.unit_candidates.len() > 1 || act.entity_candidates.len() > 1 {
                // Compound or derived entity ambiguity (e.g. "5.5x10-3 kg/cm³" -> concentration vs density)
                assert!(
                    unit_names.contains(&exp_unit),
                    "unit candidates {unit_names:?} missing {exp_unit:?} for {input:?}"
                );
                assert!(
                    entity_names.contains(&exp_entity),
                    "entity candidates {entity_names:?} missing {exp_entity:?} for {input:?}"
                );
            } else {
                assert_eq!(
                    unit_names,
                    vec![exp_unit],
                    "unit mismatch for [{category}] {input:?}"
                );
                assert_eq!(
                    entity_names,
                    vec![exp_entity],
                    "entity mismatch for [{category}] {input:?}"
                );
            }
        }
    }
}

#[test]
fn custom_unit_measurement_extraction_matches_upstream() {
    let baseline = load_unit_baseline();
    let custom_case = &baseline["custom_unit_case"];
    let input = custom_case["input"].as_str().unwrap();
    let expected_items = custom_case["expected"].as_array().unwrap();

    let custom_json = r#"{
        "smoot": {
            "surfaces": ["smoot"],
            "entity": "length",
            "URI": "Smoot",
            "symbols": ["smt"],
            "dimensions": []
        }
    }"#;

    let reg = RegistryBuilder::new("en_US")
        .with_custom_units_json(custom_json)
        .build()
        .unwrap();

    let actual = extract_measurements(input, &reg).unwrap();
    assert_eq!(actual.len(), expected_items.len());
    for (act, exp) in actual.iter().zip(expected_items.iter()) {
        assert!((act.value - exp["value"].as_f64().unwrap()).abs() < 1e-12);
        assert_eq!(act.unit_candidates[0].name, exp["unit"].as_str().unwrap());
        assert_eq!(
            act.entity_candidates[0].name,
            exp["entity"].as_str().unwrap()
        );
        assert_eq!(act.surface, exp["surface"].as_str().unwrap());
        let exp_span = (
            exp["span"][0].as_u64().unwrap() as usize,
            exp["span"][1].as_u64().unwrap() as usize,
        );
        assert_eq!(act.span, exp_span);
    }
}

#[test]
fn gh_212_compound_unit_is_deterministic() {
    let reg = Registry::shared_en_us().unwrap();
    for _ in 0..50 {
        let res = extract_measurements("-34 cm / kg", &reg).unwrap();
        assert_eq!(res.len(), 1);
        assert!((res[0].value - (-34.0)).abs() < 1e-12);
        assert_eq!(res[0].surface, "-34 cm / kg");
        assert_eq!(res[0].span, (0, 11));
        assert_eq!(res[0].unit_candidates[0].name, "centimetre per kilogram");
    }
}
