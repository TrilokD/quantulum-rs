use std::sync::Arc;

use quantulum_rs::{
    QuantulumParser, RegistryBuilder, UnitPreferences, parse, parse_with_diagnostics,
};

#[test]
fn stage27_3_conflicting_local_context_and_ambiguous_symbols() {
    let cases = [
        (
            "The oven operates at 350 F, near the 10 F capacitor.",
            vec!["degree fahrenheit", "farad"],
        ),
        (
            "The sailboat cruised at 18 kt after the 50 kt blast test.",
            vec!["knot", "kiloton"],
        ),
        (
            "Weigh 4 oz of flour, then pour 6 fl oz of water.",
            vec!["ounce", "fluid ounce"],
        ),
        (
            "The parcel weighed 12 pounds, while shipping cost 15 pounds.",
            vec!["pound-mass", "pound sterling"],
        ),
        (
            "Measured 2.5 C electrostatic charge while the room is at 25 C ambient temperature.",
            vec!["coulomb", "degree Celsius"],
        ),
        (
            "Acoustic noise measured 4 dB near the 64 B memory disk.",
            vec!["decibel", "byte"],
        ),
    ];

    for (text, expected_units) in cases {
        let qs = parse(text).unwrap();
        let got: Vec<&str> = qs.iter().map(|q| q.unit.name.as_str()).collect();
        assert_eq!(got, expected_units, "failed on: {text}");
    }
}

#[test]
fn stage27_3_opt_in_diagnostics_and_fallback_detection() {
    let (qs, diags) = parse_with_diagnostics("Preheat the kiln to 450 F.").unwrap();
    assert_eq!(qs.len(), 1);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].selected_unit, "degree fahrenheit");
    assert_eq!(diags[0].selected_entity, "temperature");
    assert_eq!(diags[0].backend, "heuristic");
    assert!(!diags[0].used_fallback);
    assert!(
        diags[0]
            .evidence_tokens
            .iter()
            .any(|t| t == "preheat" || t == "kiln"),
        "expected lexical evidence tokens, got {:?}",
        diags[0].evidence_tokens
    );
    assert!(diags[0].unit_candidates.len() >= 2);
    assert_eq!(diags[0].unit_candidates[0].name, "degree fahrenheit");

    // Zero contextual evidence -> used_fallback = true
    let (qs_fb, diags_fb) = parse_with_diagnostics("Value: 20 F").unwrap();
    assert_eq!(qs_fb.len(), 1);
    assert_eq!(diags_fb.len(), 1);
    assert!(diags_fb[0].used_fallback);
    assert!(diags_fb[0].evidence_tokens.is_empty());

    // Unambiguous measurement -> used_fallback = false, 1 candidate
    let (_, diags_unambig) = parse_with_diagnostics("12.5 km").unwrap();
    assert_eq!(diags_unambig.len(), 1);
    assert!(!diags_unambig[0].used_fallback);
    assert_eq!(diags_unambig[0].unit_candidates.len(), 1);
}

#[test]
fn stage27_3_preferences_and_custom_registry_precedence() {
    let mut prefs = UnitPreferences::new();
    prefs
        .prefer_for_surface("F", &["farad", "degree fahrenheit"])
        .unwrap();
    let parser = QuantulumParser::builder()
        .unit_preferences(prefs)
        .build()
        .unwrap();

    // Without context, preference selects farad
    assert_eq!(parser.parse("20 F").unwrap()[0].unit.name, "farad");
    // Strong local context overrides preference
    assert_eq!(
        parser.parse("Preheat the kiln to 450 F.").unwrap()[0]
            .unit
            .name,
        "degree fahrenheit"
    );

    // Custom registry unit takes precedence over counted noun phrase
    let custom_units = r#"{
        "widget": {
            "entity": "dimensionless",
            "URI": "https://example.org/widget",
            "surfaces": ["widget", "widgets"],
            "symbols": ["wdg"]
        }
    }"#;
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom_units)
            .build()
            .unwrap(),
    );
    let custom_parser = QuantulumParser::builder().registry(reg).build().unwrap();
    let st = custom_parser
        .parse_structured("Shipped 50 widgets.")
        .unwrap();
    assert!(st.counted_entities.is_empty());
}

#[test]
fn stage27_3_structured_bare_preceding_and_counted_noun_phrases() {
    let parser = QuantulumParser::new().unwrap();

    // Bare units: headings, labels, parenthesized compounds, and negatives
    let st_bare = parser
        .parse_structured(
            "Temperature (°C), Mass (kg), Units: kg/m^3, measured in kilograms, sat in the car, measured in F.",
        )
        .unwrap();
    let bare_names: Vec<&str> = st_bare
        .bare_units
        .iter()
        .map(|b| b.unit.name.as_str())
        .collect();
    assert_eq!(
        bare_names,
        vec![
            "degree Celsius",
            "kilogram",
            "kilogram per cubic metre",
            "kilogram"
        ]
    );

    // Counted noun phrases with modifiers & irregular plurals + negatives
    let st_counted = parser
        .parse_structured(
            "Added 50 electric cars, 12 large books, 3 desktop computers, 200 local residents, 10 industrial machines, 50 people, 1 car; 50 quickly ran, 50 went home, 12 are ready.",
        )
        .unwrap();
    let nouns: Vec<&str> = st_counted
        .counted_entities
        .iter()
        .map(|c| c.noun.as_str())
        .collect();
    assert_eq!(
        nouns,
        vec![
            "electric cars",
            "large books",
            "desktop computers",
            "local residents",
            "industrial machines",
            "people",
            "car",
        ]
    );
    // Unicode span check
    for ce in &st_counted.counted_entities {
        let sliced: String =
            "Added 50 electric cars, 12 large books, 3 desktop computers, 200 local residents, 10 industrial machines, 50 people, 1 car; 50 quickly ran, 50 went home, 12 are ready."
                .chars()
                .skip(ce.span.0)
                .take(ce.span.1 - ce.span.0)
                .collect();
        assert_eq!(sliced, ce.surface);
    }
}

#[test]
fn stage27_3_contextual_disambiguation_corpus_verification() {
    let raw = std::fs::read_to_string("tests/fixtures/contextual_disambiguation_corpus.json")
        .expect("corpus fixture");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
    let cases = v["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 105);

    let parser = QuantulumParser::new().unwrap();
    let mut parse_exp = 0usize;
    let mut parse_got = 0usize;
    let mut unit_ok = 0usize;
    let mut ent_ok = 0usize;
    let mut span_ok = 0usize;

    for case in cases {
        let text = case["text"].as_str().unwrap();
        let mode = case["mode"].as_str().unwrap();
        if mode == "parse" {
            let exp = case["expected"].as_array().unwrap();
            let got = parser.parse(text).unwrap();
            parse_exp += exp.len();
            parse_got += got.len();
            assert_eq!(got.len(), exp.len(), "count mismatch for: {text}");
            for (g, e) in got.iter().zip(exp.iter()) {
                let exp_units: Vec<&str> = e["unit"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|u| u.as_str().unwrap())
                    .collect();
                let exp_ents: Vec<&str> = e["entity"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap())
                    .collect();
                if exp_units.contains(&g.unit.name.as_str()) {
                    unit_ok += 1;
                }
                if exp_ents.contains(&g.unit.entity.name.as_str()) {
                    ent_ok += 1;
                }
                let exp_span = (
                    e["span"][0].as_u64().unwrap() as usize,
                    e["span"][1].as_u64().unwrap() as usize,
                );
                if g.span == Some(exp_span) {
                    span_ok += 1;
                }
            }
        } else {
            let kind = case["kind"].as_str().unwrap();
            let exp = case["expected"].as_array().unwrap();
            let st = parser.parse_structured(text).unwrap();
            match kind {
                "bare_units" => {
                    assert_eq!(
                        st.bare_units.len(),
                        exp.len(),
                        "bare_units count for {text}"
                    );
                    for (g, e) in st.bare_units.iter().zip(exp.iter()) {
                        assert_eq!(g.unit.name, e["unit"].as_str().unwrap());
                        assert_eq!(g.surface, e["surface"].as_str().unwrap());
                    }
                }
                "preceding_units" => {
                    assert_eq!(
                        st.preceding_units.len(),
                        exp.len(),
                        "preceding_units count for {text}"
                    );
                    for (g, e) in st.preceding_units.iter().zip(exp.iter()) {
                        assert_eq!(g.unit.name, e["unit"].as_str().unwrap());
                        assert!((g.index - e["index"].as_f64().unwrap()).abs() < 1e-12);
                    }
                }
                "counted_entities" => {
                    assert_eq!(
                        st.counted_entities.len(),
                        exp.len(),
                        "counted_entities count for {text}"
                    );
                    for (g, e) in st.counted_entities.iter().zip(exp.iter()) {
                        assert_eq!(g.noun, e["noun"].as_str().unwrap());
                        assert!((g.value - e["value"].as_f64().unwrap()).abs() < 1e-12);
                    }
                }
                other => panic!("unknown structured kind: {other}"),
            }
        }
    }

    assert_eq!(parse_got, parse_exp);
    assert!(
        unit_ok * 100 >= parse_exp * 90,
        "unit accuracy below 90%: {unit_ok}/{parse_exp}"
    );
    assert!(
        ent_ok * 100 >= parse_exp * 90,
        "entity accuracy below 90%: {ent_ok}/{parse_exp}"
    );
    assert!(
        span_ok * 100 >= parse_exp * 95,
        "span accuracy below 95%: {span_ok}/{parse_exp}"
    );
}
