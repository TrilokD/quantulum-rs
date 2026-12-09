//! `Quantity`, `AnnotatedQuantity`, and `SourceMetadata` data models (e.g. `"42.5 km"`).

use serde::{Deserialize, Serialize};

use crate::unit::Unit;

/// Granular source-text metadata for an [`AnnotatedQuantity`], preserving original
/// numeric and unit fragments using half-open Unicode code-point (`char`) spans.
///
/// For single contiguous fragments, only [`raw_unit`](Self::raw_unit),
/// [`numeric_surface`](Self::numeric_surface), [`numeric_span`](Self::numeric_span),
/// and [`unit_span`](Self::unit_span) are populated, avoiding redundant `String` or
/// `Vec` allocations. Multi-component vectors (`numeric_spans`, `numeric_surfaces`,
/// `unit_spans`, `raw_units`) are populated only when fragments are non-contiguous or
/// repeated (e.g. `"between 1 and 2 million dollars"`, `"2in-100in"`, `"$5/kg"`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceMetadata {
    /// Raw unit text as it appeared in the original input (`None` for dimensionless,
    /// synthetic, or non-contiguous unit fragments).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_unit: Option<String>,
    /// Raw numeric surface as it appeared in the original input (`None` when numeric
    /// fragments are non-contiguous, such as in multi-part ranges).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric_surface: Option<String>,
    /// Half-open `[start, end)` Unicode code-point span of the contiguous numeric fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric_span: Option<(usize, usize)>,
    /// Half-open `[start, end)` Unicode code-point span of the contiguous unit fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_span: Option<(usize, usize)>,
    /// Multi-part numeric component spans in the original input (empty when single/contiguous).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numeric_spans: Vec<(usize, usize)>,
    /// Multi-part numeric component surfaces corresponding 1-to-1 with [`Self::numeric_spans`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numeric_surfaces: Vec<String>,
    /// Multi-part unit component spans in the original input (empty when single/contiguous).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unit_spans: Vec<(usize, usize)>,
    /// Multi-part unit component surfaces corresponding 1-to-1 with [`Self::unit_spans`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_units: Vec<String>,
    /// `true` when the unit was inherited from a coordinated quantity (e.g. `"10"` in `"10 and 20 kg"`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unit_inherited: bool,
    /// `true` when the unit was synthesized by a modifier rule (e.g. `"absolute 20"` -> kelvin).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unit_synthetic: bool,
}

impl SourceMetadata {
    /// Returns all numeric `(span, surface)` components (either the single contiguous
    /// component or the multi-part component list).
    #[must_use]
    pub fn numeric_components(&self) -> Vec<((usize, usize), &str)> {
        if !self.numeric_spans.is_empty() {
            self.numeric_spans
                .iter()
                .copied()
                .zip(self.numeric_surfaces.iter().map(String::as_str))
                .collect()
        } else if let (Some(sp), Some(surf)) = (self.numeric_span, self.numeric_surface.as_deref())
        {
            vec![(sp, surf)]
        } else {
            Vec::new()
        }
    }

    /// Returns all unit `(span, raw_unit)` components (either the single contiguous
    /// component or the multi-part component list).
    #[must_use]
    pub fn unit_components(&self) -> Vec<((usize, usize), &str)> {
        if !self.unit_spans.is_empty() {
            self.unit_spans
                .iter()
                .copied()
                .zip(self.raw_units.iter().map(String::as_str))
                .collect()
        } else if let (Some(sp), Some(surf)) = (self.unit_span, self.raw_unit.as_deref()) {
            vec![(sp, surf)]
        } else {
            Vec::new()
        }
    }
}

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

/// An opt-in [`Quantity`] paired with granular [`SourceMetadata`], returned by
/// [`crate::parse_with_metadata`] and [`crate::QuantulumParser::parse_with_metadata`].
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotatedQuantity {
    /// Extracted [`Quantity`].
    pub quantity: Quantity,
    /// Granular numeric and unit source-text metadata.
    pub source_metadata: SourceMetadata,
}

impl AnnotatedQuantity {
    /// Creates a new [`AnnotatedQuantity`].
    #[must_use]
    pub fn new(quantity: Quantity, source_metadata: SourceMetadata) -> Self {
        Self {
            quantity,
            source_metadata,
        }
    }

    /// Returns the raw unit text as it appeared in the input, if contiguous and present.
    #[must_use]
    pub fn raw_unit(&self) -> Option<&str> {
        self.source_metadata.raw_unit.as_deref()
    }

    /// Returns the raw numeric surface as it appeared in the input, if contiguous and present.
    #[must_use]
    pub fn numeric_surface(&self) -> Option<&str> {
        self.source_metadata.numeric_surface.as_deref()
    }

    /// Returns the half-open Unicode code-point span of the contiguous numeric fragment, if any.
    #[must_use]
    pub fn numeric_span(&self) -> Option<(usize, usize)> {
        self.source_metadata.numeric_span
    }

    /// Returns the half-open Unicode code-point span of the contiguous unit fragment, if any.
    #[must_use]
    pub fn unit_span(&self) -> Option<(usize, usize)> {
        self.source_metadata.unit_span
    }

    /// Returns a reference to the underlying [`SourceMetadata`].
    #[must_use]
    pub fn source_metadata(&self) -> &SourceMetadata {
        &self.source_metadata
    }

    /// Consumes this [`AnnotatedQuantity`] and returns the inner [`Quantity`].
    #[must_use]
    pub fn into_quantity(self) -> Quantity {
        self.quantity
    }
}
