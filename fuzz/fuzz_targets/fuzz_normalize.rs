#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{clean_text, slice_char_span};

fuzz_target!(|data: &str| {
    if data.len() > 8192 {
        return;
    }
    let (cleaned, map) = clean_text(data);
    assert_eq!(map.orig_char_len(), data.chars().count());
    let norm_len = cleaned.len();
    if let Ok(span) = map.norm_byte_span_to_orig_char_span((0, norm_len)) {
        assert!(span.0 <= span.1 && span.1 <= map.orig_char_len());
        let _ = slice_char_span(data, span).expect("valid slice");
    }
    let (cleaned2, _) = clean_text(data);
    assert_eq!(cleaned, cleaned2);
});
