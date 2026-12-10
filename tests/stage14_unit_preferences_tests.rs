use std::sync::Arc;

use quantulum_rs::{
    ContextDataset, Disambiguator, Entity, QuantulumError, QuantulumParser, RegistryBuilder, Unit,
    UnitPreferenceLimits, UnitPreferences, parse,
};

struct FixedLastDisambiguator;

impl Disambiguator for FixedLastDisambiguator {
    fn choose_unit(
        &self,
        _surface: &str,
        _text: &str,
        candidates: &[Arc<Unit>],
        _span: Option<(usize, usize)>,
    ) -> usize {
        candidates.len().saturating_sub(1)
    }

    fn choose_entity(
        &self,
        _text: &str,
        candidates: &[Arc<Entity>],
        _span: Option<(usize, usize)>,
    ) -> usize {
        candidates.len().saturating_sub(1)
    }
}

#[test]
fn stage_14_ambiguous_symbols_and_context_precedence() {
    let default_p = QuantulumParser::new().unwrap();
    assert!(default_p.unit_preferences().is_none());

    // 1. 24" (inch vs second of arc)
    let mut arc_prefs = UnitPreferences::new();
    arc_prefs
        .prefer_for_surface("\"", &["second of arc", "inch"])
        .unwrap();
    let arc_p = QuantulumParser::builder()
        .unit_preferences(arc_prefs)
        .build()
        .unwrap();
    assert!(arc_p.unit_preferences().is_some());
    assert_eq!(default_p.parse("24\"").unwrap()[0].unit.name, "inch");
    assert_eq!(arc_p.parse("24\"").unwrap()[0].unit.name, "second of arc");

    // Strong length context still overrides tie-breaking preference for second of arc
    assert_eq!(
        arc_p.parse("It is 24\" long.").unwrap()[0].unit.name,
        "inch"
    );

    // 2. 12.5 F vs 350 F temperature context
    let mut farad_prefs = UnitPreferences::new();
    farad_prefs
        .prefer_for_surface("F", &["farad", "degree fahrenheit"])
        .unwrap();
    let farad_p = QuantulumParser::builder()
        .unit_preferences(farad_prefs)
        .build()
        .unwrap();
    assert_eq!(farad_p.parse("12.5 F").unwrap()[0].unit.name, "farad");
    assert_eq!(
        farad_p.parse("The temperature is 350 F.").unwrap()[0]
            .unit
            .name,
        "degree fahrenheit"
    );

    // 3. 5 m (exact case-sensitive symbol "m" -> "metre" beats "minute")
    let mut m_prefs = UnitPreferences::new();
    m_prefs
        .prefer_for_surface("m", &["kilogram", "minute", "metre"])
        .unwrap();
    let m_p = QuantulumParser::builder()
        .unit_preferences(m_prefs)
        .build()
        .unwrap();
    assert_eq!(m_p.parse("5 m").unwrap()[0].unit.name, "metre");

    // ContextDataset overlap still outranks tie-breaking preference on exact symbol ties ("12.5 F")
    let ds = Arc::new(
        ContextDataset::from_json(r#"[{"unit":"degree fahrenheit","text":"bake oven thermal"}]"#)
            .unwrap(),
    );
    let mut f_prefs2 = UnitPreferences::new();
    f_prefs2.prefer_for_surface("F", &["farad"]).unwrap();
    let ds_p = QuantulumParser::builder()
        .context_dataset(ds)
        .unit_preferences(f_prefs2)
        .build()
        .unwrap();
    assert_eq!(
        ds_p.parse("Bake at 350 F.").unwrap()[0].unit.name,
        "degree fahrenheit"
    );
}

#[test]
fn stage_14_validation_limits_duplicates_and_custom_registries() {
    // Unknown preferred unit rejected against active registry
    let mut bad_prefs = UnitPreferences::new();
    bad_prefs
        .prefer_for_surface("m", &["nonexistent_unit"])
        .unwrap();
    let err = QuantulumParser::builder()
        .unit_preferences(bad_prefs)
        .build()
        .unwrap_err();
    assert!(matches!(err, QuantulumError::UnknownPreferredUnit { .. }));

    // Global preferences validated too
    let mut bad_global = UnitPreferences::new();
    bad_global.prefer_units(&["bogus_unit"]).unwrap();
    assert!(matches!(
        QuantulumParser::builder()
            .unit_preferences(bad_global)
            .build(),
        Err(QuantulumError::UnknownPreferredUnit { .. })
    ));

    // Duplicate preferences deduplicated preserving first occurrence
    let mut dup_prefs = UnitPreferences::new();
    dup_prefs
        .prefer_for_surface("m", &["minute", "metre", "minute"])
        .unwrap();
    assert_eq!(
        dup_prefs.by_surface().get("m").unwrap(),
        &vec!["minute".to_string(), "metre".to_string()]
    );

    // Empty surface/unit rejected and exact vs over-limit bounds enforced
    let lim = UnitPreferenceLimits {
        max_entries: 1,
        max_units_per_entry: 2,
        max_name_bytes: 8,
    };
    let mut lim_prefs = UnitPreferences::with_limits(lim);
    assert_eq!(lim_prefs.limits(), lim);
    assert!(lim_prefs.is_empty());
    assert!(lim_prefs.global().is_empty());
    assert!(matches!(
        lim_prefs.prefer_for_surface("", &["metre"]),
        Err(QuantulumError::InvalidUnitPreference { .. })
    ));
    assert!(matches!(
        lim_prefs.prefer_for_surface("m", &[""]),
        Err(QuantulumError::InvalidUnitPreference { .. })
    ));
    assert!(matches!(
        lim_prefs.prefer_for_surface("m", &["verylongname"]),
        Err(QuantulumError::ResourceLimitExceeded { .. })
    ));
    assert!(matches!(
        lim_prefs.prefer_for_surface("m", &["a", "b", "c"]),
        Err(QuantulumError::ResourceLimitExceeded { .. })
    ));
    // Exact boundary (key len == 8, 2 units of len <= 8) must succeed
    lim_prefs
        .prefer_for_surface("12345678", &["12345678", "b"])
        .unwrap();
    assert!(!lim_prefs.is_empty());
    lim_prefs.prefer_units(&["alpha"]).unwrap();
    assert_eq!(lim_prefs.global(), &["alpha".to_string()]);
    assert!(matches!(
        lim_prefs.prefer_for_surface("s", &["b"]),
        Err(QuantulumError::ResourceLimitExceeded {
            kind: "unit preference entries",
            limit: 1,
            actual: 2,
        })
    ));

    // Custom registry with ambiguous symbol "ab"
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .use_general_entities(false)
            .use_language_entities(false)
            .use_general_units(false)
            .use_language_units(false)
            .with_custom_entities_json(r#"{"e1":{"dimensions":[]},"e2":{"dimensions":[]}}"#)
            .with_custom_units_json(
                r#"{"alpha":{"surfaces":["alpha"],"symbols":["ab"],"entity":"e1"},"beta":{"surfaces":["beta"],"symbols":["ab"],"entity":"e2"}}"#,
            )
            .build()
            .unwrap(),
    );
    let mut cust_prefs = UnitPreferences::new();
    cust_prefs.prefer_units(&["beta", "alpha"]).unwrap();
    let cust_p = QuantulumParser::builder()
        .registry(Arc::clone(&reg))
        .unit_preferences(cust_prefs)
        .build()
        .unwrap();
    assert_eq!(cust_p.parse("5 ab").unwrap()[0].unit.name, "beta");
    // Must never introduce candidates not recognized by scanner
    assert_eq!(cust_p.parse("5").unwrap()[0].unit.name, "dimensionless");
}

#[test]
fn stage_14_isolation_concurrency_strict_metadata_batch_and_custom_disambiguator() {
    let mut p1_prefs = UnitPreferences::new();
    p1_prefs.prefer_for_surface("F", &["farad"]).unwrap();
    let mut p2_prefs = UnitPreferences::new();
    p2_prefs
        .prefer_for_surface("F", &["degree fahrenheit"])
        .unwrap();

    let p1 = QuantulumParser::builder()
        .unit_preferences(p1_prefs)
        .strict_compound_delimiters(true)
        .build()
        .unwrap();
    let p2 = QuantulumParser::builder()
        .unit_preferences(p2_prefs)
        .build()
        .unwrap();

    // Independent instances + concurrent parsing
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                assert_eq!(p1.parse("12.5 F").unwrap()[0].unit.name, "farad");
                assert_eq!(
                    p2.parse("12.5 F").unwrap()[0].unit.name,
                    "degree fahrenheit"
                );
                assert!(p1.parse("a gin").unwrap().is_empty());
            });
        }
    });

    // Source metadata + batch parsing
    let ann = p1.parse_with_metadata("12.5 F").unwrap();
    assert_eq!(ann[0].quantity.unit.name, "farad");
    assert_eq!(ann[0].raw_unit(), Some("F"));
    let batch = p1.parse_many(&["12.5 F", "10km"]).unwrap();
    assert_eq!(batch[0][0].unit.name, "farad");
    assert_eq!(batch[1][0].unit.name, "kilometre");

    // Custom Disambiguator is preserved without silent override
    let mut override_test_prefs = UnitPreferences::new();
    override_test_prefs
        .prefer_for_surface("\"", &["inch"])
        .unwrap();
    let custom_d = QuantulumParser::builder()
        .disambiguator(Arc::new(FixedLastDisambiguator))
        .unit_preferences(override_test_prefs)
        .build()
        .unwrap();
    // Candidates for `"` are sorted alphabetically: ["inch", "second of arc"]; FixedLast picks index 1 ("second of arc")
    assert_eq!(
        custom_d.parse("24\"").unwrap()[0].unit.name,
        "second of arc"
    );

    // Default parser remains identical to pre-Stage-14 parse()
    assert_eq!(
        QuantulumParser::new().unwrap().parse("24\" long").unwrap(),
        parse("24\" long").unwrap()
    );
}
