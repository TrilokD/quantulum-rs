//! `quantulum_rs` — Unofficial, compatibility-first native Rust port of Python `quantulum3`.
//!
//! Stage 1 provides the core data model, immutable thread-safe `en_US` unit and entity
//! registries, JSON serialization, and Unicode code-point span conversion utilities.

#![forbid(unsafe_code)]

pub mod dimension;
pub mod disambiguate;
pub mod entity;
pub mod error;
pub mod measurement;
pub mod normalize;
pub mod numbers;
pub mod parser;
pub mod postprocess;
pub mod quantity;
pub mod registry;
pub mod serialization;
pub mod span;
pub mod speak;
pub mod unit;
pub mod unit_scanner;

pub use dimension::{Dimension, DimensionKey, key_from_dimensions};
pub use disambiguate::{
    ContextDataset, ContextDatasetLimits, DocumentTokens, HeuristicDisambiguator,
};
pub use entity::Entity;
pub use error::QuantulumError;
pub use measurement::{
    Disambiguator, MeasurementCandidate, ReconciledUnit, build_unit_name, canonicalize_dimensions,
    extract_measurements, extract_measurements_with_scanner, get_entity_candidates_from_dimensions,
    reconcile_unit_from_dimensions,
};
pub use normalize::{OffsetMap, OffsetMapBuilder, clean_text};
pub use numbers::{
    NumericCandidate, SpelloutReplacement, extract_numeric_candidates, extract_spellout_values,
    substitute_values,
};
pub use parser::{
    QuantulumParser, QuantulumParserBuilder, inline_parse, inline_parse_and_expand,
    inline_parse_and_replace, parse,
};
pub use postprocess::{
    CommonWords, CommonWordsLimits, parse_candidates, postprocess_measurements,
    reconcile_consecutive_quantities,
};
pub use quantity::Quantity;
pub use registry::{
    EntityRegistry, METRIC_PREFIXES, Registry, RegistryBuilder, RegistryLimits, UnitRegistry,
    pluralize_en_us,
};
pub use span::{byte_span_to_char_span, char_span_to_byte_span, slice_char_span};
pub use speak::number_to_words_en;
pub use unit::Unit;
pub use unit_scanner::{
    MAX_COMPOUND_UNITS, MAX_UNIT_POWER, ScannedUnitExpr, ScannedUnitPart, UnitScanner,
};
