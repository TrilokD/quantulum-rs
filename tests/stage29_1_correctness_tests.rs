//! Stage 29.1 — Comprehensive Correctness Audit and Defect Resolution tests.

use quantulum_rs::{
    ConversionError, QuantulumParser, RegistryBuilder, UnitConverter, parse,
    parse_structured_for_language, parse_with_diagnostics, parse_with_language,
};

#[test]
fn cd01_volumetric_flow_vs_standard_litre_per_minute() {
    // Ordinary volumetric flow across EN/ES/RU must not silently become STP-referenced
    // "standard litre per minute" or "litre per minute of arc".
    for (lang, text) in [
        ("en_US", "20 litres/minute"),
        ("es_ES", "20 litros/minuto"),
        ("ru_RU", "20 литров/мин"),
    ] {
        let qs = parse_with_language(text, lang).unwrap();
        assert_eq!(qs.len(), 1, "lang={lang} text={text}");
        assert!((qs[0].value - 20.0).abs() < 1e-12);
        assert_eq!(qs[0].unit.name, "litre per minute", "lang={lang}");
        assert_eq!(qs[0].unit.entity.name, "volumetric flow", "lang={lang}");
    }

    // Explicit standard litre expressions must be preserved.
    for text in ["20 SLM", "20 SLPM", "20 standard litre per minute"] {
        let qs = parse(text).unwrap();
        assert_eq!(qs.len(), 1, "text={text}");
        assert_eq!(qs[0].unit.name, "standard litre per minute", "text={text}");
        assert_eq!(qs[0].unit.entity.name, "volumetric flow", "text={text}");
    }
}

#[test]
fn cd02_specific_energy_vs_radiation_absorbed_dose() {
    // Generic energy-per-mass must not unconditionally be classified as radiation absorbed dose.
    let q1 = parse("4.184 J/g").unwrap();
    assert_eq!(q1.len(), 1);
    assert_eq!(q1[0].unit.name, "joule per gram");
    assert_eq!(q1[0].unit.entity.name, "unknown");

    let q2 = parse("Specific energy of 4.184 J/g").unwrap();
    assert_eq!(q2.len(), 1);
    assert_eq!(q2[0].unit.name, "joule per gram");
    assert_eq!(q2[0].unit.entity.name, "unknown");

    // Explicit radiation context resolves to radiation absorbed dose.
    let q3 = parse("Radiation absorbed dose of 4.184 J/g").unwrap();
    assert_eq!(q3.len(), 1);
    assert_eq!(q3[0].unit.name, "joule per gram");
    assert_eq!(q3[0].unit.entity.name, "radiation absorbed dose");

    // Explicit gray and sievert units retain their registry entity.
    let gy = parse("Absorbed dose of 5 Gy").unwrap();
    assert_eq!(gy[0].unit.name, "gray");
    assert_eq!(gy[0].unit.entity.name, "radiation absorbed dose");

    let sv = parse("5 Sv").unwrap();
    assert_eq!(sv[0].unit.name, "sievert");
    assert_eq!(sv[0].unit.entity.name, "radiation absorbed dose");
}

#[test]
fn cd03_custom_unit_overriding_canonical_name_respects_custom_dimensions() {
    // Override canonical "foot" with custom dimensions (10 inches instead of built-in 12 inches).
    // Unknown base in custom unit is rejected at registry build time.
    let bad_units_json = r#"{
        "custom_bad_metre": {
            "surfaces": ["badm"],
            "symbols": ["bm"],
            "entity": "length",
            "URI": "BadM",
            "dimensions": [{"base": "nonexistent_base", "power": 1}]
        }
    }"#;
    let bad_reg_err = RegistryBuilder::new("en_US")
        .with_custom_units_json(bad_units_json)
        .build()
        .unwrap_err();
    assert!(
        matches!(
            bad_reg_err,
            quantulum_rs::QuantulumError::UnknownDimensionBase { .. }
        ),
        "err={bad_reg_err:?}"
    );

    // Override canonical "foot" with custom dimensions (`inch^2` instead of built-in `foot^1`).
    let units_json = r#"{
        "foot": {
            "surfaces": ["foot"],
            "symbols": ["ft"],
            "entity": "length",
            "URI": "Foot",
            "dimensions": [{"base": "inch", "power": 2}]
        }
    }"#;
    let reg = std::sync::Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(units_json)
            .build()
            .unwrap(),
    );
    let conv = UnitConverter::new(reg);

    // Must NOT inherit built-in `foot = 12 inch` when overridden to `inch^2`.
    let incompat = conv.convert_value(2.0, "foot", "inch").unwrap_err();
    assert!(
        matches!(incompat, ConversionError::IncompatibleDimensions { .. }),
        "err={incompat:?}"
    );
    let sq_in = conv.convert_value(2.0, "foot", "inch^2").unwrap();
    assert!((sq_in - 2.0).abs() < 1e-12, "got {sq_in}");

    // Unknown unit query returns UnknownUnit error.
    let err = conv
        .convert_value(1.0, "nonexistent_unit", "inch")
        .unwrap_err();
    assert!(
        matches!(err, ConversionError::UnknownUnit { .. }),
        "err={err:?}"
    );
}

#[test]
fn cd04_false_positive_and_boundary_regression_matrix() {
    // "100 try" must not decompose into "ton of refrigeration year".
    let qs = parse("100 try").unwrap();
    assert_eq!(qs.len(), 1);
    assert_eq!(qs[0].unit.name, "dimensionless");
    assert_eq!(qs[0].surface.as_deref(), Some("100"));

    // Valid compact measurements preserved.
    for (text, exp_val, exp_unit) in [
        ("10km", 10.0, "kilometre"),
        ("100kWh", 100.0, "kilowatt hour"),
        ("20°C", 20.0, "degree Celsius"),
        ("65 Wh", 65.0, "watt hour"),
        ("1E3 m", 1000.0, "metre"),
        ("USD 100", 100.0, "united states dollar"),
    ] {
        let res = parse(text).unwrap();
        assert_eq!(res.len(), 1, "text={text}");
        assert!((res[0].value - exp_val).abs() < 1e-9, "text={text}");
        assert_eq!(res[0].unit.name, exp_unit, "text={text}");
    }

    let ru = parse_with_language("90 км/ч", "ru_RU").unwrap();
    assert_eq!(ru.len(), 1);
    assert_eq!(ru[0].unit.name, "kilometre per hour");

    // Ordinals suppressed while invalid ordinal suffixes remain preserved.
    assert!(
        parse("Finished in 5th place during the tournament.")
            .unwrap()
            .is_empty()
    );
    assert_eq!(parse("11st").unwrap()[0].unit.name, "stere");
}

#[test]
fn cd05_clause_local_disambiguation_and_diagnostics() {
    let text = r#"Board width is 18" at compass bearing 15" north."#;
    let (qs, diags) = parse_with_diagnostics(text).unwrap();
    assert_eq!(qs.len(), 2);
    assert_eq!(diags.len(), 2);

    assert_eq!(qs[0].surface.as_deref(), Some(r#"18""#));
    assert_eq!(qs[0].unit.name, "inch");
    assert_eq!(qs[1].surface.as_deref(), Some(r#"15""#));
    assert_eq!(qs[1].unit.name, "second of arc");

    assert_eq!(diags[0].backend, "heuristic");
    assert!(!diags[0].used_fallback);
    assert_eq!(diags[1].backend, "heuristic");
    assert!(!diags[1].used_fallback);
}

#[test]
fn cd06_measurement_heading_short_bare_symbols() {
    let en = parse_structured_for_language("Length (m) of the bridge.", "en_US").unwrap();
    assert_eq!(en.bare_units.len(), 1);
    assert_eq!(en.bare_units[0].unit.name, "metre");
    assert_eq!(en.bare_units[0].surface, "m");

    let es = parse_structured_for_language("Longitud (m) del puente.", "es_ES").unwrap();
    assert_eq!(es.bare_units.len(), 1);
    assert_eq!(es.bare_units[0].unit.name, "metre");
    assert_eq!(es.bare_units[0].surface, "m");

    let ru = parse_structured_for_language("Длина (м) моста.", "ru_RU").unwrap();
    assert_eq!(ru.bare_units.len(), 1);
    assert_eq!(ru.bare_units[0].unit.name, "metre");
    assert_eq!(ru.bare_units[0].surface, "м");

    // Non-measurement parenthesized letters remain rejected.
    let neg = parse_structured_for_language("Section (m) of the bridge.", "en_US").unwrap();
    assert!(neg.bare_units.is_empty());
}

#[test]
fn cd07_russian_prepositional_plurals() {
    let p_pa = parse_structured_for_language("Давление измеряется в паскалях.", "ru_RU").unwrap();
    assert_eq!(p_pa.bare_units.len(), 1);
    assert_eq!(p_pa.bare_units[0].unit.name, "pascal");
    assert_eq!(p_pa.bare_units[0].surface, "паскалях");

    let p_v = parse_structured_for_language("Напряжение измеряется в вольтах.", "ru_RU").unwrap();
    assert_eq!(p_v.bare_units.len(), 1);
    assert_eq!(p_v.bare_units[0].unit.name, "volt");

    // Existing Russian parser remains intact.
    let parser = QuantulumParser::with_language("ru_RU").unwrap();
    let qs = parser.parse("Масса 1 234,56 кг.").unwrap();
    assert_eq!(qs.len(), 1);
    assert!((qs[0].value - 1234.56).abs() < 1e-12);
}
