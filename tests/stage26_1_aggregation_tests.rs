//! Stage 26.1 — Compound Measurement Aggregation tests (`GH #134`, `PR #280`).

use std::sync::Arc;

use quantulum_rs::{QuantulumParser, RegistryBuilder, parse};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

#[test]
fn stage_26_1_supported_families_and_compact_syntax() {
    let agg = QuantulumParser::builder()
        .aggregate_compounds(true)
        .build()
        .expect("agg parser");
    assert!(agg.aggregate_compounds());

    let cases: &[(&str, f64, &str, &str)] = &[
        // Height and length
        ("6ft2in", 6.0 + 2.0 / 12.0, "foot", "length"),
        ("6'2\"", 6.0 + 2.0 / 12.0, "foot", "length"),
        ("5 feet 8 inches", 5.0 + 8.0 / 12.0, "foot", "length"),
        ("3 m 25 cm", 3.25, "metre", "length"),
        ("2 km 500 m", 2.5, "kilometre", "length"),
        ("1 yard 2 feet 6 inches", 1.0 + 2.5 / 3.0, "yard", "length"),
        // Duration
        ("1 hour 30 minutes", 1.5, "hour", "time"),
        (
            "2 hours 15 minutes 30 seconds",
            2.0 + 15.0 / 60.0 + 30.0 / 3600.0,
            "hour",
            "time",
        ),
        ("90 minutes 15 seconds", 90.25, "minute", "time"),
        ("1 day 12 hours", 1.5, "day", "time"),
        // Calendar quantities (exact 12 months/year; never converted to seconds/days)
        ("4 years and 6 months", 4.5, "year", "time"),
        ("2 years, and 3 months", 2.25, "year", "time"),
        // Mass
        ("2 kg 500 g", 2.5, "kilogram", "mass"),
        ("5 lb 4 oz", 5.25, "pound-mass", "mass"),
        ("1.5 kg 250 g", 1.75, "kilogram", "mass"),
    ];

    for &(input, exp_val, exp_unit, exp_entity) in cases {
        let anns = agg.parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input} -> {anns:?}");
        assert!(
            (anns[0].quantity.value - exp_val).abs() < 1e-10,
            "input={input}: got {}, exp {exp_val}",
            anns[0].quantity.value
        );
        assert_eq!(anns[0].quantity.unit.name, exp_unit, "input={input}");
        assert_eq!(
            anns[0].quantity.unit.entity.name, exp_entity,
            "input={input}"
        );
        assert_eq!(anns[0].quantity.surface.as_deref(), Some(input));
        assert_eq!(
            slice_chars(input, anns[0].quantity.span.expect("span")),
            input
        );
        // Granular component metadata preserved
        let meta = anns[0].source_metadata();
        assert!(meta.raw_unit.is_none());
        assert!(meta.unit_span.is_none());
        assert!(meta.numeric_spans.len() >= 2);
        assert_eq!(meta.numeric_spans.len(), meta.numeric_surfaces.len());
        for (&sp, surf) in meta.numeric_spans.iter().zip(&meta.numeric_surfaces) {
            assert_eq!(slice_chars(input, sp), *surf);
        }
        assert_eq!(meta.unit_spans.len(), meta.raw_units.len());
        for (&sp, raw) in meta.unit_spans.iter().zip(&meta.raw_units) {
            assert_eq!(slice_chars(input, sp), *raw);
        }
    }
}

#[test]
fn stage_26_1_default_disabled_preserves_prior_behavior() {
    let default_p = QuantulumParser::new().expect("default");
    assert!(!default_p.aggregate_compounds());

    assert_eq!(parse("5 feet 8 inches").unwrap().len(), 2);
    assert_eq!(parse("1 hour 30 minutes").unwrap().len(), 2);
    assert_eq!(parse("4 years and 6 months").unwrap().len(), 2);
    assert_eq!(parse("2 kg 500 g").unwrap().len(), 2);
    assert_eq!(parse("5 lb 4 oz").unwrap().len(), 2);

    // Compact "6ft2in" and "6'2\"" keep pre-Stage-26.1 default behavior when disabled
    assert_eq!(default_p.parse("6ft2in").unwrap(), parse("6ft2in").unwrap());
    assert_eq!(default_p.parse("6'2\"").unwrap(), parse("6'2\"").unwrap());
}

#[test]
fn stage_26_1_negative_and_ambiguity_cases_not_merged() {
    let agg = QuantulumParser::builder()
        .aggregate_compounds(true)
        .build()
        .expect("agg parser");

    let separate_cases: &[(&str, usize)] = &[
        ("5 kg and 10 metres", 2),
        ("2 hours or 30 minutes", 2),
        ("3 kg to 5 kg", 1), // range reconciliation (3..5 -> 4 ± 1 kg)
        ("5 kg, followed by an unrelated 500 g measurement", 2),
        ("100 USD and 50 EUR", 2),
        ("20 °C and 5 °C", 2),
        ("Alice ran 5 km and Bob ran 500 m", 2),
        ("6 ft × 2 ft", 2),
        ("30 minutes 2 hours", 2), // ascending order must not merge
        ("1 year 30 minutes", 2),  // calendar year + duration minute must not merge
        ("5 kg and 5 kg", 2),      // equal scale must not merge
        ("-2 kg 500 g", 2),        // negative component must not merge
        ("5 ± 0.1 kg 500 g", 2),   // uncertain component must not merge
    ];

    for &(input, exp_len) in separate_cases {
        let qs = agg.parse(input).expect("parse");
        assert_eq!(qs.len(), exp_len, "input={input} -> {qs:?}");
    }

    // Bounded component cap: MAX_AGGREGATE_COMPONENTS = 4
    let five_parts = agg
        .parse("1 day 2 hours 3 minutes 4 seconds 5 milliseconds")
        .expect("parse");
    assert_eq!(five_parts.len(), 2);
    assert_eq!(five_parts[0].unit.name, "day");
    assert_eq!(five_parts[1].unit.name, "millisecond");

    // Existing strict compound delimiters, custom registry, and ranges remain intact
    let strict_agg = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .aggregate_compounds(true)
        .build()
        .expect("strict agg");
    assert_eq!(
        strict_agg.parse("1 PayPal").unwrap()[0].unit.name,
        "dimensionless"
    );
    let strict_res = strict_agg.parse("2 hours 15 minutes 30 seconds").unwrap();
    assert_eq!(strict_res.len(), 1);
    assert_eq!(strict_res[0].unit.name, "hour");

    // Custom non-standard unit is not blindly merged from dimensional equivalence alone
    let custom_reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(
                r#"{"smoot": {"entity": "length", "URI": "Smoot", "surfaces": ["smoot"], "symbols": ["smt"]}}"#,
            )
            .build()
            .expect("custom"),
    );
    let custom_agg = QuantulumParser::builder()
        .registry(custom_reg)
        .aggregate_compounds(true)
        .build()
        .expect("custom agg");
    assert_eq!(custom_agg.parse("2 smoot 5 inches").unwrap().len(), 2);
}
