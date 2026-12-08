//! Stage 7 frozen unseen holdout evaluation on `tests/fixtures/holdout_eval_corpus.json`.

use serde_json::Value;

use quantulum_rs::parse;

const HOLDOUT_EVAL_CORPUS_JSON: &str = include_str!("fixtures/holdout_eval_corpus.json");

#[test]
fn holdout_eval_corpus_metrics() {
    let corpus: Value =
        serde_json::from_str(HOLDOUT_EVAL_CORPUS_JSON).expect("holdout_eval_corpus.json valid");
    let cases = corpus["cases"].as_array().unwrap();

    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut fn_count = 0usize;
    let mut unit_correct = 0usize;
    let mut entity_correct = 0usize;
    let mut span_exact = 0usize;

    for case in cases {
        let text = case["text"].as_str().unwrap();
        let expected = case["expected"].as_array().unwrap();
        let actual = parse(text).unwrap();

        let mut matched_actual = vec![false; actual.len()];

        for exp in expected {
            let exp_val = exp["value"].as_f64().unwrap();
            let exp_surf = exp["surface"].as_str().unwrap();
            let exp_span = (
                exp["span"][0].as_u64().unwrap() as usize,
                exp["span"][1].as_u64().unwrap() as usize,
            );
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
                if act.span == Some(exp_span) {
                    span_exact += 1;
                }
                if allowed_units.contains(&act.unit.name.as_str()) {
                    unit_correct += 1;
                } else {
                    eprintln!(
                        "HOLDOUT UNIT MISMATCH in {text:?}: surf={:?} got={:?} expected={allowed_units:?}",
                        act.surface, act.unit.name
                    );
                }
                if allowed_entities.contains(&act.unit.entity.name.as_str()) {
                    entity_correct += 1;
                } else {
                    eprintln!(
                        "HOLDOUT ENTITY MISMATCH in {text:?}: surf={:?} got={:?} expected={allowed_entities:?}",
                        act.surface, act.unit.entity.name
                    );
                }
            } else {
                fn_count += 1;
                eprintln!("HOLDOUT FN in {text:?}: expected surf={exp_surf:?} val={exp_val}");
            }
        }

        for (i, used) in matched_actual.iter().enumerate() {
            if !used {
                fp += 1;
                eprintln!(
                    "HOLDOUT FP in {text:?}: got surf={:?} val={} unit={:?} entity={:?} span={:?}",
                    actual[i].surface,
                    actual[i].value,
                    actual[i].unit.name,
                    actual[i].unit.entity.name,
                    actual[i].span,
                );
            }
        }
    }

    let precision = tp as f64 / (tp + fp) as f64;
    let recall = tp as f64 / (tp + fn_count) as f64;
    let f1 = 2.0 * precision * recall / (precision + recall);
    let unit_acc = unit_correct as f64 / tp as f64;
    let entity_acc = entity_correct as f64 / tp as f64;
    let span_acc = span_exact as f64 / tp as f64;

    eprintln!(
        "HOLDOUT EVAL (Rust): cases={}, expected={}, tp={}, fp={}, fn={}, P={:.4}, R={:.4}, F1={:.4}, unit_acc={}/{} ({:.4}), entity_acc={}/{} ({:.4}), exact_span={}/{} ({:.4})",
        cases.len(),
        tp + fn_count,
        tp,
        fp,
        fn_count,
        precision,
        recall,
        f1,
        unit_correct,
        tp,
        unit_acc,
        entity_correct,
        tp,
        entity_acc,
        span_exact,
        tp,
        span_acc
    );

    // Emit JSON dump marker lines only if requested via env? No, just assert non-degenerate baseline.
    assert!(tp > 0);
}
