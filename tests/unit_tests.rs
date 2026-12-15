//! Unit, edge-case, Unicode span, error-handling, and concurrency tests.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::thread;

use quantulum_rs::{
    Entity, Quantity, QuantulumError, Registry, RegistryBuilder, RegistryLimits, Unit,
    byte_span_to_char_span, char_span_to_byte_span, slice_char_span,
};

fn hash_of<T: Hash>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

#[test]
fn unicode_spans_cover_all_required_cases() {
    let cases = [
        ("ASCII", "42 kg", (0, 5), "42 kg"),
        ("Accented", "café €5.50", (5, 10), "€5.50"),
        ("Combining mark", "cafe\u{0301} 10 m", (6, 10), "10 m"),
        ("Superscripts", "5.5 kg/cm³", (0, 10), "5.5 kg/cm³"),
        ("Greek symbols", "10 µm and 5 Ω", (3, 5), "µm"),
        ("Emoji", "🚀 traveled 10 km", (11, 16), "10 km"),
        (
            "Multibyte unit symbols",
            "price ₨100 or £50",
            (6, 10),
            "₨100",
        ),
        ("Empty start", "10 km", (0, 0), ""),
        ("Empty middle", "10 km", (3, 3), ""),
        ("Empty end", "10 km", (5, 5), ""),
    ];

    for (label, text, char_span, expected_slice) in cases {
        let byte_span = char_span_to_byte_span(text, char_span).expect(label);
        assert_eq!(&text[byte_span.0..byte_span.1], expected_slice, "{label}");
        assert_eq!(
            slice_char_span(text, char_span).unwrap(),
            expected_slice,
            "{label}"
        );
        let roundtrip = byte_span_to_char_span(text, byte_span).expect(label);
        assert_eq!(roundtrip, char_span, "{label}");
    }
}

#[test]
fn unicode_spans_reject_invalid_boundaries_and_out_of_range() {
    let text = "🚀 10 km"; // 🚀 is 4 bytes (0..4)

    // Invalid UTF-8 byte boundary
    assert!(matches!(
        byte_span_to_char_span(text, (1, 4)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    assert!(matches!(
        byte_span_to_char_span(text, (0, 2)),
        Err(QuantulumError::InvalidSpan { .. })
    ));

    // Inverted spans
    assert!(matches!(
        byte_span_to_char_span(text, (5, 4)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    assert!(matches!(
        char_span_to_byte_span(text, (3, 2)),
        Err(QuantulumError::InvalidSpan { .. })
    ));

    // Out-of-range offsets
    assert!(matches!(
        byte_span_to_char_span(text, (0, text.len() + 1)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
    assert!(matches!(
        char_span_to_byte_span(text, (0, text.chars().count() + 1)),
        Err(QuantulumError::InvalidSpan { .. })
    ));
}

#[test]
fn entity_unit_quantity_equality_and_nan_semantics() {
    let e1 = Entity::new("length", vec![], Some("Length".to_string()));
    let e2 = Entity::new("length", vec![], Some("Different_URI".to_string()));
    assert_eq!(e1, e2);
    assert_eq!(hash_of(&e1), hash_of(&e2));

    let mut u1 = Unit::new("metre", e1.clone());
    u1.surfaces = vec!["metre".to_string()];
    let mut u2 = Unit::new("metre", e2);
    u2.surfaces = vec!["meter".to_string()];
    assert_eq!(u1, u2);
    assert_eq!(hash_of(&u1), hash_of(&u2));

    let q_nan = Quantity::new(f64::NAN, u1.clone());
    assert_ne!(q_nan, q_nan);

    let q1 = Quantity::new(10.0, u1);
    let q2 = q1.with_vals(
        Some(20.0),
        None,
        Some("20 m".to_string()),
        Some((0, 4)),
        None,
        None,
    );
    assert_eq!(q2.value, 20.0);
    assert_eq!(q2.surface.as_deref(), Some("20 m"));
    assert_eq!(q2.span, Some((0, 4)));
}

#[test]
fn non_finite_floats_fail_json_serialization() {
    let e = Entity::new("length", vec![], None);
    let u = Unit::new("metre", e);

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let q = Quantity::new(bad, u.clone());
        assert!(matches!(
            q.to_json(false, false),
            Err(QuantulumError::NonFiniteFloat { field: "value", .. })
        ));
    }
}

#[test]
fn malformed_registry_definitions_return_explicit_errors_without_panicking() {
    // 1. Duplicate entity key in same JSON object
    let dup_entity = r#"{"foo": {"URI": "A"}, "foo": {"URI": "B"}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .use_general_entities(false)
            .use_language_entities(false)
            .use_general_units(false)
            .use_language_units(false)
            .with_custom_entities_json(dup_entity)
            .build(),
        Err(QuantulumError::Json(_))
    ));

    // 2. Unknown entity referenced by unit
    let unknown_ent_unit =
        r#"{"widget": {"entity": "nonexistent_entity", "surfaces": ["widget"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(unknown_ent_unit)
            .build(),
        Err(QuantulumError::UnknownEntity { .. })
    ));

    // 3. Unknown dimension base in entity
    let bad_ent_dim = r#"{"weird": {"dimensions": [{"base": "missing_base", "power": 1}]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .use_general_units(false)
            .use_language_units(false)
            .with_custom_entities_json(bad_ent_dim)
            .build(),
        Err(QuantulumError::UnknownDimensionBase { .. })
    ));

    // 4. Unknown dimension base in unit
    let bad_unit_dim = r#"{"weird_unit": {"entity": "length", "dimensions": [{"base": "missing_unit", "power": 1}]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(bad_unit_dim)
            .build(),
        Err(QuantulumError::UnknownDimensionBase { .. })
    ));

    // 5. Unsupported prefix
    let bad_prefix = r#"{"furlong": {"entity": "length", "URI": "Furlong", "surfaces": ["furlong"], "symbols": ["fur"], "prefixes": ["Qx"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(bad_prefix)
            .build(),
        Err(QuantulumError::UnsupportedPrefix { .. })
    ));

    // 6. Prefix with multiple dimensions
    let multi_dim_prefix = r#"{"weird": {"entity": "speed", "URI": "Speed", "surfaces": ["weird"], "symbols": ["w"], "dimensions": [{"base": "metre", "power": 1}, {"base": "second", "power": -1}], "prefixes": ["k"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(multi_dim_prefix)
            .build(),
        Err(QuantulumError::PrefixWithMultipleDimensions { .. })
    ));

    // 7. Missing URI on prefixed unit
    let missing_uri = r#"{"furlong": {"entity": "length", "surfaces": ["furlong"], "symbols": ["fur"], "prefixes": ["k"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(missing_uri)
            .build(),
        Err(QuantulumError::MissingRequiredField { field: "URI", .. })
    ));

    // 8. Invalid dimension power (e.g. zero denominator or non-numeric string)
    let bad_power = r#"{"weird_unit": {"entity": "length", "dimensions": [{"base": "metre", "power": "1/0"}]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(bad_power)
            .build(),
        Err(QuantulumError::InvalidDimensionPower { .. })
    ));

    // 9. Unsupported language
    assert!(matches!(
        RegistryBuilder::new("fr_FR").build(),
        Err(QuantulumError::UnsupportedLanguage(_))
    ));
}

#[test]
fn isolated_registries_and_concurrent_reads() {
    let reg_a = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(
                r#"{"smoot": {"entity": "length", "surfaces": ["smoot"], "symbols": ["smt"]}}"#,
            )
            .build()
            .unwrap(),
    );
    let reg_b = Arc::new(Registry::default_en_us().unwrap());

    assert!(reg_a.units.get("smoot").is_some());
    assert!(reg_b.units.get("smoot").is_none());

    let mut handles = Vec::new();
    for _ in 0..8 {
        let a = Arc::clone(&reg_a);
        let b = Arc::clone(&reg_b);
        handles.push(thread::spawn(move || {
            for _ in 0..100 {
                assert_eq!(a.units.lookup_surface("smoots").len(), 1);
                assert!(b.units.lookup_surface("smoots").is_empty());
                assert!(!a.units.lookup_symbol("m").is_empty());
                assert!(!b.units.lookup_symbol_lower("KM").is_empty());
            }
        }));
    }
    for h in handles {
        h.join().expect("thread completed cleanly");
    }
}

#[test]
fn shared_default_registry_initializes_once_concurrently() {
    let mut handles = Vec::new();
    for _ in 0..16 {
        handles.push(thread::spawn(|| Registry::shared_en_us().unwrap()));
    }
    let first = handles.pop().unwrap().join().unwrap();
    for h in handles {
        let other = h.join().unwrap();
        assert!(
            Arc::ptr_eq(&first, &other),
            "must reuse shared Arc<Registry>"
        );
    }
}

#[test]
fn cyclic_dimensions_and_excessive_depth_are_rejected() {
    // Direct self-cycle in entity
    let self_ent = r#"{"loop_ent": {"dimensions": [{"base": "loop_ent", "power": 1}]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .use_general_entities(false)
            .use_language_entities(false)
            .use_general_units(false)
            .use_language_units(false)
            .with_custom_entities_json(self_ent)
            .build(),
        Err(QuantulumError::CyclicDimension { .. })
    ));

    // Indirect 3-node cycle in units: a -> b -> c -> a
    let cycle_units = r#"{
        "ua": {"entity": "length", "dimensions": [{"base": "ub", "power": 1}]},
        "ub": {"entity": "length", "dimensions": [{"base": "uc", "power": 1}]},
        "uc": {"entity": "length", "dimensions": [{"base": "ua", "power": 1}]}
    }"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(cycle_units)
            .build(),
        Err(QuantulumError::CyclicDimension { .. })
    ));

    // Valid acyclic chain succeeds, but fails if max_graph_depth is exceeded
    let chain_units = r#"{
        "u1": {"entity": "length"},
        "u2": {"entity": "length", "dimensions": [{"base": "u1", "power": 1}]},
        "u3": {"entity": "length", "dimensions": [{"base": "u2", "power": 1}]},
        "u4": {"entity": "length", "dimensions": [{"base": "u3", "power": 1}]}
    }"#;
    assert!(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(chain_units)
            .build()
            .is_ok()
    );
    let tight_limits = RegistryLimits {
        max_graph_depth: 2,
        ..RegistryLimits::default()
    };
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_limits(tight_limits)
            .with_custom_units_json(chain_units)
            .build(),
        Err(QuantulumError::DimensionDepthExceeded { .. })
    ));
}

#[test]
fn external_registry_resource_limits_are_enforced() {
    let tiny = RegistryLimits {
        max_json_bytes: 32,
        max_entities: 80,
        max_units: 600,
        max_dimensions_per_item: 1,
        max_prefixes_per_unit: 1,
        max_graph_depth: 64,
    };

    // Exceeds max_json_bytes
    let big_json = r#"{"smoot": {"entity": "length", "surfaces": ["smoot"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_limits(tiny)
            .with_custom_units_json(big_json)
            .build(),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "custom unit JSON bytes",
            ..
        })
    ));

    // Exceeds max_prefixes_per_unit
    let two_prefixes = RegistryLimits {
        max_json_bytes: 1024,
        ..tiny
    };
    let pref_json = r#"{"furlong": {"entity": "length", "URI": "Furlong", "surfaces": ["furlong"], "symbols": ["fur"], "prefixes": ["k", "m"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_limits(two_prefixes)
            .with_custom_units_json(pref_json)
            .build(),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "prefixes per unit",
            ..
        })
    ));

    // Exceeds aggregate max_units via prefix expansion (built-in 559 + 1 base + 3 prefixes = 563 > 561)
    let agg_limits = RegistryLimits {
        max_json_bytes: 1024,
        max_units: 561,
        max_prefixes_per_unit: 10,
        ..tiny
    };
    let three_prefixes = r#"{"furlong": {"entity": "length", "URI": "Furlong", "surfaces": ["furlong"], "symbols": ["fur"], "prefixes": ["k", "m", "c"]}}"#;
    assert!(matches!(
        RegistryBuilder::new("en_US")
            .with_limits(agg_limits)
            .with_custom_units_json(three_prefixes)
            .build(),
        Err(QuantulumError::ResourceLimitExceeded { kind: "units", .. })
    ));
}
