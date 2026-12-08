//! Dimensional representation and canonical key helpers.

use serde::{Deserialize, Serialize};

/// A single dimensional component of a [`crate::Unit`] or [`crate::Entity`].
///
/// Mirrors upstream dictionary entries `{"base": ..., "power": ..., ("surface": ...)}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dimension {
    /// Base unit name (for units) or base entity name (for entities).
    pub base: String,
    /// Exponent power for this dimension (e.g., `2` for squared, `-1` for per).
    pub power: i64,
    /// Optional matched surface text when extracted from input text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
}

impl Dimension {
    /// Creates a new [`Dimension`] without a surface string.
    #[must_use]
    pub fn new(base: impl Into<String>, power: i64) -> Self {
        Self {
            base: base.into(),
            power,
            surface: None,
        }
    }

    /// Creates a new [`Dimension`] with an associated surface string.
    #[must_use]
    pub fn with_surface(base: impl Into<String>, power: i64, surface: impl Into<String>) -> Self {
        Self {
            base: base.into(),
            power,
            surface: Some(surface.into()),
        }
    }
}

/// Canonical ordered key for indexing derived units and entities by dimensionality.
///
/// Mirrors `quantulum3.load.get_key_from_dimensions`, preserving `(base, power)` pairs.
pub type DimensionKey = Vec<(String, i64)>;

/// Converts a slice of [`Dimension`]s into a [`DimensionKey`].
#[must_use]
pub fn key_from_dimensions(dimensions: &[Dimension]) -> DimensionKey {
    dimensions
        .iter()
        .map(|d| (d.base.clone(), d.power))
        .collect()
}
