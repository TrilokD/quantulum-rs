use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use quantulum_rs::{
    Dimension, MAX_EXPONENT_DENOM, MAX_EXPONENT_NUM, QuantulumParser, RationalPower, Registry,
    RegistryBuilder, Unit, key_from_dimensions, parse, parse_structured, parse_with_metadata,
    reconcile_unit_from_dimensions,
};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

fn hash_of<T: Hash>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

#[test]
fn rational_arithmetic_normalization_hashing_and_limits() {
    // Reduction and canonical zero
    assert_eq!(RationalPower::new(2, 4), RationalPower::new(1, 2));
    assert_eq!(RationalPower::new(-6, 4), RationalPower::new(-3, 2));
    assert_eq!(RationalPower::new(0, 7), Some(RationalPower::ZERO));
    assert_eq!(RationalPower::new(0, 7).unwrap().denominator(), 1);

    // Invalid denominators rejected
    assert_eq!(RationalPower::new(1, 0), None);
    assert_eq!(RationalPower::new(0, 0), None);
    assert_eq!(RationalPower::new(1, -2), None);

    // Bounds enforced
    assert!(RationalPower::new(1, MAX_EXPONENT_DENOM as i64).is_some());
    assert!(RationalPower::new(1, (MAX_EXPONENT_DENOM as i64) + 1).is_none());
    assert!(RationalPower::new(MAX_EXPONENT_NUM, 1).is_some());
    assert!(RationalPower::new(MAX_EXPONENT_NUM + 1, 1).is_none());

    // Exact equality, hashing, accessors, formatting, and ordering
    let a = RationalPower::new(2, 4).unwrap();
    let b = RationalPower::from_decimal_str("0.5").unwrap();
    assert_eq!(a, b);
    assert_eq!(hash_of(&a), hash_of(&b));
    assert_eq!(a.numerator(), 1);
    assert_eq!(a.denominator(), 2);
    assert!(!a.is_integer());
    assert_eq!(a.as_i64(), None);
    assert!((a.to_f64() - 0.5).abs() < 1e-12);
    assert!(!a.is_negative());
    assert!(a.is_positive());
    assert_eq!(a.to_string(), "1/2");
    assert_eq!(RationalPower::from_int(2).as_i64(), Some(2));
    assert!(RationalPower::from_int(2).is_integer());
    assert_eq!(RationalPower::from_int(2).to_string(), "2");
    assert_eq!(RationalPower::from_int(2), 2i64);
    assert_eq!(2i64, RationalPower::from_int(2));
    assert_ne!(1i64, a);
    assert!(!RationalPower::ZERO.is_negative());
    assert!(!RationalPower::ZERO.is_positive());
    let neg_half = RationalPower::new(-1, 2).unwrap();
    assert!(neg_half.is_negative());
    assert!(!neg_half.is_positive());
    assert_eq!(neg_half.checked_abs(), Some(a));
    assert!(neg_half < RationalPower::ZERO);
    assert!(RationalPower::new(1, 3).unwrap() < RationalPower::new(1, 2).unwrap());
    assert!(RationalPower::new(2, 3).unwrap() > RationalPower::new(1, 2).unwrap());

    // Property-style checks over a deterministic grid of rationals
    let samples: Vec<RationalPower> = [
        (-3, 2),
        (-1, 2),
        (-1, 3),
        (0, 1),
        (1, 4),
        (1, 3),
        (1, 2),
        (2, 3),
        (3, 2),
    ]
    .into_iter()
    .map(|(n, d)| RationalPower::new(n, d).unwrap())
    .collect();

    for &x in &samples {
        assert_eq!(x.checked_add(RationalPower::ZERO), Some(x));
        let neg = x.checked_neg().unwrap();
        assert_eq!(x.checked_add(neg), Some(RationalPower::ZERO));
        assert_eq!(x.checked_sub(x), Some(RationalPower::ZERO));
        assert_eq!(x.checked_mul(RationalPower::ONE), Some(x));
        assert_eq!(
            x.checked_mul(RationalPower::ZERO),
            Some(RationalPower::ZERO)
        );
        for &y in &samples {
            assert_eq!(x.checked_add(y), y.checked_add(x));
            assert_eq!(x.checked_mul(y), y.checked_mul(x));
            for &z in &samples {
                let lhs = x.checked_add(y).and_then(|s| s.checked_add(z));
                let rhs = y.checked_add(z).and_then(|s| x.checked_add(s));
                assert_eq!(lhs, rhs);
            }
        }
    }
}

#[test]
fn fractional_exponent_parsing_and_spans() {
    let half = RationalPower::new(1, 2).unwrap();
    let neg_half = RationalPower::new(-1, 2).unwrap();

    let cases = [
        ("5 m^0.5", 5.0, vec![("metre", half)]),
        ("10 m^(1/2)", 10.0, vec![("metre", half)]),
        ("3 m^(-1/2)", 3.0, vec![("metre", neg_half)]),
        ("4 m^-0.5", 4.0, vec![("metre", neg_half)]),
        (
            "20 m/s^0.5",
            20.0,
            vec![("metre", RationalPower::ONE), ("second", neg_half)],
        ),
        (
            "5 kg m^0.5/s^2",
            5.0,
            vec![
                ("kilogram", RationalPower::ONE),
                ("metre", half),
                ("second", RationalPower::from_int(-2)),
            ],
        ),
        (
            "10 (m/s)^(1/2)",
            10.0,
            vec![("metre", half), ("second", neg_half)],
        ),
    ];

    for (text, exp_val, exp_dims) in cases {
        let res = parse_with_metadata(text).unwrap();
        assert_eq!(res.len(), 1, "for {text:?}: {res:?}");
        let q = &res[0].quantity;
        assert!((q.value - exp_val).abs() < 1e-12, "for {text:?}");
        let got_dims: Vec<(&str, RationalPower)> = q
            .unit
            .dimensions
            .iter()
            .map(|d| (d.base.as_str(), d.power))
            .collect();
        assert_eq!(got_dims, exp_dims, "for {text:?}");
        assert_eq!(q.unit.entity.name, "unknown", "for {text:?}");
        let sp = q.span.expect("span");
        assert_eq!(slice_chars(text, sp), q.surface.as_deref().unwrap());
    }

    // Unicode prefix + fractional exponent span
    let u = "α-test: 10 (m/s)^(1/2) end";
    let ru = parse(u).unwrap();
    assert_eq!(ru.len(), 1);
    assert_eq!(slice_chars(u, ru[0].span.unwrap()), "10 (m/s)^(1/2)");
}

#[test]
fn dimensional_algebra_and_cancellation() {
    let reg = Registry::shared_en_us().unwrap();

    // 2 (m^2)^(1/2) -> metre (length)
    let q_sqrt_sq = parse("2 (m^2)^(1/2)").unwrap();
    assert_eq!(q_sqrt_sq.len(), 1);
    assert_eq!(q_sqrt_sq[0].unit.name, "metre");
    assert_eq!(q_sqrt_sq[0].unit.entity.name, "length");

    // m^(1/2) * m^(1/2) = m (length)
    let mul = parse("5 m^(1/2)*m^(1/2)").unwrap();
    assert_eq!(mul.len(), 1);
    assert_eq!(mul[0].unit.name, "metre");
    assert_eq!(mul[0].unit.entity.name, "length");

    // m^(1/2) / m^(1/2) = dimensionless
    let div = parse("5 m^(1/2)/m^(1/2)").unwrap();
    assert_eq!(div.len(), 1);
    assert_eq!(div[0].unit.name, "dimensionless");
    assert_eq!(div[0].unit.entity.name, "dimensionless");

    // m^(2/4) == m^(1/2) == m^0.5 identical normalized keys
    let q_2_4 = parse("5 m^(2/4)").unwrap();
    let q_1_2 = parse("5 m^(1/2)").unwrap();
    let q_0_5 = parse("5 m^0.5").unwrap();
    assert_eq!(
        key_from_dimensions(&q_2_4[0].unit.dimensions),
        key_from_dimensions(&q_1_2[0].unit.dimensions)
    );
    assert_eq!(
        key_from_dimensions(&q_1_2[0].unit.dimensions),
        key_from_dimensions(&q_0_5[0].unit.dimensions)
    );

    // Direct algebraic reconciliation check
    let half = RationalPower::new(1, 2).unwrap();
    let rec = reconcile_unit_from_dimensions(
        &[Dimension::new("metre", half), Dimension::new("metre", half)],
        &reg,
    )
    .unwrap();
    assert_eq!(rec.units[0].name, "metre");
}

#[test]
fn registry_serialization_and_custom_fractional_units() {
    // Integer JSON serialization remains an integer
    let int_dim = Dimension::new("metre", 2);
    let int_json = serde_json::to_string(&int_dim).unwrap();
    assert!(int_json.contains("\"power\":2"), "got {int_json}");
    let int_round: Dimension = serde_json::from_str(&int_json).unwrap();
    assert_eq!(int_round, int_dim);

    // Fractional JSON serialization is deterministic string "1/2"
    let frac_dim = Dimension::new("metre", RationalPower::new(1, 2).unwrap());
    let frac_json = serde_json::to_string(&frac_dim).unwrap();
    assert!(frac_json.contains("\"power\":\"1/2\""), "got {frac_json}");
    let frac_round: Dimension = serde_json::from_str(&frac_json).unwrap();
    assert_eq!(frac_round, frac_dim);

    // Unit to_json / from_json round-trip
    let u = parse("5 m^0.5").unwrap().pop().unwrap().unit;
    let u_json = u.to_json(true).unwrap();
    let u_round = Unit::from_json(&u_json).unwrap();
    assert_eq!(u_round.dimensions, u.dimensions);

    // Custom registry with rational dimension
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_entities_json(
                r#"{"root_length": {"dimensions": [{"base": "length", "power": "1/2"}]}}"#,
            )
            .with_custom_units_json(
                r#"{"root_metre": {"entity": "root_length", "surfaces": ["root metre"], "symbols": ["rm"], "dimensions": [{"base": "metre", "power": "1/2"}]}}"#,
            )
            .build()
            .unwrap(),
    );
    let parser = QuantulumParser::from_registry(reg);
    let custom = parser.parse("3 m^0.5").unwrap();
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].unit.name, "root_metre");
    assert_eq!(custom[0].unit.entity.name, "root_length");
}

#[test]
fn negative_malformed_fractional_exponents_do_not_partially_consume_units() {
    for bad in [
        "5 m^(1/0)",
        "5 m^(0/0)",
        "5 m^(1/-2)",
        "5 m^0.1234567890123",
        "5 m^((1/2))",
        "5 m^(1/2)^2",
        "5 m^0.",
        "5 m^.5",
        "5 m^(1/2",
        "5 m^(100/1)",
        "5 (m/s)^(1/0)",
    ] {
        let res = parse(bad).unwrap();
        assert!(
            res.iter().all(|q| q.unit.name == "dimensionless"),
            "malformed exponent {bad:?} must not produce misleading unit: {res:?}"
        );
    }

    // Preserve scientific notation, numeric fractions, geometric dimensions, and aggregation
    assert!((parse("1.2×10⁻³ A").unwrap()[0].value - 0.0012).abs() < 1e-12);
    assert_eq!(parse("1 1/2 m").unwrap()[0].value, 1.5);
    assert_eq!(
        parse_structured("16 × 18 inches")
            .unwrap()
            .geometric_dimensions
            .len(),
        1
    );
    let agg = QuantulumParser::builder()
        .aggregate_compounds(true)
        .build()
        .unwrap();
    assert!((agg.parse("6ft2in").unwrap()[0].value - (6.0 + 2.0 / 12.0)).abs() < 1e-10);
}
