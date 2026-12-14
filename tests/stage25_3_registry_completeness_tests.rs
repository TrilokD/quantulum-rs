//! Stage 25.3 — Registry Completeness Follow-up tests.

use std::sync::Arc;

use quantulum_rs::{
    AnnotatedQuantity, QuantulumError, QuantulumParser, Registry, RegistryBuilder, RegistryLimits,
    parse, parse_with_metadata,
};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

fn assert_metadata_invariants(text: &str, ann: &AnnotatedQuantity) {
    assert_eq!(
        slice_chars(text, ann.quantity.span.expect("span")),
        ann.quantity.surface.as_deref().expect("surface")
    );
    if let (Some(ns), Some(surf)) = (ann.numeric_span(), ann.numeric_surface()) {
        assert_eq!(slice_chars(text, ns), surf);
    }
    if let (Some(us), Some(raw)) = (ann.unit_span(), ann.raw_unit()) {
        assert_eq!(slice_chars(text, us), raw);
    }
}

/// All 155 active national and regional ISO 4217 currencies (SIX List One, 2026-09-17).
const ACTIVE_ISO_4217_CODES: &[&str] = &[
    "AED", "AFN", "ALL", "AMD", "AOA", "ARS", "AUD", "AWG", "AZN", "BAM", "BBD", "BDT", "BHD",
    "BIF", "BMD", "BND", "BOB", "BRL", "BSD", "BTN", "BWP", "BYN", "BZD", "CAD", "CDF", "CHF",
    "CLP", "CNY", "COP", "CRC", "CUP", "CVE", "CZK", "DJF", "DKK", "DOP", "DZD", "EGP", "ERN",
    "ETB", "EUR", "FJD", "FKP", "GBP", "GEL", "GHS", "GIP", "GMD", "GNF", "GTQ", "GYD", "HKD",
    "HNL", "HTG", "HUF", "IDR", "ILS", "INR", "IQD", "IRR", "ISK", "JMD", "JOD", "JPY", "KES",
    "KGS", "KHR", "KMF", "KPW", "KRW", "KWD", "KYD", "KZT", "LAK", "LBP", "LKR", "LRD", "LSL",
    "LYD", "MAD", "MDL", "MGA", "MKD", "MMK", "MNT", "MOP", "MRU", "MUR", "MVR", "MWK", "MXN",
    "MYR", "MZN", "NAD", "NGN", "NIO", "NOK", "NPR", "NZD", "OMR", "PAB", "PEN", "PGK", "PHP",
    "PKR", "PLN", "PYG", "QAR", "RON", "RSD", "RUB", "RWF", "SAR", "SBD", "SCR", "SDG", "SEK",
    "SGD", "SHP", "SLE", "SOS", "SRD", "SSP", "STN", "SVC", "SYP", "SZL", "THB", "TJS", "TMT",
    "TND", "TOP", "TRY", "TTD", "TWD", "TZS", "UAH", "UGX", "USD", "UYU", "UZS", "VED", "VES",
    "VND", "VUV", "WST", "XAF", "XCD", "XCG", "XOF", "XPF", "YER", "ZAR", "ZMW", "ZWG",
];

#[test]
fn stage_25_3_all_155_active_iso_4217_currencies_prefix_and_suffix() {
    assert_eq!(ACTIVE_ISO_4217_CODES.len(), 155);
    let parser = QuantulumParser::new().expect("parser");
    for &code in ACTIVE_ISO_4217_CODES {
        let pref = format!("{code} 125.50");
        let qs_p = parser.parse_with_metadata(&pref).expect("parse prefix");
        assert_eq!(qs_p.len(), 1, "prefix={pref}");
        assert!((qs_p[0].quantity.value - 125.50).abs() < 1e-12);
        assert_eq!(qs_p[0].quantity.unit.entity.name, "currency");
        assert_eq!(qs_p[0].quantity.unit.currency_code.as_deref(), Some(code));
        assert_metadata_invariants(&pref, &qs_p[0]);

        let suff = format!("125.50 {code}");
        let qs_s = parser.parse_with_metadata(&suff).expect("parse suffix");
        assert_eq!(qs_s.len(), 1, "suffix={suff}");
        assert!((qs_s[0].quantity.value - 125.50).abs() < 1e-12);
        assert_eq!(qs_s[0].quantity.unit.entity.name, "currency");
        assert_eq!(qs_s[0].quantity.unit.currency_code.as_deref(), Some(code));
        assert_metadata_invariants(&suff, &qs_s[0]);
    }
}

#[test]
fn stage_25_3_excluded_non_circulating_iso_codes_and_ambiguous_prose() {
    // Precious metals, testing/no-currency, bond/IMF accounting units, and funds are excluded
    for excluded in [
        "XAG", "XAU", "XPD", "XPT", "XTS", "XXX", "XDR", "XSU", "XUA", "XBA", "XBB", "XBC", "XBD",
        "BOV", "CHE", "CHW", "CLF", "COU", "MXV", "USN", "UYI", "UYW", "XAD",
    ] {
        for sample in [format!("{excluded} 100"), format!("100 {excluded}")] {
            let qs = parse(&sample).expect("parse");
            assert!(
                qs.iter().all(|q| q.unit.entity.name != "currency"),
                "excluded code matched currency: {sample} -> {qs:?}"
            );
        }
    }

    // Potentially ambiguous active codes work in exact uppercase, rejected in lowercase prose
    let strict = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .expect("strict");
    for code in [
        "ALL", "AMD", "BAM", "MAD", "TOP", "TRY", "PEN", "COP", "GEL",
    ] {
        let up = parse(&format!("100 {code}")).expect("parse");
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].unit.currency_code.as_deref(), Some(code));

        let lower = code.to_ascii_lowercase();
        let lp = parse(&format!("{lower} 100")).expect("parse");
        assert!(
            lp.iter().all(|q| q.unit.entity.name != "currency"),
            "lowercase prefix matched currency: {lower}"
        );
        let ls = strict.parse(&format!("100 {lower}")).expect("parse");
        assert!(
            ls.iter().all(|q| q.unit.entity.name != "currency"),
            "lowercase suffix matched currency: {lower}"
        );
    }

    // Existing sub-unit / historical currency definitions remain preserved
    for (input, exp_unit) in [("50 cents", "cent"), ("10 pennies", "penny")] {
        let qs = parse(input).expect("parse");
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].unit.name, exp_unit);
    }
}

#[test]
fn stage_25_3_manually_defined_prefixed_unit_aliases() {
    let cases = [
        ("5 kjoule", "kilojoule", "energy", "kjoule"),
        ("12 kjoules", "kilojoule", "energy", "kjoules"),
        ("250 mjoule", "millijoule", "energy", "mjoule"),
        ("64 Mbyte", "megabyte", "data storage", "Mbyte"),
        ("2 Gbytes", "gigabyte", "data storage", "Gbytes"),
        ("4 Kibyte", "kibibyte", "data storage", "Kibyte"),
        ("5 kgram", "kilogram", "mass", "kgram"),
        ("250 mgram", "milligram", "mass", "mgram"),
        ("100 kpascal", "kilopascal", "pressure", "kpascal"),
        ("10 Mpascal", "megapascal", "pressure", "Mpascal"),
        ("5 msecond", "millisecond", "time", "msecond"),
        ("50 knewton", "kilonewton", "force", "knewton"),
        (
            "2.5 kelectronvolt",
            "kiloelectronvolt",
            "energy",
            "kelectronvolt",
        ),
    ];

    let strict = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .expect("strict");

    for (input, exp_unit, exp_entity, exp_raw) in cases {
        let anns = parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input}");
        assert_eq!(anns[0].quantity.unit.name, exp_unit, "input={input}");
        assert_eq!(
            anns[0].quantity.unit.entity.name, exp_entity,
            "input={input}"
        );
        assert_eq!(anns[0].raw_unit(), Some(exp_raw), "input={input}");
        assert_metadata_invariants(input, &anns[0]);

        let qs_strict = strict.parse(input).expect("strict parse");
        assert_eq!(qs_strict.len(), 1, "strict input={input}");
        assert_eq!(qs_strict[0].unit.name, exp_unit, "strict input={input}");
    }

    // Exact-case prefix boundary: "5 Kjoule" (uppercase K) must NOT match "kilojoule"
    let upper_kj = parse("5 Kjoule").expect("parse");
    assert_ne!(
        upper_kj.first().map(|q| q.unit.name.as_str()),
        Some("kilojoule")
    );

    // Custom manually defined prefixed unit inherits base surfaces cleanly
    let custom_json = r#"{
        "glorb": {
            "entity": "mass",
            "URI": "Glorb",
            "surfaces": ["glorb"],
            "symbols": ["gl"]
        },
        "kiloglorb": {
            "entity": "mass",
            "URI": "Kiloglorb",
            "surfaces": ["kiloglorb"],
            "symbols": ["kgl"]
        }
    }"#;
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom_json)
            .build()
            .expect("custom reg"),
    );
    let parser = QuantulumParser::builder().registry(reg).build().unwrap();
    let qs = parser.parse("8 kglorb").expect("parse");
    assert_eq!(qs.len(), 1);
    assert_eq!(qs[0].unit.name, "kiloglorb");
}

#[test]
fn stage_25_3_registry_counts_and_resource_limits() {
    let reg = Registry::default_en_us().expect("default registry");
    assert_eq!(reg.entities.names.len(), 74);
    assert_eq!(reg.units.names.len(), 559);
    assert_eq!(reg.units.derived.len(), 612);
    assert!(reg.units.prefix_symbols.contains_key("ALL"));
    assert!(reg.units.prefix_symbols.contains_key("ZWG"));

    // Custom currency resource limits preserved
    let err = RegistryBuilder::new("en_US")
        .with_limits(RegistryLimits {
            max_units: 559,
            ..Default::default()
        })
        .with_custom_units_json(r#"{"zcoin": {"entity": "currency", "surfaces": ["zcoin"]}}"#)
        .build()
        .unwrap_err();
    assert!(matches!(
        err,
        QuantulumError::ResourceLimitExceeded { kind: "units", .. }
    ));
}
