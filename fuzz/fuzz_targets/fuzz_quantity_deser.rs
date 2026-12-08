#![no_main]

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{QuantulumError, Quantity};

fuzz_target!(|data: &str| {
    if data.len() > 8192 {
        return;
    }
    if let Ok(q) = Quantity::from_json(data) {
        if q.value.is_finite() && q.uncertainty.is_none_or(f64::is_finite) {
            let s1 = q.to_json(true, true).expect("finite quantity serializes");
            let s2 = q.to_json(false, false).expect("finite simplified serializes");
            assert!(!s1.is_empty() && !s2.is_empty());
        } else {
            let err = q.to_json(true, true).unwrap_err();
            assert!(matches!(err, QuantulumError::NonFiniteFloat { .. }));
        }
    }
});
