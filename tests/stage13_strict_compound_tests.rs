use std::sync::Arc;

use quantulum_rs::{QuantulumParser, RegistryBuilder, parse};

#[test]
fn stage_13_strict_vs_default_false_positives_and_valid_compounds() {
    let default_parser = QuantulumParser::new().unwrap();
    let strict_parser = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .unwrap();

    assert!(!default_parser.strict_compound_delimiters());
    assert!(strict_parser.strict_compound_delimiters());

    // 1. Word decomposition prevention in strict mode
    // "a gin": default decomposes "gin" as g * in ("gram inch"); strict rejects implicit adj -> []
    let def_gin = default_parser.parse("a gin").unwrap();
    assert_eq!(def_gin.len(), 1);
    assert_eq!(def_gin[0].unit.name, "gram inch");
    assert!(strict_parser.parse("a gin").unwrap().is_empty());

    // "1 PayPal" & "1 pplga" -> dimensionless "1" in strict mode (never decomposed)
    for text in ["1 PayPal", "1 pplga"] {
        let s = strict_parser.parse(text).unwrap();
        assert_eq!(s.len(), 1, "strict {text:?}");
        assert!((s[0].value - 1.0).abs() < 1e-12);
        assert_eq!(s[0].unit.name, "dimensionless", "strict {text:?}");
        assert_eq!(s[0].surface.as_deref(), Some("1"), "strict {text:?}");
    }

    // 2. Valid compact atomic units & explicit compound operators preserved in strict mode
    for (input, exp_val, exp_unit, exp_surf) in [
        ("10km", 10.0, "kilometre", "10km"),
        ("100kWh", 100.0, "kilowatt hour", "100kWh"),
        ("20°C", 20.0, "degree Celsius", "20°C"),
        ("9.8 m/s²", 9.8, "metre per square second", "9.8 m/s²"),
        (
            "0.25 W/(m*K)",
            0.25,
            "watt per metre per kelvin",
            "0.25 W/(m*K)",
        ),
        ("10 N m", 10.0, "newton metre", "10 N m"),
        ("10 N*m", 10.0, "newton metre", "10 N*m"),
        ("10 N·m", 10.0, "newton metre", "10 N·m"),
        ("10 m per s", 10.0, "metre per second", "10 m per s"),
        (
            "20 kWh/m²",
            20.0,
            "kilowatt hour per square metre",
            "20 kWh/m²",
        ),
    ] {
        let d = default_parser.parse(input).unwrap();
        let s = strict_parser.parse(input).unwrap();
        assert_eq!(s.len(), 1, "strict {input:?}");
        assert!((s[0].value - exp_val).abs() < 1e-12, "strict {input:?}");
        assert_eq!(s[0].unit.name, exp_unit, "strict {input:?}");
        assert_eq!(s[0].surface.as_deref(), Some(exp_surf), "strict {input:?}");
        assert_eq!(s, d, "strict vs default {input:?}");
    }
}

#[test]
fn stage_13_strict_custom_units_ambiguity_malformed_and_metadata() {
    let reg = RegistryBuilder::new("en_US")
        .with_custom_entities_json(r#"{"widgetness": {"dimensions": [], "URI": null}}"#)
        .with_custom_units_json(
            r#"{"widget": {"surfaces": ["widget", "widgets"], "symbols": ["wg"], "entity": "widgetness"}}"#,
        )
        .build()
        .unwrap();
    let strict_custom = QuantulumParser::builder()
        .registry(Arc::new(reg))
        .strict_compound_delimiters(true)
        .build()
        .unwrap();

    // Custom atomic & explicit compound unit work; implicit concatenation "7 wgwg" does not
    let ok = strict_custom.parse("7 wg/s").unwrap();
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].unit.name, "widget per second");
    let no_concat = strict_custom.parse("7 wgwg").unwrap();
    assert_eq!(no_concat.len(), 1);
    assert_eq!(no_concat[0].unit.name, "dimensionless");

    let strict = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .unwrap();

    // Ambiguous symbols still disambiguate normally
    assert_eq!(
        strict.parse("Capacitor rated at 12.5 F.").unwrap()[0]
            .unit
            .name,
        "farad"
    );
    assert_eq!(
        strict.parse("The oven operates at 350 F.").unwrap()[0]
            .unit
            .name,
        "degree fahrenheit"
    );

    // Malformed compound expressions roll back safely
    for (bad, exp_unit, exp_surf) in [
        ("0.25 W/(m*K", "watt", "0.25 W"),
        ("0.25 W/()", "watt", "0.25 W"),
        ("10 N/", "newton", "10 N"),
    ] {
        let res = strict.parse(bad).unwrap();
        assert_eq!(res.len(), 1, "bad={bad:?}");
        assert_eq!(res[0].unit.name, exp_unit, "bad={bad:?}");
        assert_eq!(res[0].surface.as_deref(), Some(exp_surf), "bad={bad:?}");
    }

    // Source metadata preserved in strict mode
    let ann = strict.parse_with_metadata("0.25 W/(m*K)").unwrap();
    assert_eq!(ann.len(), 1);
    assert_eq!(ann[0].raw_unit(), Some("W/(m*K)"));
    assert_eq!(ann[0].numeric_surface(), Some("0.25"));
    assert_eq!(ann[0].numeric_span(), Some((0, 4)));
    assert_eq!(ann[0].unit_span(), Some((5, 12)));

    // Default top-level parse remains unchanged
    assert_eq!(parse("a gin").unwrap()[0].unit.name, "gram inch");
}
