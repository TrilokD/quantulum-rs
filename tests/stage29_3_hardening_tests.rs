//! Stage 29.3 — Mutation Testing and Regression Hardening tests.

use std::sync::Arc;

use quantulum_rs::{
    ConversionError, QuantulumParser, RationalPower, RegistryBuilder, UnitConverter,
    UnitPreferences, convert_temperature_difference, convert_value, parse,
    parse_structured_for_language, parse_with_diagnostics, parse_with_language,
};

#[test]
fn stage29_3_cd12_a_unit_and_common_word_compound_pruning() {
    // Protected invariant: ordinary English nouns "unit"/"units" must not decompose into
    // `atomic mass unit * candela per square metre` (`u` + `nit`).
    let q1 = parse("100 try is not a unit.").unwrap();
    assert_eq!(q1.len(), 1);
    assert!((q1[0].value - 100.0).abs() < 1e-12);
    assert_eq!(q1[0].unit.name, "dimensionless");

    assert!(parse("a unit").unwrap().is_empty());

    let q2 = parse("13 units").unwrap();
    assert_eq!(q2.len(), 1);
    assert!((q2[0].value - 13.0).abs() < 1e-12);
    assert_eq!(q2[0].unit.name, "dimensionless");
}

#[test]
fn stage29_3_disambiguation_hardening_and_ties() {
    // Immediate vs local vs far cues & conflicting clauses
    let (qs, diags) = parse_with_diagnostics("The oven heated to 350 F.").unwrap();
    assert_eq!(qs[0].unit.name, "degree fahrenheit");
    assert!(!diags[0].used_fallback);
    assert_eq!(diags[0].backend, "heuristic");
    assert!(!diags[0].evidence_tokens.is_empty());

    // Zero contextual evidence -> used_fallback = true
    let (qs_fb, diags_fb) = parse_with_diagnostics("Value: 20 F").unwrap();
    assert_eq!(qs_fb[0].unit.name, "degree fahrenheit");
    assert!(diags_fb[0].used_fallback);

    // UnitPreferences tie-breaking when context is absent vs overridden by strong context
    let mut prefs = UnitPreferences::new();
    prefs
        .prefer_for_surface("F", &["farad", "degree fahrenheit"])
        .unwrap();
    let pref_parser = QuantulumParser::builder()
        .unit_preferences(prefs)
        .build()
        .unwrap();
    assert_eq!(
        pref_parser.parse("Value: 20 F").unwrap()[0].unit.name,
        "farad"
    );
    assert_eq!(
        pref_parser.parse("Preheat the oven to 350 F.").unwrap()[0]
            .unit
            .name,
        "degree fahrenheit"
    );

    // Case-sensitive symbol distinction ("A" -> ampere vs "a" -> year/are)
    assert_eq!(
        parse("The motor draws 17.0 A of current.").unwrap()[0]
            .unit
            .name,
        "ampere"
    );
}

#[test]
fn stage29_3_spanish_and_russian_numeric_grammar_hardening() {
    // Spanish numeric formatting, grouping, spellout gender, long-scale, ordinals, and overflow
    for (text, exp_val, exp_unit) in [
        ("1.234,56 km", 1234.56, "kilometre"),
        ("1\u{00A0}234,56 m", 1234.56, "metre"),
        ("-12,5 °C", -12.5, "degree Celsius"),
        ("veintiuna toneladas", 21.0, "tonne"),
        ("doscientas millas", 200.0, "mile"),
        ("un millardo de metros", 1e9, "metre"),
        ("un billón de vatios", 1e12, "watt"),
        ("tres cuartos de litro", 0.75, "litre"),
    ] {
        let qs = parse_with_language(text, "es_ES").unwrap();
        assert_eq!(qs.len(), 1, "es text={text}");
        assert!(
            (qs[0].value - exp_val).abs() < 1e-6 * exp_val.abs().max(1.0),
            "es text={text}"
        );
        assert_eq!(qs[0].unit.name, exp_unit, "es text={text}");
    }
    assert!(
        parse_with_language("1.º lugar", "es_ES")
            .unwrap()
            .is_empty()
    );

    // Russian spellout hardening targeting historical mutants in `extract_spellout_values_ru`
    // 1) Negative spellout (`scale_f < 0.0`)
    let neg_ru = parse_with_language("минус пять метров", "ru_RU").unwrap();
    assert_eq!(neg_ru.len(), 1);
    assert!((neg_ru[0].value - (-5.0)).abs() < 1e-12);
    assert_eq!(neg_ru[0].unit.name, "metre");

    // 2) Leading comma + spellout, hyphen-prefixed digit `"5-десять"`, trailing digit `"пять 2"`,
    //    trailing Unicode fraction `"пять ½"`, standalone `"с"`, and non-finite `1e500`
    let comma_ru = parse_with_language(", пять метров", "ru_RU").unwrap();
    assert_eq!(comma_ru.len(), 1);
    assert!((comma_ru[0].value - 5.0).abs() < 1e-12);

    let hyph_ru = parse_with_language("5-десять метров", "ru_RU").unwrap();
    assert!(!hyph_ru.is_empty());

    let trail_digit = parse_with_language("пять 2 метра", "ru_RU").unwrap();
    assert!(trail_digit.iter().all(|q| (q.value - 2.0).abs() < 1e-12));

    let trail_frac = parse_with_language("пять ½ метра", "ru_RU").unwrap();
    assert!(trail_frac.iter().any(|q| (q.value - 0.5).abs() < 1e-12));

    assert!(parse_with_language("с", "ru_RU").unwrap().is_empty());
    assert!(parse_with_language("1e500 метров", "ru_RU").is_ok());

    // 3) Invalid grouping / NBSP / NNBSP / Russian range & ordinal
    let nnbsp = parse_with_language("1\u{202F}234,56 кг", "ru_RU").unwrap();
    assert_eq!(nnbsp.len(), 1);
    assert!((nnbsp[0].value - 1234.56).abs() < 1e-12);
    assert!(parse_with_language("1-й этаж", "ru_RU").unwrap().is_empty());
}

#[test]
fn stage29_3_structured_and_conversion_rational_hardening() {
    // Structured extraction negative & boundary guards
    assert!(
        parse_structured_for_language("Section (m) of text.", "en_US")
            .unwrap()
            .bare_units
            .is_empty()
    );
    assert!(
        parse_structured_for_language("Sección (m) del texto.", "es_ES")
            .unwrap()
            .bare_units
            .is_empty()
    );
    assert!(
        parse_structured_for_language("Раздел (м) текста.", "ru_RU")
            .unwrap()
            .bare_units
            .is_empty()
    );

    // RationalPower checked arithmetic & bounds
    assert!(RationalPower::new(1, 0).is_none());
    let half = RationalPower::new(2, 4).unwrap();
    assert_eq!(half, RationalPower::new(1, 2).unwrap());
    assert_eq!(half.checked_add(half).unwrap(), 1);
    assert_eq!(
        half.checked_neg().unwrap(),
        RationalPower::new(-1, 2).unwrap()
    );
    assert_eq!(half.checked_mul(RationalPower::from_int(2)).unwrap(), 1);

    // Prefix exponent scaling (`cm^2 -> m^2` = 1e-4)
    let m2 = convert_value(10000.0, "centimetre^2", "metre^2").unwrap();
    assert!((m2 - 1.0).abs() < 1e-12);

    // Affine temperature & absolute-zero boundaries
    assert!((convert_value(0.0, "degree Celsius", "kelvin").unwrap() - 273.15).abs() < 1e-12);
    assert!(
        (convert_value(-40.0, "degree Celsius", "degree fahrenheit").unwrap() - (-40.0)).abs()
            < 1e-12
    );
    assert!(matches!(
        convert_value(-273.16, "degree Celsius", "kelvin").unwrap_err(),
        ConversionError::BelowAbsoluteZero { .. }
    ));
    assert!(
        (convert_temperature_difference(10.0, "degree Celsius", "degree fahrenheit").unwrap()
            - 18.0)
            .abs()
            < 1e-12
    );

    // Calendar vs fixed duration & non-finite rejection
    assert!(convert_value(1.0, "month", "second").is_err());
    assert!(matches!(
        convert_value(f64::NAN, "metre", "kilometre").unwrap_err(),
        ConversionError::NonFiniteValue { .. }
    ));

    // Cyclic custom unit rejection
    let cyc_json = r#"{
        "cyc_a": {"entity": "length", "URI": "CycA", "surfaces": ["cyca"], "symbols": ["ca"], "dimensions": [{"base": "cyc_b", "power": 1}]},
        "cyc_b": {"entity": "length", "URI": "CycB", "surfaces": ["cycb"], "symbols": ["cb"], "dimensions": [{"base": "cyc_a", "power": 1}]}
    }"#;
    let cyc_err = RegistryBuilder::new("en_US")
        .with_custom_units_json(cyc_json)
        .build()
        .unwrap_err();
    let _ = Arc::new(cyc_err);

    // Custom unit with matching entity but overridden dimensions
    let custom_conv_json = r#"{
        "inch": {"entity": "length", "URI": "Inch", "surfaces": ["inch"], "symbols": ["in"], "dimensions": [{"base": "metre", "power": 2}]}
    }"#;
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom_conv_json)
            .build()
            .unwrap(),
    );
    let conv = UnitConverter::new(reg);
    assert!(matches!(
        conv.convert_value(1.0, "inch", "metre").unwrap_err(),
        ConversionError::IncompatibleDimensions { .. }
    ));
}
