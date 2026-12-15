use std::sync::Arc;
use std::thread;

use quantulum_rs::{
    DecimalSeparator, Disambiguator, Entity, GroupingSeparator, InflectionMode, LanguagePack,
    LocaleFormat, QuantulumError, QuantulumParser, RegistryBuilder, Unit, supported_languages,
    validate_language_id,
};

struct MockPotionDisambiguator;

impl Disambiguator for MockPotionDisambiguator {
    fn choose_unit(
        &self,
        _surface: &str,
        _text: &str,
        _candidates: &[Arc<Unit>],
        _span: Option<(usize, usize)>,
    ) -> usize {
        0
    }

    fn choose_entity(
        &self,
        _text: &str,
        _candidates: &[Arc<Entity>],
        _span: Option<(usize, usize)>,
    ) -> usize {
        0
    }

    fn backend_name(&self) -> &'static str {
        "potion"
    }
}

#[test]
fn stage28_1_default_and_explicit_english_compatibility() {
    assert_eq!(supported_languages(), &["en_US"]);
    assert_eq!(validate_language_id("en_US").unwrap(), "en_US");
    assert_eq!(validate_language_id("en-US").unwrap(), "en_US");

    let p_def = QuantulumParser::new().unwrap();
    let p_exp = QuantulumParser::with_language("en_US").unwrap();
    assert_eq!(p_def.language(), "en_US");
    assert_eq!(p_exp.language(), "en_US");
    assert_eq!(p_def.locale_format(), LocaleFormat::en_us());

    let qs = p_exp.parse("12.5 km and 100 USD").unwrap();
    assert_eq!(qs.len(), 2);
    assert_eq!(qs[0].lang, "en_US");
    assert_eq!(qs[1].lang, "en_US");
    assert_eq!(qs[0].unit.name, "kilometre");
    assert_eq!(qs[1].unit.name, "united states dollar");
}

#[test]
fn stage28_1_unsupported_languages_never_fallback_to_english() {
    for bad in ["es", "es_ES", "ru", "ru_RU", "fr_FR", "de_DE", ""] {
        assert!(
            matches!(
                QuantulumParser::with_language(bad),
                Err(QuantulumError::UnsupportedLanguage(_))
            ),
            "expected UnsupportedLanguage for {bad:?}"
        );
        assert!(matches!(
            QuantulumParser::builder().language(bad).build(),
            Err(QuantulumError::UnsupportedLanguage(_))
        ));
    }
    // Production supported list must not advertise Spanish or Russian yet
    assert!(!supported_languages().contains(&"es_ES"));
    assert!(!supported_languages().contains(&"ru_RU"));
}

#[test]
fn stage28_1_locale_format_validation_and_parsing() {
    assert!(matches!(
        LocaleFormat::new(DecimalSeparator::Dot, GroupingSeparator::Dot, true, true),
        Err(QuantulumError::InvalidLocaleFormat { .. })
    ));
    assert!(matches!(
        LocaleFormat::new(
            DecimalSeparator::Comma,
            GroupingSeparator::Comma,
            true,
            true
        ),
        Err(QuantulumError::InvalidLocaleFormat { .. })
    ));

    let es = LocaleFormat::es_es();
    assert_eq!(es.parse_number_str("12,5"), Some(12.5));
    assert_eq!(es.parse_number_str("1.234,56"), Some(1234.56));
    assert_eq!(es.parse_number_str("1\u{00A0}234,56"), Some(1234.56));
    // Reject mixed/ambiguous separator conventions
    assert_eq!(es.parse_number_str("1,234.56"), None);
    assert_eq!(es.parse_number_str("1.23,56"), None);

    let ru = LocaleFormat::ru_ru();
    assert_eq!(ru.parse_number_str("10\u{00A0}000,25"), Some(10000.25));
    assert_eq!(ru.parse_number_str("10 000,25"), Some(10000.25));
}

#[test]
fn stage28_1_synthetic_language_pack_extensibility_and_isolation() {
    // Demonstrate extensibility with a synthetic test language ("xx_TEST") without
    // modifying production supported_languages() or applying English plural rules.
    let pack = LanguagePack::builder("xx_TEST", LocaleFormat::es_es())
        .unwrap()
        .inflection_mode(InflectionMode::Identity)
        .number_words(&["uno", "dos"])
        .magnitude_words(&["mil"])
        .range_connectors(&["a"])
        .compound_delimiters_div(&["/", "por"])
        .bare_unit_anchors(&["medido en"])
        .with_entity_cues("length", &["distancia", "largo"])
        .build();

    let custom_units = r#"{
        "kilovara": {
            "entity": "length",
            "URI": "https://example.org/kilovara",
            "surfaces": ["kilovara"],
            "symbols": ["kvx"]
        }
    }"#;
    let reg = Arc::new(
        RegistryBuilder::new("xx_TEST")
            .use_general_units(false)
            .use_language_entities(false)
            .use_language_units(false)
            .with_custom_units_json(custom_units)
            .build()
            .unwrap(),
    );

    // Non-en_US language pack must reject English-only Potion disambiguator
    assert!(matches!(
        QuantulumParser::builder()
            .language_pack(Arc::clone(&pack))
            .registry(Arc::clone(&reg))
            .disambiguator(Arc::new(MockPotionDisambiguator))
            .build(),
        Err(QuantulumError::UnsupportedLanguage(_))
    ));

    let parser = Arc::new(
        QuantulumParser::builder()
            .language_pack(pack)
            .registry(reg)
            .build()
            .unwrap(),
    );

    assert_eq!(parser.language(), "xx_TEST");
    assert_eq!(parser.locale_format(), LocaleFormat::es_es());

    // Comma decimal & dot grouping with exact Unicode scalar spans
    let text = "🚀 Distancia: 1.234,56 kilovara y 12,5 kvx";
    let qs = parser.parse(text).unwrap();
    assert_eq!(qs.len(), 2);
    assert_eq!(qs[0].lang, "xx_TEST");
    assert_eq!(qs[0].unit.name, "kilovara");
    assert!((qs[0].value - 1234.56).abs() < 1e-12);
    let sp0 = qs[0].span.unwrap();
    let sliced0: String = text.chars().skip(sp0.0).take(sp0.1 - sp0.0).collect();
    assert_eq!(sliced0, "1.234,56 kilovara");
    assert_eq!(qs[0].surface.as_deref(), Some("1.234,56 kilovara"));

    assert!((qs[1].value - 12.5).abs() < 1e-12);
    assert_eq!(qs[1].unit.name, "kilovara");

    // English pluralization ("kilovaras") must NOT be auto-generated for non-English registry
    let qs_no_en_plural = parser.parse("5 kilovaras").unwrap();
    assert_eq!(qs_no_en_plural[0].unit.name, "dimensionless");

    // Thread-safety across concurrent readers
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let p = Arc::clone(&parser);
            thread::spawn(move || {
                let r = p.parse("12,5 kilovara").unwrap();
                assert_eq!(r.len(), 1);
                assert!((r[0].value - 12.5).abs() < 1e-12);
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn stage28_1_memory_footprint_check() {
    // Verify LanguagePack::en_us() is shared (same Arc pointer) and LocaleFormat is compact.
    let a = LanguagePack::en_us();
    let b = LanguagePack::en_us();
    assert!(Arc::ptr_eq(&a, &b));
    assert!(std::mem::size_of::<LocaleFormat>() <= 8);
}
