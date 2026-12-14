use quantulum_rs::{MAX_GEOMETRIC_AXES, QuantulumParser, VaguePrecision, parse, parse_structured};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

#[test]
fn gh_207_equivalent_unit_ranges() {
    let cases = [
        (
            "30 °F (−1.1 °C) to 40 °F (4.4 °C)",
            "degree fahrenheit",
            "degree Celsius",
            30.0,
            -1.1,
            40.0,
            4.4,
        ),
        (
            "10 miles (16.1 km) to 20 miles (32.2 km)",
            "mile",
            "kilometre",
            10.0,
            16.1,
            20.0,
            32.2,
        ),
        (
            "5 kg (11 lb) to 10 kg (22 lb)",
            "kilogram",
            "pound-mass",
            5.0,
            11.0,
            10.0,
            22.0,
        ),
    ];

    for (text, p_unit, eq_unit, s_p, s_eq, e_p, e_eq) in cases {
        let res = parse_structured(text).unwrap();
        assert_eq!(
            res.equivalent_ranges.len(),
            1,
            "expected 1 equivalent range for {text:?}, got {:?}",
            res.equivalent_ranges
        );
        let r = &res.equivalent_ranges[0];
        assert_eq!(
            r.low.primary.unit.name, p_unit,
            "low primary unit for {text:?}"
        );
        assert!((r.low.primary.value - s_p).abs() < 1e-9);
        let low_eq = r.low.equivalent.as_ref().expect("low equivalent");
        assert_eq!(low_eq.unit.name, eq_unit, "low eq unit for {text:?}");
        assert!((low_eq.value - s_eq).abs() < 1e-9);

        assert_eq!(
            r.high.primary.unit.name, p_unit,
            "high primary unit for {text:?}"
        );
        assert!((r.high.primary.value - e_p).abs() < 1e-9);
        let high_eq = r.high.equivalent.as_ref().expect("high equivalent");
        assert_eq!(high_eq.unit.name, eq_unit, "high eq unit for {text:?}");
        assert!((high_eq.value - e_eq).abs() < 1e-9);

        assert_eq!(slice_chars(text, r.span), r.surface);
    }
}

#[test]
fn gh_207_rejects_unrelated_parenthesized_measurements() {
    let negatives = [
        "10 miles (5 kg) to 20 miles (10 kg)",
        "30 °F (100 °C) to 40 °F (200 °C)",
        "10 miles (2020) to 20 miles (2021)",
        "5 kg to 10 kg",
    ];
    for text in negatives {
        let res = parse_structured(text).unwrap();
        assert!(
            res.equivalent_ranges.is_empty(),
            "expected no equivalent ranges for {text:?}, got {:?}",
            res.equivalent_ranges
        );
    }
}

#[test]
fn gh_205_vague_numerical_expressions() {
    let t1 = "a couple hundred years ago";
    let r1 = parse_structured(t1).unwrap();
    assert_eq!(r1.vague_quantities.len(), 1);
    assert_eq!(
        r1.vague_quantities[0].precision,
        VaguePrecision::Approximate
    );
    assert_eq!(r1.vague_quantities[0].approximate_value, Some(200.0));
    assert_eq!(r1.vague_quantities[0].bounds, None);
    assert_eq!(r1.vague_quantities[0].unit.name, "year");
    assert_eq!(
        slice_chars(t1, r1.vague_quantities[0].span),
        r1.vague_quantities[0].surface
    );

    let t2 = "a couple of kilometres";
    let r2 = parse_structured(t2).unwrap();
    assert_eq!(r2.vague_quantities.len(), 1);
    assert_eq!(
        r2.vague_quantities[0].precision,
        VaguePrecision::Approximate
    );
    assert_eq!(r2.vague_quantities[0].approximate_value, Some(2.0));
    assert_eq!(r2.vague_quantities[0].bounds, None);
    assert_eq!(r2.vague_quantities[0].unit.name, "kilometre");
    assert_eq!(
        slice_chars(t2, r2.vague_quantities[0].span),
        r2.vague_quantities[0].surface
    );

    let t3 = "a few dozen metres";
    let r3 = parse_structured(t3).unwrap();
    assert_eq!(r3.vague_quantities.len(), 1);
    assert_eq!(
        r3.vague_quantities[0].precision,
        VaguePrecision::Approximate
    );
    assert_eq!(r3.vague_quantities[0].approximate_value, None);
    assert_eq!(r3.vague_quantities[0].bounds, None);
    assert_eq!(r3.vague_quantities[0].unit.name, "metre");
    assert_eq!(
        slice_chars(t3, r3.vague_quantities[0].span),
        r3.vague_quantities[0].surface
    );

    let t4 = "several hundred people";
    let r4 = parse_structured(t4).unwrap();
    assert_eq!(r4.vague_quantities.len(), 1);
    assert_eq!(
        r4.vague_quantities[0].precision,
        VaguePrecision::Indeterminate
    );
    assert_eq!(r4.vague_quantities[0].approximate_value, None);
    assert_eq!(r4.vague_quantities[0].bounds, None);
    assert_eq!(
        slice_chars(t4, r4.vague_quantities[0].span),
        r4.vague_quantities[0].surface
    );

    let t5 = "hundreds of kilometres";
    let r5 = parse_structured(t5).unwrap();
    assert_eq!(r5.vague_quantities.len(), 1);
    assert_eq!(
        r5.vague_quantities[0].precision,
        VaguePrecision::Indeterminate
    );
    assert_eq!(r5.vague_quantities[0].approximate_value, None);
    assert_eq!(r5.vague_quantities[0].bounds, None);
    assert_eq!(r5.vague_quantities[0].unit.name, "kilometre");
    assert_eq!(
        slice_chars(t5, r5.vague_quantities[0].span),
        r5.vague_quantities[0].surface
    );

    let t6 = "thousands of dollars";
    let r6 = parse_structured(t6).unwrap();
    assert_eq!(r6.vague_quantities.len(), 1);
    assert_eq!(
        r6.vague_quantities[0].precision,
        VaguePrecision::Indeterminate
    );
    assert_eq!(r6.vague_quantities[0].approximate_value, None);
    assert_eq!(r6.vague_quantities[0].bounds, None);
    assert_eq!(r6.vague_quantities[0].unit.name, "dollar");
    assert_eq!(
        slice_chars(t6, r6.vague_quantities[0].span),
        r6.vague_quantities[0].surface
    );
}

#[test]
fn gh_205_rejects_ordinary_prose() {
    for text in [
        "a couple of things went wrong",
        "several people attended",
        "a few ideas emerged",
        "hundreds of reasons exist",
    ] {
        let res = parse_structured(text).unwrap();
        assert!(
            res.vague_quantities.is_empty(),
            "expected no vague quantities for {text:?}, got {:?}",
            res.vague_quantities
        );
    }
}

#[test]
fn gh_158_geometric_dimensions() {
    let cases = [
        ("16 × 18 inches", vec![16.0, 18.0], "inch"),
        ("16 x 18 inches", vec![16.0, 18.0], "inch"),
        ("16 by 18 inches", vec![16.0, 18.0], "inch"),
        ("10 × 20 × 30 cm", vec![10.0, 20.0, 30.0], "centimetre"),
        ("2 m × 3 m", vec![2.0, 3.0], "metre"),
        ("6 ft by 4 ft", vec![6.0, 4.0], "foot"),
    ];

    for (text, vals, unit_name) in cases {
        let res = parse_structured(text).unwrap();
        assert_eq!(
            res.geometric_dimensions.len(),
            1,
            "expected 1 geometric dimension for {text:?}, got {:?}",
            res.geometric_dimensions
        );
        let g = &res.geometric_dimensions[0];
        assert_eq!(g.axes.len(), vals.len());
        for (axis, expected) in g.axes.iter().zip(vals.iter()) {
            assert!((axis.value - expected).abs() < 1e-9);
            assert_eq!(axis.unit.name, unit_name);
            assert_eq!(slice_chars(text, axis.span), axis.surface);
        }
        assert_eq!(slice_chars(text, g.span), g.surface);
    }
}

#[test]
fn gh_158_rejects_scientific_multiplication_and_enforces_axis_limit() {
    for text in ["1.2 × 10^3 m", "5 kg × 2", "10 N*m", "2^4", "10 W/(m*K)"] {
        let res = parse_structured(text).unwrap();
        assert!(
            res.geometric_dimensions.is_empty(),
            "expected no geometric dimensions for {text:?}, got {:?}",
            res.geometric_dimensions
        );
    }

    let four_axes = "1 x 2 x 3 x 4 m";
    let res4 = parse_structured(four_axes).unwrap();
    assert_eq!(res4.geometric_dimensions.len(), 1);
    assert_eq!(res4.geometric_dimensions[0].axes.len(), MAX_GEOMETRIC_AXES);

    let five_axes = "1 x 2 x 3 x 4 x 5 m";
    let res5 = parse_structured(five_axes).unwrap();
    assert!(
        res5.geometric_dimensions
            .iter()
            .all(|g| g.axes.len() <= MAX_GEOMETRIC_AXES)
    );
}

#[test]
fn stage26_2_backward_compatibility_and_parser_options() {
    let text = "The room is 16 × 18 inches and grew 30 °F (−1.1 °C) to 40 °F (4.4 °C) over a couple hundred years.";
    let plain = parse(text).unwrap();
    let structured = parse_structured(text).unwrap();
    assert_eq!(plain.len(), structured.quantities.len());
    for (p, a) in plain.iter().zip(structured.quantities.iter()) {
        assert_eq!(p, &a.quantity);
        if let Some(span) = p.span {
            assert_eq!(slice_chars(text, span), p.surface.clone().unwrap());
        }
    }

    let strict_parser = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .aggregate_compounds(true)
        .build()
        .unwrap();
    let strict_res = strict_parser
        .parse_structured("10 miles (16.1 km) to 20 miles (32.2 km)")
        .unwrap();
    assert_eq!(strict_res.equivalent_ranges.len(), 1);
}

#[test]
fn stage26_2_boundary_and_mutation_hardening() {
    // Range connector variants and rejections
    let dash_rng = parse_structured("10 miles (16.1 km) – 20 miles (32.2 km)").unwrap();
    assert_eq!(dash_rng.equivalent_ranges.len(), 1);

    for bad_rng in [
        "10 miles (16.1 km) and 20 miles (32.2 km)",
        "10 miles (16.1 km) to 20 miles (32.2 s)",
        "10 miles (16.1 km) to 20 kg (44 lb)",
    ] {
        let r = parse_structured(bad_rng).unwrap();
        assert!(
            r.equivalent_ranges.is_empty(),
            "expected no equivalent range for {bad_rng:?}, got {:?}",
            r.equivalent_ranges
        );
    }

    // Vague scale multipliers: dozen, thousand, million, billion
    for (text, exp) in [
        ("a couple dozen years", 24.0),
        ("a couple thousand years", 2_000.0),
        ("a couple million dollars", 2_000_000.0),
        ("a couple billion years", 2_000_000_000.0),
    ] {
        let r = parse_structured(text).unwrap();
        assert_eq!(r.vague_quantities.len(), 1, "expected vague for {text:?}");
        assert_eq!(r.vague_quantities[0].approximate_value, Some(exp));
    }

    // Geometric separators and non-length rejections
    let star = parse_structured("10 * 20 cm").unwrap();
    assert_eq!(star.geometric_dimensions.len(), 1);
    assert_eq!(star.geometric_dimensions[0].axes[0].value, 10.0);
    assert_eq!(star.geometric_dimensions[0].axes[1].value, 20.0);

    for non_geom in ["10 20 cm", "5 s × 10 s", "5 kg × 10 m"] {
        let r = parse_structured(non_geom).unwrap();
        assert!(
            r.geometric_dimensions.is_empty(),
            "expected no geometric dimension for {non_geom:?}, got {:?}",
            r.geometric_dimensions
        );
    }
}
