//! Stage 4 differential tests against Python `quantulum3 0.11.0`
//! (`tests/fixtures/postprocess_baseline.json`) plus `test_parse_ranges.py` & defect tests.

use serde_json::Value;

use quantulum_rs::{CommonWords, Registry, UnitScanner, parse_candidates};

const POSTPROCESS_BASELINE_JSON: &str = include_str!("fixtures/postprocess_baseline.json");

fn load_baseline() -> Value {
    serde_json::from_str(POSTPROCESS_BASELINE_JSON).expect("postprocess_baseline.json valid")
}

#[test]
fn postprocess_and_ranges_match_upstream_0_11_0() {
    let baseline = load_baseline();
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    for case in baseline["cases"].as_array().unwrap() {
        let category = case["category"].as_str().unwrap();
        let input = case["input"].as_str().unwrap();
        let expected_items = case["expected"].as_array().unwrap();

        let actual = parse_candidates(input, &reg, &scanner, None).expect("parse_candidates ok");

        assert_eq!(
            actual.len(),
            expected_items.len(),
            "count mismatch for [{category}] {input:?}: actual={actual:?}"
        );

        for (act, exp) in actual.iter().zip(expected_items.iter()) {
            let exp_val = exp["value"].as_f64().unwrap();
            assert!(
                (act.value - exp_val).abs() < 1e-12,
                "value mismatch for [{category}] {input:?}: {} vs {}",
                act.value,
                exp_val
            );
            match (act.uncertainty, exp["uncertainty"].as_f64()) {
                (Some(a), Some(e)) => {
                    assert!((a - e).abs() < 1e-12, "uncert mismatch for {input:?}")
                }
                (None, None) => {}
                _ => panic!("uncertainty mismatch for [{category}] {input:?}: {act:?} vs {exp:?}"),
            }
            assert_eq!(
                act.surface,
                exp["surface"].as_str().unwrap(),
                "surface mismatch for [{category}] {input:?}"
            );
            let exp_span = (
                exp["span"][0].as_u64().unwrap() as usize,
                exp["span"][1].as_u64().unwrap() as usize,
            );
            assert_eq!(
                act.span, exp_span,
                "span mismatch for [{category}] {input:?}"
            );

            let exp_unit = exp["unit"].as_str().unwrap();
            let unit_names: Vec<&str> = act
                .unit_candidates
                .iter()
                .map(|u| u.name.as_str())
                .collect();
            assert!(
                unit_names.contains(&exp_unit),
                "unit candidates {unit_names:?} missing {exp_unit:?} for [{category}] {input:?}"
            );
        }
    }
}

#[test]
fn upstream_test_parse_ranges_cases() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    let qualified =
        "The limits range between about 1 and 2 kg and between about 3 and 4 kg, respectively.";
    let res = parse_candidates(qualified, &reg, &scanner, None).unwrap();
    assert_eq!(res.len(), 2);
    assert!((res[0].value - 1.5).abs() < 1e-12);
    assert_eq!(res[0].uncertainty, Some(0.5));
    assert!((res[1].value - 3.5).abs() < 1e-12);
    assert_eq!(res[1].uncertainty, Some(0.5));

    for prefix in ["Notes (", "Notes—"] {
        let phrase = "Between 5 and 6 kg";
        let full = format!("{prefix}{phrase}");
        let res_p = parse_candidates(&full, &reg, &scanner, None).unwrap();
        assert_eq!(res_p.len(), 1);
        assert!((res_p[0].value - 5.5).abs() < 1e-12);
        assert_eq!(res_p[0].uncertainty, Some(0.5));
        assert_eq!(res_p[0].surface, phrase);
        let p_chars = prefix.chars().count();
        assert_eq!(res_p[0].span, (p_chars, full.chars().count()));
    }

    let non_range = "Put a book between them. 5 and 6 cm are the sizes.";
    let nr = parse_candidates(non_range, &reg, &scanner, None).unwrap();
    assert_eq!(nr.len(), 2);
    assert_eq!(nr[0].surface, "5");
    assert_eq!(nr[0].unit_candidates[0].name, "centimetre");
    assert_eq!(nr[1].surface, "6 cm");
    assert_eq!(nr[1].unit_candidates[0].name, "centimetre");
}

#[test]
fn stage4_preserves_defect_fixes_and_improves_signed_ranges() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    // Audit-01 + unit integration
    let pm = parse_candidates("5 plus or minus 0.5 kg", &reg, &scanner, None).unwrap();
    assert_eq!(pm.len(), 1);
    assert!((pm[0].value - 5.0).abs() < 1e-12);
    assert_eq!(pm[0].uncertainty, Some(0.5));
    assert_eq!(pm[0].unit_candidates[0].name, "kilogram");
    assert_eq!(pm[0].surface, "5 plus or minus 0.5 kg");

    // Audit-02 + compound unit
    let sup = parse_candidates("5.5 × 10⁻³ kg/cm³", &reg, &scanner, None).unwrap();
    assert_eq!(sup.len(), 1);
    assert!((sup[0].value - 0.0055).abs() < 1e-12);
    assert_eq!(
        sup[0].unit_candidates[0].name,
        "kilogram per cubic centimetre"
    );

    // Signed range "-5 to -2 °C" (upstream 0.11.0 returns [])
    let neg_range = parse_candidates("-5 to -2 °C", &reg, &scanner, None).unwrap();
    assert_eq!(neg_range.len(), 1);
    assert!((neg_range[0].value - (-3.5)).abs() < 1e-12);
    assert_eq!(neg_range[0].uncertainty, Some(1.5));
    assert_eq!(neg_range[0].unit_candidates[0].name, "degree Celsius");

    // GH #40 + between range
    let mixed_range = parse_candidates(
        "Between one and one-half and two metres",
        &reg,
        &scanner,
        None,
    )
    .unwrap();
    assert_eq!(mixed_range.len(), 1);
    assert!((mixed_range[0].value - 1.75).abs() < 1e-12);
    assert_eq!(mixed_range[0].uncertainty, Some(0.25));
    assert_eq!(mixed_range[0].unit_candidates[0].name, "metre");
    assert_eq!(
        mixed_range[0].surface,
        "Between one and one-half and two metres"
    );
}

#[test]
fn synthetic_common_words_external_loader_prunes_multi_unit_words() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);
    let cw = CommonWords::from_txt("# synthetic test list\nmkg\n").unwrap();

    // Without common_words, "5 mkg" parses as 5 metre * kilogram;
    // with synthetic CommonWords containing "mkg", the multi-unit match is pruned!
    let without_cw = parse_candidates("5 mkg", &reg, &scanner, None).unwrap();
    assert_eq!(without_cw.len(), 1);
    assert_eq!(without_cw[0].surface, "5 mkg");

    let with_cw = parse_candidates("5 mkg", &reg, &scanner, Some(&cw)).unwrap();
    assert_eq!(with_cw.len(), 1);
    assert_eq!(with_cw[0].surface, "5");
    assert_eq!(with_cw[0].unit_candidates[0].name, "dimensionless");
}
