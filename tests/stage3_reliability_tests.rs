//! Stage 3 reliability, Audit-03 bounded execution, dimensional reconciliation,
//! and cross-process determinism tests.

use quantulum_rs::{
    Dimension, QuantulumError, Registry, canonicalize_dimensions, extract_measurements,
    reconcile_unit_from_dimensions,
};

#[test]
fn audit_03_bounded_execution_on_adversarial_unit_inputs() {
    let reg = Registry::shared_en_us().unwrap();

    let repeated_ops = format!("5 {} kg", " / ".repeat(500));
    let long_ws = format!("5{}kg", " ".repeat(5_000));
    let repeated_prefixes = format!("5 {}metre", "kilo".repeat(200));
    let overlapping = "5 square metre per cubic centimetre";
    let invalid_compound = "5 m^999 and 5 m^-999 and 5 / / / m";
    let large_doc = "The mass is 5 kg/m³ and speed is 120 km/h. ".repeat(250);

    for input in [
        repeated_ops.as_str(),
        long_ws.as_str(),
        repeated_prefixes.as_str(),
        overlapping,
        invalid_compound,
        large_doc.as_str(),
    ] {
        let res = extract_measurements(input, &reg).expect("no error or panic");
        for m in &res {
            assert!(m.value.is_finite());
        }
    }

    let doc_res = extract_measurements(&large_doc, &reg).unwrap();
    assert_eq!(doc_res.len(), 500);
}

#[test]
fn dimensional_reconciliation_combines_and_cancels_bases() {
    let reg = Registry::shared_en_us().unwrap();

    // Repeated base: metre * metre -> square metre
    let sq = vec![Dimension::new("metre", 1), Dimension::new("metre", 1)];
    let rec = reconcile_unit_from_dimensions(&sq, &reg).unwrap();
    assert_eq!(rec.units[0].name, "square metre");
    assert_eq!(rec.entities[0].name, "area");
    assert_eq!(rec.dimensions, vec![Dimension::new("metre", 2)]);
    assert_eq!(rec.units[0].original_dimensions.as_ref().unwrap().len(), 2);

    // Cancellation: metre / metre -> dimensionless, preserving original_dimensions
    let cancel = vec![Dimension::new("metre", 1), Dimension::new("metre", -1)];
    let rec_c = reconcile_unit_from_dimensions(&cancel, &reg).unwrap();
    assert_eq!(rec_c.units[0].name, "dimensionless");
    assert_eq!(rec_c.entities[0].name, "dimensionless");
    assert!(rec_c.dimensions.is_empty());

    // Overflow protection in canonicalize_dimensions
    let overflow = vec![
        Dimension::new("metre", i64::MAX),
        Dimension::new("metre", 1),
    ];
    assert!(matches!(
        canonicalize_dimensions(&overflow),
        Err(QuantulumError::InvalidDimensionPower { .. })
    ));
}

#[test]
fn cross_process_determinism_check() {
    if std::env::var("QUANTULUM_RS_CHILD_CHECK").as_deref() == Ok("1") {
        let reg = Registry::shared_en_us().unwrap();
        let res = extract_measurements("-34 cm / kg; 100 W/m²; 2½'", &reg).unwrap();
        assert_eq!(res.len(), 3);
        assert_eq!(res[0].unit_candidates[0].name, "centimetre per kilogram");
        assert_eq!(res[1].unit_candidates[0].name, "watt per square metre");
        let cands: Vec<&str> = res[2]
            .unit_candidates
            .iter()
            .map(|u| u.name.as_str())
            .collect();
        assert_eq!(cands, vec!["foot", "minute", "minute of arc"]);
        println!(
            "QUANTULUM_OUT={}|{}|{}",
            res[0].unit_candidates[0].name,
            res[1].unit_candidates[0].name,
            cands.join(",")
        );
        return;
    }

    let exe = std::env::current_exe().unwrap();
    let mut outputs = Vec::new();
    for _ in 0..3 {
        let out = std::process::Command::new(&exe)
            .env("QUANTULUM_RS_CHILD_CHECK", "1")
            .arg("--exact")
            .arg("cross_process_determinism_check")
            .arg("--nocapture")
            .output()
            .expect("spawn child test process");
        assert!(out.status.success(), "child process failed: {:?}", out);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout
            .lines()
            .find(|l| l.starts_with("QUANTULUM_OUT="))
            .expect("child emitted QUANTULUM_OUT")
            .to_string();
        outputs.push(line);
    }
    assert_eq!(outputs[0], outputs[1]);
    assert_eq!(outputs[1], outputs[2]);
}
