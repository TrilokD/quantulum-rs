//! Stage 5 reliability, Stage 4 hardening (extreme finite ranges & CommonWordsLimits),
//! concurrency, and cross-process determinism tests.

use std::sync::Arc;
use std::thread;
use std::time::Instant;

use quantulum_rs::{
    CommonWords, CommonWordsLimits, QuantulumError, QuantulumParser, RegistryBuilder, parse,
};

#[test]
fn extreme_finite_ranges_do_not_overflow_to_infinity() {
    let same_sign = parse("1e308 to 1.5e308 kg").unwrap();
    assert_eq!(same_sign.len(), 1);
    assert!(same_sign[0].value.is_finite());
    assert!((same_sign[0].value - 1.25e308).abs() / 1.25e308 < 1e-12);
    assert!(same_sign[0].uncertainty.unwrap().is_finite());

    let opp_sign = parse("-1e308 to 1e308 kg").unwrap();
    assert_eq!(opp_sign.len(), 1);
    assert!(opp_sign[0].value.is_finite());
    assert!((opp_sign[0].value - 0.0).abs() < 1e-12);
    assert!(opp_sign[0].uncertainty.unwrap().is_finite());
}

#[test]
fn common_words_limits_are_enforced() {
    let tiny_bytes = CommonWordsLimits {
        max_bytes: 5,
        max_words: 100,
    };
    assert!(matches!(
        CommonWords::from_txt_with_limits("hello\nworld\n", tiny_bytes),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "common-words bytes",
            ..
        })
    ));

    let tiny_words = CommonWordsLimits {
        max_bytes: 1024,
        max_words: 2,
    };
    assert!(matches!(
        CommonWords::from_txt_with_limits("one\ntwo\nthree\n", tiny_words),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "common-words entries",
            ..
        })
    ));
}

#[test]
fn concurrent_shared_and_custom_parsers_are_thread_safe() {
    let mut handles = Vec::new();
    for _ in 0..8 {
        handles.push(thread::spawn(|| {
            for _ in 0..25 {
                let res = parse("The package weighs 20 pounds and the box is 5 m.").unwrap();
                assert_eq!(res.len(), 2);
                assert_eq!(res[0].unit.name, "pound-mass");
                assert_eq!(res[1].unit.name, "metre");
            }
        }));
    }

    for i in 0..4 {
        handles.push(thread::spawn(move || {
            let custom_json =
                format!(r#"{{"unit_{i}": {{"entity": "length", "surfaces": ["unit{i}"]}}}}"#);
            let reg = Arc::new(
                RegistryBuilder::new("en_US")
                    .with_custom_units_json(custom_json)
                    .build()
                    .unwrap(),
            );
            let parser = QuantulumParser::from_registry(reg);
            let text = format!("5 unit{i}");
            let res = parser.parse(&text).unwrap();
            assert_eq!(res[0].unit.name, format!("unit_{i}"));
        }));
    }

    for h in handles {
        h.join().expect("thread completed cleanly");
    }
}

#[test]
fn stress_thousands_of_ambiguous_measurements_and_empty_inputs() {
    assert!(parse("").unwrap().is_empty());
    assert!(parse("   \t\n  ").unwrap().is_empty());

    let doc = "The package weighs 20 pounds. ".repeat(1_000);
    let t0 = Instant::now();
    let res = parse(&doc).unwrap();
    let elapsed = t0.elapsed();
    assert_eq!(res.len(), 1_000);
    assert!(res.iter().all(|q| q.unit.name == "pound-mass"));
    assert!(elapsed.as_secs_f64() < 10.0, "took {elapsed:?}");
}

#[test]
fn stage5_cross_process_determinism() {
    if std::env::var("QUANTULUM_RS_STAGE5_CHILD").as_deref() == Ok("1") {
        let res =
            parse("The ticket costs 20 pounds and temperature rose 10 degrees; 2½'.").unwrap();
        let summary: Vec<String> = res
            .iter()
            .map(|q| format!("{}:{}:{}", q.value, q.unit.name, q.unit.entity.name))
            .collect();
        println!("STAGE5_OUT={}", summary.join("|"));
        return;
    }

    let exe = std::env::current_exe().unwrap();
    let mut outputs = Vec::new();
    for _ in 0..3 {
        let out = std::process::Command::new(&exe)
            .env("QUANTULUM_RS_STAGE5_CHILD", "1")
            .arg("--exact")
            .arg("stage5_cross_process_determinism")
            .arg("--nocapture")
            .output()
            .expect("spawn child");
        assert!(out.status.success());
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout
            .lines()
            .find(|l| l.starts_with("STAGE5_OUT="))
            .expect("STAGE5_OUT line")
            .to_string();
        outputs.push(line);
    }
    assert_eq!(outputs[0], outputs[1]);
    assert_eq!(outputs[1], outputs[2]);
}
