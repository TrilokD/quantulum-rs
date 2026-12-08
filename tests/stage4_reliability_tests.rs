//! Stage 4 reliability, MAX_UNIT_POWER=12 boundary, and adversarial stress tests.

use std::time::Instant;

use quantulum_rs::{MAX_UNIT_POWER, Registry, UnitScanner, parse_candidates};

#[test]
fn max_unit_power_12_and_malformed_powers() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    let max_ok = format!("5 m^{MAX_UNIT_POWER}");
    let res_ok = parse_candidates(&max_ok, &reg, &scanner, None).unwrap();
    assert_eq!(res_ok.len(), 1);
    assert_eq!(res_ok[0].dimensions[0].power, MAX_UNIT_POWER);

    let over_max = format!("5 m^{}", MAX_UNIT_POWER + 1);
    let res_over = parse_candidates(&over_max, &reg, &scanner, None).unwrap();
    // Exponent > MAX_UNIT_POWER is not consumed as a unit power; "m" stays power 1
    assert_eq!(res_over[0].dimensions[0].power, 1);

    let neg_over = format!("5 m^-{}", MAX_UNIT_POWER + 1);
    let res_neg = parse_candidates(&neg_over, &reg, &scanner, None).unwrap();
    assert_eq!(res_neg[0].dimensions[0].power, 1);
}

#[test]
fn stage4_adversarial_stress_and_resource_safety() {
    let reg = Registry::shared_en_us().unwrap();
    let scanner = UnitScanner::from_registry(&reg.units);

    let consecutive_nums = "10 ".repeat(2_000);
    let repeated_ranges = format!("{}6 kg", "5 to ".repeat(500));
    let long_conjunctions = format!("{}4 kg", "1 and 2 or 3 but ".repeat(200));
    let malformed_accounting = "((($99.99 ($abc) ($ )";
    let extreme_suffix = "1e305T";
    let repeated_uncert = "5 ± ± ± 0.5 kg";
    let large_mixed = "Item 42 costs ($12.50) and weighs between 5 and 6 kg, 1990s. ".repeat(250);

    let t0 = Instant::now();
    for (label, input) in [
        ("consecutive_nums", consecutive_nums.as_str()),
        ("repeated_ranges", repeated_ranges.as_str()),
        ("long_conjunctions", long_conjunctions.as_str()),
        ("malformed_accounting", malformed_accounting),
        ("extreme_suffix", extreme_suffix),
        ("repeated_uncert", repeated_uncert),
        ("large_mixed", large_mixed.as_str()),
    ] {
        let res = parse_candidates(input, &reg, &scanner, None)
            .unwrap_or_else(|e| panic!("{label} failed: {e}"));
        for m in &res {
            assert!(m.value.is_finite(), "non-finite value in {label}");
            if let Some(u) = m.uncertainty {
                assert!(u.is_finite(), "non-finite uncert in {label}");
            }
        }
        // Ensure non-overlapping forward-progress spans
        for pair in res.windows(2) {
            assert!(
                pair[0].span.1 <= pair[1].span.0,
                "overlapping spans in {label}: {:?} vs {:?}",
                pair[0].span,
                pair[1].span
            );
        }
    }
    let elapsed = t0.elapsed();
    assert!(
        elapsed.as_secs_f64() < 10.0,
        "stress suite took too long: {elapsed:?}"
    );
}
