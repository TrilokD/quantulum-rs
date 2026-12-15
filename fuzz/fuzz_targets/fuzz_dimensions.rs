#![no_main]

use std::sync::LazyLock;

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use quantulum_rs::{
    Dimension, MAX_EXPONENT_DENOM, RationalPower, Registry, canonicalize_dimensions,
    get_entity_candidates_from_dimensions, reconcile_unit_from_dimensions,
};

static REG: LazyLock<std::sync::Arc<Registry>> =
    LazyLock::new(|| Registry::shared_en_us().unwrap());

#[derive(Arbitrary, Debug)]
struct RawDim {
    base_choice: u8,
    custom_base: String,
    num: i64,
    den: i64,
    surface: Option<String>,
}

const KNOWN_BASES: &[&str] = &[
    "metre",
    "second",
    "kilogram",
    "ampere",
    "kelvin",
    "watt",
    "hour",
    "volt",
    "newton",
    "joule",
    "length",
    "time",
    "mass",
    "energy",
    "power",
    "force",
    "dimensionless",
];

fuzz_target!(|raw_dims: Vec<RawDim>| {
    if raw_dims.len() > 16 {
        return;
    }
    let dims: Vec<Dimension> = raw_dims
        .into_iter()
        .map(|d| {
            let base = if d.base_choice % 4 != 0 {
                KNOWN_BASES[(d.base_choice as usize) % KNOWN_BASES.len()].to_string()
            } else {
                d.custom_base.chars().take(24).collect()
            };
            let power = RationalPower::new(d.num, d.den)
                .unwrap_or_else(|| RationalPower::from_int(d.num));
            assert!(power.denominator() >= 1);
            if RationalPower::new(d.num, d.den).is_some() {
                assert!(power.denominator() <= MAX_EXPONENT_DENOM);
                if let Some(neg) = power.checked_neg() {
                    assert_eq!(power.checked_add(neg), Some(RationalPower::ZERO));
                }
            }
            Dimension {
                base,
                power,
                surface: d.surface.map(|s| s.chars().take(16).collect()),
            }
        })
        .collect();

    if let Ok(canon) = canonicalize_dimensions(&dims) {
        let ents1 = get_entity_candidates_from_dimensions(&canon, &REG);
        let ents2 = get_entity_candidates_from_dimensions(&canon, &REG);
        assert!(!ents1.is_empty());
        assert_eq!(ents1, ents2);
    }
    if let Ok(rec) = reconcile_unit_from_dimensions(&dims, &REG) {
        assert!(!rec.units.is_empty());
        assert!(!rec.entities.is_empty());
    }
});
