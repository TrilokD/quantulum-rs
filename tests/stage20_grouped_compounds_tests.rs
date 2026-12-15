//! Stage 20 regression tests for nested and grouped compound unit parsing (GH #6).

use std::sync::Arc;

use quantulum_rs::{QuantulumParser, RegistryBuilder, UnitPreferences, parse, parse_with_metadata};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

fn dim_map(q: &quantulum_rs::Quantity) -> Vec<(String, i64)> {
    let mut v: Vec<(String, i64)> = q
        .unit
        .dimensions
        .iter()
        .map(|d| (d.base.clone(), d.power.as_i64().expect("integer dim")))
        .collect();
    v.sort();
    v
}

#[test]
fn stage_20_positive_grouped_and_nested_compounds() {
    // 1. 5 kg/(m*(s^2)) -> kg^1 m^-1 s^-2 (or pascal)
    let p = parse_with_metadata("5 kg/(m*(s^2))").unwrap();
    assert_eq!(p.len(), 1);
    assert!((p[0].quantity.value - 5.0).abs() < 1e-12);
    assert_eq!(p[0].raw_unit(), Some("kg/(m*(s^2))"));
    assert_eq!(p[0].unit_span(), Some((2, 14)));
    assert_eq!(p[0].numeric_span(), Some((0, 1)));
    assert_eq!(
        dim_map(&p[0].quantity),
        vec![
            ("kilogram".to_string(), 1),
            ("metre".to_string(), -1),
            ("second".to_string(), -2),
        ]
    );

    // 2. 10 (N*m)/s -> N^1 m^1 s^-1
    let p2 = parse_with_metadata("10 (N*m)/s").unwrap();
    assert_eq!(p2.len(), 1);
    assert!((p2[0].quantity.value - 10.0).abs() < 1e-12);
    assert_eq!(p2[0].raw_unit(), Some("(N*m)/s"));
    assert_eq!(p2[0].unit_span(), Some((3, 10)));
    assert_eq!(p2[0].quantity.span, Some((0, 10)));
    assert_eq!(
        dim_map(&p2[0].quantity),
        vec![
            ("metre".to_string(), 1),
            ("newton".to_string(), 1),
            ("second".to_string(), -1),
        ]
    );

    // 3. 5 kg/(m/s) -> kg^1 m^-1 s^1
    let p3 = parse("5 kg/(m/s)").unwrap();
    assert_eq!(p3.len(), 1);
    assert_eq!(
        dim_map(&p3[0]),
        vec![
            ("kilogram".to_string(), 1),
            ("metre".to_string(), -1),
            ("second".to_string(), 1),
        ]
    );

    // 4. 10 (m/s)^2 and 10 (m/s)² -> m^2 s^-2
    for input in ["10 (m/s)^2", "10 (m/s)²"] {
        let res = parse_with_metadata(input).unwrap();
        assert_eq!(res.len(), 1, "for {input:?}");
        assert_eq!(
            dim_map(&res[0].quantity),
            vec![("metre".to_string(), 2), ("second".to_string(), -2)]
        );
        let sp = res[0].quantity.span.unwrap();
        assert_eq!(
            slice_chars(input, sp),
            res[0].quantity.surface.as_deref().unwrap()
        );
    }

    // 5. 5 (kg*m)/(s^2) -> kg^1 m^1 s^-2
    let p5 = parse("5 (kg*m)/(s^2)").unwrap();
    assert_eq!(p5.len(), 1);
    assert_eq!(
        dim_map(&p5[0]),
        vec![
            ("kilogram".to_string(), 1),
            ("metre".to_string(), 1),
            ("second".to_string(), -2),
        ]
    );

    // 6. Existing expressions preserved
    assert_eq!(
        parse("8.314 J/(mol*K)").unwrap()[0].unit.name,
        "joule per mole per kelvin"
    );
    assert_eq!(
        parse("0.25 W/(m*K)").unwrap()[0].unit.name,
        "watt per metre per kelvin"
    );
    assert_eq!(
        parse("9.8 m/s²").unwrap()[0].unit.entity.name,
        "acceleration"
    );
    assert_eq!(
        parse("9.8 m/s/s").unwrap()[0].unit.entity.name,
        "acceleration"
    );

    // 7. Nested cancellation: 5 (m*s)/(s^2) -> m^1 s^-1
    let cancel = parse("5 (m*s)/(s^2)").unwrap();
    assert_eq!(cancel.len(), 1);
    assert_eq!(
        dim_map(&cancel[0]),
        vec![("metre".to_string(), 1), ("second".to_string(), -1)]
    );

    // 8. Grouped currency denominator with ISO prefix: USD 100/(kg*s)
    let curr = parse("USD 100/(kg*s)").unwrap();
    assert_eq!(curr.len(), 1);
    assert!((curr[0].value - 100.0).abs() < 1e-12);
    assert_eq!(
        dim_map(&curr[0]),
        vec![
            ("kilogram".to_string(), -1),
            ("second".to_string(), -1),
            ("united states dollar".to_string(), 1),
        ]
    );
}

#[test]
fn stage_20_strict_prefs_and_custom_registry() {
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(
                r#"{"smoot": {"entity": "length", "surfaces": ["smoot"], "symbols": ["smt"]}}"#,
            )
            .build()
            .unwrap(),
    );
    let mut prefs = UnitPreferences::new();
    prefs.prefer_for_surface("F", &["farad"]).unwrap();

    let strict_parser = QuantulumParser::builder()
        .registry(reg)
        .strict_compound_delimiters(true)
        .unit_preferences(prefs)
        .build()
        .unwrap();

    let custom = strict_parser.parse("10 (smt*kg)/s").unwrap();
    assert_eq!(custom.len(), 1);
    assert_eq!(
        dim_map(&custom[0]),
        vec![
            ("kilogram".to_string(), 1),
            ("second".to_string(), -1),
            ("smoot".to_string(), 1),
        ]
    );

    assert_eq!(strict_parser.parse("12.5 F").unwrap()[0].unit.name, "farad");
    let ambig = strict_parser.parse("5 (F*m)/s").unwrap();
    assert_eq!(ambig.len(), 1);
    assert!(
        ambig[0]
            .unit
            .dimensions
            .iter()
            .any(|d| d.base == "metre" && d.power == 1)
    );
}

#[test]
fn stage_20_malformed_bounds_and_recovery() {
    // Unclosed, empty, unexpected closing, dangling operators, prose, excessive depth/factors, overflow, fractional
    for (input, expected_vals) in [
        (
            "5 kg/(m*(s^2)",
            vec![(5.0, "kilogram"), (2.0, "dimensionless")],
        ),
        ("10 (m/s", vec![(10.0, "dimensionless")]),
        ("5 kg/()", vec![(5.0, "kilogram")]),
        ("10 ()", vec![(10.0, "dimensionless")]),
        ("5 kg)", vec![(5.0, "kilogram")]),
        ("5 kg/(m*s))", vec![(5.0, "kilogram per metre per second")]),
        ("5 kg/(m**s)", vec![(5.0, "kilogram")]),
        ("5 kg/(m*)", vec![(5.0, "kilogram")]),
        ("10 (N*)/s", vec![(10.0, "dimensionless")]),
        ("5 (((((m)))))", vec![(5.0, "dimensionless")]),
        ("5 kg/(((((m*s)))))", vec![(5.0, "kilogram")]),
        ("5 (kg*m*s*A*K)", vec![(5.0, "dimensionless")]),
        (
            "10 ((m^6)^3)",
            vec![
                (10.0, "dimensionless"),
                (6.0, "dimensionless"),
                (3.0, "dimensionless"),
            ],
        ),
        (
            "10 (m/s)^99999999999999999999",
            vec![(10.0, "dimensionless"), (1e20, "dimensionless")],
        ),
        (
            "10 (m/s)^0.5",
            vec![(10.0, "metre to the 1/2 per second to the 1/2")],
        ),
        (
            "10 (m/s)^(1/2)",
            vec![(10.0, "metre to the 1/2 per second to the 1/2")],
        ),
        ("10 (hello world)", vec![(10.0, "dimensionless")]),
    ] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), expected_vals.len(), "for {input:?}: {res:?}");
        for (q, (ev, eu)) in res.iter().zip(expected_vals.iter()) {
            assert!((q.value - ev).abs() < 1e-12, "for {input:?}");
            assert_eq!(q.unit.name, *eu, "for {input:?}");
        }
    }

    // Malformed expression followed by valid measurement must not consume following measurement
    let rec = parse("5 kg/(m* and 10 m").unwrap();
    assert_eq!(rec.len(), 2, "rec={rec:?}");
    assert_eq!(rec[0].unit.name, "kilogram");
    assert_eq!(rec[1].unit.name, "metre");

    // Adjacent unrelated quantities
    let adj_in = "10 (m/s)^2 and 5 kg";
    let adj = parse(adj_in).unwrap();
    assert_eq!(adj.len(), 2, "adj={adj:?}");
    assert_eq!(adj[0].unit.entity.name, "unknown");
    assert_eq!(adj[1].unit.name, "kilogram");
}

#[test]
fn stage_20_mutation_boundary_and_operator_cases() {
    // Max compound factor bounds across chained/nested groups
    let q_4_chain = parse("10 (m*s)*kg*N*K").unwrap();
    assert_eq!(q_4_chain.len(), 1);
    assert_eq!(q_4_chain[0].unit.dimensions.len(), 4);
    assert!(
        !q_4_chain[0]
            .unit
            .dimensions
            .iter()
            .any(|d| d.base == "kelvin")
    );

    let q_4_rollback = parse("10 (m)*(s*kg*N*K)").unwrap();
    assert_eq!(q_4_rollback.len(), 1);
    assert_eq!(q_4_rollback[0].unit.name, "metre");

    let q_nested_overflow = parse("10 (m*(s*kg*N*K))").unwrap();
    assert_eq!(q_nested_overflow.len(), 1);
    assert_eq!(q_nested_overflow[0].unit.name, "dimensionless");

    // Exact MAX_GROUP_DEPTH = 4 succeeds, while depth 5 fails (tested above)
    let q_depth_4 = parse("5 ((((m*s))))").unwrap();
    assert_eq!(q_depth_4.len(), 1);
    assert_eq!(
        dim_map(&q_depth_4[0]),
        vec![("metre".to_string(), 1), ("second".to_string(), 1)]
    );

    // Exact MAX_UNIT_POWER = 12 succeeds
    let q_pow_12 = parse("10 (m^4)^3").unwrap();
    assert_eq!(q_pow_12.len(), 1);
    assert_eq!(dim_map(&q_pow_12[0]), vec![("metre".to_string(), 12)]);

    // Chained exponents on groups are rejected
    let q_chained_exp = parse("10 (m/s)^2^3").unwrap();
    assert_eq!(q_chained_exp.len(), 2);
    assert_eq!(q_chained_exp[0].unit.name, "dimensionless");

    // Outer operator consistency & division-then-multiplication after grouped numerator
    let q_div_mul = parse("10 (N*m)/s*kg").unwrap();
    assert_eq!(q_div_mul.len(), 1);
    assert_eq!(
        dim_map(&q_div_mul[0]),
        vec![
            ("kilogram".to_string(), 1),
            ("metre".to_string(), 1),
            ("newton".to_string(), 1),
            ("second".to_string(), -1),
        ]
    );

    let q_same_mul = parse("10 (N*m)*kg*s").unwrap();
    assert_eq!(q_same_mul.len(), 1);
    assert_eq!(q_same_mul[0].unit.dimensions.len(), 4);

    let q_mixed_mul = parse("10 (N*m)*kg s").unwrap();
    assert_eq!(q_mixed_mul.len(), 1);
    assert_eq!(
        dim_map(&q_mixed_mul[0]),
        vec![
            ("kilogram".to_string(), 1),
            ("metre".to_string(), 1),
            ("newton".to_string(), 1),
        ]
    );

    // Inner operator consistency & implicit multiplication in default vs strict mode
    let q_inner_same = parse("10 (N*m*kg)").unwrap();
    assert_eq!(q_inner_same.len(), 1);
    assert_eq!(q_inner_same[0].unit.dimensions.len(), 3);

    let q_inner_mixed = parse("10 (N*m kg)").unwrap();
    assert_eq!(q_inner_mixed.len(), 1);
    assert_eq!(q_inner_mixed[0].unit.name, "dimensionless");

    let q_inner_div_mul = parse("10 (N/m*kg)").unwrap();
    assert_eq!(q_inner_div_mul.len(), 1);
    assert_eq!(
        dim_map(&q_inner_div_mul[0]),
        vec![
            ("kilogram".to_string(), 1),
            ("metre".to_string(), -1),
            ("newton".to_string(), 1),
        ]
    );

    let strict = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .unwrap();

    let q_implicit_paren = parse("10 (m(s*kg))").unwrap();
    assert_eq!(q_implicit_paren[0].unit.dimensions.len(), 3);
    let q_implicit_paren_strict = strict.parse("10 (m(s*kg))").unwrap();
    assert_eq!(q_implicit_paren_strict[0].unit.name, "dimensionless");

    let q_implicit_adj = parse("10 (kgm)").unwrap();
    assert_eq!(
        dim_map(&q_implicit_adj[0]),
        vec![("kilogram".to_string(), 1), ("metre".to_string(), 1)]
    );
    let q_implicit_adj_strict = strict.parse("10 (kgm)").unwrap();
    assert_eq!(q_implicit_adj_strict[0].unit.name, "dimensionless");
}
