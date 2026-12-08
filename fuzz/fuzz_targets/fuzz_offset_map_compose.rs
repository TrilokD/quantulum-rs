#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use quantulum_rs::OffsetMapBuilder;

#[derive(Arbitrary, Debug)]
struct SegmentOp {
    take_unchanged: u8,
    replace_orig_len: u8,
    replacement: String,
}

#[derive(Arbitrary, Debug)]
struct ComposeInput {
    base: String,
    stage1: Vec<SegmentOp>,
    stage2: Vec<SegmentOp>,
    query_a: u16,
    query_b: u16,
}

fn build_stage(src: &str, ops: &[SegmentOp]) -> (String, quantulum_rs::OffsetMap) {
    let chars: Vec<char> = src.chars().collect();
    let mut b = OffsetMapBuilder::new(src);
    let mut idx = 0usize;
    for op in ops.iter().take(32) {
        let keep = (op.take_unchanged as usize).min(chars.len() - idx);
        for &c in &chars[idx..idx + keep] {
            b.push_unchanged_char(idx, c);
            idx += 1;
        }
        if idx < chars.len() && op.replace_orig_len > 0 {
            let rep_len = ((op.replace_orig_len as usize) % (chars.len() - idx + 1)).max(1);
            let repl: String = op.replacement.chars().take(8).collect();
            b.push_segment(idx, idx + rep_len, &repl);
            idx += rep_len;
        }
    }
    while idx < chars.len() {
        b.push_unchanged_char(idx, chars[idx]);
        idx += 1;
    }
    b.finish()
}

fuzz_target!(|input: ComposeInput| {
    if input.base.len() > 1024 {
        return;
    }
    let (s1, m1) = build_stage(&input.base, &input.stage1);
    let (s2, m2) = build_stage(&s1, &input.stage2);
    let composed = m1.compose(&m2);
    assert_eq!(composed.orig_char_len(), input.base.chars().count());
    assert_eq!(composed.norm_char_len(), s2.chars().count());

    let boundaries: Vec<usize> = s2.char_indices().map(|(b, _)| b).chain(std::iter::once(s2.len())).collect();
    let a = boundaries[(input.query_a as usize) % boundaries.len()];
    let b = boundaries[(input.query_b as usize) % boundaries.len()];
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if let Ok((os, oe)) = composed.norm_byte_span_to_orig_char_span((lo, hi)) {
        assert!(os <= oe && oe <= input.base.chars().count());
        let _ = composed.slice_orig(&input.base, (os, oe)).expect("valid composed orig slice");
    }
});
