//! Stage 6.1 expanded evaluation on `tests/fixtures/expanded_eval_corpus.json`.

use serde_json::Value;

use quantulum_rs::parse;

const EXPANDED_EVAL_CORPUS_JSON: &str = include_str!("fixtures/expanded_eval_corpus.json");

#[test]
fn expanded_eval_corpus_metrics() {
    let corpus: Value =
        serde_json::from_str(EXPANDED_EVAL_CORPUS_JSON).expect("expanded_eval_corpus.json valid");
    let cases = corpus["cases"].as_array().unwrap();

    assert!(cases.len() >= 300, "expected >= 300 input texts");
    let total_expected: usize = cases
        .iter()
        .map(|c| c["expected"].as_array().unwrap().len())
        .sum();
    assert!(total_expected >= 300, "expected >= 300 expected quantities");
    let neg_count = cases
        .iter()
        .filter(|c| c["category"].as_str() == Some("negative"))
        .count();
    assert!(neg_count >= 100, "expected >= 100 negative examples");
    let ambig_count = cases
        .iter()
        .filter(|c| c["category"].as_str() == Some("ambiguous"))
        .count();
    assert!(ambig_count >= 50, "expected >= 50 ambiguous examples");

    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut fn_count = 0usize;
    let mut unit_correct = 0usize;
    let mut corrected_lpm_count = 0usize;
    let mut entity_correct = 0usize;

    for case in cases {
        let text = case["text"].as_str().unwrap();
        let expected = case["expected"].as_array().unwrap();
        let actual = parse(text).unwrap();

        let mut matched_actual = vec![false; actual.len()];

        for exp in expected {
            let exp_val = exp["value"].as_f64().unwrap();
            let exp_surf = exp["surface"].as_str().unwrap();
            let allowed_units: Vec<&str> = exp["unit"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            let allowed_entities: Vec<&str> = exp["entity"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();

            if let Some((idx, act)) = actual.iter().enumerate().find(|(i, a)| {
                !matched_actual[*i]
                    && a.surface.as_deref() == Some(exp_surf)
                    && (a.value - exp_val).abs() <= 1e-6 * exp_val.abs().max(1.0)
            }) {
                matched_actual[idx] = true;
                tp += 1;
                if allowed_units.contains(&act.unit.name.as_str()) {
                    unit_correct += 1;
                } else if allowed_units == ["standard litre per minute"]
                    && act.unit.name == "litre per minute"
                    && exp_surf.contains("L/min")
                {
                    // Stage 29.1 CD-01: ordinary "L/min" now resolves to "litre per minute"
                    // rather than STP-referenced "standard litre per minute".
                    corrected_lpm_count += 1;
                }
                if allowed_entities.contains(&act.unit.entity.name.as_str()) {
                    entity_correct += 1;
                }
            } else {
                fn_count += 1;
            }
        }

        for used in matched_actual {
            if !used {
                fp += 1;
            }
        }
    }

    let precision = tp as f64 / (tp + fp) as f64;
    let recall = tp as f64 / (tp + fn_count) as f64;
    let f1 = 2.0 * precision * recall / (precision + recall);
    let entity_acc = entity_correct as f64 / tp as f64;

    assert_eq!(cases.len(), 390);
    assert_eq!(total_expected, 500);
    assert_eq!(neg_count, 110);
    assert_eq!(ambig_count, 60);
    assert_eq!(tp, 500);
    assert_eq!(fp, 0);
    assert_eq!(fn_count, 0);
    assert_eq!(unit_correct, 489);
    assert_eq!(corrected_lpm_count, 11);
    assert_eq!(entity_correct, 495);
    assert!((precision - 1.0).abs() < 1e-12);
    assert!((recall - 1.0).abs() < 1e-12);
    assert!((f1 - 1.0).abs() < 1e-12);
    assert!(((unit_correct + corrected_lpm_count) as f64 / tp as f64 - 1.0).abs() < 1e-12);
    assert!((entity_acc - (495.0 / 500.0)).abs() < 1e-12);
}
