//! JSON serialization and deserialization matching upstream `quantulum3.classes.JSONMIxin`.
//!
//! # Floating-Point Non-Finite Values
//! `serde_json` follows RFC 8259 and rejects `NaN`, `f64::INFINITY`, and `f64::NEG_INFINITY`
//! with [`QuantulumError::Json`] (unlike Python's `json.dumps`, which emits non-standard
//! `NaN`/`Infinity` tokens by default).

use serde::{Deserialize, Serialize};

use crate::dimension::Dimension;
use crate::entity::Entity;
use crate::error::QuantulumError;
use crate::quantity::{AnnotatedQuantity, Quantity, SourceMetadata};
use crate::unit::Unit;

#[derive(Serialize)]
struct UnitSimplifiedRef<'a> {
    name: &'a str,
    surfaces: &'a [String],
    entity: &'a str,
    uri: &'a Option<String>,
    symbols: &'a [String],
    dimensions: &'a [Dimension],
    original_dimensions: &'a Option<Vec<Dimension>>,
    currency_code: &'a Option<String>,
    lang: &'a str,
}

#[derive(Serialize)]
struct UnitNestedRef<'a> {
    name: &'a str,
    surfaces: &'a [String],
    entity: &'a Entity,
    uri: &'a Option<String>,
    symbols: &'a [String],
    dimensions: &'a [Dimension],
    original_dimensions: &'a Option<Vec<Dimension>>,
    currency_code: &'a Option<String>,
    lang: &'a str,
}

#[derive(Serialize)]
struct QuantitySimplifiedRef<'a> {
    value: f64,
    unit: &'a str,
    entity: &'a str,
    surface: &'a Option<String>,
    span: Option<(usize, usize)>,
    uncertainty: Option<f64>,
    lang: &'a str,
}

#[derive(Serialize)]
struct QuantityNestedRef<'a, U: Serialize> {
    value: f64,
    unit: U,
    entity: &'a str,
    surface: &'a Option<String>,
    span: Option<(usize, usize)>,
    uncertainty: Option<f64>,
    lang: &'a str,
}

#[derive(Deserialize)]
struct QuantityFullOwned {
    value: f64,
    unit: Unit,
    #[serde(default)]
    surface: Option<String>,
    #[serde(default)]
    span: Option<(usize, usize)>,
    #[serde(default)]
    uncertainty: Option<f64>,
    #[serde(default = "default_lang")]
    lang: String,
}

#[derive(Deserialize)]
struct AnnotatedQuantityFullOwned {
    value: f64,
    unit: Unit,
    #[serde(default)]
    surface: Option<String>,
    #[serde(default)]
    span: Option<(usize, usize)>,
    #[serde(default)]
    uncertainty: Option<f64>,
    #[serde(default = "default_lang")]
    lang: String,
    #[serde(default)]
    source_metadata: Option<SourceMetadata>,
}

#[derive(Serialize)]
struct QuantityExtendedRef<'a, U: Serialize> {
    value: f64,
    unit: U,
    entity: &'a str,
    surface: &'a Option<String>,
    span: Option<(usize, usize)>,
    uncertainty: Option<f64>,
    lang: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_unit: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    numeric_surface: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    numeric_span: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit_span: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_metadata: &'a Option<SourceMetadata>,
}

fn default_lang() -> String {
    "en_US".to_string()
}

impl Entity {
    /// Serializes this [`Entity`] to JSON, matching `Entity.to_json()`.
    pub fn to_json(&self) -> Result<String, QuantulumError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Deserializes an [`Entity`] from JSON, matching `Entity.from_json()`.
    pub fn from_json(json_str: &str) -> Result<Self, QuantulumError> {
        Ok(serde_json::from_str(json_str)?)
    }
}

impl Unit {
    /// Serializes this [`Unit`] to JSON, matching `Unit.to_json(include_entity_dict=...)`.
    pub fn to_json(&self, include_entity_dict: bool) -> Result<String, QuantulumError> {
        if include_entity_dict {
            let repr = UnitNestedRef {
                name: &self.name,
                surfaces: &self.surfaces,
                entity: &self.entity,
                uri: &self.uri,
                symbols: &self.symbols,
                dimensions: &self.dimensions,
                original_dimensions: &self.original_dimensions,
                currency_code: &self.currency_code,
                lang: &self.lang,
            };
            Ok(serde_json::to_string(&repr)?)
        } else {
            let repr = UnitSimplifiedRef {
                name: &self.name,
                surfaces: &self.surfaces,
                entity: &self.entity.name,
                uri: &self.uri,
                symbols: &self.symbols,
                dimensions: &self.dimensions,
                original_dimensions: &self.original_dimensions,
                currency_code: &self.currency_code,
                lang: &self.lang,
            };
            Ok(serde_json::to_string(&repr)?)
        }
    }

    /// Deserializes a [`Unit`] from nested JSON (as produced by `to_json(true)`).
    pub fn from_json(json_str: &str) -> Result<Self, QuantulumError> {
        Ok(serde_json::from_str(json_str)?)
    }
}

impl Quantity {
    /// Serializes this [`Quantity`] to JSON, matching
    /// `Quantity.to_json(include_unit_dict=..., include_entity_dict=...)`.
    pub fn to_json(
        &self,
        include_unit_dict: bool,
        include_entity_dict: bool,
    ) -> Result<String, QuantulumError> {
        if !self.value.is_finite() {
            return Err(QuantulumError::NonFiniteFloat {
                field: "value",
                value: self.value,
            });
        }
        if let Some(u) = self.uncertainty {
            if !u.is_finite() {
                return Err(QuantulumError::NonFiniteFloat {
                    field: "uncertainty",
                    value: u,
                });
            }
        }
        if !include_unit_dict {
            let repr = QuantitySimplifiedRef {
                value: self.value,
                unit: &self.unit.name,
                entity: &self.unit.entity.name,
                surface: &self.surface,
                span: self.span,
                uncertainty: self.uncertainty,
                lang: &self.lang,
            };
            Ok(serde_json::to_string(&repr)?)
        } else if include_entity_dict {
            let unit_repr = UnitNestedRef {
                name: &self.unit.name,
                surfaces: &self.unit.surfaces,
                entity: &self.unit.entity,
                uri: &self.unit.uri,
                symbols: &self.unit.symbols,
                dimensions: &self.unit.dimensions,
                original_dimensions: &self.unit.original_dimensions,
                currency_code: &self.unit.currency_code,
                lang: &self.unit.lang,
            };
            let repr = QuantityNestedRef {
                value: self.value,
                unit: unit_repr,
                entity: &self.unit.entity.name,
                surface: &self.surface,
                span: self.span,
                uncertainty: self.uncertainty,
                lang: &self.lang,
            };
            Ok(serde_json::to_string(&repr)?)
        } else {
            let unit_repr = UnitSimplifiedRef {
                name: &self.unit.name,
                surfaces: &self.unit.surfaces,
                entity: &self.unit.entity.name,
                uri: &self.unit.uri,
                symbols: &self.unit.symbols,
                dimensions: &self.unit.dimensions,
                original_dimensions: &self.unit.original_dimensions,
                currency_code: &self.unit.currency_code,
                lang: &self.unit.lang,
            };
            let repr = QuantityNestedRef {
                value: self.value,
                unit: unit_repr,
                entity: &self.unit.entity.name,
                surface: &self.surface,
                span: self.span,
                uncertainty: self.uncertainty,
                lang: &self.lang,
            };
            Ok(serde_json::to_string(&repr)?)
        }
    }

    /// Deserializes a [`Quantity`] from full nested JSON (as produced by `to_json(true, true)`).
    pub fn from_json(json_str: &str) -> Result<Self, QuantulumError> {
        let raw: QuantityFullOwned = serde_json::from_str(json_str)?;
        Ok(Self {
            value: raw.value,
            unit: raw.unit,
            surface: raw.surface,
            span: raw.span,
            uncertainty: raw.uncertainty,
            lang: raw.lang,
        })
    }
}

impl AnnotatedQuantity {
    /// Serializes this [`AnnotatedQuantity`] to extended JSON including `raw_unit`,
    /// `numeric_surface`, `numeric_span`, `unit_span`, and `source_metadata`.
    pub fn to_json(
        &self,
        include_unit_dict: bool,
        include_entity_dict: bool,
    ) -> Result<String, QuantulumError> {
        let q = &self.quantity;
        if !q.value.is_finite() {
            return Err(QuantulumError::NonFiniteFloat {
                field: "value",
                value: q.value,
            });
        }
        if let Some(u) = q.uncertainty {
            if !u.is_finite() {
                return Err(QuantulumError::NonFiniteFloat {
                    field: "uncertainty",
                    value: u,
                });
            }
        }
        let raw_unit = self.raw_unit();
        let numeric_surface = self.numeric_surface();
        let numeric_span = self.numeric_span();
        let unit_span = self.unit_span();
        let source_metadata = Some(self.source_metadata.clone());

        if !include_unit_dict {
            let repr = QuantityExtendedRef {
                value: q.value,
                unit: &q.unit.name,
                entity: &q.unit.entity.name,
                surface: &q.surface,
                span: q.span,
                uncertainty: q.uncertainty,
                lang: &q.lang,
                raw_unit,
                numeric_surface,
                numeric_span,
                unit_span,
                source_metadata: &source_metadata,
            };
            Ok(serde_json::to_string(&repr)?)
        } else if include_entity_dict {
            let unit_repr = UnitNestedRef {
                name: &q.unit.name,
                surfaces: &q.unit.surfaces,
                entity: &q.unit.entity,
                uri: &q.unit.uri,
                symbols: &q.unit.symbols,
                dimensions: &q.unit.dimensions,
                original_dimensions: &q.unit.original_dimensions,
                currency_code: &q.unit.currency_code,
                lang: &q.unit.lang,
            };
            let repr = QuantityExtendedRef {
                value: q.value,
                unit: unit_repr,
                entity: &q.unit.entity.name,
                surface: &q.surface,
                span: q.span,
                uncertainty: q.uncertainty,
                lang: &q.lang,
                raw_unit,
                numeric_surface,
                numeric_span,
                unit_span,
                source_metadata: &source_metadata,
            };
            Ok(serde_json::to_string(&repr)?)
        } else {
            let unit_repr = UnitSimplifiedRef {
                name: &q.unit.name,
                surfaces: &q.unit.surfaces,
                entity: &q.unit.entity.name,
                uri: &q.unit.uri,
                symbols: &q.unit.symbols,
                dimensions: &q.unit.dimensions,
                original_dimensions: &q.unit.original_dimensions,
                currency_code: &q.unit.currency_code,
                lang: &q.unit.lang,
            };
            let repr = QuantityExtendedRef {
                value: q.value,
                unit: unit_repr,
                entity: &q.unit.entity.name,
                surface: &q.surface,
                span: q.span,
                uncertainty: q.uncertainty,
                lang: &q.lang,
                raw_unit,
                numeric_surface,
                numeric_span,
                unit_span,
                source_metadata: &source_metadata,
            };
            Ok(serde_json::to_string(&repr)?)
        }
    }

    /// Deserializes an [`AnnotatedQuantity`] from extended JSON or legacy nested `Quantity` JSON.
    pub fn from_json(json_str: &str) -> Result<Self, QuantulumError> {
        let raw: AnnotatedQuantityFullOwned = serde_json::from_str(json_str)?;
        Ok(Self {
            quantity: Quantity {
                value: raw.value,
                unit: raw.unit,
                surface: raw.surface,
                span: raw.span,
                uncertainty: raw.uncertainty,
                lang: raw.lang,
            },
            source_metadata: raw.source_metadata.unwrap_or_default(),
        })
    }
}
