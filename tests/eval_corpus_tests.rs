//! Independent correctness evaluation on frozen `tests/fixtures/eval_corpus.json`.

use serde_json::Value;

use quantulum_rs::parse;

const EVAL_CORPUS_JSON: &str = include_str!("fixtures/eval_corpus.json");

#[test]
fn independent_eval_corpus_precision_recall_f1_unit_entity_accuracy() {
    let corpus: Value = serde_json::from_str(EVAL_CORPUS_JSON).expect("eval_corpus.json valid");
    let cases = corpus["cases"].as_array().unwrap();

    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut fn_count = 0usize;
    let mut unit_correct = 0usize;
    let mut entity_correct = 0usize;

    for case in cases {
        let _domain = case["domain"].as_str().unwrap();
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
                    && (a.value - exp_val).abs() <= 1e-9 * exp_val.abs().max(1.0)
            }) {
                matched_actual[idx] = true;
                tp += 1;
                if allowed_units.contains(&act.unit.name.as_str()) {
                    unit_correct += 1;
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
    let unit_acc = unit_correct as f64 / tp as f64;
    let entity_acc = entity_correct as f64 / tp as f64;

    // Stage 6.1 verified metrics on frozen eval_corpus.json (without external CommonWords):
    // - A1 fixed: "450 km/h at" no longer absorbs "at" -> "450 km/h" (kilometre per hour)
    // - A2 fixed: "5 pm in" re-filters "5 pm" as time expression -> 0 FP
    // - A3 fixed: "65 Wh" -> entity "energy" via one-step entity dimension cancellation
    // - Remaining 2 mismatches reflect upstream quantulum3 unit/disambiguation choices:
    //   * "250 ml" -> "cubic centimetre" (expected "millilitre")
    //   * "20 kt" -> "kiloton" / entity "energy" (expected "mass"/"speed")
    assert_eq!(tp, 23);
    assert_eq!(fp, 0);
    assert_eq!(fn_count, 0);
    assert_eq!(unit_correct, 22);
    assert_eq!(entity_correct, 22);
    assert!((precision - 1.0).abs() < 1e-12);
    assert!((recall - 1.0).abs() < 1e-12);
    assert!((f1 - 1.0).abs() < 1e-12);
    assert!((unit_acc - (22.0 / 23.0)).abs() < 1e-12);
    assert!((entity_acc - (22.0 / 23.0)).abs() < 1e-12);
}
