//! Stage 19 regression tests for registry-driven ISO currency code prefix recognition.

use std::sync::Arc;

use quantulum_rs::{QuantulumParser, RegistryBuilder, UnitPreferences, parse, parse_with_metadata};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

#[test]
fn stage_19_iso_currency_prefixes_and_formats() {
    let cases = [
        ("USD 100", 100.0, "united states dollar", "USD"),
        ("EUR 50.25", 50.25, "euro", "EUR"),
        ("INR 5,000", 5000.0, "indian rupee", "INR"),
        ("GBP -250", -250.0, "pound sterling", "GBP"),
        ("JPY 10000", 10000.0, "japanese yen", "JPY"),
        ("CAD 42", 42.0, "canadian dollar", "CAD"),
        ("AUD 75", 75.0, "australian dollar", "AUD"),
        ("NZD 15", 15.0, "new zealand dollar", "NZD"),
        ("CHF 80", 80.0, "swiss franc", "CHF"),
        ("ZAR 300", 300.0, "south african rand", "ZAR"),
        ("BRL 120", 120.0, "brazilian real", "BRL"),
        ("MXN 900", 900.0, "mexican peso", "MXN"),
        ("RUB 1200", 1200.0, "russian ruble", "RUB"),
        ("CNY 600", 600.0, "chinese yuan", "CNY"),
        ("KRW 50000", 50000.0, "south korean won", "KRW"),
        ("USD 1.5e6", 1_500_000.0, "united states dollar", "USD"),
        (
            "USD 1.5 million",
            1_500_000.0,
            "united states dollar",
            "USD",
        ),
        ("USD one hundred", 100.0, "united states dollar", "USD"),
        ("USD 5k", 5000.0, "united states dollar", "USD"),
        ("100 USD", 100.0, "united states dollar", "USD"),
        ("$100", 100.0, "dollar", "USD"),
        ("€50", 50.0, "euro", "EUR"),
        ("₹5000", 5000.0, "indian rupee", "INR"),
        ("USD\u{00A0}100", 100.0, "united states dollar", "USD"),
        ("EUR\u{2009}50", 50.0, "euro", "EUR"),
    ];

    for (input, expected_val, expected_unit, expected_code) in cases {
        let res = parse(input).unwrap();
        assert_eq!(
            res.len(),
            1,
            "expected 1 quantity for {input:?}, got {res:?}"
        );
        assert!(
            (res[0].value - expected_val).abs() < 1e-6,
            "value mismatch for {input:?}: {} != {expected_val}",
            res[0].value
        );
        assert_eq!(
            res[0].unit.name, expected_unit,
            "unit mismatch for {input:?}"
        );
        assert_eq!(res[0].unit.entity.name, "currency");
        assert_eq!(res[0].unit.currency_code.as_deref(), Some(expected_code));
        let sp = res[0].span.unwrap();
        assert_eq!(slice_chars(input, sp), res[0].surface.as_deref().unwrap());
    }
}

#[test]
fn stage_19_ranges_uncertainties_compounds_and_metadata() {
    // Range with shared ISO currency prefix
    let r1 = parse_with_metadata("USD 100 to 200").unwrap();
    assert_eq!(r1.len(), 1);
    assert!((r1[0].quantity.value - 150.0).abs() < 1e-9);
    assert_eq!(r1[0].quantity.uncertainty, Some(50.0));
    assert_eq!(r1[0].quantity.unit.name, "united states dollar");
    assert_eq!(r1[0].quantity.span, Some((0, 14)));
    assert_eq!(r1[0].raw_unit(), Some("USD"));
    assert_eq!(r1[0].unit_span(), Some((0, 3)));
    assert!(!r1[0].source_metadata().unit_inherited);

    let coord_inherited = parse_with_metadata("100 and 200 USD").unwrap();
    assert_eq!(coord_inherited.len(), 2);
    assert_eq!(
        coord_inherited[0].quantity.unit.name,
        "united states dollar"
    );
    assert!(coord_inherited[0].source_metadata().unit_inherited);
    assert_eq!(coord_inherited[0].raw_unit(), Some("USD"));
    assert_eq!(coord_inherited[0].unit_span(), Some((12, 15)));
    assert_eq!(
        coord_inherited[1].quantity.unit.name,
        "united states dollar"
    );
    assert!(!coord_inherited[1].source_metadata().unit_inherited);

    // Repeated ISO currency range
    let r2 = parse("USD 100 to USD 200").unwrap();
    assert_eq!(r2.len(), 1);
    assert!((r2[0].value - 150.0).abs() < 1e-9);
    assert_eq!(r2[0].uncertainty, Some(50.0));
    assert_eq!(r2[0].unit.name, "united states dollar");
    assert_eq!(r2[0].span, Some((0, 18)));

    // Mixed-currency range must NOT merge
    let mixed = parse("USD 100 to EUR 200").unwrap();
    assert_eq!(mixed.len(), 2);
    assert_eq!(mixed[0].unit.name, "united states dollar");
    assert_eq!(mixed[1].unit.name, "euro");

    // Uncertainty
    let unc = parse_with_metadata("USD 100 ± 5").unwrap();
    assert_eq!(unc.len(), 1);
    assert!((unc[0].quantity.value - 100.0).abs() < 1e-9);
    assert_eq!(unc[0].quantity.uncertainty, Some(5.0));
    assert_eq!(unc[0].quantity.unit.name, "united states dollar");
    assert_eq!(unc[0].raw_unit(), Some("USD"));
    assert_eq!(unc[0].unit_span(), Some((0, 3)));
    assert_eq!(unc[0].numeric_span(), Some((4, 11)));
    assert_eq!(unc[0].numeric_surface(), Some("100 ± 5"));

    // Compound currency unit
    let comp = parse_with_metadata("USD 100/kg").unwrap();
    assert_eq!(comp.len(), 1);
    assert!((comp[0].quantity.value - 100.0).abs() < 1e-9);
    assert_eq!(
        comp[0].quantity.unit.name,
        "united states dollar per kilogram"
    );
    assert_eq!(comp[0].quantity.span, Some((0, 10)));
    assert_eq!(comp[0].numeric_span(), Some((4, 7)));
    assert_eq!(comp[0].numeric_surface(), Some("100"));
    assert_eq!(comp[0].raw_unit(), None); // non-contiguous prefix + suffix
    assert_eq!(comp[0].source_metadata.unit_components().len(), 2);
}

#[test]
fn stage_19_boundaries_adjacent_quantities_strict_and_custom_registry() {
    // Unknown code, lowercase code, embedded identifier, compact form
    for input in ["XYZ 100", "usd 100", "eur 50", "MYUSD 100", "foo_USD 100"] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), 1, "expected 1 dimensionless for {input:?}");
        assert_eq!(res[0].unit.name, "dimensionless", "for {input:?}");
    }
    assert!(parse("USD100").unwrap().is_empty());

    // Multiple adjacent quantities: prefix cannot consume prior quantity's unit
    let adj = parse("USD 100 EUR 50").unwrap();
    assert_eq!(adj.len(), 2);
    assert_eq!(adj[0].unit.name, "united states dollar");
    assert!((adj[0].value - 100.0).abs() < 1e-9);
    assert_eq!(adj[1].unit.name, "euro");
    assert!((adj[1].value - 50.0).abs() < 1e-9);

    let no_reconsume = parse("100 USD 50").unwrap();
    assert_eq!(no_reconsume.len(), 2);
    assert_eq!(no_reconsume[0].unit.name, "united states dollar");
    assert_eq!(no_reconsume[1].unit.name, "dimensionless");

    // Conflicting currency prefix and suffix does not panic
    let conflict = parse("$100 USD").unwrap();
    assert_eq!(conflict.len(), 1);

    // Custom registered currency code (without putting code in symbols)
    let custom_reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(
                r#"{"galacti": {"entity": "currency", "currency_code": "GLX", "surfaces": ["galacti"], "symbols": []}}"#,
            )
            .build()
            .unwrap(),
    );
    let mut prefs = UnitPreferences::new();
    prefs.prefer_for_surface("F", &["farad"]).unwrap();
    let parser = QuantulumParser::builder()
        .registry(custom_reg)
        .strict_compound_delimiters(true)
        .unit_preferences(prefs)
        .build()
        .unwrap();

    let custom_res = parser.parse("GLX 42.5 and USD 10/kg").unwrap();
    assert_eq!(custom_res.len(), 2);
    assert_eq!(custom_res[0].unit.name, "galacti");
    assert_eq!(custom_res[0].unit.currency_code.as_deref(), Some("GLX"));
    assert!((custom_res[0].value - 42.5).abs() < 1e-9);
    assert_eq!(custom_res[1].unit.name, "united states dollar per kilogram");
}
