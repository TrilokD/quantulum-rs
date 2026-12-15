use std::sync::Arc;

use quantulum_rs::{
    ConversionError, Entity, Quantity, QuantulumParser, Registry, RegistryBuilder, Unit,
    UnitConverter, can_convert, convert_quantity, convert_temperature_difference, convert_value,
    parse,
};

fn assert_close(actual: f64, expected: f64, rel_tol: f64, abs_tol: f64, ctx: &str) {
    let diff = (actual - expected).abs();
    let bound = abs_tol.max(rel_tol * expected.abs().max(1.0));
    assert!(
        diff <= bound,
        "{ctx}: actual={actual}, expected={expected}, diff={diff}, bound={bound}"
    );
}

#[test]
fn stage27_2_linear_unit_families_and_roundtrips() {
    let cases = [
        // Length (SI + Imperial/US + Astronomical)
        (1.0, "kilometre", "metre", 1000.0),
        (2.5, "mile", "kilometre", 4.02336),
        (12.0, "inch", "foot", 1.0),
        (1.0, "yard", "metre", 0.9144),
        (1.0, "millimetre", "metre", 1e-3),
        (1.0, "astronomical unit", "metre", 149_597_870_700.0),
        (1.0, "light-year", "metre", 9_460_730_472_580_800.0),
        (1.0, "gigametre", "metre", 1e9),
        (1.0, "nanometre", "metre", 1e-9),
        // Area
        (1.0, "hectare", "square metre", 10_000.0),
        (1.0, "acre", "square metre", 4046.8564224),
        (1.0, "kilometre^2", "hectare", 100.0),
        (1.0, "centimetre^2", "square metre", 1e-4),
        // Volume
        (1.0, "litre", "cubic metre", 1e-3),
        (1000.0, "millilitre", "litre", 1.0),
        (1.0, "millimetre^3", "cubic metre", 1e-9),
        // Mass
        (1.0, "kilogram", "gram", 1000.0),
        (1.0, "pound-mass", "kilogram", 0.45359237),
        (16.0, "ounce", "pound-mass", 1.0),
        (1.0, "tonne", "kilogram", 1000.0),
        (1000.0, "milligram", "gram", 1.0),
        // Fixed Duration
        (1.0, "hour", "second", 3600.0),
        (1.0, "day", "hour", 24.0),
        (1.0, "week", "day", 7.0),
        (1.0, "millisecond", "second", 1e-3),
        // Calendar (strictly within Calendar)
        (1.0, "year", "month", 12.0),
        (1.0, "century", "year", 100.0),
        (1.0, "decade", "year", 10.0),
        (1.0, "millennium", "century", 10.0),
        // Speed & Acceleration
        (72.0, "kilometre per hour", "metre per second", 20.0),
        (60.0, "mile per hour", "kilometre per hour", 96.56064),
        (1.0, "knot", "metre per second", 1852.0 / 3600.0),
        (100.0, "centimetre/second^2", "metre per square second", 1.0),
        // Force
        (1.0, "newton", "kilogram metre per second squared", 1.0),
        (1.0, "pound-force", "newton", 4.4482216152605),
        // Energy & Work
        (1.0, "kilowatt-hour", "joule", 3_600_000.0),
        (1.0, "kilojoule", "joule", 1000.0),
        (1.0, "calorie", "joule", 4.184),
        (1.0, "kilocalorie", "joule", 4184.0),
        (1.0, "British thermal unit", "joule", 1055.05585262),
        // Power
        (1.0, "kilowatt", "watt", 1000.0),
        (1.0, "horsepower", "watt", 745.6998715822702),
        // Pressure
        (1.0, "bar", "pascal", 100_000.0),
        (1.0, "standard atmosphere", "pascal", 101_325.0),
        (1.0, "pound per square inch", "pascal", 6894.757293168361),
        // Frequency
        (1.0, "megahertz", "hertz", 1_000_000.0),
        (1.0, "kilohertz", "hertz", 1000.0),
        // Electrical
        (1000.0, "milliampere", "ampere", 1.0),
        (1.0, "coulomb", "ampere second", 1.0),
        (1.0, "kilovolt", "volt", 1000.0),
        (1.0, "kiloohm", "ohm", 1000.0),
        // Digital Information (SI & IEC)
        (1.0, "byte", "bit", 8.0),
        (1.0, "kibibyte", "byte", 1024.0),
        (1.0, "kilobyte", "byte", 1000.0),
        (1.0, "mibibyte", "kibibyte", 1024.0),
        (1.0, "gibibyte", "mibibyte", 1024.0),
        // Plane Angles
        (180.0, "degree angle", "radian", std::f64::consts::PI),
        (60.0, "minute of arc", "degree angle", 1.0),
        (60.0, "second of arc", "minute of arc", 1.0),
    ];

    for (val, from, to, expected) in cases {
        assert!(can_convert(from, to), "expected can_convert({from}, {to})");
        let fwd = convert_value(val, from, to)
            .unwrap_or_else(|e| panic!("failed {val} {from} -> {to}: {e}"));
        assert_close(fwd, expected, 1e-9, 1e-12, &format!("{val} {from} -> {to}"));

        let rev = convert_value(fwd, to, from)
            .unwrap_or_else(|e| panic!("failed roundtrip {to} -> {from}: {e}"));
        assert_close(rev, val, 1e-9, 1e-12, &format!("roundtrip {from} <-> {to}"));
    }
}

#[test]
fn stage27_2_compound_derived_and_fractional_exponent_conversions() {
    // 72 km/h -> m/s
    let v1 = convert_value(72.0, "kilometre/hour", "metre/second").unwrap();
    assert_close(v1, 20.0, 1e-12, 1e-12, "72 km/h -> m/s");

    // 1 g/cm^3 -> kg/m^3
    let v2 = convert_value(1.0, "gram/centimetre^3", "kilogram/metre^3").unwrap();
    assert_close(v2, 1000.0, 1e-12, 1e-12, "1 g/cm^3 -> kg/m^3");

    // 1 N*m -> joule (work/torque dimensional alignment)
    let v3 = convert_value(1.0, "newton*metre", "joule").unwrap();
    assert_close(v3, 1.0, 1e-12, 1e-12, "1 N*m -> joule");

    // 1 s^-1 -> hertz (negative exponent)
    let v4 = convert_value(5.0, "second^-1", "hertz").unwrap();
    assert_close(v4, 5.0, 1e-12, 1e-12, "5 s^-1 -> hertz");

    // Fractional exponent: 1 cm^(1/2) -> m^(1/2) = 0.1
    let v5 = convert_value(1.0, "centimetre^(1/2)", "metre^(1/2)").unwrap();
    assert_close(v5, 0.1, 1e-12, 1e-12, "1 cm^(1/2) -> m^(1/2)");

    // Fractional exponent with surface aliases via parser
    let qs = parse("5 m^0.5").unwrap();
    assert_eq!(qs.len(), 1);
    let converted = convert_quantity(&qs[0], "cm^0.5").unwrap();
    assert_close(converted.value, 50.0, 1e-12, 1e-12, "5 m^0.5 -> cm^0.5");
}

#[test]
fn stage27_2_temperature_affine_and_difference_conversions() {
    assert!(can_convert("degree Celsius", "degree Fahrenheit"));
    assert!(can_convert("kelvin", "degree Rankine"));

    assert_close(
        convert_value(0.0, "degree Celsius", "kelvin").unwrap(),
        273.15,
        1e-12,
        1e-12,
        "0 C -> K",
    );
    assert_close(
        convert_value(100.0, "degree Celsius", "degree Fahrenheit").unwrap(),
        212.0,
        1e-12,
        1e-12,
        "100 C -> F",
    );
    assert_close(
        convert_value(-40.0, "degree Celsius", "degree Fahrenheit").unwrap(),
        -40.0,
        1e-12,
        1e-12,
        "-40 C -> F",
    );
    assert_close(
        convert_value(0.0, "kelvin", "degree Rankine").unwrap(),
        0.0,
        1e-12,
        1e-12,
        "0 K -> R",
    );
    assert_close(
        convert_value(491.67, "degree Rankine", "degree Celsius").unwrap(),
        0.0,
        1e-12,
        1e-9,
        "491.67 R -> C",
    );
    assert_close(
        convert_value(212.0, "degree Fahrenheit", "degree Celsius").unwrap(),
        100.0,
        1e-12,
        1e-12,
        "212 F -> C",
    );
    assert_close(
        convert_value(32.0, "degree Fahrenheit", "kelvin").unwrap(),
        273.15,
        1e-12,
        1e-12,
        "32 F -> K",
    );
    assert_close(
        convert_value(-273.15, "degree Celsius", "kelvin").unwrap(),
        0.0,
        1e-12,
        1e-12,
        "-273.15 C -> 0 K",
    );
    assert_close(
        convert_value(-459.67, "degree Fahrenheit", "kelvin").unwrap(),
        0.0,
        1e-12,
        1e-9,
        "-459.67 F -> 0 K",
    );

    // Temperature differences (linear scale ratio, no affine offset)
    assert_close(
        convert_temperature_difference(10.0, "degree Celsius", "degree Fahrenheit").unwrap(),
        18.0,
        1e-12,
        1e-12,
        "delta 10 C -> F",
    );
    assert_close(
        convert_temperature_difference(18.0, "degree Fahrenheit", "kelvin").unwrap(),
        10.0,
        1e-12,
        1e-12,
        "delta 18 F -> K",
    );

    // Quantity conversion with uncertainty propagation
    let qs = parse("25 ± 2 °C").unwrap();
    assert_eq!(qs.len(), 1);
    let q_f = convert_quantity(&qs[0], "degree Fahrenheit").unwrap();
    assert_close(q_f.value, 77.0, 1e-12, 1e-12, "25 C -> F");
    assert_close(
        q_f.uncertainty.unwrap(),
        3.6,
        1e-12,
        1e-12,
        "±2 C -> ±3.6 F",
    );
    assert_eq!(q_f.unit.name, "degree fahrenheit");
    assert_eq!(q_f.surface, qs[0].surface);
    assert_eq!(q_f.span, qs[0].span);

    // Below absolute zero rejected
    let err = convert_value(-274.0, "degree Celsius", "kelvin").unwrap_err();
    assert!(matches!(err, ConversionError::BelowAbsoluteZero { .. }));
    let err_r = convert_value(-1.0, "degree Rankine", "kelvin").unwrap_err();
    assert!(matches!(err_r, ConversionError::BelowAbsoluteZero { .. }));
}

#[test]
fn stage27_2_rejects_dangerous_and_unsupported_conversions() {
    assert!(!can_convert("kilogram", "metre"));
    assert!(!can_convert("degree Celsius", "kilogram"));
    assert!(!can_convert("month", "second"));
    assert!(!can_convert("kilogram", "litre"));
    assert!(!can_convert("joule", "watt"));
    assert!(!can_convert("decibel", "decibel"));
    assert!(!can_convert("gallon", "litre"));
    assert!(!can_convert("ton", "kilogram"));
    assert!(!can_convert("steradian", "radian"));
    assert!(!can_convert("United States dollar", "euro"));

    assert!(matches!(
        convert_value(1.0, "kilogram", "metre").unwrap_err(),
        ConversionError::IncompatibleDimensions { .. }
    ));
    assert!(matches!(
        convert_value(1.0, "month", "second").unwrap_err(),
        ConversionError::IncompatibleDimensions { .. }
    ));
    assert!(matches!(
        convert_value(1.0, "joule", "watt").unwrap_err(),
        ConversionError::IncompatibleDimensions { .. }
    ));
    assert!(matches!(
        convert_value(10.0, "decibel", "decibel").unwrap_err(),
        ConversionError::UnsupportedUnit { .. }
    ));
    assert!(matches!(
        convert_value(1.0, "gallon", "litre").unwrap_err(),
        ConversionError::UnsupportedUnit { .. }
    ));
    assert!(matches!(
        convert_value(1.0, "ton", "kilogram").unwrap_err(),
        ConversionError::UnsupportedUnit { .. }
    ));
    assert!(matches!(
        convert_value(1.0, "United States dollar", "euro").unwrap_err(),
        ConversionError::UnsupportedUnit { .. }
    ));
    assert!(matches!(
        convert_value(f64::NAN, "metre", "kilometre").unwrap_err(),
        ConversionError::NonFiniteValue { .. }
    ));
    assert!(matches!(
        convert_value(f64::INFINITY, "metre", "kilometre").unwrap_err(),
        ConversionError::NonFiniteValue { .. }
    ));
    assert!(matches!(
        convert_value(1.0, "degree Celsius/metre", "kelvin/metre").unwrap_err(),
        ConversionError::AffineInCompound { .. }
    ));

    // Invalid uncertainty in Quantity
    let mut bad_q = parse("5 m").unwrap().pop().unwrap();
    bad_q.uncertainty = Some(-1.0);
    assert!(matches!(
        convert_quantity(&bad_q, "kilometre").unwrap_err(),
        ConversionError::InvalidUncertainty { .. }
    ));
}

#[test]
fn stage27_2_custom_registry_and_parser_methods() {
    let custom_units = r#"{
        "my_yard_alias": {
            "entity": "length",
            "URI": "https://example.org/my_yard_alias",
            "surfaces": ["myyard"],
            "symbols": ["myyd"],
            "dimensions": [{"base": "yard", "power": 1}]
        },
        "widget": {
            "entity": "length",
            "URI": "https://example.org/widget",
            "surfaces": ["widget"],
            "symbols": ["wdg"]
        }
    }"#;

    let registry = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom_units)
            .build()
            .unwrap(),
    );
    let parser = QuantulumParser::builder()
        .registry(Arc::clone(&registry))
        .build()
        .unwrap();

    assert!(parser.can_convert("my_yard_alias", "yard"));
    let yards = parser.convert_value(1.0, "my_yard_alias", "yard").unwrap();
    assert_close(yards, 1.0, 1e-12, 1e-12, "custom derived unit");

    let qs = parser.parse("5 km").unwrap();
    let q_m = parser.convert_quantity(&qs[0], "metre").unwrap();
    assert_close(q_m.value, 5000.0, 1e-12, 1e-12, "parser.convert_quantity");

    let converter = UnitConverter::new(registry);
    assert!(matches!(
        converter.convert_value(1.0, "widget", "metre").unwrap_err(),
        ConversionError::UnsupportedUnit { .. }
    ));

    // Also test Quantity directly for custom incompatible entity guard
    let fake_entity = Entity::new("custom_non_length", vec![], None);
    let fake_unit = Unit::new("metre", fake_entity);
    let fake_metre = Quantity::new(1.0, fake_unit);
    assert!(matches!(
        convert_quantity(&fake_metre, "kilometre").unwrap_err(),
        ConversionError::IncompatibleCustomUnit { .. }
    ));
}

#[test]
fn stage27_2_registry_coverage_audit() {
    let reg = Arc::new(Registry::default_en_us().unwrap());
    let converter = UnitConverter::new(Arc::clone(&reg));
    let total = reg.units.names.len();
    let mut convertible = 0usize;
    let mut unsupported = 0usize;
    for unit in reg.units.names.values() {
        if converter.can_convert_units(unit, unit) {
            convertible += 1;
        } else {
            unsupported += 1;
        }
    }
    eprintln!(
        "Stage 27.2 Registry Conversion Audit: total={total}, convertible={convertible}, unsupported={unsupported}"
    );
    assert_eq!(total, convertible + unsupported);
    assert!(
        convertible >= 180,
        "expected >=180 convertible units, got {convertible}"
    );
}
