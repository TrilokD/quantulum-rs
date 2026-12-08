#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{ContextDataset, ContextDatasetLimits};

fuzz_target!(|data: &str| {
    let limits = ContextDatasetLimits {
        max_json_bytes: 4096,
        max_entries: 64,
        max_tokens_per_entry: 64,
    };
    let _ = ContextDataset::from_json_with_limits(data, limits);
});
