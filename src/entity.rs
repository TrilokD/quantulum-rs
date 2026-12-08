//! `Entity` data model (e.g. `"length"`, `"mass"`, `"volume"`).

use serde::{Deserialize, Serialize};

use crate::dimension::Dimension;

/// Represents a physical or abstract quantity entity (e.g., `"volume"`, `"currency"`).
///
/// Equality and hashing match upstream `quantulum3.classes.Entity`:
/// two entities are equal if their `name` and `dimensions` match (`uri` is ignored).
#[derive(Debug, Clone, Eq, Serialize, Deserialize)]
pub struct Entity {
    /// Canonical entity name.
    pub name: String,
    /// Dimensional composition in terms of base entities.
    #[serde(default)]
    pub dimensions: Vec<Dimension>,
    /// Optional Wikipedia URI slug (e.g., `"Length"`).
    #[serde(default)]
    pub uri: Option<String>,
}

impl Entity {
    /// Creates a new [`Entity`].
    #[must_use]
    pub fn new(name: impl Into<String>, dimensions: Vec<Dimension>, uri: Option<String>) -> Self {
        Self {
            name: name.into(),
            dimensions,
            uri,
        }
    }
}

impl PartialEq for Entity {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.dimensions == other.dimensions
    }
}

impl std::hash::Hash for Entity {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.dimensions.hash(state);
    }
}
