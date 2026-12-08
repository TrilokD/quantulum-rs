//! `Unit` data model (e.g. `"kilometre"`, `"gallon"`, `"dollar"`).

use serde::{Deserialize, Serialize};

use crate::dimension::Dimension;
use crate::entity::Entity;

/// Represents a unit of measurement or currency.
///
/// Equality matches upstream `quantulum3.classes.Unit.__eq__` semantics:
/// `name`, `entity`, and `(base, power)` pairs of `dimensions` are compared
/// (`surfaces`, `symbols`, `uri`, `currency_code`, `original_dimensions`, and `lang` are ignored).
/// Unlike Python's `zip()`, Rust also requires `dimensions.len()` to match so `PartialEq`
/// remains symmetric and transitive.
#[derive(Debug, Clone, Eq, Serialize, Deserialize)]
pub struct Unit {
    /// Canonical unit name (e.g., `"kilometre"`).
    pub name: String,
    /// Associated [`Entity`] (e.g., `"length"`).
    pub entity: Entity,
    /// Known surface forms (e.g., `["kilometre", "kilometer"]`).
    #[serde(default)]
    pub surfaces: Vec<String>,
    /// Optional Wikipedia URI slug.
    #[serde(default)]
    pub uri: Option<String>,
    /// Known symbol forms (e.g., `["km"]`).
    #[serde(default)]
    pub symbols: Vec<String>,
    /// Dimensional composition in terms of base units.
    #[serde(default)]
    pub dimensions: Vec<Dimension>,
    /// ISO 4217 currency code if this unit is a currency.
    #[serde(default)]
    pub currency_code: Option<String>,
    /// Untampered dimensions parsed from input text, if any.
    #[serde(default)]
    pub original_dimensions: Option<Vec<Dimension>>,
    /// Language code (default `"en_US"`).
    #[serde(default = "default_lang")]
    pub lang: String,
}

fn default_lang() -> String {
    "en_US".to_string()
}

impl Unit {
    /// Creates a new [`Unit`] with `"en_US"` as the default language.
    #[must_use]
    pub fn new(name: impl Into<String>, entity: Entity) -> Self {
        Self {
            name: name.into(),
            entity,
            surfaces: Vec::new(),
            uri: None,
            symbols: Vec::new(),
            dimensions: Vec::new(),
            currency_code: None,
            original_dimensions: None,
            lang: default_lang(),
        }
    }
}

impl PartialEq for Unit {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.entity == other.entity
            && self.dimensions.len() == other.dimensions.len()
            && self
                .dimensions
                .iter()
                .zip(other.dimensions.iter())
                .all(|(d1, d2)| d1.base == d2.base && d1.power == d2.power)
    }
}

impl std::hash::Hash for Unit {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.entity.hash(state);
        self.dimensions.len().hash(state);
        for d in &self.dimensions {
            d.base.hash(state);
            d.power.hash(state);
        }
    }
}
