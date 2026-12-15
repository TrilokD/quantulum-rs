#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{can_convert, convert_temperature_difference, convert_value};

fuzz_target!(|data: (f64, &str, &str)| {
    let (value, from, to) = data;
    if from.len() > 128 || to.len() > 128 {
        return;
    }

    let can = can_convert(from, to);
    match convert_value(value, from, to) {
        Ok(out) => {
            assert!(out.is_finite());
            if value.is_finite() && from == to && value.abs() < 1e100 {
                assert!((out - value).abs() <= 1e-6 * value.abs().max(1.0));
            }
            assert!(can || from == to);
        }
        Err(_) => {}
    }

    if let Ok(dt) = convert_temperature_difference(value, from, to) {
        assert!(dt.is_finite());
    }
});
