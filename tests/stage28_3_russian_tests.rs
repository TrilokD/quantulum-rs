use std::sync::Arc;

use quantulum_rs::{
    Disambiguator, Entity, LocaleFormat, QuantulumError, QuantulumParser, Registry,
    RegistryBuilder, Unit, UnitConverter, supported_languages, validate_language_id,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct ExpectedQ {
    value: f64,
    #[serde(default)]
    uncertainty: Option<f64>,
    unit: String,
    #[serde(default)]
    entity: Option<String>,
    surface: String,
}

#[derive(Deserialize)]
struct ExpectedBare {
    unit: String,
}

#[derive(Deserialize)]
struct ExpectedPreceding {
    unit: String,
    index: f64,
}

#[derive(Deserialize)]
struct ExpectedVague {
    unit: String,
    #[serde(default)]
    approximate_value: Option<f64>,
}

#[derive(Deserialize)]
struct ExpectedGeom {
    axes: usize,
    unit: String,
}

#[derive(Deserialize)]
struct ExpectedCounted {
    value: f64,
    noun: String,
}

#[derive(Deserialize)]
struct RuCorpusItem {
    category: String,
    text: String,
    #[serde(default)]
    expected: Option<Vec<ExpectedQ>>,
    #[serde(default)]
    expected_bare: Option<Vec<ExpectedBare>>,
    #[serde(default)]
    expected_preceding: Option<Vec<ExpectedPreceding>>,
    #[serde(default)]
    expected_vague: Option<Vec<ExpectedVague>>,
    #[serde(default)]
    expected_geom: Option<Vec<ExpectedGeom>>,
    #[serde(default)]
    expected_counted: Option<Vec<ExpectedCounted>>,
}

fn slice_char_span(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

#[test]
fn stage28_3_russian_api_locale_and_script_boundaries() {
    assert_eq!(supported_languages(), &["en_US", "es_ES", "ru_RU"]);
    assert_eq!(validate_language_id("ru_RU").unwrap(), "ru_RU");
    assert_eq!(validate_language_id("ru-RU").unwrap(), "ru_RU");
    assert_eq!(validate_language_id("ru").unwrap(), "ru_RU");

    let p = QuantulumParser::with_language("ru_RU").unwrap();
    assert_eq!(p.language(), "ru_RU");
    assert_eq!(p.locale_format(), LocaleFormat::ru_ru());

    // Unicode scalar spans and SourceMetadata on Russian space/NBSP-grouped text
    let text = "Длина 1\u{00a0}234,56 м и масса 12,5 кг.";
    let anns = p.parse_with_metadata(text).unwrap();
    assert_eq!(anns.len(), 2);
    assert!((anns[0].quantity.value - 1234.56).abs() < 1e-9);
    assert_eq!(anns[0].quantity.unit.name, "metre");
    assert_eq!(anns[0].quantity.lang, "ru_RU");
    let sp0 = anns[0].quantity.span.unwrap();
    assert_eq!(slice_char_span(text, sp0), "1\u{00a0}234,56 м");
    assert_eq!(
        anns[0].source_metadata.numeric_surface.as_deref(),
        Some("1\u{00a0}234,56")
    );
    assert_eq!(
        slice_char_span(text, anns[0].source_metadata.numeric_span.unwrap()),
        "1\u{00a0}234,56"
    );
    assert_eq!(
        slice_char_span(text, anns[0].source_metadata.unit_span.unwrap()),
        "м"
    );

    // Cyrillic vs Latin lookalike separation & case sensitivity:
    // Lowercase Russian preposition "в" must NOT match uppercase "В" (volt)
    let prose = p.parse("В доме 5 комнат в городе.").unwrap();
    assert_eq!(prose.len(), 1);
    assert_eq!(prose[0].unit.name, "dimensionless");

    // Malformed grouping rejected cleanly
    assert!(LocaleFormat::ru_ru().parse_number_str("1,234.56").is_none());
    assert!(LocaleFormat::ru_ru().parse_number_str("1 23,45").is_none());
    assert!(
        (LocaleFormat::ru_ru()
            .parse_number_str("1\u{202f}234,56")
            .unwrap()
            - 1234.56)
            .abs()
            < 1e-9
    );
}

#[test]
fn stage28_3_russian_conversion_custom_registry_thread_safety_and_potion_gate() {
    let reg = Registry::shared_ru_ru().unwrap();
    let conv = UnitConverter::new(Arc::clone(&reg));
    let p = QuantulumParser::with_language("ru_RU").unwrap();

    // Verify Russian aliases resolve for км/ч -> м/с, кг -> г, л -> м³, °C -> K
    let speed = p.parse("Скорость 90 км/ч.").unwrap();
    assert_eq!(speed.len(), 1);
    let speed_ms = conv
        .convert_quantity(&speed[0], "metre per second")
        .unwrap();
    assert!((speed_ms.value - 25.0).abs() < 1e-9);

    let mass = p.parse("Вес 2,5 кг.").unwrap();
    let mass_g = conv.convert_quantity(&mass[0], "gram").unwrap();
    assert!((mass_g.value - 2500.0).abs() < 1e-9);

    let vol = p.parse("Объём 500 л.").unwrap();
    let vol_m3 = conv.convert_quantity(&vol[0], "cubic metre").unwrap();
    assert!((vol_m3.value - 0.5).abs() < 1e-9);

    let temp = p.parse("Температура 30 °C.").unwrap();
    let temp_k = conv.convert_quantity(&temp[0], "kelvin").unwrap();
    assert!((temp_k.value - 303.15).abs() < 1e-9);

    // Custom isolated registry with ru_RU
    let custom_reg = Arc::new(
        RegistryBuilder::new("ru_RU")
            .with_custom_units_json(
                r#"{"верста": {"surfaces": ["верста", "версты", "вёрст"], "entity": "length", "URI": "Verst"}}"#,
            )
            .with_custom_entities_json(r#"{"length": {"URI": "Length"}}"#)
            .build()
            .unwrap(),
    );
    let p_custom = QuantulumParser::builder()
        .language("ru_RU")
        .registry(custom_reg)
        .build()
        .unwrap();
    let cq = p_custom.parse("До станции 3 версты.").unwrap();
    assert_eq!(cq.len(), 1);
    assert_eq!(cq[0].unit.name, "верста");
    assert_eq!(cq[0].lang, "ru_RU");

    // Thread-safe concurrent parsing
    let shared_p = Arc::new(p);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let sp = Arc::clone(&shared_p);
            std::thread::spawn(move || {
                for _ in 0..20 {
                    let qs = sp.parse("Масса 12,5 кг и 90 км/ч.").unwrap();
                    assert_eq!(qs.len(), 2);
                    assert_eq!(qs[0].unit.name, "kilogram");
                    assert_eq!(qs[1].unit.name, "kilometre per hour");
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    // Potion disambiguator is gated to en_US only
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
    let err = QuantulumParser::builder()
        .language("ru_RU")
        .disambiguator(Arc::new(MockPotionDisambiguator))
        .build()
        .unwrap_err();
    assert!(matches!(err, QuantulumError::UnsupportedLanguage(_)));
}

#[test]
fn stage28_3_russian_dev_corpus() {
    let raw = include_str!("fixtures/ru_dev_corpus.json");
    let items: Vec<RuCorpusItem> = serde_json::from_str(raw).unwrap();
    let parser = QuantulumParser::builder()
        .language("ru_RU")
        .aggregate_compounds(true)
        .build()
        .unwrap();

    let mut failures = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        if let Some(exp) = &item.expected {
            let got = parser.parse(&item.text).unwrap();
            if got.len() != exp.len() {
                failures.push(format!(
                    "[{idx} {}] count mismatch for {:?}: got {} ({:?}), expected {}",
                    item.category,
                    item.text,
                    got.len(),
                    got.iter()
                        .map(|q| (&q.unit.name, q.value, &q.surface))
                        .collect::<Vec<_>>(),
                    exp.len()
                ));
                continue;
            }
            for (g, e) in got.iter().zip(exp.iter()) {
                let val_ok = (g.value - e.value).abs() <= 1e-6 * e.value.abs().max(1.0);
                let unc_ok = match (g.uncertainty, e.uncertainty) {
                    (None, None) => true,
                    (Some(gu), Some(eu)) => (gu - eu).abs() <= 1e-6 * eu.abs().max(1.0),
                    _ => false,
                };
                let unit_ok = g.unit.name == e.unit;
                let ent_ok = e.entity.as_ref().is_none_or(|ee| g.unit.entity.name == *ee);
                let surf_ok = g.surface.as_deref() == Some(e.surface.as_str());
                let span_ok = g
                    .span
                    .is_some_and(|sp| slice_char_span(&item.text, sp) == e.surface);
                if !(val_ok && unc_ok && unit_ok && ent_ok && surf_ok && span_ok) {
                    failures.push(format!(
                        "[{idx} {}] mismatch for {:?}: got (val={}, unc={:?}, unit={}, ent={}, surf={:?}) expected (val={}, unc={:?}, unit={}, ent={:?}, surf={:?})",
                        item.category,
                        item.text,
                        g.value,
                        g.uncertainty,
                        g.unit.name,
                        g.unit.entity.name,
                        g.surface,
                        e.value,
                        e.uncertainty,
                        e.unit,
                        e.entity,
                        e.surface
                    ));
                }
            }
        } else {
            let st = parser.parse_structured(&item.text).unwrap();
            if let Some(exp_b) = &item.expected_bare {
                if st.bare_units.len() != exp_b.len()
                    || st
                        .bare_units
                        .iter()
                        .zip(exp_b)
                        .any(|(g, e)| g.unit.name != e.unit)
                {
                    failures.push(format!(
                        "[{idx} {}] bare mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.bare_units
                            .iter()
                            .map(|b| &b.unit.name)
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if let Some(exp_p) = &item.expected_preceding {
                if st.preceding_units.len() != exp_p.len()
                    || st
                        .preceding_units
                        .iter()
                        .zip(exp_p)
                        .any(|(g, e)| g.unit.name != e.unit || (g.index - e.index).abs() > 1e-6)
                {
                    failures.push(format!(
                        "[{idx} {}] preceding mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.preceding_units
                            .iter()
                            .map(|p| (&p.unit.name, p.index))
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if let Some(exp_v) = &item.expected_vague {
                if st.vague_quantities.len() != exp_v.len()
                    || st.vague_quantities.iter().zip(exp_v).any(|(g, e)| {
                        g.unit.name != e.unit
                            || e.approximate_value.is_some_and(|av| {
                                g.approximate_value.is_none_or(|gv| (gv - av).abs() > 1e-6)
                            })
                    })
                {
                    failures.push(format!(
                        "[{idx} {}] vague mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.vague_quantities
                            .iter()
                            .map(|v| (&v.unit.name, v.approximate_value))
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if let Some(exp_g) = &item.expected_geom {
                if st.geometric_dimensions.len() != exp_g.len()
                    || st.geometric_dimensions.iter().zip(exp_g).any(|(g, e)| {
                        g.axes.len() != e.axes
                            || g.axes.last().is_none_or(|a| a.unit.name != e.unit)
                    })
                {
                    failures.push(format!(
                        "[{idx} {}] geom mismatch for {:?}",
                        item.category, item.text
                    ));
                }
            }
            if let Some(exp_c) = &item.expected_counted {
                if st.counted_entities.len() != exp_c.len()
                    || st
                        .counted_entities
                        .iter()
                        .zip(exp_c)
                        .any(|(g, e)| (g.value - e.value).abs() > 1e-6 || g.noun != e.noun)
                {
                    failures.push(format!(
                        "[{idx} {}] counted mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.counted_entities
                            .iter()
                            .map(|c| (c.value, &c.noun))
                            .collect::<Vec<_>>()
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Russian dev corpus failures ({}/{}):\n{}",
        failures.len(),
        items.len(),
        failures.join("\n")
    );
}

#[test]
fn stage28_3_russian_frozen_eval_corpus() {
    let raw = include_str!("fixtures/ru_eval_corpus.json");
    let items: Vec<RuCorpusItem> = serde_json::from_str(raw).unwrap();
    let parser = QuantulumParser::builder()
        .language("ru_RU")
        .aggregate_compounds(true)
        .build()
        .unwrap();

    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut fn_ = 0usize;
    let mut val_ok_cnt = 0usize;
    let mut unit_ok_cnt = 0usize;
    let mut ent_ok_cnt = 0usize;
    let mut ent_total = 0usize;
    let mut span_ok_cnt = 0usize;
    let mut structured_ok = 0usize;
    let mut structured_total = 0usize;
    let mut failures = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        if let Some(exp) = &item.expected {
            let got = parser.parse(&item.text).unwrap();
            let matched = got.len().min(exp.len());
            tp += matched;
            if got.len() > exp.len() {
                fp += got.len() - exp.len();
            } else if exp.len() > got.len() {
                fn_ += exp.len() - got.len();
            }
            if got.len() != exp.len() {
                failures.push(format!(
                    "[{idx} {}] count mismatch for {:?}: got {} ({:?}), expected {}",
                    item.category,
                    item.text,
                    got.len(),
                    got.iter()
                        .map(|q| (&q.unit.name, q.value, &q.surface))
                        .collect::<Vec<_>>(),
                    exp.len()
                ));
                continue;
            }
            for (g, e) in got.iter().zip(exp.iter()) {
                let val_ok = (g.value - e.value).abs() <= 1e-6 * e.value.abs().max(1.0);
                let unc_ok = match (g.uncertainty, e.uncertainty) {
                    (None, None) => true,
                    (Some(gu), Some(eu)) => (gu - eu).abs() <= 1e-6 * eu.abs().max(1.0),
                    _ => false,
                };
                if val_ok && unc_ok {
                    val_ok_cnt += 1;
                }
                let unit_ok = g.unit.name == e.unit;
                if unit_ok {
                    unit_ok_cnt += 1;
                }
                if let Some(ee) = &e.entity {
                    ent_total += 1;
                    if g.unit.entity.name == *ee {
                        ent_ok_cnt += 1;
                    }
                }
                let span_ok = g
                    .span
                    .is_some_and(|sp| slice_char_span(&item.text, sp) == e.surface);
                if span_ok {
                    span_ok_cnt += 1;
                }
                let ent_ok = e.entity.as_ref().is_none_or(|ee| g.unit.entity.name == *ee);
                let surf_ok = g.surface.as_deref() == Some(e.surface.as_str());
                if !(val_ok && unc_ok && unit_ok && ent_ok && surf_ok && span_ok) {
                    failures.push(format!(
                        "[{idx} {}] mismatch for {:?}: got (val={}, unc={:?}, unit={}, ent={}, surf={:?}) expected (val={}, unc={:?}, unit={}, ent={:?}, surf={:?})",
                        item.category,
                        item.text,
                        g.value,
                        g.uncertainty,
                        g.unit.name,
                        g.unit.entity.name,
                        g.surface,
                        e.value,
                        e.uncertainty,
                        e.unit,
                        e.entity,
                        e.surface
                    ));
                }
            }
        } else {
            structured_total += 1;
            let st = parser.parse_structured(&item.text).unwrap();
            let mut ok = true;
            if let Some(exp_b) = &item.expected_bare {
                if st.bare_units.len() != exp_b.len()
                    || st
                        .bare_units
                        .iter()
                        .zip(exp_b)
                        .any(|(g, e)| g.unit.name != e.unit)
                {
                    ok = false;
                    failures.push(format!(
                        "[{idx} {}] bare mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.bare_units
                            .iter()
                            .map(|b| &b.unit.name)
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if let Some(exp_p) = &item.expected_preceding {
                if st.preceding_units.len() != exp_p.len()
                    || st
                        .preceding_units
                        .iter()
                        .zip(exp_p)
                        .any(|(g, e)| g.unit.name != e.unit || (g.index - e.index).abs() > 1e-6)
                {
                    ok = false;
                    failures.push(format!(
                        "[{idx} {}] preceding mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.preceding_units
                            .iter()
                            .map(|p| (&p.unit.name, p.index))
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if let Some(exp_v) = &item.expected_vague {
                if st.vague_quantities.len() != exp_v.len()
                    || st.vague_quantities.iter().zip(exp_v).any(|(g, e)| {
                        g.unit.name != e.unit
                            || e.approximate_value.is_some_and(|av| {
                                g.approximate_value.is_none_or(|gv| (gv - av).abs() > 1e-6)
                            })
                    })
                {
                    ok = false;
                    failures.push(format!(
                        "[{idx} {}] vague mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.vague_quantities
                            .iter()
                            .map(|v| (&v.unit.name, v.approximate_value))
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if let Some(exp_g) = &item.expected_geom {
                if st.geometric_dimensions.len() != exp_g.len()
                    || st.geometric_dimensions.iter().zip(exp_g).any(|(g, e)| {
                        g.axes.len() != e.axes
                            || g.axes.last().is_none_or(|a| a.unit.name != e.unit)
                    })
                {
                    ok = false;
                    failures.push(format!(
                        "[{idx} {}] geom mismatch for {:?}",
                        item.category, item.text
                    ));
                }
            }
            if let Some(exp_c) = &item.expected_counted {
                if st.counted_entities.len() != exp_c.len()
                    || st
                        .counted_entities
                        .iter()
                        .zip(exp_c)
                        .any(|(g, e)| (g.value - e.value).abs() > 1e-6 || g.noun != e.noun)
                {
                    ok = false;
                    failures.push(format!(
                        "[{idx} {}] counted mismatch for {:?}: got {:?}",
                        item.category,
                        item.text,
                        st.counted_entities
                            .iter()
                            .map(|c| (c.value, &c.noun))
                            .collect::<Vec<_>>()
                    ));
                }
            }
            if ok {
                structured_ok += 1;
            }
        }
    }

    let precision = tp as f64 / (tp + fp).max(1) as f64;
    let recall = tp as f64 / (tp + fn_).max(1) as f64;
    let f1 = if precision + recall > 0.0 {
        2.0 * precision * recall / (precision + recall)
    } else {
        0.0
    };
    eprintln!(
        "ru_eval_corpus ({} items): P={precision:.4} R={recall:.4} F1={f1:.4} value_acc={}/{} unit_acc={}/{} entity_acc={}/{} span_acc={}/{} structured={}/{}",
        items.len(),
        val_ok_cnt,
        tp,
        unit_ok_cnt,
        tp,
        ent_ok_cnt,
        ent_total,
        span_ok_cnt,
        tp,
        structured_ok,
        structured_total
    );

    assert!(precision >= 0.99, "precision={precision}");
    assert!(recall >= 0.99, "recall={recall}");
    assert!(f1 >= 0.99, "f1={f1}");
    assert_eq!(val_ok_cnt, tp, "value_acc");
    assert_eq!(unit_ok_cnt, tp, "unit_acc");
    assert_eq!(ent_ok_cnt, ent_total, "entity_acc");
    assert_eq!(span_ok_cnt, tp, "span_acc");
    assert!(
        structured_ok >= 7,
        "structured_ok={structured_ok}/{structured_total}"
    );
}
