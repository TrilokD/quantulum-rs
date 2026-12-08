//! Differential compatibility tests against Python `quantulum3 0.11.0`
//! (`tests/fixtures/numeric_baseline.json`).

use serde_json::Value;

use quantulum_rs::{clean_text, extract_numeric_candidates, extract_spellout_values};

const NUMERIC_BASELINE_JSON: &str = include_str!("fixtures/numeric_baseline.json");

fn load_numeric_baseline() -> Value {
    serde_json::from_str(NUMERIC_BASELINE_JSON).expect("numeric_baseline.json is valid JSON")
}

#[test]
fn clean_text_matches_upstream_0_11_0() {
    let baseline = load_numeric_baseline();
    for case in baseline["clean_text_cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected = case["cleaned"].as_str().unwrap();
        let (actual, map) = clean_text(input);
        assert_eq!(actual, expected, "clean_text mismatch for {input:?}");
        assert_eq!(map.orig_char_len(), input.chars().count());
    }
}

#[test]
fn spellout_extraction_matches_upstream_0_11_0() {
    let baseline = load_numeric_baseline();
    for case in baseline["spellout_cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected_items = case["expected"].as_array().unwrap();
        let actual = extract_spellout_values(input);

        let expected_vals: Vec<&str> = expected_items
            .iter()
            .map(|v| v["new_surface"].as_str().unwrap())
            .collect();
        let actual_vals: Vec<&str> = actual.iter().map(|v| v.new_surface.as_str()).collect();
        assert_eq!(
            actual_vals, expected_vals,
            "spellout mismatch for {input:?}"
        );

        for (act, exp) in actual.iter().zip(expected_items.iter()) {
            let exp_span = (
                exp["old_span"][0].as_u64().unwrap() as usize,
                exp["old_span"][1].as_u64().unwrap() as usize,
            );
            assert_eq!(act.old_span, exp_span, "span mismatch for {input:?}");
        }
    }
}

#[test]
fn numeric_candidates_match_upstream_0_11_0() {
    let baseline = load_numeric_baseline();
    for case in baseline["numeric_cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected_items = case["expected"].as_array().unwrap();
        let actual = extract_numeric_candidates(input);

        // Intentional GH #87 defect correction: upstream 0.11.0 splits "2^4" into [2.0, 4.0],
        // whereas quantulum-rs parses standalone exponentials as 16.0.
        if input == "2^4" {
            assert_eq!(actual.len(), 1);
            assert!((actual[0].value - 16.0).abs() < 1e-12);
            continue;
        }

        assert_eq!(
            actual.len(),
            expected_items.len(),
            "candidate count mismatch for {input:?}: actual={actual:?}"
        );

        for (act, exp) in actual.iter().zip(expected_items.iter()) {
            let exp_val = exp["value"].as_f64().unwrap();
            assert!(
                (act.value - exp_val).abs() < 1e-12,
                "value mismatch for {input:?}: {} vs {}",
                act.value,
                exp_val
            );
            let exp_uncert = exp["uncertainty"].as_f64();
            match (act.uncertainty, exp_uncert) {
                (Some(a), Some(e)) => {
                    assert!((a - e).abs() < 1e-12, "uncert mismatch for {input:?}")
                }
                (None, None) => {}
                _ => panic!("uncertainty presence mismatch for {input:?}: {act:?} vs {exp:?}"),
            }
            assert_eq!(
                act.surface,
                exp["surface"].as_str().unwrap(),
                "surface mismatch for {input:?}"
            );
            let exp_span = (
                exp["span"][0].as_u64().unwrap() as usize,
                exp["span"][1].as_u64().unwrap() as usize,
            );
            assert_eq!(act.span, exp_span, "span mismatch for {input:?}");
        }
    }
}
