//! Internal batch evaluation harness reading `Vec<String>` JSON from stdin and writing
//! parsed `Quantity` arrays as JSON to stdout for differential evaluation scripts.

use std::io::{self, Read};

use quantulum_rs::{Quantity, QuantulumError, parse};
use serde::Serialize;

#[derive(Serialize)]
struct EvalQuantity<'a> {
    value: f64,
    unit: &'a str,
    entity: &'a str,
    surface: Option<&'a str>,
    span: Option<(usize, usize)>,
    uncertainty: Option<f64>,
}

fn convert(q: &Quantity) -> EvalQuantity<'_> {
    EvalQuantity {
        value: q.value,
        unit: &q.unit.name,
        entity: &q.unit.entity.name,
        surface: q.surface.as_deref(),
        span: q.span,
        uncertainty: q.uncertainty,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut buf = String::new();
    io::stdin().read_to_string(&mut buf)?;
    let texts: Vec<String> = serde_json::from_str(&buf)?;
    let mut results = Vec::with_capacity(texts.len());
    for text in &texts {
        let parsed: Vec<Quantity> = match parse(text) {
            Ok(v) => v,
            Err(QuantulumError::NonFiniteFloat { .. }) => Vec::new(),
            Err(e) => return Err(Box::new(e)),
        };
        let mapped: Vec<EvalQuantity<'_>> = parsed.iter().map(convert).collect();
        let json_val = serde_json::to_value(&mapped)?;
        results.push(json_val);
    }
    serde_json::to_writer(io::stdout(), &results)?;
    Ok(())
}
