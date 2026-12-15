//! Typed error definitions for `quantulum_rs`.

use thiserror::Error;

/// Errors returned by `quantulum_rs` registry loading, span conversion, and serialization.
#[derive(Debug, Error)]
pub enum QuantulumError {
    /// Failed to parse or serialize JSON data.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// I/O error while reading external registry or fixture files.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Duplicate entity name encountered in a single registry layer.
    #[error("duplicate entity definition: {0}")]
    DuplicateEntity(String),

    /// Duplicate unit name encountered during loading.
    #[error("duplicate unit definition: {0}")]
    DuplicateUnit(String),

    /// A unit references an entity that is not present in the entity registry.
    #[error("unit '{unit}' references unknown entity '{entity}'")]
    UnknownEntity { unit: String, entity: String },

    /// A dimension entry references an unknown base unit or base entity.
    #[error("{context} references unknown dimension base '{base}'")]
    UnknownDimensionBase { context: String, base: String },

    /// A unit specifies an unsupported metric/binary prefix.
    #[error("unit '{unit}' specifies unsupported prefix '{prefix}'")]
    UnsupportedPrefix { unit: String, prefix: String },

    /// Upstream forbids prefix expansion on units with more than one dimension.
    #[error("prefixing is not supported for multiple dimensions in unit '{unit}'")]
    PrefixWithMultipleDimensions { unit: String },

    /// A unit or entity definition is missing a required field.
    #[error("{kind} '{name}' is missing required field '{field}'")]
    MissingRequiredField {
        kind: &'static str,
        name: String,
        field: &'static str,
    },

    /// A dimension power is non-integer or non-finite.
    #[error("{context} has invalid dimension power: {power}")]
    InvalidDimensionPower { context: String, power: f64 },

    /// A span is out of bounds, inverted (`start > end`), or not on UTF-8 char boundaries.
    #[error("invalid span ({start}, {end}) for text of length {len}: {reason}")]
    InvalidSpan {
        start: usize,
        end: usize,
        len: usize,
        reason: &'static str,
    },

    /// Non-finite floating-point value cannot be represented in standard JSON (RFC 8259).
    #[error("non-finite float in field '{field}': {value}")]
    NonFiniteFloat { field: &'static str, value: f64 },

    /// Requested language is not supported.
    #[error("unsupported language: {0}")]
    UnsupportedLanguage(String),

    /// Cyclic dimension dependency detected in entity or unit definitions.
    #[error("cyclic dimension dependency in {context}: {}", cycle.join(" -> "))]
    CyclicDimension { context: String, cycle: Vec<String> },

    /// Dimension graph traversal exceeded the configured maximum depth.
    #[error("dimension graph depth exceeded limit {max_depth} at {context}")]
    DimensionDepthExceeded { context: String, max_depth: usize },

    /// External registry definition exceeded a configured resource limit.
    #[error("registry resource limit exceeded for {kind}: {actual} > {limit}")]
    ResourceLimitExceeded {
        kind: &'static str,
        limit: usize,
        actual: usize,
    },

    /// Failed to initialize the shared default registry.
    #[error("registry initialization failed: {0}")]
    RegistryInit(String),

    /// A unit preference entry references a unit name absent from the active registry.
    #[error("unknown preferred unit '{unit}' in active registry")]
    UnknownPreferredUnit { unit: String },

    /// A unit preference entry is malformed (e.g. empty surface key or empty unit name).
    #[error("invalid unit preference configuration: {reason}")]
    InvalidUnitPreference { reason: &'static str },

    /// Locale numeric formatting configuration is invalid or ambiguous.
    #[error("invalid locale format: {reason}")]
    InvalidLocaleFormat { reason: &'static str },

    /// Language pack configuration is invalid.
    #[error("invalid language configuration: {reason}")]
    InvalidLanguageConfig { reason: &'static str },
}
