use std::sync::Arc;

use quantulum_rs::{PrecedingUnitKind, QuantulumParser, RegistryBuilder, parse, parse_structured};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

#[test]
fn gh_226_bare_unit_recognition_positive_and_negative() {
    let positives = [
        ("measured in kilograms", "kilogram", "kilograms"),
        (
            "expressed in metres per second",
            "metre per second",
            "metres per second",
        ),
        (
            "temperature in degrees Celsius",
            "degree Celsius",
            "degrees Celsius",
        ),
        ("capacity in litres", "litre", "litres"),
        ("distance in kilometres", "kilometre", "kilometres"),
        ("pressure in pascals", "pascal", "pascals"),
        ("intake (g/day)", "gram per day", "g/day"),
    ];

    for (text, exp_unit, exp_surface) in positives {
        // Default parse() remains unchanged (no fabricated 0 or 1 quantities)
        assert!(
            parse(text).unwrap().is_empty(),
            "parse() should stay empty for {text:?}"
        );

        let res = parse_structured(text).unwrap();
        assert_eq!(
            res.bare_units.len(),
            1,
            "expected 1 bare unit for {text:?}, got {:?}",
            res.bare_units
        );
        let b = &res.bare_units[0];
        assert_eq!(b.unit.name, exp_unit, "unit mismatch for {text:?}");
        assert_eq!(b.surface, exp_surface);
        assert_eq!(slice_chars(text, b.span), b.surface);
    }

    // Negative / ambiguous bare symbols and ordinary prose
    for neg in [
        "in the car",
        "in May",
        "in a box",
        "measured in 5 kg",
        "measured in F",
        "expressed in m",
        "pressure in at",
    ] {
        let res = parse_structured(neg).unwrap();
        assert!(
            res.bare_units.is_empty(),
            "expected no bare units for {neg:?}, got {:?}",
            res.bare_units
        );
    }
}

#[test]
fn gh_168_preceding_temporal_indices_and_false_positive_prevention() {
    let positives = [
        ("on day 5", "day", 5.0, "day 5"),
        ("day 12", "day", 12.0, "day 12"),
        ("week 3", "week", 3.0, "week 3"),
        ("month 6", "month", 6.0, "month 6"),
        ("year 2", "year", 2.0, "year 2"),
        ("hour 4", "hour", 4.0, "hour 4"),
    ];

    for (text, exp_unit, exp_idx, exp_surf) in positives {
        let res = parse_structured(text).unwrap();
        assert_eq!(
            res.preceding_units.len(),
            1,
            "expected 1 preceding unit for {text:?}, got {:?}",
            res.preceding_units
        );
        let p = &res.preceding_units[0];
        assert_eq!(p.unit.name, exp_unit);
        assert_eq!(p.index, exp_idx);
        assert_eq!(p.kind, PrecedingUnitKind::TemporalIndex);
        assert_eq!(p.surface, exp_surf);
        assert_eq!(slice_chars(text, p.span), p.surface);
    }

    // Negative cases: unrelated nouns, serials, dates, durations
    for neg in [
        "chapter 5",
        "room 12",
        "version 2",
        "day 5A",
        "week 3-B",
        "day 5/12/2024",
        "month 6, 2024",
        "ID-day 5",
        "5 days",
        "USD 100",
    ] {
        let res = parse_structured(neg).unwrap();
        assert!(
            res.preceding_units.is_empty(),
            "expected no preceding units for {neg:?}, got {:?}",
            res.preceding_units
        );
    }

    // ISO currency prefix remains intact in quantities
    let usd = parse_structured("USD 100").unwrap();
    assert_eq!(usd.quantities.len(), 1);
    assert_eq!(
        usd.quantities[0].quantity.unit.currency_code.as_deref(),
        Some("USD")
    );
}

#[test]
fn gh_25_counted_entities_and_custom_registry_precedence() {
    let positives = [
        ("50 cars", 50.0, "cars"),
        ("12 books", 12.0, "books"),
        ("3 computers", 3.0, "computers"),
        ("200 people", 200.0, "people"),
        ("5 apples", 5.0, "apples"),
        ("10 machines", 10.0, "machines"),
    ];

    for (text, exp_val, exp_noun) in positives {
        // parse() keeps dimensionless behavior
        let plain = parse(text).unwrap();
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].unit.name, "dimensionless");

        let res = parse_structured(text).unwrap();
        assert_eq!(
            res.counted_entities.len(),
            1,
            "expected 1 counted entity for {text:?}, got {:?}",
            res.counted_entities
        );
        let c = &res.counted_entities[0];
        assert_eq!(c.value, exp_val);
        assert_eq!(c.noun, exp_noun);
        assert_eq!(c.surface, text);
        assert_eq!(slice_chars(text, c.span), c.surface);
    }

    // Ordinary prose / non-entity words / recognized physical units must NOT become CountedEntity
    for neg in [
        "50 went home",
        "12 are ready",
        "3 is prime",
        "500 per year",
        "200 of them",
        "50 metres",
        "10 kg",
        "50 cars-per-day",
        "100 various",
    ] {
        let res = parse_structured(neg).unwrap();
        assert!(
            res.counted_entities.is_empty(),
            "expected no counted entities for {neg:?}, got {:?}",
            res.counted_entities
        );
    }

    // Custom registry precedence: if "widget" / "widgets" is registered as a unit,
    // "5 widgets" resolves as a Quantity with unit "widget" and NOT as CountedEntity.
    let custom_reg = RegistryBuilder::new("en_US")
        .with_custom_entities_json(r#"{"manufacturing": {"dimensions": []}}"#)
        .with_custom_units_json(
            r#"{"widget": {"entity": "manufacturing", "surfaces": ["widget", "widgets"], "symbols": []}}"#,
        )
        .build()
        .unwrap();
    let custom_parser = QuantulumParser::from_registry(Arc::new(custom_reg));
    let custom_res = custom_parser
        .parse_structured("5 widgets and 3 machines")
        .unwrap();
    assert_eq!(custom_res.quantities.len(), 2);
    assert_eq!(custom_res.quantities[0].quantity.unit.name, "widget");
    assert_eq!(custom_res.counted_entities.len(), 1);
    assert_eq!(custom_res.counted_entities[0].noun, "machines");
}

#[test]
fn stage26_3_unicode_spans_and_coexistence_with_stage26_2() {
    let text = "α-wafer measured in kilograms on day 5 with 50 cars, 16 × 18 inches, a couple hundred years, and 30 °F (−1.1 °C) to 40 °F (4.4 °C).";
    let res = parse_structured(text).unwrap();
    assert_eq!(res.bare_units.len(), 1);
    assert_eq!(res.bare_units[0].unit.name, "kilogram");
    assert_eq!(
        slice_chars(text, res.bare_units[0].span),
        res.bare_units[0].surface
    );

    assert_eq!(res.preceding_units.len(), 1);
    assert_eq!(res.preceding_units[0].surface, "day 5");
    assert_eq!(slice_chars(text, res.preceding_units[0].span), "day 5");

    assert_eq!(res.counted_entities.len(), 1);
    assert_eq!(res.counted_entities[0].noun, "cars");
    assert_eq!(slice_chars(text, res.counted_entities[0].span), "50 cars");

    assert_eq!(res.geometric_dimensions.len(), 1);
    assert_eq!(res.vague_quantities.len(), 1);
    assert_eq!(res.equivalent_ranges.len(), 1);
    assert_eq!(parse(text).unwrap().len(), res.quantities.len());

    // Fuzz regression: multi-byte UTF-8 character straddling byte 8 after "in " must not panic
    let fuzz_input = "30 °F (−1.\npressure in p150 1 °C)";
    let _ = parse_structured(fuzz_input).unwrap();
}
