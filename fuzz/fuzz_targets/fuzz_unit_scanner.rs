#![no_main]

use std::sync::LazyLock;

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use quantulum_rs::{
    MAX_COMPOUND_UNITS, MAX_EXPONENT_DENOM, MAX_UNIT_POWER, Registry, UnitScanner,
};

static REG_AND_SCANNER: LazyLock<(std::sync::Arc<Registry>, UnitScanner)> = LazyLock::new(|| {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);
    (reg, scanner)
});

#[derive(Arbitrary, Debug)]
struct ScanInput {
    text: String,
    start_idx: u16,
    end_idx: u16,
}

fuzz_target!(|input: ScanInput| {
    if input.text.len() > 2048 {
        return;
    }
    let boundaries: Vec<usize> = input
        .text
        .char_indices()
        .map(|(b, _)| b)
        .chain(std::iter::once(input.text.len()))
        .collect();
    let s = boundaries[(input.start_idx as usize) % boundaries.len()];
    let e = boundaries[(input.end_idx as usize) % boundaries.len()];
    let (num_s, num_e) = if s <= e { (s, e) } else { (e, s) };

    let (reg, scanner) = &*REG_AND_SCANNER;
    let res = scanner.scan_after_number(&input.text, num_s, num_e, &reg.units);
    assert!(res.parts.len() <= MAX_COMPOUND_UNITS);
    assert!(res.start_byte <= num_s && res.end_byte >= num_e && res.end_byte <= input.text.len());
    assert!(input.text.is_char_boundary(res.start_byte));
    assert!(input.text.is_char_boundary(res.end_byte));
    for p in &res.parts {
        assert!(p.power.to_f64().abs() <= MAX_UNIT_POWER as f64);
        assert!(p.power.denominator() >= 1 && p.power.denominator() <= MAX_EXPONENT_DENOM);
        assert!(p.byte_span.0 <= p.byte_span.1 && p.byte_span.1 <= input.text.len());
        assert!(input.text.is_char_boundary(p.byte_span.0));
        assert!(input.text.is_char_boundary(p.byte_span.1));
    }
    let res2 = scanner.scan_after_number(&input.text, num_s, num_e, &reg.units);
    assert_eq!(res.start_byte, res2.start_byte);
    assert_eq!(res.end_byte, res2.end_byte);

    let strict = scanner.scan_after_number_with_options(&input.text, num_s, num_e, &reg.units, true);
    assert!(strict.parts.len() <= MAX_COMPOUND_UNITS);
    assert!(strict.start_byte <= num_s && strict.end_byte >= num_e && strict.end_byte <= input.text.len());
    assert!(input.text.is_char_boundary(strict.start_byte));
    assert!(input.text.is_char_boundary(strict.end_byte));
    for p in &strict.parts {
        assert!(p.power.to_f64().abs() <= MAX_UNIT_POWER as f64);
        assert!(p.power.denominator() >= 1 && p.power.denominator() <= MAX_EXPONENT_DENOM);
        assert!(p.byte_span.0 <= p.byte_span.1 && p.byte_span.1 <= input.text.len());
    }
    assert_eq!(res.parts.len(), res2.parts.len());
});
