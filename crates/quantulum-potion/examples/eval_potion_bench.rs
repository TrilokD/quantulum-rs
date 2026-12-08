use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use quantulum_potion::PotionDisambiguator;
use quantulum_rs::{QuantulumParser, parse};
use serde_json::Value;

fn eval_corpus(label: &str, path: &Path, parser: &QuantulumParser) {
    let raw = std::fs::read_to_string(path).unwrap();
    let corpus: Value = serde_json::from_str(&raw).unwrap();
    let cases = corpus["cases"].as_array().unwrap();

    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut fn_count = 0usize;
    let mut unit_correct = 0usize;
    let mut entity_correct = 0usize;

    for case in cases {
        let text = case["text"].as_str().unwrap();
        let expected = case["expected"].as_array().unwrap();
        let actual = parser.parse(text).unwrap();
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

    let p = tp as f64 / (tp + fp) as f64;
    let r = tp as f64 / (tp + fn_count) as f64;
    let f1 = 2.0 * p * r / (p + r);
    println!(
        "{label}: tp={tp} fp={fp} fn={fn_count} P={p:.4} R={r:.4} F1={f1:.4} unit_acc={:.4} ({unit_correct}/{tp}) entity_acc={:.4} ({entity_correct}/{tp})",
        unit_correct as f64 / tp as f64,
        entity_correct as f64 / tp as f64,
    );
}

fn main() {
    let model_dir = std::env::var("QUANTULUM_POTION_DIR")
        .unwrap_or_else(|_| r"C:\Users\Trilok\AppData\Local\Temp\quantulum3-potion-0.11.0".into());
    let potion = Arc::new(PotionDisambiguator::from_dir(&model_dir).expect("load potion"));
    let neural_parser = QuantulumParser::builder()
        .disambiguator(Arc::clone(&potion) as Arc<dyn quantulum_rs::Disambiguator>)
        .build()
        .unwrap();
    let heur_parser = QuantulumParser::new().unwrap();

    // 1. Differential probes
    let probes = [
        "The oven operates at 350 F.",
        "The capacitor has 10 F.",
        "Motor draws 17.0 A at startup.",
        "The wind speed reached 20 kt.",
        "Explosive yield was 20 kt TNT.",
        "🚀 traveled 10 km and paid €5!",
        "The screen has 250 nits brightness.",
        "The pipe has 2 in diameter.",
    ];
    println!("=== PROBES ===");
    for p in &probes {
        let res = neural_parser.parse(p).unwrap();
        let summary: Vec<String> = res
            .iter()
            .map(|q| {
                format!(
                    "({:?}, {}, {}, {:?})",
                    q.value, q.unit.name, q.unit.entity.name, q.span
                )
            })
            .collect();
        println!("RUST_NEURAL | {p} => [{}]", summary.join(", "));
    }

    // 2. Corpus evals
    println!("=== CORPORA ===");
    let root = Path::new(r"..\..");
    for (name, file) in [
        ("eval_corpus", "tests/fixtures/eval_corpus.json"),
        ("expanded_eval", "tests/fixtures/expanded_eval_corpus.json"),
        ("holdout_eval", "tests/fixtures/holdout_eval_corpus.json"),
    ] {
        let p = root.join(file);
        eval_corpus(&format!("{name} [rust-heur]"), &p, &heur_parser);
        eval_corpus(&format!("{name} [rust-neural]"), &p, &neural_parser);
    }

    // 3. Benchmark Rust neural vs heuristic on ambiguous probes
    let iters = 200usize;
    let t0 = Instant::now();
    for _ in 0..iters {
        for p in &probes {
            let _ = std::hint::black_box(parse(p).unwrap());
        }
    }
    let dt_heur = t0.elapsed();

    let t1 = Instant::now();
    for _ in 0..iters {
        for p in &probes {
            let _ = std::hint::black_box(neural_parser.parse(p).unwrap());
        }
    }
    let dt_neural = t1.elapsed();
    println!(
        "BENCH ({} x {} calls): rust_heur={:.3} ms ({:.3} us/call), rust_neural={:.3} ms ({:.3} us/call)",
        iters,
        probes.len(),
        dt_heur.as_secs_f64() * 1000.0,
        dt_heur.as_secs_f64() * 1e6 / (iters * probes.len()) as f64,
        dt_neural.as_secs_f64() * 1000.0,
        dt_neural.as_secs_f64() * 1e6 / (iters * probes.len()) as f64,
    );
}
