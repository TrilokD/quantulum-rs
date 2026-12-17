//! `quantulum_rs` — Unofficial, compatibility-first native Rust port of Python `quantulum3` (`0.11.0`).
//!
//! Provides the full pure-Rust extraction and disambiguation pipeline: immutable thread-safe
//! `en_US` registries, O(n) Unicode normalization (`OffsetMap`), numeric/spellout extraction,
//! Trie-based compound unit scanning, dimensional reconciliation, post-processing and range
//! reconciliation, deterministic `HeuristicDisambiguator`, English spoken expansion, inline
//! annotation/replacement, and JSON serialization.

#![forbid(unsafe_code)]

pub(crate) mod convert;
pub mod dimension;
pub mod disambiguate;
pub mod entity;
pub mod error;
pub mod lang;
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
pub mod structured;
pub mod unit;
pub mod unit_scanner;

pub use convert::{
    ConversionError, UnitConverter, can_convert, convert_quantity, convert_temperature_difference,
    convert_value,
};
pub use dimension::{
    Dimension, DimensionKey, MAX_EXPONENT_DENOM, MAX_EXPONENT_NUM, RationalPower,
    key_from_dimensions,
};
pub use disambiguate::{
    ContextDataset, ContextDatasetLimits, DisambiguationCandidateScore, DisambiguationDiagnostic,
    DocumentTokens, HeuristicDisambiguator, UnitPreferenceLimits, UnitPreferences,
};
pub use entity::Entity;
pub use error::QuantulumError;
pub use lang::{
    DecimalSeparator, GroupingSeparator, InflectionMode, LanguagePack, LanguagePackBuilder,
    LocaleFormat, SUPPORTED_LANGUAGES, supported_languages, validate_language_id,
};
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
    inline_parse_and_replace, parse, parse_structured, parse_structured_for_language,
    parse_with_diagnostics, parse_with_diagnostics_for_language, parse_with_language,
    parse_with_metadata, parse_with_metadata_for_language,
};
pub use postprocess::{
    CommonWords, CommonWordsLimits, parse_candidates, postprocess_measurements,
    reconcile_consecutive_quantities,
};
pub use quantity::{AnnotatedQuantity, Quantity, SourceMetadata};
pub use registry::{
    BINARY_PREFIXES, EntityRegistry, METRIC_PREFIXES, Registry, RegistryBuilder, RegistryLimits,
    SI_PREFIXES, UnitRegistry, pluralize_en_us, pluralize_es_es,
};
pub use span::{byte_span_to_char_span, char_span_to_byte_span, slice_char_span};
pub use speak::number_to_words_en;
pub use structured::{
    BareUnit, CountedEntity, DimensionAxis, EquivalentRange, GeometricDimension,
    MAX_GEOMETRIC_AXES, PrecedingUnit, PrecedingUnitKind, RangeEndpoint, StructuredExtraction,
    VaguePrecision, VagueQuantity,
};
pub use unit::Unit;
pub use unit_scanner::{
    MAX_COMPOUND_UNITS, MAX_GROUP_DEPTH, MAX_UNIT_POWER, ScannedUnitExpr, ScannedUnitPart,
    UnitScanner,
};
