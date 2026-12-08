//! Stage 6 differential tests for spoken expansion (`to_spoken`), `inline_parse*`,
//! `errors.json`, and full `Quantity` field parity (`tests/fixtures/stage6_baseline.json`).

use serde_json::Value;

use quantulum_rs::{
    Entity, Quantity, Unit, inline_parse, inline_parse_and_expand, inline_parse_and_replace, parse,
};

const STAGE6_BASELINE_JSON: &str = include_str!("fixtures/stage6_baseline.json");

fn load_baseline() -> Value {
    serde_json::from_str(STAGE6_BASELINE_JSON).expect("stage6_baseline.json valid")
}

#[test]
fn expand_and_inline_parse_match_upstream_0_11_0() {
    let baseline = load_baseline();
    for case in baseline["expand_cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        assert_eq!(
            inline_parse(input).unwrap(),
            case["inline_parse"].as_str().unwrap(),
            "inline_parse mismatch for {input:?}"
        );
        assert_eq!(
            inline_parse_and_replace(input).unwrap(),
            case["inline_parse_and_replace"].as_str().unwrap(),
            "inline_parse_and_replace mismatch for {input:?}"
        );
        assert_eq!(
            inline_parse_and_expand(input).unwrap(),
            case["inline_parse_and_expand"].as_str().unwrap(),
            "inline_parse_and_expand mismatch for {input:?}"
        );
    }
}

#[test]
fn spoken_edge_cases_and_large_numbers_match_upstream() {
    let baseline = load_baseline();
    for case in baseline["spoken_edges"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected: Vec<&str> = case["spoken"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let actual: Vec<String> = parse(input)
            .unwrap()
            .iter()
            .map(|q| q.to_spoken())
            .collect();
        let actual_refs: Vec<&str> = actual.iter().map(String::as_str).collect();
        assert_eq!(actual_refs, expected, "spoken mismatch for {input:?}");
    }

    let mut u = Unit::new("metre", Entity::new("length", vec![], None));
    u.surfaces = vec!["metre".to_string()];
    let q_big = Quantity::new(1e100, u);
    assert_eq!(q_big.to_spoken(), "1e+100 metres");
}

#[test]
fn errors_json_cases_do_not_panic_and_match_upstream_counts() {
    let baseline = load_baseline();
    for case in baseline["errors_cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected_count = case["count"].as_u64().unwrap() as usize;
        let actual = parse(input).expect("must not panic or error");
        assert_eq!(actual.len(), expected_count, "count mismatch for {input:?}");
    }
}

#[test]
fn full_quantity_fields_match_upstream_0_11_0() {
    let baseline = load_baseline();
    for case in baseline["full_fields"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected = case["quantities"].as_array().unwrap();
        let actual = parse(input).unwrap();
        assert_eq!(actual.len(), expected.len());

        for (act, exp) in actual.iter().zip(expected.iter()) {
            assert!((act.value - exp["value"].as_f64().unwrap()).abs() < 1e-12);
            assert_eq!(act.uncertainty, exp["uncertainty"].as_f64());
            assert_eq!(act.surface.as_deref(), exp["surface"].as_str());
            let exp_span = (
                exp["span"][0].as_u64().unwrap() as usize,
                exp["span"][1].as_u64().unwrap() as usize,
            );
            assert_eq!(act.span, Some(exp_span));
            assert_eq!(act.unit.name, exp["unit"].as_str().unwrap());
            assert_eq!(act.unit.entity.name, exp["entity"].as_str().unwrap());
            assert_eq!(
                act.unit.currency_code.as_deref(),
                exp["currency_code"].as_str()
            );
            assert_eq!(act.unit.uri.as_deref(), exp["uri"].as_str());
        }
    }
}

#[test]
fn inline_parse_preserves_unicode_and_non_measurement_text() {
    let text = "🚀 traveled 10 km and paid €5!";
    let annotated = inline_parse(text).unwrap();
    assert_eq!(
        annotated,
        "🚀 traveled 10 km {ten kilometres} and paid €5 {five euros}!"
    );
    let expanded = inline_parse_and_expand(text).unwrap();
    assert_eq!(expanded, "🚀 traveled ten kilometres and paid five euros!");
}
