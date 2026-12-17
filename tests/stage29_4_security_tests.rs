//! Stage 29.4 — Conversion, Custom Registry, RationalPower, and Resource Safety Security Tests.

use std::sync::Arc;
use std::time::Instant;

use quantulum_rs::{
    ConversionError, QuantulumError, QuantulumParser, RationalPower, RegistryBuilder,
    UnitConverter, parse,
};

#[test]
fn stage29_4_conversion_depth_and_custom_override_security() {
    // 1. Deep derived-unit chain: depth 4 succeeds, depth 5 exceeds MAX_CONVERSION_DEPTH.
    let chain_json = r#"{
        "d1": {"entity": "length", "URI": "D1", "surfaces": ["d1"], "symbols": ["d1"], "dimensions": [{"base": "metre", "power": 1}]},
        "d2": {"entity": "length", "URI": "D2", "surfaces": ["d2"], "symbols": ["d2"], "dimensions": [{"base": "d1", "power": 1}]},
        "d3": {"entity": "length", "URI": "D3", "surfaces": ["d3"], "symbols": ["d3"], "dimensions": [{"base": "d2", "power": 1}]},
        "d4": {"entity": "length", "URI": "D4", "surfaces": ["d4"], "symbols": ["d4"], "dimensions": [{"base": "d3", "power": 1}]},
        "d5": {"entity": "length", "URI": "D5", "surfaces": ["d5"], "symbols": ["d5"], "dimensions": [{"base": "d4", "power": 1}]}
    }"#;
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(chain_json)
            .build()
            .unwrap(),
    );
    let conv = UnitConverter::new(reg);
    assert!((conv.convert_value(3.0, "d4", "metre").unwrap() - 3.0).abs() < 1e-12);
    let err = conv.convert_value(3.0, "d5", "metre").unwrap_err();
    assert!(
        matches!(err, ConversionError::UnsupportedUnit { .. }),
        "expected depth limit error, got {err:?}"
    );

    // 2. Canonical unit overridden with unknown entity is rejected at RegistryBuilder::build(),
    //    and canonical unit overridden with empty dimensions must not inherit built-in factor.
    let unknown_ent_json = r#"{
        "metre": {"entity": "unknown", "URI": "Metre", "surfaces": ["metre"], "symbols": ["m"], "dimensions": []}
    }"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(unknown_ent_json)
            .build()
            .unwrap_err(),
        QuantulumError::UnknownEntity { .. }
    ));

    let wrong_ent_override_json = r#"{
        "foot": {"entity": "mass", "URI": "Foot", "surfaces": ["foot"], "symbols": ["ft"], "dimensions": []}
    }"#;
    let reg_ov = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(wrong_ent_override_json)
            .build()
            .unwrap(),
    );
    let conv_ov = UnitConverter::new(reg_ov);
    assert!(matches!(
        conv_ov.convert_value(1.0, "foot", "inch").unwrap_err(),
        ConversionError::IncompatibleCustomUnit { .. }
    ));

    // 3. Multi-unit cycle rejected at RegistryBuilder::build().
    let cyc_json = r#"{
        "ca": {"entity": "length", "URI": "CA", "surfaces": ["ca"], "symbols": ["ca"], "dimensions": [{"base": "cb", "power": 1}]},
        "cb": {"entity": "length", "URI": "CB", "surfaces": ["cb"], "symbols": ["cb"], "dimensions": [{"base": "cc", "power": 1}]},
        "cc": {"entity": "length", "URI": "CC", "surfaces": ["cc"], "symbols": ["cc"], "dimensions": [{"base": "ca", "power": 1}]}
    }"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(cyc_json)
            .build()
            .unwrap_err(),
        QuantulumError::CyclicDimension { .. }
    ));

    // 4. Extreme conversion magnitude overflow -> NonFiniteResult.
    assert!(matches!(
        quantulum_rs::convert_value(1e308, "kilometre", "millimetre").unwrap_err(),
        ConversionError::NonFiniteResult
    ));
}

#[test]
fn stage29_4_rational_power_invariants_and_deserialization() {
    // Zero/negative denominator rejection and canonical GCD reduction.
    assert!(RationalPower::new(1, 0).is_none());
    assert!(RationalPower::new(0, 0).is_none());
    assert!(RationalPower::new(2, -4).is_none());
    let neg = RationalPower::new(-2, 4).unwrap();
    assert_eq!(neg.numerator(), -1);
    assert_eq!(neg.denominator(), 2);
    let zero = RationalPower::new(0, 9).unwrap();
    assert_eq!(zero, RationalPower::ZERO);
    assert_eq!(zero.denominator(), 1);

    // Bounds enforcement.
    assert!(RationalPower::new(120_000, 1).is_some());
    assert!(RationalPower::new(120_001, 1).is_none());
    assert!(RationalPower::new(1, 10_000).is_some());
    assert!(RationalPower::new(1, 10_001).is_none());
    assert!(RationalPower::new(i64::MIN, 1).is_none());

    // Overflowing checked_add / checked_mul.
    let big = RationalPower::new(100_000, 1).unwrap();
    assert!(big.checked_add(big).is_none());
    assert!(big.checked_mul(big).is_none());

    // Malformed RationalPower JSON deserialization must fail cleanly.
    assert!(serde_json::from_str::<RationalPower>(r#""1/0""#).is_err());
    assert!(serde_json::from_str::<RationalPower>(r#""120001/1""#).is_err());
    assert!(serde_json::from_str::<RationalPower>(r#""1/10001""#).is_err());
    assert_eq!(
        serde_json::from_str::<RationalPower>(r#""2/4""#).unwrap(),
        RationalPower::new(1, 2).unwrap()
    );
}

#[test]
fn stage29_4_bounded_pathological_stress_inputs() {
    let nested_parens = format!("5 {}m{}", "(".repeat(200), ")".repeat(200));
    let repeated_ranges = format!("{}2 m", "1 to ".repeat(200));
    let long_spellout = format!("{}metres", "one hundred ".repeat(100));
    let deep_compound = format!("10 {}s", "m/".repeat(50));

    let t0 = Instant::now();
    for s in [
        &nested_parens,
        &repeated_ranges,
        &long_spellout,
        &deep_compound,
    ] {
        let qs = parse(s).unwrap();
        for q in qs {
            assert!(q.value.is_finite());
        }
    }
    let batch: Vec<String> = (0..500).map(|i| format!("Item {i}: 12.5 km")).collect();
    let batch_refs: Vec<&str> = batch.iter().map(String::as_str).collect();
    let parser = QuantulumParser::new().unwrap();
    let out = parser.parse_many(&batch_refs).unwrap();
    assert_eq!(out.len(), 500);
    assert_eq!(parser.parse("12.5 km").unwrap().len(), 1);
    assert!(
        t0.elapsed().as_secs_f64() < 5.0,
        "stress suite exceeded 5s budget: {:?}",
        t0.elapsed()
    );
}
