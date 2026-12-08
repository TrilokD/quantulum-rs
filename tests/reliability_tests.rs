//! Rust-specific reliability, resource-safety, and Unicode OffsetMap stress tests.

use quantulum_rs::{OffsetMapBuilder, clean_text, extract_numeric_candidates};

#[test]
fn handles_overflow_underflow_div_zero_and_malformed_inputs_without_panicking() {
    let inputs = [
        "",
        "   ",
        "1e999",
        "1e-400",
        "1/0",
        "5-2",
        "2^^4",
        "3//4",
        "10^999999",
        "Area51",
        "x123",
        "---+++...",
        "1,2,3,4",
        "0/0",
    ];

    for input in inputs {
        let cands = extract_numeric_candidates(input);
        for c in &cands {
            assert!(c.value.is_finite(), "non-finite value for {input:?}: {c:?}");
            if let Some(u) = c.uncertainty {
                assert!(u.is_finite(), "non-finite uncertainty for {input:?}: {c:?}");
            }
        }
    }

    // Specific checks: overflow & div-by-zero & reversed range must produce no finite candidate
    assert!(extract_numeric_candidates("1e999").is_empty());
    assert!(extract_numeric_candidates("10^999999").is_empty());
    assert!(extract_numeric_candidates("1/0").is_empty());
    assert!(extract_numeric_candidates("5-2").is_empty());
}

#[test]
fn handles_extremely_long_numeric_and_adversarial_repeated_text() {
    let long_digits = "9".repeat(5_000);
    let cands = extract_numeric_candidates(&long_digits);
    assert!(
        cands.is_empty(),
        "5000-digit integer overflows f64 and is skipped"
    );

    let repeated_words = "one two three ".repeat(500);
    let word_cands = extract_numeric_candidates(&repeated_words);
    assert_eq!(word_cands.len(), 1500);

    let repeated_ops = "1 ^ ^ ^ 2 + - * / ".repeat(500);
    let _ = extract_numeric_candidates(&repeated_ops);
}

#[test]
fn offset_map_handles_many_to_one_and_empty_spans() {
    let orig = "twenty-one meters";
    let mut b = OffsetMapBuilder::new(orig);
    b.push_segment(0, 10, "21.0"); // many-to-one (10 chars -> 4 chars)
    for (idx, ch) in orig.chars().enumerate().skip(10) {
        b.push_unchanged_char(idx, ch);
    }
    let (norm, map) = b.finish();
    assert_eq!(norm, "21.0 meters");
    assert_eq!(
        map.norm_char_span_to_orig_char_span((0, 4)).unwrap(),
        (0, 10)
    );
    assert_eq!(map.slice_orig(orig, (0, 10)).unwrap(), "twenty-one");
    assert_eq!(
        map.norm_char_span_to_orig_char_span((5, 11)).unwrap(),
        (11, 17)
    );
}

#[test]
fn offset_map_exact_transformations_and_unicode_mix() {
    // "🚀 café\u{00A0}½" has 8 chars:
    // 0:'🚀', 1:' ', 2:'c', 3:'a', 4:'f', 5:'é', 6:'\u{00A0}', 7:'½'
    let orig = "🚀 café\u{00A0}½";
    let mut b = OffsetMapBuilder::new(orig);
    b.push_segment(0, 2, ""); // deletion
    b.push_unchanged_char(2, 'c');
    b.push_unchanged_char(3, 'a');
    b.push_unchanged_char(4, 'f');
    b.push_segment(5, 6, "e\u{0301}"); // 1-to-many
    b.push_segment(6, 7, " "); // replaced whitespace
    b.push_segment(7, 8, "0.5"); // 1-to-many
    let (norm, map) = b.finish();

    assert_eq!(norm, "cafe\u{0301} 0.5");
    // "0.5" in norm is at char span (6, 9) -> maps back to (7, 8) ("½") in orig
    let orig_span = map.norm_char_span_to_orig_char_span((6, 9)).unwrap();
    assert_eq!(orig_span, (7, 8));
    assert_eq!(map.slice_orig(orig, orig_span).unwrap(), "½");

    // Empty span at 0 maps cleanly
    assert_eq!(
        map.norm_char_span_to_orig_char_span((0, 0)).unwrap(),
        (2, 2)
    );

    // Malformed / out-of-bounds spans return Err
    assert!(map.norm_char_span_to_orig_char_span((5, 3)).is_err());
    assert!(map.norm_char_span_to_orig_char_span((0, 100)).is_err());
}

#[test]
fn clean_text_preserves_mixed_unicode_greek_and_superscripts() {
    let text = "🚀 5.5×10⁻³ µm/s² – John's 2 Ω";
    let (cleaned, map) = clean_text(text);
    assert_eq!(cleaned, "🚀 5.5x10⁻³ µm/s² - John   2 Ω");
    assert_eq!(map.orig_char_len(), text.chars().count());

    let cands = extract_numeric_candidates(text);
    assert_eq!(cands.len(), 2); // 5.5e-3 and 2 (unit power s² is properly skipped)
    assert!((cands[0].value - 0.0055).abs() < 1e-12);
    assert_eq!(cands[0].surface, "5.5×10⁻³");
    assert!((cands[1].value - 2.0).abs() < 1e-12);
    assert_eq!(cands[1].surface, "2");
}

#[test]
fn numeric_candidate_spans_exclude_trailing_whitespace_and_units() {
    for text in ["5 kg", "5   km", "5\tmetres"] {
        let cands = extract_numeric_candidates(text);
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].span, (0, 1));
        assert_eq!(cands[0].surface, "5");
    }
}

#[test]
fn offset_map_three_stage_compose_preserves_original_spans() {
    let orig = "×10–20";
    let (cleaned, map1) = clean_text(orig);
    assert_eq!(cleaned, "x10-20");

    // Stage 2: delete leading 'x'
    let mut b2 = OffsetMapBuilder::new(&cleaned);
    b2.push_segment(0, 1, "");
    for (idx, ch) in cleaned.chars().enumerate().skip(1) {
        b2.push_unchanged_char(idx, ch);
    }
    let (mid, map2) = b2.finish();
    assert_eq!(mid, "10-20");

    // Stage 3: replace "10-20" with "15.0"
    let mut b3 = OffsetMapBuilder::new(&mid);
    b3.push_segment(0, 5, "15.0");
    let (final_s, map3) = b3.finish();
    assert_eq!(final_s, "15.0");

    let composed = map1.compose(&map2).compose(&map3);
    let span = composed.norm_char_span_to_orig_char_span((0, 4)).unwrap();
    assert_eq!(span, (1, 6));
    assert_eq!(composed.slice_orig(orig, span).unwrap(), "10–20");
}
