#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{parse, slice_char_span};

fuzz_target!(|data: &str| {
    if data.len() > 8192 {
        return;
    }
    if let Ok(qs) = parse(data) {
        let char_len = data.chars().count();
        let mut prev_end = 0usize;
        for q in &qs {
            assert!(q.value.is_finite(), "non-finite value: {:?}", q.value);
            if let Some(u) = q.uncertainty {
                assert!(u.is_finite(), "non-finite uncertainty: {:?}", u);
            }
            if let Some((s, e)) = q.span {
                assert!(s <= e && e <= char_len, "invalid span ({s}, {e}) for len {char_len}");
                assert!(s >= prev_end, "overlapping spans: prev_end={prev_end}, next_start={s}");
                prev_end = e;
                let _ = slice_char_span(data, (s, e)).expect("valid UTF-8 char span slice");
            }
        }
        let qs2 = parse(data).expect("deterministic re-parse");
        assert_eq!(qs, qs2);
    }
});
