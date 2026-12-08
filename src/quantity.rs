//! `Quantity` data model (e.g. `"42.5 km"`).

use crate::unit::Unit;

/// Represents an extracted measurement quantity.
///
/// Mirrors `quantulum3.classes.Quantity`.
///
/// # Equality and Hashing
/// Because `value` and `uncertainty` are `f64` (IEEE 754 floating-point), `Quantity`
/// implements [`PartialEq`] (matching upstream `Quantity.__eq__`, which compares
/// `value`, `unit`, `surface`, `span`, and `uncertainty`, ignoring `lang`) and
/// intentionally does **not** implement [`Eq`] or [`std::hash::Hash`].
#[derive(Debug, Clone)]
pub struct Quantity {
    /// Numeric value of the quantity.
    pub value: f64,
    /// Unit of the quantity.
    pub unit: Unit,
    /// Original matched surface substring in the input text.
    pub surface: Option<String>,
    /// Half-open `[start, end)` **Unicode code-point** span in the original text.
    pub span: Option<(usize, usize)>,
    /// Optional uncertainty (e.g., `0.5` for `"5 +/- 0.5 kg"` or `"1-2 kg"`).
    pub uncertainty: Option<f64>,
    /// Language code (default `"en_US"`).
    pub lang: String,
}

impl Quantity {
    /// Creates a new [`Quantity`] with `"en_US"` as the default language.
    #[must_use]
    pub fn new(value: f64, unit: Unit) -> Self {
        Self {
            value,
            unit,
            surface: None,
            span: None,
            uncertainty: None,
            lang: "en_US".to_string(),
        }
    }

    /// Returns a cloned [`Quantity`] with optional field overrides, mirroring `Quantity.with_vals`.
    #[must_use]
    pub fn with_vals(
        &self,
        value: Option<f64>,
        unit: Option<Unit>,
        surface: Option<String>,
        span: Option<(usize, usize)>,
        uncertainty: Option<f64>,
        lang: Option<String>,
    ) -> Self {
        Self {
            value: value.unwrap_or(self.value),
            unit: unit.unwrap_or_else(|| self.unit.clone()),
            surface: surface.or_else(|| self.surface.clone()),
            span: span.or(self.span),
            uncertainty: uncertainty.or(self.uncertainty),
            lang: lang.unwrap_or_else(|| self.lang.clone()),
        }
    }
}

impl PartialEq for Quantity {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
            && self.unit == other.unit
            && self.surface == other.surface
            && self.span == other.span
            && self.uncertainty == other.uncertainty
    }
}
