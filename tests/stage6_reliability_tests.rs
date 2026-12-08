//! Stage 6 numerical edge cases (negative zero, subnormals), inline_parse safety,
//! and Quantity/Unit/Entity/Dimension invariants.

use quantulum_rs::{Entity, Quantity, Unit, inline_parse, inline_parse_and_expand, parse};

#[test]
fn negative_zero_and_subnormal_floats_behave_safely() {
    let mut u = Unit::new("metre", Entity::new("length", vec![], None));
    u.surfaces = vec!["metre".to_string()];

    let q_neg_zero = Quantity::new(-0.0, u.clone());
    assert_eq!(q_neg_zero.to_spoken(), "zero metres");
    let json = q_neg_zero.to_json(true, true).unwrap();
    let roundtrip = Quantity::from_json(&json).unwrap();
    assert_eq!(roundtrip.value, 0.0);

    let subnormal = f64::MIN_POSITIVE / 2.0;
    assert!(subnormal.is_subnormal());
    let q_sub = Quantity::new(subnormal, u);
    assert!(q_sub.to_json(true, true).is_ok());
    assert!(!q_sub.to_spoken().is_empty());
}

#[test]
fn inline_parse_handles_empty_and_malformed_inputs_without_panicking() {
    for input in ["", "   ", "Area51", "20/2030 and", "1 '2", "$99(", "($99"] {
        assert!(inline_parse(input).is_ok());
        assert!(inline_parse_and_expand(input).is_ok());
    }

    // No quantities -> returns original text verbatim
    let plain = "No measurements here, just café 🚀!";
    assert_eq!(inline_parse(plain).unwrap(), plain);
    assert!(parse(plain).unwrap().is_empty());
}
