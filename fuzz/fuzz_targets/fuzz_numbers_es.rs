#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{LocaleFormat, parse_with_language, slice_char_span};

fuzz_target!(|data: &str| {
    if data.len() > 4096 {
        return;
    }
    let es_locale = LocaleFormat::es_es();
    if let Some(v) = es_locale.parse_number_str(data) {
        assert!(v.is_finite(), "non-finite es_ES number: {v:?}");
    }
    // Exercise Spanish spelled-out & locale-normalized numeric extraction + span integrity
    if let Ok(qs) = parse_with_language(data, "es_ES") {
        let char_len = data.chars().count();
        for q in &qs {
            assert!(q.value.is_finite(), "non-finite value: {:?}", q.value);
            if let Some(u) = q.uncertainty {
                assert!(u.is_finite(), "non-finite uncertainty: {:?}", u);
            }
            if let Some((s, e)) = q.span {
                assert!(s <= e && e <= char_len);
                let sliced = slice_char_span(data, (s, e)).expect("valid UTF-8 char span");
                assert_eq!(q.surface.as_deref(), Some(sliced));
            }
        }
        let qs2 = parse_with_language(data, "es_ES").expect("deterministic es_ES re-parse");
        assert_eq!(qs, qs2);
    }
});
