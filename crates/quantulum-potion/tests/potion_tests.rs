use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use quantulum_potion::{
    FallbackPolicy, MAX_CHARS, MAX_REL, PotionDisambiguator, PotionError, PotionOptions, featurize,
    token_case, window,
};
use quantulum_rs::QuantulumParser;

fn local_potion_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QUANTULUM_POTION_DIR") {
        let pb = PathBuf::from(p);
        if pb.join("model.onnx").exists() {
            return Some(pb);
        }
    }
    let temp_dir = Path::new(r"C:\Users\Trilok\AppData\Local\Temp\quantulum3-potion-0.11.0");
    if temp_dir.join("model.onnx").exists() {
        return Some(temp_dir.to_path_buf());
    }
    None
}

fn make_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantulum_potion_test_{}_{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn token_case_matches_upstream() {
    assert_eq!(token_case("hello"), 0);
    assert_eq!(token_case("1234"), 0);
    assert_eq!(token_case("°c"), 0);
    assert_eq!(token_case("Hello"), 1);
    assert_eq!(token_case("Celsius"), 1);
    assert_eq!(token_case("F"), 2);
    assert_eq!(token_case("KM"), 2);
    assert_eq!(token_case("A"), 2);
    assert_eq!(token_case("mB"), 3);
    assert_eq!(token_case("kWh"), 3);
    assert_eq!(token_case("aB"), 3);
}

#[test]
fn window_crops_unicode_safely_by_char_offsets() {
    let text = "🚀".repeat(800) + " 10 m " + &"🌍".repeat(800);
    let span = (801, 805);
    let (cropped, rel_span) = window(&text, Some(span), MAX_CHARS);
    assert!(cropped.chars().count() <= MAX_CHARS);
    let (rs, re) = rel_span.unwrap();
    let sliced: String = cropped.chars().skip(rs).take(re - rs).collect();
    assert_eq!(sliced, "10 m");

    let (no_span_crop, no_span) = window(&text, None, 100);
    assert_eq!(no_span, None);
    assert_eq!(no_span_crop.chars().count(), 100);
}

#[test]
fn from_dir_validates_errors_and_bounds() {
    let missing = make_temp_dir("missing");
    fs::remove_dir_all(&missing).unwrap();
    assert!(matches!(
        PotionDisambiguator::from_dir(&missing),
        Err(PotionError::Io { .. })
    ));

    let bad_threads = make_temp_dir("bad_threads");
    let err = PotionDisambiguator::from_dir_with_options(
        &bad_threads,
        PotionOptions {
            intra_threads: 0,
            fallback_policy: FallbackPolicy::Heuristic,
        },
    )
    .unwrap_err();
    assert!(matches!(err, PotionError::InvalidConfig(_)));
    let _ = fs::remove_dir_all(&bad_threads);

    let bad_mode = make_temp_dir("bad_mode");
    fs::write(
        bad_mode.join("config.json"),
        r#"{"text_mode":"cleaned","use_case":true}"#,
    )
    .unwrap();
    let err = PotionDisambiguator::from_dir(&bad_mode).unwrap_err();
    assert!(matches!(err, PotionError::InvalidConfig(_)));
    let _ = fs::remove_dir_all(&bad_mode);

    let empty_labels = make_temp_dir("empty_labels");
    fs::write(empty_labels.join("labels.json"), "[]").unwrap();
    let err = PotionDisambiguator::from_dir(&empty_labels).unwrap_err();
    assert!(matches!(err, PotionError::InvalidConfig(_)));
    let _ = fs::remove_dir_all(&empty_labels);

    let dup_labels = make_temp_dir("dup_labels");
    fs::write(dup_labels.join("labels.json"), r#"["metre","metre"]"#).unwrap();
    let err = PotionDisambiguator::from_dir(&dup_labels).unwrap_err();
    assert!(matches!(err, PotionError::InvalidConfig(_)));
    let _ = fs::remove_dir_all(&dup_labels);

    let big_cfg = make_temp_dir("big_cfg");
    fs::write(big_cfg.join("config.json"), vec![b' '; 70_000]).unwrap();
    let err = PotionDisambiguator::from_dir(&big_cfg).unwrap_err();
    assert!(matches!(err, PotionError::FileTooLarge { .. }));
    let _ = fs::remove_dir_all(&big_cfg);
}

#[test]
fn potion_disambiguator_inference_and_thread_safety_if_model_present() {
    let Some(dir) = local_potion_dir() else {
        eprintln!("Skipping ONNX model test: local potion model directory not found");
        return;
    };

    let potion = Arc::new(PotionDisambiguator::from_dir(&dir).expect("load potion model"));
    assert_eq!(potion.labels().len(), 65);
    assert!(potion.config().use_case);

    // Verify featurize handles empty and Unicode inputs cleanly
    let tok = tokenizers::Tokenizer::from_file(dir.join("tokenizer.json")).unwrap();
    let empty_feat = featurize(&tok, "", None, true, MAX_CHARS).unwrap();
    assert_eq!(empty_feat.ids, vec![0]);
    assert_eq!(empty_feat.flags, vec![0]);
    assert_eq!(empty_feat.rel, vec![MAX_REL as i64]);
    assert_eq!(empty_feat.case, Some(vec![0]));

    let logits = potion
        .predict_logits("The oven temperature is 350 F.", Some((24, 29)))
        .unwrap();
    assert_eq!(logits.len(), 65);
    assert!(logits.iter().all(|v| v.is_finite()));

    let parser = QuantulumParser::builder()
        .disambiguator(Arc::clone(&potion) as Arc<dyn quantulum_rs::Disambiguator>)
        .build()
        .unwrap();

    let temp_res = parser.parse("The oven operates at 350 F.").unwrap();
    assert_eq!(temp_res.len(), 1);
    assert_eq!(temp_res[0].unit.name, "degree fahrenheit");

    let cap_res = parser.parse("The capacitor has 10 F.").unwrap();
    assert_eq!(cap_res.len(), 1);
    assert_eq!(cap_res[0].unit.name, "farad");

    // Concurrent multi-threaded inference must be deterministic and safe
    let inputs = [
        "The oven operates at 350 F.",
        "The capacitor has 10 F.",
        "🚀 traveled 10 km and paid €5!",
        "The wind speed reached 20 kt.",
    ];
    let baseline: Vec<_> = inputs.iter().map(|s| parser.parse(s).unwrap()).collect();

    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                for (i, inp) in inputs.iter().enumerate() {
                    let res = parser.parse(inp).unwrap();
                    assert_eq!(res.len(), baseline[i].len());
                    for (a, b) in res.iter().zip(baseline[i].iter()) {
                        assert_eq!(a.unit.name, b.unit.name);
                        assert_eq!(a.unit.entity.name, b.unit.entity.name);
                        assert_eq!(a.span, b.span);
                    }
                }
            });
        }
    });

    // Stage 14: UnitPreferences validated against registry without overriding confident neural predictions
    let mut prefs = quantulum_rs::UnitPreferences::new();
    prefs
        .prefer_for_surface("F", &["farad", "degree fahrenheit"])
        .unwrap();
    let neural_with_prefs = QuantulumParser::builder()
        .disambiguator(Arc::clone(&potion) as Arc<dyn quantulum_rs::Disambiguator>)
        .unit_preferences(prefs)
        .build()
        .unwrap();
    assert_eq!(
        neural_with_prefs
            .parse("The oven operates at 350 F.")
            .unwrap()[0]
            .unit
            .name,
        "degree fahrenheit"
    );
}

#[test]
fn controlled_bundle_overrides_heuristic_and_featurizes_identically_if_present() {
    let Ok(ctrl_dir) = std::env::var("QUANTULUM_CTRL_POTION_DIR") else {
        return;
    };
    let ctrl_path = Path::new(&ctrl_dir);
    if !ctrl_path.join("model.onnx").is_file() {
        return;
    }

    let potion = Arc::new(
        PotionDisambiguator::from_dir(ctrl_path).expect("controlled potion bundle loads"),
    );
    let neural_parser = QuantulumParser::builder()
        .disambiguator(Arc::clone(&potion) as Arc<dyn quantulum_rs::Disambiguator>)
        .build()
        .unwrap();
    let heur_parser = QuantulumParser::new().unwrap();

    // Heuristic falls back to "degree fahrenheit" on "Value: 20 F".
    let (h_qs, h_diags) = heur_parser.parse_with_diagnostics("Value: 20 F").unwrap();
    assert_eq!(h_qs[0].unit.name, "degree fahrenheit");
    assert!(h_diags[0].used_fallback);

    // Controlled ONNX model overrides heuristic -> "farad" with backend == "potion" and used_fallback == false.
    let (n_qs, n_diags) = neural_parser.parse_with_diagnostics("Value: 20 F").unwrap();
    assert_eq!(n_qs[0].unit.name, "farad");
    assert_eq!(n_diags[0].backend, "potion");
    assert!(!n_diags[0].used_fallback);

    // Verify featurization against Python expected vector if QUANTULUM_EXPECTED_FEAT_JSON is provided.
    if let Ok(feat_json) = std::env::var("QUANTULUM_EXPECTED_FEAT_JSON") {
        let v: serde_json::Value = serde_json::from_str(&feat_json).unwrap();
        let tok = tokenizers::Tokenizer::from_file(ctrl_path.join("tokenizer.json")).unwrap();
        let feat = featurize(&tok, "Value: 20 F", Some((7, 11)), true, MAX_CHARS).unwrap();
        let exp_ids: Vec<i64> = v["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_i64().unwrap())
            .collect();
        let exp_flags: Vec<i64> = v["flags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_i64().unwrap())
            .collect();
        let exp_rel: Vec<i64> = v["rel"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_i64().unwrap())
            .collect();
        let exp_case: Vec<i64> = v["case"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_i64().unwrap())
            .collect();
        assert_eq!(feat.ids, exp_ids);
        assert_eq!(feat.flags, exp_flags);
        assert_eq!(feat.rel, exp_rel);
        assert_eq!(feat.case.unwrap(), exp_case);
    }
}
