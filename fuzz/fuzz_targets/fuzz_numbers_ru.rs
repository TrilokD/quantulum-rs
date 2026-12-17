#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{LocaleFormat, parse_with_language, slice_char_span};

fuzz_target!(|data: &str| {
    if data.len() > 4096 {
        return;
    }
    let ru_locale = LocaleFormat::ru_ru();
    if let Some(v) = ru_locale.parse_number_str(data) {
        assert!(v.is_finite(), "non-finite ru_RU number: {v:?}");
    }
    if let Ok(qs) = parse_with_language(data, "ru_RU") {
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
        let qs2 = parse_with_language(data, "ru_RU").expect("deterministic ru_RU re-parse");
        assert_eq!(qs, qs2);
    }
});
