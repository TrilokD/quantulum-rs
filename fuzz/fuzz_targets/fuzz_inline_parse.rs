#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{inline_parse, inline_parse_and_expand, inline_parse_and_replace};

fuzz_target!(|data: &str| {
    if data.len() > 4096 {
        return;
    }
    let r1 = inline_parse(data);
    let r2 = inline_parse(data);
    assert_eq!(r1.is_ok(), r2.is_ok());
    if let (Ok(a), Ok(b)) = (r1, r2) {
        assert_eq!(a, b);
    }
    let _ = inline_parse_and_replace(data);
    let _ = inline_parse_and_expand(data);
});
