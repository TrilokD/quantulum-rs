//! Stage 25.1 — Core Parser Correctness tests for DEF-01 through DEF-07.

use quantulum_rs::{AnnotatedQuantity, QuantulumParser, parse, parse_with_metadata};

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

#[test]
fn def_01_ordinal_filtering_preserves_stere_and_rejects_ordinals() {
    // Valid stere measurements (no longer misclassified as ordinals)
    for (input, exp_val) in [("11st", 11.0), ("4.1st", 4.1), ("10st", 10.0)] {
        let qs = parse(input).expect("parse");
        assert_eq!(qs.len(), 1, "input={input}");
        assert!((qs[0].value - exp_val).abs() < 1e-12, "input={input}");
        assert_eq!(qs[0].unit.name, "stere", "input={input}");
        assert_eq!(
            slice_chars(input, qs[0].span.expect("span")),
            qs[0].surface.as_deref().expect("surface")
        );
    }

    let multi = parse("The wrestler is 11st 6lb").expect("parse");
    assert_eq!(multi.len(), 2);
    assert!((multi[0].value - 11.0).abs() < 1e-12);
    assert_eq!(multi[0].unit.name, "stere");
    assert!((multi[1].value - 6.0).abs() < 1e-12);
    assert_eq!(multi[1].unit.name, "pound-mass");

    // Genuine English ordinals remain suppressed
    for ord in [
        "1st",
        "2nd",
        "3rd",
        "4th",
        "11th",
        "12th",
        "13th",
        "21st",
        "22nd",
        "23rd",
        "101st",
        "111th",
        "112th",
        "113th",
        "The 1st place winner took 2nd and 3rd.",
    ] {
        assert!(
            parse(ord).expect("parse").is_empty(),
            "ordinal should be filtered: {ord}"
        );
    }

    // Invalid ordinal suffixes with registered units remain preserved
    let invalid_ord = parse("12st and 3.0st").expect("parse");
    assert_eq!(invalid_ord.len(), 2);
    assert_eq!(invalid_ord[0].unit.name, "stere");
    assert_eq!(invalid_ord[1].unit.name, "stere");

    // Invalid 12nd / 13rd are not genuine ordinals
    let inv_nd = parse("12nd").expect("parse");
    assert_eq!(inv_nd.len(), 1);
    let inv_rd = parse("13rd").expect("parse");
    assert_eq!(inv_rd.len(), 1);
}

#[test]
fn def_02_capital_e_scientific_notation_and_code_rejection() {
    let cases = [
        ("1E3 m", 1000.0, "metre"),
        ("1E3", 1000.0, "dimensionless"),
        ("2.5E-4 kg", 0.00025, "kilogram"),
        ("1E+3 m", 1000.0, "metre"),
        ("-1E3 m", -1000.0, "metre"),
        ("1e3 m", 1000.0, "metre"),
        ("2.5e-4 kg", 0.00025, "kilogram"),
    ];
    for (input, exp_val, exp_unit) in cases {
        let anns = parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input}");
        assert!(
            (anns[0].quantity.value - exp_val).abs() < 1e-12,
            "input={input}"
        );
        assert_eq!(anns[0].quantity.unit.name, exp_unit, "input={input}");
        assert_metadata_invariants(input, &anns[0]);
    }

    // Alphanumeric codes and malformed capital-E tokens remain rejected
    for code in ["42A12", "A1E3", "1E3X", "E3"] {
        let qs = parse(code).expect("parse");
        assert!(
            qs.is_empty(),
            "code/malformed token should be empty: {code} -> {qs:?}"
        );
    }
    for malformed in ["1E", "1E+"] {
        let qs = parse(malformed).expect("parse");
        assert!(
            qs.iter().all(|q| (q.value - 1.0).abs() < 1e-12),
            "malformed scientific token must not parse exponent: {malformed} -> {qs:?}"
        );
    }
}

#[test]
fn def_03_range_magnitude_propagation_and_kelvin_preservation() {
    let cases = [
        ("2-3k m", 2500.0, Some(500.0), "metre"),
        ("2–3k m", 2500.0, Some(500.0), "metre"),
        ("2-3k kg", 2500.0, Some(500.0), "kilogram"),
    ];
    for (input, exp_val, exp_unc, exp_unit) in cases {
        let anns = parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input}");
        assert!(
            (anns[0].quantity.value - exp_val).abs() < 1e-9,
            "input={input}"
        );
        assert_eq!(anns[0].quantity.uncertainty, exp_unc, "input={input}");
        assert_eq!(anns[0].quantity.unit.name, exp_unit, "input={input}");
        assert_metadata_invariants(input, &anns[0]);
    }

    // Preserve Kelvin temperature expressions
    let k1 = parse("300 K").expect("parse");
    assert_eq!(k1.len(), 1);
    assert!((k1[0].value - 300.0).abs() < 1e-12);
    assert_eq!(k1[0].unit.name, "kelvin");

    let k2 = parse("2-3 K").expect("parse");
    assert_eq!(k2.len(), 1);
    assert!((k2[0].value - 2.5).abs() < 1e-12);
    assert_eq!(k2[0].uncertainty, Some(0.5));
    assert_eq!(k2[0].unit.name, "kelvin");

    // Preserve strict compound delimiter mode
    let strict = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .expect("builder");
    let ks = strict.parse("2-3k m").expect("parse");
    assert_eq!(ks.len(), 1);
    assert!((ks[0].value - 2500.0).abs() < 1e-9);
    assert_eq!(ks[0].unit.name, "metre");

    // Non-symbolic word unit after attached k still propagates
    let km_word = parse("2-3k metre").expect("parse");
    assert_eq!(km_word.len(), 1);
    assert!((km_word[0].value - 2500.0).abs() < 1e-9);
    assert_eq!(km_word[0].unit.name, "metre");
}

#[test]
fn def_04_unicode_scientific_notation_and_unit_attachment() {
    let cases = [
        ("1.2×10⁻³ A", 0.0012, "ampere", "A"),
        ("1.2×10^-3 A", 0.0012, "ampere", "A"),
        ("1.2×10³ m", 1200.0, "metre", "m"),
        ("3×10⁻⁶ s", 3e-6, "second", "s"),
        ("Value is 1.2×10⁻³ A in circuit.", 0.0012, "ampere", "A"),
    ];
    for (input, exp_val, exp_unit, exp_raw) in cases {
        let anns = parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input}");
        assert!(
            (anns[0].quantity.value - exp_val).abs() < 1e-12,
            "input={input}"
        );
        assert_eq!(anns[0].quantity.unit.name, exp_unit, "input={input}");
        assert_eq!(anns[0].raw_unit(), Some(exp_raw), "input={input}");
        assert_metadata_invariants(input, &anns[0]);
    }

    // Ensure "5 m^2" still extracts area cleanly
    let area = parse("5 m^2").expect("parse");
    assert_eq!(area.len(), 1);
    assert_eq!(area[0].unit.name, "square metre");
}

#[test]
fn def_05_sentence_final_dot_after_c_preserves_centavo_when_contextual() {
    let temp = parse("The ambient temperature was 23 C.").expect("parse");
    assert_eq!(temp.len(), 1);
    assert_eq!(temp[0].unit.name, "degree Celsius");
    assert_eq!(temp[0].surface.as_deref(), Some("23 C"));
    assert_eq!(
        slice_chars(
            "The ambient temperature was 23 C.",
            temp[0].span.expect("span")
        ),
        "23 C"
    );

    let anns = parse_with_metadata("Heated to 6.4 C. Then cooled to 3.2 C.").expect("parse");
    assert_eq!(anns.len(), 2);
    assert_eq!(anns[0].quantity.unit.name, "degree Celsius");
    assert_eq!(anns[0].quantity.surface.as_deref(), Some("6.4 C"));
    assert_eq!(anns[0].raw_unit(), Some("C"));
    assert_metadata_invariants("Heated to 6.4 C. Then cooled to 3.2 C.", &anns[0]);
    assert_eq!(anns[1].quantity.unit.name, "degree Celsius");
    assert_eq!(anns[1].quantity.surface.as_deref(), Some("3.2 C"));
    assert_eq!(anns[1].raw_unit(), Some("C"));
    assert_metadata_invariants("Heated to 6.4 C. Then cooled to 3.2 C.", &anns[1]);

    // Contextual centavo still preserves "C."
    let cent = parse("The peso coin costs 50 C. total.").expect("parse");
    assert_eq!(cent.len(), 1);
    assert_eq!(cent[0].unit.name, "centavo");
    assert_eq!(cent[0].surface.as_deref(), Some("50 C"));
}

#[test]
fn def_06_hyphenated_prose_does_not_absorb_into_unit() {
    let input = "Temperatures average 14 to 18 °C year-round.";
    let anns = parse_with_metadata(input).expect("parse");
    assert_eq!(anns.len(), 1);
    assert!((anns[0].quantity.value - 16.0).abs() < 1e-12);
    assert_eq!(anns[0].quantity.uncertainty, Some(2.0));
    assert_eq!(anns[0].quantity.unit.name, "degree Celsius");
    assert_eq!(anns[0].quantity.surface.as_deref(), Some("14 to 18 °C"));
    assert_eq!(anns[0].raw_unit(), Some("°C"));
    assert_metadata_invariants(input, &anns[0]);

    // Repeated-unit range and registered hyphenated unit remain intact
    let r = parse("2in-100in").expect("parse");
    assert_eq!(r.len(), 1);
    assert!((r[0].value - 51.0).abs() < 1e-12);
    assert_eq!(r[0].uncertainty, Some(49.0));
    assert_eq!(r[0].unit.name, "inch");

    let at = parse("5 ampere-turn").expect("parse");
    assert_eq!(at.len(), 1);
    assert_eq!(at[0].unit.name, "ampere-turn");
}

#[test]
fn def_07_accounting_parenthesized_currency_not_merged_across_to() {
    let input = "Revenue fell by (£18.5K) to £410K yesterday.";
    let anns = parse_with_metadata(input).expect("parse");
    assert_eq!(anns.len(), 2);
    assert!((anns[0].quantity.value - (-18500.0)).abs() < 1e-9);
    assert_eq!(anns[0].quantity.unit.name, "pound sterling");
    assert!((anns[1].quantity.value - 410000.0).abs() < 1e-9);
    assert_eq!(anns[1].quantity.unit.name, "pound sterling");
    assert_metadata_invariants(input, &anns[0]);
    assert_metadata_invariants(input, &anns[1]);

    // Normal unparenthesized currency range still merges
    let r = parse("£18.5K to £410K").expect("parse");
    assert_eq!(r.len(), 1);
    assert!((r[0].value - 214250.0).abs() < 1e-9);
    assert_eq!(r[0].unit.name, "pound sterling");
}
