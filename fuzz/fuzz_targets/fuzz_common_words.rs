#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{CommonWords, CommonWordsLimits};

fuzz_target!(|data: &str| {
    let limits = CommonWordsLimits {
        max_bytes: 4096,
        max_words: 256,
    };
    if let Ok(cw) = CommonWords::from_txt_with_limits(data, limits) {
        for word in data.lines().take(8) {
            let _ = cw.contains(word);
        }
    }
});
