#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use quantulum_rs::{Dimension, Entity, Quantity, Unit, number_to_words_en};

#[derive(Arbitrary, Debug)]
struct SpokenInput {
    value: f64,
    uncertainty: Option<f64>,
    unit_name: String,
    dims: Vec<(String, i64)>,
}

fuzz_target!(|input: SpokenInput| {
    let _ = number_to_words_en(input.value);
    let mut unit = Unit::new(
        input.unit_name.chars().take(24).collect::<String>(),
        Entity::new("length", vec![], None),
    );
    unit.dimensions = input
        .dims
        .into_iter()
        .take(4)
        .map(|(b, p)| Dimension::new(b.chars().take(16).collect::<String>(), p.clamp(-12, 12)))
        .collect();
    let q = Quantity {
        value: input.value,
        unit,
        surface: None,
        span: None,
        uncertainty: input.uncertainty,
        lang: "en_US".to_string(),
    };
    let s1 = q.to_spoken();
    let s2 = q.to_spoken();
    assert_eq!(s1, s2);
    assert!(s1.len() < 65536);
});
