use std::sync::Arc;

use quantulum_rs::{
    BINARY_PREFIXES, METRIC_PREFIXES, QuantulumError, QuantulumParser, Registry, RegistryBuilder,
    RegistryLimits, SI_PREFIXES, SourceMetadata, parse_with_metadata,
};

#[test]
fn stage_21_prefix_macros_all_si_and_all_binary() {
    assert_eq!(SI_PREFIXES.len(), 24);
    assert_eq!(BINARY_PREFIXES.len(), 10);
    assert_eq!(METRIC_PREFIXES.len(), 34);

    let custom_json = r#"{
        "widget": {
            "entity": "length",
            "URI": "Widget_(unit)",
            "surfaces": ["widget"],
            "symbols": ["wdg"],
            "prefixes": ["all_SI"]
        },
        "blob": {
            "entity": "data storage",
            "URI": "Blob",
            "surfaces": ["blob"],
            "symbols": ["blb"],
            "prefixes": ["all_binary"]
        }
    }"#;

    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom_json)
            .build()
            .unwrap(),
    );

    // Every SI prefix expanded on widget
    for &(sym, word) in SI_PREFIXES {
        let uname = format!("{word}widget");
        let unit = reg
            .units
            .names
            .get(&uname)
            .unwrap_or_else(|| panic!("missing SI unit {uname}"));
        assert_eq!(unit.symbols, vec![format!("{sym}wdg")]);
        assert_eq!(unit.surfaces, vec![format!("{word}widget")]);
        assert_eq!(unit.entity.name, "length");
    }
    // Binary prefixes must NOT be applied to widget
    assert!(!reg.units.names.contains_key("kibiwidget"));

    // Every binary prefix expanded on blob
    for &(sym, word) in BINARY_PREFIXES {
        let uname = format!("{word}blob");
        let unit = reg
            .units
            .names
            .get(&uname)
            .unwrap_or_else(|| panic!("missing binary unit {uname}"));
        assert_eq!(unit.symbols, vec![format!("{sym}blb")]);
        assert_eq!(unit.entity.name, "data storage");
    }
    // SI prefixes must NOT be applied to blob
    assert!(!reg.units.names.contains_key("kiloblob"));

    // Parsing expanded units
    let parser = QuantulumParser::builder().registry(reg).build().unwrap();
    let parsed = parser.parse("12 µwdg and 5 Kiblb").unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].unit.name, "microwidget");
    assert!((parsed[0].value - 12.0).abs() < 1e-12);
    assert_eq!(parsed[1].unit.name, "kibiblob");
    assert!((parsed[1].value - 5.0).abs() < 1e-12);
}

#[test]
fn stage_21_prefix_macros_mixed_dedup_deterministic_and_errors() {
    // Mixed explicit + macro + duplicates -> deterministic deduplication
    let json_a = r#"{
        "cell": {
            "entity": "data storage",
            "URI": "Cell",
            "surfaces": ["cell"],
            "symbols": ["cl"],
            "prefixes": ["k", "all_binary", "Ki", "k", "M", "all_binary"]
        }
    }"#;
    let reg_a = RegistryBuilder::new("en_US")
        .with_custom_units_json(json_a)
        .build()
        .unwrap();
    let reg_b = RegistryBuilder::new("en_US")
        .with_custom_units_json(json_a)
        .build()
        .unwrap();

    let keys_a: Vec<&String> = reg_a.units.names.keys().collect();
    let keys_b: Vec<&String> = reg_b.units.names.keys().collect();
    assert_eq!(keys_a, keys_b);

    // Exact count: default registry + 1 base ("cell") + 12 unique prefixes (k, 10 binary, M)
    let default_count = Registry::default_en_us().unwrap().units.names.len();
    assert_eq!(reg_a.units.names.len(), default_count + 13);
    assert!(reg_a.units.names.contains_key("kilocell"));
    assert!(reg_a.units.names.contains_key("megacell"));
    assert!(reg_a.units.names.contains_key("kibicell"));
    assert!(reg_a.units.names.contains_key("yobicell"));

    // Invalid macro name / wrong case rejected with UnsupportedPrefix
    for bad in [
        r#"{"x": {"entity": "length", "URI": "X", "prefixes": ["all_unknown"]}}"#,
        r#"{"x": {"entity": "length", "URI": "X", "prefixes": ["ALL_SI"]}}"#,
    ] {
        let err = RegistryBuilder::new("en_US")
            .with_custom_units_json(bad)
            .build()
            .unwrap_err();
        assert!(
            matches!(err, QuantulumError::UnsupportedPrefix { .. }),
            "unexpected error: {err:?}"
        );
    }

    // Derived-unit collision: custom unit with same dimensions still builds deterministically
    let collision_json = r#"{
        "myunit": {
            "entity": "length",
            "URI": "MyUnit",
            "surfaces": ["myunit"],
            "symbols": ["m"],
            "prefixes": ["all_SI"]
        }
    }"#;
    let col_reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(collision_json)
            .build()
            .unwrap(),
    );
    assert!(col_reg.units.names.contains_key("kilomyunit"));
    assert!(col_reg.units.names.contains_key("metre"));
}

#[test]
fn stage_21_prefix_macro_resource_limits() {
    let si_json = r#"{
        "qux": {
            "entity": "length",
            "URI": "Qux",
            "surfaces": ["qux"],
            "symbols": ["qx"],
            "prefixes": ["all_SI"]
        }
    }"#;

    let default_units = Registry::default_en_us().unwrap().units.names.len();

    // Exact boundary max_prefixes_per_unit = 24 succeeds
    let ok_limits = RegistryLimits {
        max_prefixes_per_unit: 24,
        max_units: default_units + 25,
        ..Default::default()
    };
    let ok_reg = RegistryBuilder::new("en_US")
        .with_limits(ok_limits)
        .with_custom_units_json(si_json)
        .build()
        .unwrap();
    assert_eq!(ok_reg.units.names.len(), default_units + 25);

    // max_prefixes_per_unit = 23 fails after expansion
    let tight_prefix_limits = RegistryLimits {
        max_prefixes_per_unit: 23,
        max_units: default_units + 100,
        ..Default::default()
    };
    let err_prefix = RegistryBuilder::new("en_US")
        .with_limits(tight_prefix_limits)
        .with_custom_units_json(si_json)
        .build()
        .unwrap_err();
    assert!(matches!(
        err_prefix,
        QuantulumError::ResourceLimitExceeded {
            kind: "prefixes per unit",
            limit: 23,
            actual: 24
        }
    ));

    // max_units enforced during expansion
    let tight_unit_limits = RegistryLimits {
        max_prefixes_per_unit: 64,
        max_units: default_units + 5,
        ..Default::default()
    };
    let err_units = RegistryBuilder::new("en_US")
        .with_limits(tight_unit_limits)
        .with_custom_units_json(si_json)
        .build()
        .unwrap_err();
    assert!(matches!(
        err_units,
        QuantulumError::ResourceLimitExceeded { kind: "units", .. }
    ));

    // Pre-expansion DoS cap exact boundary: 128 passes pre-cap (deduplicated to 20), 129 fails pre-cap
    let ok_128: Vec<&str> = std::iter::repeat_n("\"all_SI\"", 128).collect();
    let ok_128_json = format!(
        r#"{{"qux": {{"entity": "length", "URI": "Qux", "prefixes": [{}]}}}}"#,
        ok_128.join(",")
    );
    assert!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(&ok_128_json)
            .build()
            .is_ok()
    );

    let repeated: Vec<&str> = std::iter::repeat_n("\"all_SI\"", 129).collect();
    let dos_json = format!(
        r#"{{"qux": {{"entity": "length", "URI": "Qux", "prefixes": [{}]}}}}"#,
        repeated.join(",")
    );
    let err_dos = RegistryBuilder::new("en_US")
        .with_custom_units_json(&dos_json)
        .build()
        .unwrap_err();
    assert!(matches!(
        err_dos,
        QuantulumError::ResourceLimitExceeded {
            kind: "prefixes per unit",
            ..
        }
    ));
}

#[test]
fn stage_21_significant_digits_end_to_end_and_direct() {
    // End-to-end parse_with_metadata cases
    let cases: &[(&str, Option<usize>)] = &[
        ("1.200 m", Some(4)),
        ("0.00450 kg", Some(3)),
        ("1.20e3 m", Some(3)),
        ("1.20 × 10^3 m", Some(3)),
        ("1.20 × 10³ m", Some(3)),
        ("1200.0 m", Some(5)),
        ("1200 m", None),
        ("1,200 m", None),
        ("1,200.0 m", Some(5)),
        ("1,234 m", Some(4)),
        ("-1.200 m", Some(4)),
        ("+0.00450 kg", Some(3)),
        ("−1.20e3 m", Some(3)),
        ("0 m", Some(1)),
        ("0.0 m", Some(1)),
        ("0.00 m", Some(2)),
        ("5k m", Some(1)),
        ("($42.5M)", Some(3)),
        ("1.5 million dollars", None),
        ("10^-12 barns", None),
        ("1 1/2 cups", None),
        ("one and one half miles", None),
        ("½ cup", None),
        ("five metres", None),
        ("1 to 2 kg", None),
        ("between 1 and 2 million dollars", None),
        ("5 ± 0.2 kg", None),
        ("2in-100in", None),
    ];

    for &(input, expected) in cases {
        let res = parse_with_metadata(input).unwrap();
        assert_eq!(res.len(), 1, "expected 1 quantity for {input:?}: {res:?}");
        assert_eq!(
            res[0].source_metadata.significant_digits(),
            expected,
            "input={input:?}, numeric_surface={:?}",
            res[0].numeric_surface()
        );
    }

    // Direct SourceMetadata edge cases (Unicode, malformed, missing, multi-span)
    let long_256 = format!("0.{}1", "0".repeat(253));
    let long_257 = format!("0.{}1", "0".repeat(254));
    let direct_cases: &[(&str, Option<usize>)] = &[
        ("１．２００", Some(4)),
        ("９．２０", Some(3)),
        ("１，２００．０", Some(5)),
        ("＋1.20", Some(3)),
        (".050", Some(2)),
        ("120.", Some(3)),
        ("0.", Some(1)),
        ("-0.00", Some(2)),
        ("00", None),
        (",200", None),
        ("1234,567", None),
        ("123,456", Some(6)),
        ("1a,234", None),
        ("1,20.0", None),
        ("1..2", None),
        ("1.20e", None),
        ("", None),
        ("+", None),
        ("1.20 x 10", None),
        ("1.20 × 10³a", None),
        ("1.20 × 10³⁺", None),
        ("--1.20", None),
        (&long_256, Some(1)),
        (&long_257, None),
    ];
    for &(surf, expected) in direct_cases {
        let meta = SourceMetadata {
            numeric_surface: Some(surf.to_string()),
            ..Default::default()
        };
        assert_eq!(meta.significant_digits(), expected, "surf={surf:?}");
    }

    assert_eq!(SourceMetadata::default().significant_digits(), None);
    let multi = SourceMetadata {
        numeric_surface: Some("1.20".to_string()),
        numeric_spans: vec![(0, 4)],
        ..Default::default()
    };
    assert_eq!(multi.significant_digits(), None);
}
