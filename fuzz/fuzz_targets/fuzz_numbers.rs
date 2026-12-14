#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{SourceMetadata, extract_numeric_candidates, slice_char_span};

fuzz_target!(|data: &str| {
    if data.len() > 8192 {
        return;
    }
    let cands = extract_numeric_candidates(data);
    let char_len = data.chars().count();
    for c in &cands {
        assert!(c.value.is_finite(), "non-finite value: {:?}", c.value);
        if let Some(u) = c.uncertainty {
            assert!(u.is_finite(), "non-finite uncertainty: {:?}", u);
        }
        assert!(c.span.0 <= c.span.1 && c.span.1 <= char_len);
        let sliced = slice_char_span(data, c.span).expect("valid UTF-8 span");
        assert_eq!(sliced, c.surface);
        let meta = SourceMetadata {
            numeric_surface: Some(c.surface.clone()),
            ..Default::default()
        };
        if let Some(sd) = meta.significant_digits() {
            assert!(sd >= 1);
        }
    }
    let cands2 = extract_numeric_candidates(data);
    assert_eq!(cands, cands2);
});
