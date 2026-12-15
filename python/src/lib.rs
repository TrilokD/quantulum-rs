//! Python bindings (`quantulum_rs._native`) for `quantulum-rs` using PyO3 (`abi3-py310`).

#![forbid(unsafe_code)]

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
#[cfg(feature = "potion")]
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(feature = "potion")]
use pyo3::exceptions::{
    PyFileNotFoundError, PyMemoryError, PyOSError, PyRuntimeError, PyTypeError, PyValueError,
};
#[cfg(not(feature = "potion"))]
use pyo3::exceptions::{PyMemoryError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};
#[cfg(feature = "potion")]
use quantulum_potion::{
    FallbackPolicy as RustFallbackPolicy, PotionDisambiguator as RustPotionDisambiguator,
    PotionError as RustPotionError, PotionOptions as RustPotionOptions, init_ort_from_path,
};
#[cfg(feature = "potion")]
use quantulum_rs::Disambiguator as RustDisambiguator;
use quantulum_rs::{
    AnnotatedQuantity as RustAnnotatedQuantity, BareUnit as RustBareUnit, CommonWords,
    CommonWordsLimits as RustCommonWordsLimits, ContextDataset,
    ContextDatasetLimits as RustContextDatasetLimits, ConversionError,
    CountedEntity as RustCountedEntity, DecimalSeparator, Dimension as RustDimension,
    DimensionAxis as RustDimensionAxis, DisambiguationCandidateScore as RustCandidateScore,
    DisambiguationDiagnostic as RustDiagnostic, Entity as RustEntity,
    EquivalentRange as RustEquivalentRange, GeometricDimension as RustGeometricDimension,
    GroupingSeparator, LocaleFormat, PrecedingUnit as RustPrecedingUnit,
    PrecedingUnitKind as RustPrecedingUnitKind, Quantity as RustQuantity, QuantulumError,
    QuantulumParser as RustParser, RangeEndpoint as RustRangeEndpoint,
    RationalPower as RustRationalPower, RegistryBuilder, RegistryLimits as RustRegistryLimits,
    SourceMetadata as RustSourceMetadata, StructuredExtraction as RustStructuredExtraction,
    Unit as RustUnit, UnitPreferenceLimits as RustUnitPreferenceLimits, UnitPreferences,
    VaguePrecision as RustVaguePrecision, VagueQuantity as RustVagueQuantity,
};

fn map_conversion_err(err: ConversionError) -> PyErr {
    PyValueError::new_err(err.to_string())
}

const MAX_BATCH_TEXTS: usize = 1_000_000;

fn map_quantulum_err(err: QuantulumError) -> PyErr {
    match err {
        QuantulumError::ResourceLimitExceeded { .. } => PyMemoryError::new_err(err.to_string()),
        QuantulumError::RegistryInit(_) => PyRuntimeError::new_err(err.to_string()),
        _ => PyValueError::new_err(err.to_string()),
    }
}

fn json_val_to_py<'py>(py: Python<'py>, val: &serde_json::Value) -> PyResult<Bound<'py, PyAny>> {
    match val {
        serde_json::Value::Null => Ok(py.None().into_bound(py)),
        serde_json::Value::Bool(b) => Ok(b.into_pyobject(py)?.to_owned().into_any()),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i.into_pyobject(py)?.into_any())
            } else if let Some(u) = n.as_u64() {
                Ok(u.into_pyobject(py)?.into_any())
            } else if let Some(f) = n.as_f64() {
                Ok(f.into_pyobject(py)?.into_any())
            } else {
                Err(PyValueError::new_err("unsupported JSON number"))
            }
        }
        serde_json::Value::String(s) => Ok(s.into_pyobject(py)?.into_any()),
        serde_json::Value::Array(arr) => {
            let list = PyList::empty(py);
            for item in arr {
                list.append(json_val_to_py(py, item)?)?;
            }
            Ok(list.into_any())
        }
        serde_json::Value::Object(map) => {
            let dict = PyDict::new(py);
            for (k, v) in map {
                dict.set_item(k, json_val_to_py(py, v)?)?;
            }
            Ok(dict.into_any())
        }
    }
}

fn py_to_json_val(obj: &Bound<'_, PyAny>) -> PyResult<serde_json::Value> {
    if obj.is_none() {
        return Ok(serde_json::Value::Null);
    }
    if let Ok(b) = obj.extract::<bool>() {
        return Ok(serde_json::Value::Bool(b));
    }
    if let Ok(i) = obj.extract::<i64>() {
        return Ok(serde_json::Value::Number(i.into()));
    }
    if let Ok(f) = obj.extract::<f64>() {
        return serde_json::Number::from_f64(f)
            .map(serde_json::Value::Number)
            .ok_or_else(|| PyValueError::new_err("non-finite float cannot be serialized to JSON"));
    }
    if let Ok(s) = obj.extract::<String>() {
        return Ok(serde_json::Value::String(s));
    }
    if let Ok(list) = obj.cast::<PyList>() {
        let mut out = Vec::with_capacity(list.len());
        for item in list.iter() {
            out.push(py_to_json_val(&item)?);
        }
        return Ok(serde_json::Value::Array(out));
    }
    if let Ok(tuple) = obj.cast::<PyTuple>() {
        let mut out = Vec::with_capacity(tuple.len());
        for item in tuple.iter() {
            out.push(py_to_json_val(&item)?);
        }
        return Ok(serde_json::Value::Array(out));
    }
    if let Ok(dict) = obj.cast::<PyDict>() {
        let mut out = serde_json::Map::with_capacity(dict.len());
        for (k, v) in dict.iter() {
            let key = k
                .extract::<String>()
                .map_err(|_| PyTypeError::new_err("JSON object keys must be str"))?;
            out.insert(key, py_to_json_val(&v)?);
        }
        return Ok(serde_json::Value::Object(out));
    }
    Err(PyTypeError::new_err(format!(
        "unsupported type for JSON conversion: {}",
        obj.get_type().name()?
    )))
}

fn py_obj_to_rational_power(obj: &Bound<'_, PyAny>) -> PyResult<RustRationalPower> {
    if let Ok(i) = obj.extract::<i64>() {
        return Ok(RustRationalPower::from_int(i));
    }
    if let Ok(s) = obj.extract::<String>() {
        return RustRationalPower::parse_str(&s)
            .ok_or_else(|| PyValueError::new_err(format!("invalid dimension power: {s:?}")));
    }
    if obj.hasattr("numerator")? && obj.hasattr("denominator")? {
        let num: i64 = obj.getattr("numerator")?.extract()?;
        let den: i64 = obj.getattr("denominator")?.extract()?;
        return RustRationalPower::new(num, den)
            .ok_or_else(|| PyValueError::new_err("rational dimension power out of bounds"));
    }
    if let Ok(f) = obj.extract::<f64>() {
        if f.is_finite() {
            let s = format!("{f}");
            if let Some(rp) = RustRationalPower::from_decimal_str(&s) {
                return Ok(rp);
            }
        }
        return Err(PyValueError::new_err(format!("invalid dimension power: {f}")));
    }
    Err(PyTypeError::new_err(
        "power must be int, float, str, or fractions.Fraction",
    ))
}

/// A single `(base, power)` dimensional factor.
#[pyclass(
    name = "Dimension",
    frozen,
    eq,
    hash,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PyDimension {
    #[pyo3(get)]
    pub base: String,
    power_rational: RustRationalPower,
    #[pyo3(get)]
    pub surface: Option<String>,
}

impl From<&RustDimension> for PyDimension {
    fn from(d: &RustDimension) -> Self {
        Self {
            base: d.base.clone(),
            power_rational: d.power,
            surface: d.surface.clone(),
        }
    }
}

impl From<&PyDimension> for RustDimension {
    fn from(d: &PyDimension) -> Self {
        Self {
            base: d.base.clone(),
            power: d.power_rational,
            surface: d.surface.clone(),
        }
    }
}

#[pymethods]
impl PyDimension {
    #[new]
    #[pyo3(signature = (base, power=None, surface=None))]
    fn new(base: String, power: Option<&Bound<'_, PyAny>>, surface: Option<String>) -> PyResult<Self> {
        let power_rational = match power {
            Some(obj) => py_obj_to_rational_power(obj)?,
            None => RustRationalPower::ONE,
        };
        Ok(Self {
            base,
            power_rational,
            surface,
        })
    }

    #[getter]
    fn power(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        if let Some(i) = self.power_rational.as_i64() {
            Ok(i.into_pyobject(py)?.into_any().unbind())
        } else {
            Ok(self.power_rational.to_f64().into_pyobject(py)?.into_any().unbind())
        }
    }

    #[getter]
    fn numerator(&self) -> i64 {
        self.power_rational.numerator()
    }

    #[getter]
    fn denominator(&self) -> u32 {
        self.power_rational.denominator()
    }

    #[getter]
    fn is_integer(&self) -> bool {
        self.power_rational.is_integer()
    }

    fn to_fraction(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let fractions = py.import("fractions")?;
        let frac = fractions.getattr("Fraction")?.call1((
            self.power_rational.numerator(),
            self.power_rational.denominator(),
        ))?;
        Ok(frac.unbind())
    }

    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        dict.set_item("base", &self.base)?;
        if let Some(i) = self.power_rational.as_i64() {
            dict.set_item("power", i)?;
        } else {
            dict.set_item("power", self.power_rational.to_string())?;
        }
        if let Some(ref s) = self.surface {
            dict.set_item("surface", s)?;
        }
        Ok(dict)
    }

    #[classmethod]
    fn from_dict(
        _cls: &Bound<'_, pyo3::types::PyType>,
        ddict: &Bound<'_, PyDict>,
    ) -> PyResult<Self> {
        let base: String = ddict
            .get_item("base")?
            .ok_or_else(|| PyValueError::new_err("Dimension dict missing 'base'"))?
            .extract()?;
        let power_obj = ddict
            .get_item("power")?
            .ok_or_else(|| PyValueError::new_err("Dimension dict missing 'power'"))?;
        let power_rational = py_obj_to_rational_power(&power_obj)?;
        let surface: Option<String> = ddict
            .get_item("surface")?
            .map(|v| v.extract())
            .transpose()?;
        Ok(Self {
            base,
            power_rational,
            surface,
        })
    }

    fn __repr__(&self) -> String {
        let p_repr = if let Some(i) = self.power_rational.as_i64() {
            i.to_string()
        } else {
            format!("{:?}", self.power_rational.to_string())
        };
        match &self.surface {
            Some(s) => format!(
                "Dimension(base={:?}, power={}, surface={:?})",
                self.base, p_repr, s
            ),
            None => format!("Dimension(base={:?}, power={})", self.base, p_repr),
        }
    }
}

/// Physical or conceptual entity (e.g. `"length"`, `"energy"`).
#[pyclass(name = "Entity", frozen, from_py_object, module = "quantulum_rs")]
#[derive(Debug, Clone)]
pub struct PyEntity {
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub dimensions: Vec<PyDimension>,
    #[pyo3(get)]
    pub uri: Option<String>,
}

impl From<&RustEntity> for PyEntity {
    fn from(e: &RustEntity) -> Self {
        Self {
            name: e.name.clone(),
            dimensions: e.dimensions.iter().map(PyDimension::from).collect(),
            uri: e.uri.clone(),
        }
    }
}

impl From<&PyEntity> for RustEntity {
    fn from(e: &PyEntity) -> Self {
        Self {
            name: e.name.clone(),
            dimensions: e.dimensions.iter().map(RustDimension::from).collect(),
            uri: e.uri.clone(),
        }
    }
}

#[pymethods]
impl PyEntity {
    #[new]
    #[pyo3(signature = (name, dimensions=None, uri=None))]
    fn new(name: String, dimensions: Option<Vec<PyDimension>>, uri: Option<String>) -> Self {
        Self {
            name,
            dimensions: dimensions.unwrap_or_default(),
            uri,
        }
    }

    fn __repr__(&self) -> String {
        match &self.uri {
            Some(u) => format!("Entity(name=\"{}\", uri={})", self.name, u),
            None => format!("Entity(name=\"{}\", uri=None)", self.name),
        }
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        if let Ok(o) = other.extract::<PyEntity>() {
            RustEntity::from(self) == RustEntity::from(&o)
        } else {
            false
        }
    }

    fn __hash__(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.name.hash(&mut h);
        for d in &self.dimensions {
            d.base.hash(&mut h);
            d.power_rational.hash(&mut h);
        }
        h.finish()
    }

    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let json_str = RustEntity::from(self)
            .to_json()
            .map_err(map_quantulum_err)?;
        let val: serde_json::Value =
            serde_json::from_str(&json_str).map_err(|e| PyValueError::new_err(e.to_string()))?;
        let any = json_val_to_py(py, &val)?;
        any.cast_into::<PyDict>()
            .map_err(|_| PyRuntimeError::new_err("expected dict"))
    }

    #[classmethod]
    fn from_dict(
        _cls: &Bound<'_, pyo3::types::PyType>,
        ddict: &Bound<'_, PyDict>,
    ) -> PyResult<Self> {
        let val = py_to_json_val(ddict.as_any())?;
        let json_str =
            serde_json::to_string(&val).map_err(|e| PyValueError::new_err(e.to_string()))?;
        let ent = RustEntity::from_json(&json_str).map_err(map_quantulum_err)?;
        Ok(Self::from(&ent))
    }

    fn to_json(&self) -> PyResult<String> {
        RustEntity::from(self).to_json().map_err(map_quantulum_err)
    }

    #[classmethod]
    fn from_json(_cls: &Bound<'_, pyo3::types::PyType>, json_str: &str) -> PyResult<Self> {
        let ent = RustEntity::from_json(json_str).map_err(map_quantulum_err)?;
        Ok(Self::from(&ent))
    }
}

/// Measurement unit (e.g. `"kilometre"`, `"degree fahrenheit"`).
#[pyclass(name = "Unit", frozen, from_py_object, module = "quantulum_rs")]
#[derive(Debug, Clone)]
pub struct PyUnit {
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub entity: PyEntity,
    #[pyo3(get)]
    pub surfaces: Vec<String>,
    #[pyo3(get)]
    pub uri: Option<String>,
    #[pyo3(get)]
    pub symbols: Vec<String>,
    #[pyo3(get)]
    pub dimensions: Vec<PyDimension>,
    #[pyo3(get)]
    pub currency_code: Option<String>,
    #[pyo3(get)]
    pub original_dimensions: Option<Vec<PyDimension>>,
    #[pyo3(get)]
    pub lang: String,
}

impl From<&RustUnit> for PyUnit {
    fn from(u: &RustUnit) -> Self {
        Self {
            name: u.name.clone(),
            entity: PyEntity::from(&u.entity),
            surfaces: u.surfaces.clone(),
            uri: u.uri.clone(),
            symbols: u.symbols.clone(),
            dimensions: u.dimensions.iter().map(PyDimension::from).collect(),
            currency_code: u.currency_code.clone(),
            original_dimensions: u
                .original_dimensions
                .as_ref()
                .map(|ods| ods.iter().map(PyDimension::from).collect()),
            lang: u.lang.clone(),
        }
    }
}

impl From<&PyUnit> for RustUnit {
    fn from(u: &PyUnit) -> Self {
        Self {
            name: u.name.clone(),
            entity: RustEntity::from(&u.entity),
            surfaces: u.surfaces.clone(),
            uri: u.uri.clone(),
            symbols: u.symbols.clone(),
            dimensions: u.dimensions.iter().map(RustDimension::from).collect(),
            currency_code: u.currency_code.clone(),
            original_dimensions: u
                .original_dimensions
                .as_ref()
                .map(|ods| ods.iter().map(RustDimension::from).collect()),
            lang: u.lang.clone(),
        }
    }
}

#[pymethods]
impl PyUnit {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (name, entity, surfaces=None, uri=None, symbols=None, dimensions=None, currency_code=None, original_dimensions=None, lang="en_US"))]
    fn new(
        name: String,
        entity: PyEntity,
        surfaces: Option<Vec<String>>,
        uri: Option<String>,
        symbols: Option<Vec<String>>,
        dimensions: Option<Vec<PyDimension>>,
        currency_code: Option<String>,
        original_dimensions: Option<Vec<PyDimension>>,
        lang: &str,
    ) -> Self {
        Self {
            name,
            entity,
            surfaces: surfaces.unwrap_or_default(),
            uri,
            symbols: symbols.unwrap_or_default(),
            dimensions: dimensions.unwrap_or_default(),
            currency_code,
            original_dimensions,
            lang: lang.to_string(),
        }
    }

    #[pyo3(signature = (count=1.0, lang=None))]
    fn to_spoken(&self, count: f64, lang: Option<&str>) -> PyResult<String> {
        let target_lang = lang.unwrap_or(&self.lang);
        if target_lang != "en_US" {
            return Err(PyValueError::new_err(format!(
                "unsupported language {target_lang:?}; only \"en_US\" is supported"
            )));
        }
        Ok(RustUnit::from(self).to_spoken(count))
    }

    fn __repr__(&self) -> String {
        let uri = self.uri.as_deref().unwrap_or("None");
        format!(
            "Unit(name=\"{}\", entity=Entity(\"{}\"), uri={})",
            self.name, self.entity.name, uri
        )
    }

    fn __str__(&self) -> String {
        RustUnit::from(self).to_spoken(1.0)
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        if let Ok(o) = other.extract::<PyUnit>() {
            RustUnit::from(self) == RustUnit::from(&o)
        } else {
            false
        }
    }

    fn __hash__(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.name.hash(&mut h);
        self.entity.name.hash(&mut h);
        for d in &self.entity.dimensions {
            d.base.hash(&mut h);
            d.power_rational.hash(&mut h);
        }
        for d in &self.dimensions {
            d.base.hash(&mut h);
            d.power_rational.hash(&mut h);
        }
        h.finish()
    }

    #[pyo3(signature = (include_entity_dict=false))]
    fn to_dict<'py>(
        &self,
        py: Python<'py>,
        include_entity_dict: bool,
    ) -> PyResult<Bound<'py, PyDict>> {
        let json_str = RustUnit::from(self)
            .to_json(include_entity_dict)
            .map_err(map_quantulum_err)?;
        let val: serde_json::Value =
            serde_json::from_str(&json_str).map_err(|e| PyValueError::new_err(e.to_string()))?;
        let any = json_val_to_py(py, &val)?;
        any.cast_into::<PyDict>()
            .map_err(|_| PyRuntimeError::new_err("expected dict"))
    }

    #[classmethod]
    fn from_dict(
        _cls: &Bound<'_, pyo3::types::PyType>,
        ddict: &Bound<'_, PyDict>,
    ) -> PyResult<Self> {
        let val = py_to_json_val(ddict.as_any())?;
        let json_str =
            serde_json::to_string(&val).map_err(|e| PyValueError::new_err(e.to_string()))?;
        let unit = RustUnit::from_json(&json_str).map_err(map_quantulum_err)?;
        Ok(Self::from(&unit))
    }

    #[pyo3(signature = (include_entity_dict=false))]
    fn to_json(&self, include_entity_dict: bool) -> PyResult<String> {
        RustUnit::from(self)
            .to_json(include_entity_dict)
            .map_err(map_quantulum_err)
    }

    #[classmethod]
    fn from_json(_cls: &Bound<'_, pyo3::types::PyType>, json_str: &str) -> PyResult<Self> {
        let unit = RustUnit::from_json(json_str).map_err(map_quantulum_err)?;
        Ok(Self::from(&unit))
    }
}

/// Granular numeric and unit source-text metadata for a `Quantity`.
#[pyclass(
    name = "SourceMetadata",
    frozen,
    eq,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PySourceMetadata {
    #[pyo3(get)]
    pub raw_unit: Option<String>,
    #[pyo3(get)]
    pub numeric_surface: Option<String>,
    #[pyo3(get)]
    pub numeric_span: Option<(usize, usize)>,
    #[pyo3(get)]
    pub unit_span: Option<(usize, usize)>,
    #[pyo3(get)]
    pub numeric_spans: Vec<(usize, usize)>,
    #[pyo3(get)]
    pub numeric_surfaces: Vec<String>,
    #[pyo3(get)]
    pub unit_spans: Vec<(usize, usize)>,
    #[pyo3(get)]
    pub raw_units: Vec<String>,
    #[pyo3(get)]
    pub unit_inherited: bool,
    #[pyo3(get)]
    pub unit_synthetic: bool,
}

impl From<&RustSourceMetadata> for PySourceMetadata {
    fn from(m: &RustSourceMetadata) -> Self {
        Self {
            raw_unit: m.raw_unit.clone(),
            numeric_surface: m.numeric_surface.clone(),
            numeric_span: m.numeric_span,
            unit_span: m.unit_span,
            numeric_spans: m.numeric_spans.clone(),
            numeric_surfaces: m.numeric_surfaces.clone(),
            unit_spans: m.unit_spans.clone(),
            raw_units: m.raw_units.clone(),
            unit_inherited: m.unit_inherited,
            unit_synthetic: m.unit_synthetic,
        }
    }
}

impl From<&PySourceMetadata> for RustSourceMetadata {
    fn from(m: &PySourceMetadata) -> Self {
        Self {
            raw_unit: m.raw_unit.clone(),
            numeric_surface: m.numeric_surface.clone(),
            numeric_span: m.numeric_span,
            unit_span: m.unit_span,
            numeric_spans: m.numeric_spans.clone(),
            numeric_surfaces: m.numeric_surfaces.clone(),
            unit_spans: m.unit_spans.clone(),
            raw_units: m.raw_units.clone(),
            unit_inherited: m.unit_inherited,
            unit_synthetic: m.unit_synthetic,
        }
    }
}

#[pymethods]
impl PySourceMetadata {
    #[new]
    #[pyo3(signature = (
        raw_unit=None,
        numeric_surface=None,
        numeric_span=None,
        unit_span=None,
        numeric_spans=vec![],
        numeric_surfaces=vec![],
        unit_spans=vec![],
        raw_units=vec![],
        unit_inherited=false,
        unit_synthetic=false,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        raw_unit: Option<String>,
        numeric_surface: Option<String>,
        numeric_span: Option<(usize, usize)>,
        unit_span: Option<(usize, usize)>,
        numeric_spans: Vec<(usize, usize)>,
        numeric_surfaces: Vec<String>,
        unit_spans: Vec<(usize, usize)>,
        raw_units: Vec<String>,
        unit_inherited: bool,
        unit_synthetic: bool,
    ) -> Self {
        Self {
            raw_unit,
            numeric_surface,
            numeric_span,
            unit_span,
            numeric_spans,
            numeric_surfaces,
            unit_spans,
            raw_units,
            unit_inherited,
            unit_synthetic,
        }
    }

    fn significant_digits(&self) -> Option<usize> {
        RustSourceMetadata::from(self).significant_digits()
    }

    fn __repr__(&self) -> String {
        format!(
            "SourceMetadata(raw_unit={:?}, numeric_surface={:?}, numeric_span={:?}, unit_span={:?})",
            self.raw_unit, self.numeric_surface, self.numeric_span, self.unit_span
        )
    }
}

/// Extracted measurement quantity.
#[pyclass(name = "Quantity", frozen, from_py_object, module = "quantulum_rs")]
#[derive(Debug, Clone)]
pub struct PyQuantity {
    #[pyo3(get)]
    pub value: f64,
    #[pyo3(get)]
    pub unit: PyUnit,
    #[pyo3(get)]
    pub surface: Option<String>,
    #[pyo3(get)]
    pub span: Option<(usize, usize)>,
    #[pyo3(get)]
    pub uncertainty: Option<f64>,
    #[pyo3(get)]
    pub lang: String,
    #[pyo3(get)]
    pub raw_unit: Option<String>,
    #[pyo3(get)]
    pub numeric_surface: Option<String>,
    #[pyo3(get)]
    pub numeric_span: Option<(usize, usize)>,
    #[pyo3(get)]
    pub unit_span: Option<(usize, usize)>,
    #[pyo3(get)]
    pub source_metadata: Option<PySourceMetadata>,
}

impl From<&RustQuantity> for PyQuantity {
    fn from(q: &RustQuantity) -> Self {
        Self {
            value: q.value,
            unit: PyUnit::from(&q.unit),
            surface: q.surface.clone(),
            span: q.span,
            uncertainty: q.uncertainty,
            lang: q.lang.clone(),
            raw_unit: None,
            numeric_surface: None,
            numeric_span: None,
            unit_span: None,
            source_metadata: None,
        }
    }
}

impl From<&RustAnnotatedQuantity> for PyQuantity {
    fn from(aq: &RustAnnotatedQuantity) -> Self {
        let q = &aq.quantity;
        let meta = &aq.source_metadata;
        Self {
            value: q.value,
            unit: PyUnit::from(&q.unit),
            surface: q.surface.clone(),
            span: q.span,
            uncertainty: q.uncertainty,
            lang: q.lang.clone(),
            raw_unit: meta.raw_unit.clone(),
            numeric_surface: meta.numeric_surface.clone(),
            numeric_span: meta.numeric_span,
            unit_span: meta.unit_span,
            source_metadata: Some(PySourceMetadata::from(meta)),
        }
    }
}

impl From<&PyQuantity> for RustQuantity {
    fn from(q: &PyQuantity) -> Self {
        Self {
            value: q.value,
            unit: RustUnit::from(&q.unit),
            surface: q.surface.clone(),
            span: q.span,
            uncertainty: q.uncertainty,
            lang: q.lang.clone(),
        }
    }
}

impl PyQuantity {
    fn to_annotated_rust(&self) -> RustAnnotatedQuantity {
        let meta = self
            .source_metadata
            .as_ref()
            .map(RustSourceMetadata::from)
            .unwrap_or_else(|| RustSourceMetadata {
                raw_unit: self.raw_unit.clone(),
                numeric_surface: self.numeric_surface.clone(),
                numeric_span: self.numeric_span,
                unit_span: self.unit_span,
                numeric_spans: Vec::new(),
                numeric_surfaces: Vec::new(),
                unit_spans: Vec::new(),
                raw_units: Vec::new(),
                unit_inherited: false,
                unit_synthetic: false,
            });
        RustAnnotatedQuantity::new(RustQuantity::from(self), meta)
    }
}

#[pymethods]
impl PyQuantity {
    #[new]
    #[pyo3(signature = (
        value,
        unit,
        surface=None,
        span=None,
        uncertainty=None,
        lang="en_US",
        raw_unit=None,
        numeric_surface=None,
        numeric_span=None,
        unit_span=None,
        source_metadata=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        value: f64,
        unit: PyUnit,
        surface: Option<String>,
        span: Option<(usize, usize)>,
        uncertainty: Option<f64>,
        lang: &str,
        raw_unit: Option<String>,
        numeric_surface: Option<String>,
        numeric_span: Option<(usize, usize)>,
        unit_span: Option<(usize, usize)>,
        source_metadata: Option<PySourceMetadata>,
    ) -> Self {
        Self {
            value,
            unit,
            surface,
            span,
            uncertainty,
            lang: lang.to_string(),
            raw_unit: raw_unit
                .or_else(|| source_metadata.as_ref().and_then(|m| m.raw_unit.clone())),
            numeric_surface: numeric_surface.or_else(|| {
                source_metadata
                    .as_ref()
                    .and_then(|m| m.numeric_surface.clone())
            }),
            numeric_span: numeric_span
                .or_else(|| source_metadata.as_ref().and_then(|m| m.numeric_span)),
            unit_span: unit_span.or_else(|| source_metadata.as_ref().and_then(|m| m.unit_span)),
            source_metadata,
        }
    }

    #[pyo3(signature = (
        value=None,
        unit=None,
        surface=None,
        span=None,
        uncertainty=None,
        lang=None,
        raw_unit=None,
        numeric_surface=None,
        numeric_span=None,
        unit_span=None,
        source_metadata=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn with_vals(
        &self,
        value: Option<f64>,
        unit: Option<PyUnit>,
        surface: Option<String>,
        span: Option<(usize, usize)>,
        uncertainty: Option<f64>,
        lang: Option<String>,
        raw_unit: Option<String>,
        numeric_surface: Option<String>,
        numeric_span: Option<(usize, usize)>,
        unit_span: Option<(usize, usize)>,
        source_metadata: Option<PySourceMetadata>,
    ) -> Self {
        Self {
            value: value.unwrap_or(self.value),
            unit: unit.unwrap_or_else(|| self.unit.clone()),
            surface: surface.or_else(|| self.surface.clone()),
            span: span.or(self.span),
            uncertainty: uncertainty.or(self.uncertainty),
            lang: lang.unwrap_or_else(|| self.lang.clone()),
            raw_unit: raw_unit.or_else(|| self.raw_unit.clone()),
            numeric_surface: numeric_surface.or_else(|| self.numeric_surface.clone()),
            numeric_span: numeric_span.or(self.numeric_span),
            unit_span: unit_span.or(self.unit_span),
            source_metadata: source_metadata.or_else(|| self.source_metadata.clone()),
        }
    }

    fn significant_digits(&self) -> Option<usize> {
        if let Some(meta) = &self.source_metadata {
            return RustSourceMetadata::from(meta).significant_digits();
        }
        let numeric_surface = self.numeric_surface.as_ref()?;
        RustSourceMetadata {
            numeric_surface: Some(numeric_surface.clone()),
            ..Default::default()
        }
        .significant_digits()
    }

    #[pyo3(signature = (lang=None))]
    fn to_spoken(&self, lang: Option<&str>) -> PyResult<String> {
        let target_lang = lang.unwrap_or(&self.lang);
        if target_lang != "en_US" {
            return Err(PyValueError::new_err(format!(
                "unsupported language {target_lang:?}; only \"en_US\" is supported"
            )));
        }
        Ok(RustQuantity::from(self).to_spoken())
    }

    /// Converts this `Quantity` to `to_unit`, transforming uncertainty linearly
    /// and preserving original `surface`, `span`, and `lang`.
    fn convert_to(&self, to_unit: &str) -> PyResult<PyQuantity> {
        let converted = quantulum_rs::convert_quantity(&RustQuantity::from(self), to_unit)
            .map_err(map_conversion_err)?;
        Ok(PyQuantity::from(&converted))
    }

    fn __repr__(&self) -> String {
        format!("Quantity({}, \"{}\")", self.value, self.unit.__repr__())
    }

    fn __str__(&self) -> String {
        RustQuantity::from(self).to_spoken()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        if let Ok(o) = other.extract::<PyQuantity>() {
            RustQuantity::from(self) == RustQuantity::from(&o)
        } else {
            false
        }
    }

    #[pyo3(signature = (include_unit_dict=false, include_entity_dict=false, include_source_metadata=false))]
    fn to_dict<'py>(
        &self,
        py: Python<'py>,
        include_unit_dict: bool,
        include_entity_dict: bool,
        include_source_metadata: bool,
    ) -> PyResult<Bound<'py, PyDict>> {
        let json_str = if include_source_metadata {
            self.to_annotated_rust()
                .to_json(include_unit_dict, include_entity_dict)
        } else {
            RustQuantity::from(self).to_json(include_unit_dict, include_entity_dict)
        }
        .map_err(map_quantulum_err)?;
        let val: serde_json::Value =
            serde_json::from_str(&json_str).map_err(|e| PyValueError::new_err(e.to_string()))?;
        let any = json_val_to_py(py, &val)?;
        any.cast_into::<PyDict>()
            .map_err(|_| PyRuntimeError::new_err("expected dict"))
    }

    #[classmethod]
    fn from_dict(
        _cls: &Bound<'_, pyo3::types::PyType>,
        ddict: &Bound<'_, PyDict>,
    ) -> PyResult<Self> {
        let has_meta = ddict.contains("source_metadata")?;
        let val = py_to_json_val(ddict.as_any())?;
        let json_str =
            serde_json::to_string(&val).map_err(|e| PyValueError::new_err(e.to_string()))?;
        if has_meta {
            let aq = RustAnnotatedQuantity::from_json(&json_str).map_err(map_quantulum_err)?;
            Ok(Self::from(&aq))
        } else {
            let q = RustQuantity::from_json(&json_str).map_err(map_quantulum_err)?;
            Ok(Self::from(&q))
        }
    }

    #[pyo3(signature = (include_unit_dict=false, include_entity_dict=false, include_source_metadata=false))]
    fn to_json(
        &self,
        include_unit_dict: bool,
        include_entity_dict: bool,
        include_source_metadata: bool,
    ) -> PyResult<String> {
        if include_source_metadata {
            self.to_annotated_rust()
                .to_json(include_unit_dict, include_entity_dict)
        } else {
            RustQuantity::from(self).to_json(include_unit_dict, include_entity_dict)
        }
        .map_err(map_quantulum_err)
    }

    #[classmethod]
    fn from_json(_cls: &Bound<'_, pyo3::types::PyType>, json_str: &str) -> PyResult<Self> {
        if json_str.contains("\"source_metadata\"") {
            let aq = RustAnnotatedQuantity::from_json(json_str).map_err(map_quantulum_err)?;
            Ok(Self::from(&aq))
        } else {
            let q = RustQuantity::from_json(json_str).map_err(map_quantulum_err)?;
            Ok(Self::from(&q))
        }
    }
}

/// Resource limits for loading custom unit/entity registries.
#[pyclass(
    name = "RegistryLimits",
    frozen,
    eq,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PyRegistryLimits {
    #[pyo3(get)]
    pub max_json_bytes: usize,
    #[pyo3(get)]
    pub max_entities: usize,
    #[pyo3(get)]
    pub max_units: usize,
    #[pyo3(get)]
    pub max_dimensions_per_item: usize,
    #[pyo3(get)]
    pub max_prefixes_per_unit: usize,
    #[pyo3(get)]
    pub max_graph_depth: usize,
}

impl From<&PyRegistryLimits> for RustRegistryLimits {
    fn from(l: &PyRegistryLimits) -> Self {
        Self {
            max_json_bytes: l.max_json_bytes,
            max_entities: l.max_entities,
            max_units: l.max_units,
            max_dimensions_per_item: l.max_dimensions_per_item,
            max_prefixes_per_unit: l.max_prefixes_per_unit,
            max_graph_depth: l.max_graph_depth,
        }
    }
}

#[pymethods]
impl PyRegistryLimits {
    #[new]
    #[pyo3(signature = (
        max_json_bytes=10 * 1024 * 1024,
        max_entities=10_000,
        max_units=50_000,
        max_dimensions_per_item=32,
        max_prefixes_per_unit=64,
        max_graph_depth=64
    ))]
    fn new(
        max_json_bytes: usize,
        max_entities: usize,
        max_units: usize,
        max_dimensions_per_item: usize,
        max_prefixes_per_unit: usize,
        max_graph_depth: usize,
    ) -> Self {
        Self {
            max_json_bytes,
            max_entities,
            max_units,
            max_dimensions_per_item,
            max_prefixes_per_unit,
            max_graph_depth,
        }
    }
}

/// Resource limits for loading external `CommonWords` dictionaries.
#[pyclass(
    name = "CommonWordsLimits",
    frozen,
    eq,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PyCommonWordsLimits {
    #[pyo3(get)]
    pub max_bytes: usize,
    #[pyo3(get)]
    pub max_words: usize,
}

impl From<&PyCommonWordsLimits> for RustCommonWordsLimits {
    fn from(l: &PyCommonWordsLimits) -> Self {
        Self {
            max_bytes: l.max_bytes,
            max_words: l.max_words,
        }
    }
}

#[pymethods]
impl PyCommonWordsLimits {
    #[new]
    #[pyo3(signature = (max_bytes=10 * 1024 * 1024, max_words=500_000))]
    fn new(max_bytes: usize, max_words: usize) -> Self {
        Self {
            max_bytes,
            max_words,
        }
    }
}

/// Resource limits for loading external `ContextDataset` JSONs.
#[pyclass(
    name = "ContextDatasetLimits",
    frozen,
    eq,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PyContextDatasetLimits {
    #[pyo3(get)]
    pub max_json_bytes: usize,
    #[pyo3(get)]
    pub max_entries: usize,
    #[pyo3(get)]
    pub max_tokens_per_entry: usize,
}

impl From<&PyContextDatasetLimits> for RustContextDatasetLimits {
    fn from(l: &PyContextDatasetLimits) -> Self {
        Self {
            max_json_bytes: l.max_json_bytes,
            max_entries: l.max_entries,
            max_tokens_per_entry: l.max_tokens_per_entry,
        }
    }
}

#[pymethods]
impl PyContextDatasetLimits {
    #[new]
    #[pyo3(signature = (max_json_bytes=10 * 1024 * 1024, max_entries=50_000, max_tokens_per_entry=2_048))]
    fn new(max_json_bytes: usize, max_entries: usize, max_tokens_per_entry: usize) -> Self {
        Self {
            max_json_bytes,
            max_entries,
            max_tokens_per_entry,
        }
    }
}

/// Resource limits for user-configured `unit_preferences`.
#[pyclass(
    name = "UnitPreferenceLimits",
    frozen,
    eq,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PyUnitPreferenceLimits {
    #[pyo3(get)]
    pub max_entries: usize,
    #[pyo3(get)]
    pub max_units_per_entry: usize,
    #[pyo3(get)]
    pub max_name_bytes: usize,
}

impl From<&PyUnitPreferenceLimits> for RustUnitPreferenceLimits {
    fn from(l: &PyUnitPreferenceLimits) -> Self {
        Self {
            max_entries: l.max_entries,
            max_units_per_entry: l.max_units_per_entry,
            max_name_bytes: l.max_name_bytes,
        }
    }
}

#[pymethods]
impl PyUnitPreferenceLimits {
    #[new]
    #[pyo3(signature = (max_entries=4_096, max_units_per_entry=64, max_name_bytes=256))]
    fn new(max_entries: usize, max_units_per_entry: usize, max_name_bytes: usize) -> Self {
        Self {
            max_entries,
            max_units_per_entry,
            max_name_bytes,
        }
    }
}

#[cfg(feature = "potion")]
fn map_potion_err(err: RustPotionError) -> PyErr {
    match &err {
        RustPotionError::Io { source, .. }
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            PyFileNotFoundError::new_err(err.to_string())
        }
        RustPotionError::Io { .. } => PyOSError::new_err(err.to_string()),
        RustPotionError::FileTooLarge { .. } => PyMemoryError::new_err(err.to_string()),
        RustPotionError::Json { .. }
        | RustPotionError::InvalidConfig(_)
        | RustPotionError::Tokenizer(_) => PyValueError::new_err(err.to_string()),
        RustPotionError::Onnx(_)
        | RustPotionError::InvalidLogits(_)
        | RustPotionError::EmptyCandidates => PyRuntimeError::new_err(err.to_string()),
    }
}

/// Optional neural disambiguation backend (`PotionBackend`, feature-gated via `potion`).
#[pyclass(name = "PotionBackend", frozen, module = "quantulum_rs")]
pub struct PyPotionBackend {
    #[cfg(feature = "potion")]
    inner: Arc<RustPotionDisambiguator>,
}

#[cfg(feature = "potion")]
#[pymethods]
impl PyPotionBackend {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        model_dir=None,
        *,
        model_path=None,
        tokenizer_path=None,
        labels_path=None,
        config_path=None,
        ort_dylib_path=None,
        intra_threads=4,
        fallback_policy="heuristic"
    ))]
    fn new(
        py: Python<'_>,
        model_dir: Option<PathBuf>,
        model_path: Option<PathBuf>,
        tokenizer_path: Option<PathBuf>,
        labels_path: Option<PathBuf>,
        config_path: Option<PathBuf>,
        ort_dylib_path: Option<PathBuf>,
        intra_threads: usize,
        fallback_policy: &str,
    ) -> PyResult<Self> {
        let policy = match fallback_policy {
            "heuristic" => RustFallbackPolicy::Heuristic,
            "first_candidate" => RustFallbackPolicy::FirstCandidate,
            _ => {
                return Err(PyValueError::new_err(format!(
                    "unsupported fallback_policy {fallback_policy:?}; expected \"heuristic\" or \"first_candidate\""
                )));
            }
        };
        let options = RustPotionOptions {
            intra_threads,
            fallback_policy: policy,
        };

        let inner = py
            .detach(|| -> Result<RustPotionDisambiguator, RustPotionError> {
                if let Some(ref dylib) = ort_dylib_path {
                    init_ort_from_path(dylib)?;
                }
                match (model_dir, model_path, tokenizer_path, labels_path) {
                    (Some(dir), None, None, None) => {
                        RustPotionDisambiguator::from_dir_with_options(dir, options)
                    }
                    (None, Some(mp), Some(tp), Some(lp)) => {
                        RustPotionDisambiguator::from_paths(
                            mp,
                            tp,
                            lp,
                            config_path.as_deref(),
                            options,
                        )
                    }
                    (Some(_), _, _, _) => Err(RustPotionError::InvalidConfig(
                        "pass either model_dir or explicit (model_path, tokenizer_path, labels_path), not both".to_string(),
                    )),
                    (None, _, _, _) => Err(RustPotionError::InvalidConfig(
                        "must provide either model_dir or all of model_path, tokenizer_path, and labels_path".to_string(),
                    )),
                }
            })
            .map_err(map_potion_err)?;

        Ok(Self {
            inner: Arc::new(inner),
        })
    }

    #[getter]
    fn labels(&self) -> Vec<String> {
        self.inner.labels().to_vec()
    }

    #[getter]
    fn text_mode(&self) -> String {
        self.inner.config().text_mode.clone()
    }

    #[getter]
    fn use_case(&self) -> bool {
        self.inner.config().use_case
    }

    #[getter]
    fn quantized(&self) -> bool {
        self.inner.config().quantized
    }

    fn __repr__(&self) -> String {
        format!(
            "PotionBackend(labels={}, text_mode={:?}, use_case={}, quantized={})",
            self.inner.labels().len(),
            self.inner.config().text_mode,
            self.inner.config().use_case,
            self.inner.config().quantized
        )
    }
}

#[cfg(not(feature = "potion"))]
#[pymethods]
impl PyPotionBackend {
    #[new]
    #[allow(unused_variables, clippy::too_many_arguments)]
    #[pyo3(signature = (
        model_dir=None,
        *,
        model_path=None,
        tokenizer_path=None,
        labels_path=None,
        config_path=None,
        ort_dylib_path=None,
        intra_threads=4,
        fallback_policy="heuristic"
    ))]
    fn new(
        model_dir: Option<&Bound<'_, PyAny>>,
        model_path: Option<&Bound<'_, PyAny>>,
        tokenizer_path: Option<&Bound<'_, PyAny>>,
        labels_path: Option<&Bound<'_, PyAny>>,
        config_path: Option<&Bound<'_, PyAny>>,
        ort_dylib_path: Option<&Bound<'_, PyAny>>,
        intra_threads: usize,
        fallback_policy: &str,
    ) -> PyResult<Self> {
        Err(PyRuntimeError::new_err(
            "quantulum_rs was built without the optional 'potion' neural feature; rebuild with `maturin build --release --features potion` (and provide ONNX Runtime + local Potion model artifacts) to enable PotionBackend",
        ))
    }

    fn __repr__(&self) -> &'static str {
        "PotionBackend(unavailable)"
    }
}

/// Returns `True` when this `quantulum_rs` wheel was compiled with the `potion` neural backend.
#[pyfunction]
fn is_potion_available() -> bool {
    cfg!(feature = "potion")
}

/// Configurable, immutable, thread-safe (`Send + Sync`) quantity parser.
#[pyclass(name = "QuantulumParser", frozen, module = "quantulum_rs")]
pub struct PyQuantulumParser {
    inner: Arc<RustParser>,
}

#[pymethods]
impl PyQuantulumParser {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        *,
        lang="en_US",
        entities_json=None,
        units_json=None,
        use_general_units=true,
        registry_limits=None,
        common_words=None,
        common_words_limits=None,
        context_dataset_json=None,
        context_limits=None,
        strict_compound_delimiters=false,
        aggregate_compounds=false,
        unit_preferences=None,
        unit_preference_limits=None,
        potion_backend=None,
        decimal_separator=None,
        grouping_separator=None
    ))]
    fn new(
        lang: &str,
        entities_json: Option<&str>,
        units_json: Option<&str>,
        use_general_units: bool,
        registry_limits: Option<PyRegistryLimits>,
        common_words: Option<Vec<String>>,
        common_words_limits: Option<PyCommonWordsLimits>,
        context_dataset_json: Option<&str>,
        context_limits: Option<PyContextDatasetLimits>,
        strict_compound_delimiters: bool,
        aggregate_compounds: bool,
        unit_preferences: Option<&Bound<'_, PyAny>>,
        unit_preference_limits: Option<PyUnitPreferenceLimits>,
        potion_backend: Option<&PyPotionBackend>,
        decimal_separator: Option<&str>,
        grouping_separator: Option<&str>,
    ) -> PyResult<Self> {
        let canon_lang = quantulum_rs::validate_language_id(lang).map_err(map_quantulum_err)?;

        let reg_limits = registry_limits
            .as_ref()
            .map(RustRegistryLimits::from)
            .unwrap_or_default();

        let has_custom_reg = entities_json.is_some() || units_json.is_some() || !use_general_units;
        let mut builder = if has_custom_reg {
            let mut rb = RegistryBuilder::new(lang)
                .with_limits(reg_limits)
                .use_general_entities(use_general_units)
                .use_language_entities(use_general_units)
                .use_general_units(use_general_units)
                .use_language_units(use_general_units);
            if let Some(ej) = entities_json {
                rb = rb.with_custom_entities_json(ej);
            }
            if let Some(uj) = units_json {
                rb = rb.with_custom_units_json(uj);
            }
            let reg = Arc::new(rb.build().map_err(map_quantulum_err)?);
            RustParser::builder().language(canon_lang).registry(reg)
        } else {
            RustParser::builder().language(canon_lang)
        };

        if decimal_separator.is_some() || grouping_separator.is_some() {
            let dec = match decimal_separator {
                None | Some(".") => DecimalSeparator::Dot,
                Some(",") => DecimalSeparator::Comma,
                Some(other) => {
                    return Err(PyValueError::new_err(format!(
                        "unsupported decimal_separator {other:?}; expected '.' or ','"
                    )));
                }
            };
            let grp = match grouping_separator {
                None => match dec {
                    DecimalSeparator::Dot => GroupingSeparator::Comma,
                    DecimalSeparator::Comma => GroupingSeparator::Dot,
                },
                Some(",") => GroupingSeparator::Comma,
                Some(".") => GroupingSeparator::Dot,
                Some(" ") => GroupingSeparator::Space,
                Some("\u{00A0}") => GroupingSeparator::Nbsp,
                Some("none") | Some("") => GroupingSeparator::None,
                Some(other) => {
                    return Err(PyValueError::new_err(format!(
                        "unsupported grouping_separator {other:?}"
                    )));
                }
            };
            let loc = LocaleFormat::new(dec, grp, true, true).map_err(map_quantulum_err)?;
            builder = builder.locale_format(loc);
        }

        if let Some(words) = common_words {
            let cw_limits = common_words_limits
                .as_ref()
                .map(RustCommonWordsLimits::from)
                .unwrap_or_default();
            let cw_txt = words.join("\n");
            let cw =
                CommonWords::from_txt_with_limits(&cw_txt, cw_limits).map_err(map_quantulum_err)?;
            builder = builder.common_words(cw);
        }

        if let Some(ctx_json) = context_dataset_json {
            let ds_limits = context_limits
                .as_ref()
                .map(RustContextDatasetLimits::from)
                .unwrap_or_default();
            let ds = ContextDataset::from_json_with_limits(ctx_json, ds_limits)
                .map_err(map_quantulum_err)?;
            builder = builder.context_dataset(Arc::new(ds));
        }

        if let Some(prefs_obj) = unit_preferences {
            let pref_limits = unit_preference_limits
                .as_ref()
                .map(RustUnitPreferenceLimits::from)
                .unwrap_or_default();
            let mut prefs = UnitPreferences::with_limits(pref_limits);
            if let Ok(dict) = prefs_obj.cast::<PyDict>() {
                for (k, v) in dict.iter() {
                    let key: String = k.extract()?;
                    let list: Vec<String> = v.extract()?;
                    let refs: Vec<&str> = list.iter().map(String::as_str).collect();
                    if key == "*" {
                        prefs.prefer_units(&refs).map_err(map_quantulum_err)?;
                    } else {
                        prefs
                            .prefer_for_surface(key, &refs)
                            .map_err(map_quantulum_err)?;
                    }
                }
            } else if let Ok(list) = prefs_obj.extract::<Vec<String>>() {
                let refs: Vec<&str> = list.iter().map(String::as_str).collect();
                prefs.prefer_units(&refs).map_err(map_quantulum_err)?;
            } else {
                return Err(PyTypeError::new_err(
                    "unit_preferences must be a dict[str, list[str]] or sequence of str",
                ));
            }
            builder = builder.unit_preferences(prefs);
        }

        if let Some(pb) = potion_backend {
            #[cfg(feature = "potion")]
            {
                let disambig = Arc::clone(&pb.inner) as Arc<dyn RustDisambiguator>;
                builder = builder.disambiguator(disambig);
            }
            #[cfg(not(feature = "potion"))]
            {
                let _ = pb;
                return Err(PyRuntimeError::new_err(
                    "quantulum_rs was built without the optional 'potion' neural feature",
                ));
            }
        }

        let builder = builder
            .strict_compound_delimiters(strict_compound_delimiters)
            .aggregate_compounds(aggregate_compounds);
        let parser = builder.build().map_err(map_quantulum_err)?;
        Ok(Self {
            inner: Arc::new(parser),
        })
    }

    #[getter]
    fn strict_compound_delimiters(&self) -> bool {
        self.inner.strict_compound_delimiters()
    }

    #[getter]
    fn aggregate_compounds(&self) -> bool {
        self.inner.aggregate_compounds()
    }

    #[getter]
    fn language(&self) -> &str {
        self.inner.language()
    }

    #[getter]
    fn decimal_separator(&self) -> &'static str {
        match self.inner.locale_format().decimal_separator {
            DecimalSeparator::Dot => ".",
            DecimalSeparator::Comma => ",",
        }
    }

    #[getter]
    fn grouping_separator(&self) -> &'static str {
        match self.inner.locale_format().grouping_separator {
            GroupingSeparator::Comma => ",",
            GroupingSeparator::Dot => ".",
            GroupingSeparator::Space => " ",
            GroupingSeparator::Nbsp => "\u{00A0}",
            GroupingSeparator::None => "none",
        }
    }

    /// Parses `text` into a list of [`Quantity`] objects (releasing the Python GIL).
    fn parse(&self, py: Python<'_>, text: &str) -> PyResult<Vec<PyQuantity>> {
        let parser = Arc::clone(&self.inner);
        let quantities = py
            .detach(|| parser.parse(text))
            .map_err(map_quantulum_err)?;
        Ok(quantities.iter().map(PyQuantity::from).collect())
    }

    /// Parses `text` and returns a [`StructuredExtraction`] containing the
    /// standard quantities alongside opt-in structured forms (releasing the GIL).
    fn parse_structured(&self, py: Python<'_>, text: &str) -> PyResult<PyStructuredExtraction> {
        let parser = Arc::clone(&self.inner);
        let extraction = py
            .detach(|| parser.parse_structured(text))
            .map_err(map_quantulum_err)?;
        Ok(PyStructuredExtraction::from(&extraction))
    }

    /// Converts `value` from `from_unit` to `to_unit` using this parser's registry.
    fn convert_value(&self, value: f64, from_unit: &str, to_unit: &str) -> PyResult<f64> {
        self.inner
            .convert_value(value, from_unit, to_unit)
            .map_err(map_conversion_err)
    }

    /// Converts a temperature difference `delta` between temperature units using this parser's registry.
    fn convert_temperature_difference(
        &self,
        delta: f64,
        from_unit: &str,
        to_unit: &str,
    ) -> PyResult<f64> {
        self.inner
            .convert_temperature_difference(delta, from_unit, to_unit)
            .map_err(map_conversion_err)
    }

    /// Returns `True` if `from_unit` and `to_unit` are convertible within this parser's registry.
    fn can_convert(&self, from_unit: &str, to_unit: &str) -> bool {
        self.inner.can_convert(from_unit, to_unit)
    }

    /// Converts `quantity` to `to_unit` using this parser's registry.
    fn convert_quantity(&self, quantity: &PyQuantity, to_unit: &str) -> PyResult<PyQuantity> {
        let converted = self
            .inner
            .convert_quantity(&RustQuantity::from(quantity), to_unit)
            .map_err(map_conversion_err)?;
        Ok(PyQuantity::from(&converted))
    }

    /// Parses a sequence of `texts` in order (releasing the Python GIL during Rust parsing).
    fn parse_many(
        &self,
        py: Python<'_>,
        texts: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<Vec<PyQuantity>>> {
        let mut arena = String::new();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for item in texts.try_iter()? {
            if spans.len() >= MAX_BATCH_TEXTS {
                return Err(PyMemoryError::new_err(format!(
                    "batch exceeds maximum allowed length of {MAX_BATCH_TEXTS} texts"
                )));
            }
            let obj = item?;
            let s: &str = obj.extract()?;
            let start = arena.len();
            arena.push_str(s);
            spans.push((start, arena.len()));
        }
        let parser = Arc::clone(&self.inner);
        let batch = py
            .detach(|| -> Result<Vec<Vec<RustQuantity>>, QuantulumError> {
                let mut out = Vec::with_capacity(spans.len());
                for &(start, end) in &spans {
                    out.push(parser.parse(&arena[start..end])?);
                }
                Ok(out)
            })
            .map_err(map_quantulum_err)?;
        Ok(batch
            .iter()
            .map(|qs| qs.iter().map(PyQuantity::from).collect())
            .collect())
    }

    /// Parses `text` in a single pass with granular `SourceMetadata` populated.
    fn parse_with_metadata(&self, py: Python<'_>, text: &str) -> PyResult<Vec<PyQuantity>> {
        let parser = Arc::clone(&self.inner);
        let quantities = py
            .detach(|| parser.parse_with_metadata(text))
            .map_err(map_quantulum_err)?;
        Ok(quantities.iter().map(PyQuantity::from).collect())
    }

    /// Parses `text` and returns `(quantities, diagnostics)` with opt-in disambiguation diagnostics.
    fn parse_with_diagnostics(
        &self,
        py: Python<'_>,
        text: &str,
    ) -> PyResult<(Vec<PyQuantity>, Vec<PyDisambiguationDiagnostic>)> {
        let parser = Arc::clone(&self.inner);
        let (quantities, diagnostics) = py
            .detach(|| parser.parse_with_diagnostics(text))
            .map_err(map_quantulum_err)?;
        Ok((
            quantities.iter().map(PyQuantity::from).collect(),
            diagnostics
                .iter()
                .map(PyDisambiguationDiagnostic::from)
                .collect(),
        ))
    }

    /// Parses a sequence of `texts` in order with granular `SourceMetadata` populated.
    fn parse_many_with_metadata(
        &self,
        py: Python<'_>,
        texts: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<Vec<PyQuantity>>> {
        let mut arena = String::new();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for item in texts.try_iter()? {
            if spans.len() >= MAX_BATCH_TEXTS {
                return Err(PyMemoryError::new_err(format!(
                    "batch exceeds maximum allowed length of {MAX_BATCH_TEXTS} texts"
                )));
            }
            let obj = item?;
            let s: &str = obj.extract()?;
            let start = arena.len();
            arena.push_str(s);
            spans.push((start, arena.len()));
        }
        let parser = Arc::clone(&self.inner);
        let batch = py
            .detach(
                || -> Result<Vec<Vec<RustAnnotatedQuantity>>, QuantulumError> {
                    let mut out = Vec::with_capacity(spans.len());
                    for &(start, end) in &spans {
                        out.push(parser.parse_with_metadata(&arena[start..end])?);
                    }
                    Ok(out)
                },
            )
            .map_err(map_quantulum_err)?;
        Ok(batch
            .iter()
            .map(|qs| qs.iter().map(PyQuantity::from).collect())
            .collect())
    }

    fn inline_parse(&self, py: Python<'_>, text: &str) -> PyResult<String> {
        let parser = Arc::clone(&self.inner);
        py.detach(|| parser.inline_parse(text))
            .map_err(map_quantulum_err)
    }

    fn inline_parse_and_replace(&self, py: Python<'_>, text: &str) -> PyResult<String> {
        let parser = Arc::clone(&self.inner);
        py.detach(|| parser.inline_parse_and_replace(text))
            .map_err(map_quantulum_err)
    }

    fn inline_parse_and_expand(&self, py: Python<'_>, text: &str) -> PyResult<String> {
        let parser = Arc::clone(&self.inner);
        py.detach(|| parser.inline_parse_and_expand(text))
            .map_err(map_quantulum_err)
    }

    fn __repr__(&self) -> String {
        format!(
            "QuantulumParser(lang={:?}, units={})",
            self.inner.registry().lang,
            self.inner.registry().units.names.len()
        )
    }
}

/// Extracts `Quantity` objects from English (`en_US`) text, releasing the Python GIL.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn parse(py: Python<'_>, text: &str, lang: &str) -> PyResult<Vec<PyQuantity>> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    let quantities = py
        .detach(|| quantulum_rs::parse(text))
        .map_err(map_quantulum_err)?;
    Ok(quantities.iter().map(PyQuantity::from).collect())
}

/// Extracts `Quantity` objects for each string in `texts`, preserving input order
/// and releasing the Python GIL during Rust parsing.
#[pyfunction]
#[pyo3(signature = (texts, lang="en_US"))]
fn parse_many(
    py: Python<'_>,
    texts: &Bound<'_, PyAny>,
    lang: &str,
) -> PyResult<Vec<Vec<PyQuantity>>> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    let mut arena = String::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for item in texts.try_iter()? {
        if spans.len() >= MAX_BATCH_TEXTS {
            return Err(PyMemoryError::new_err(format!(
                "batch exceeds maximum allowed length of {MAX_BATCH_TEXTS} texts"
            )));
        }
        let obj = item?;
        let s: &str = obj.extract()?;
        let start = arena.len();
        arena.push_str(s);
        spans.push((start, arena.len()));
    }
    let batch = py
        .detach(|| -> Result<Vec<Vec<RustQuantity>>, QuantulumError> {
            let mut out = Vec::with_capacity(spans.len());
            for &(start, end) in &spans {
                out.push(quantulum_rs::parse(&arena[start..end])?);
            }
            Ok(out)
        })
        .map_err(map_quantulum_err)?;
    Ok(batch
        .iter()
        .map(|qs| qs.iter().map(PyQuantity::from).collect())
        .collect())
}

/// Extracts `Quantity` objects with granular `SourceMetadata` from English (`en_US`) text.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn parse_with_metadata(py: Python<'_>, text: &str, lang: &str) -> PyResult<Vec<PyQuantity>> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    let quantities = py
        .detach(|| quantulum_rs::parse_with_metadata(text))
        .map_err(map_quantulum_err)?;
    Ok(quantities.iter().map(PyQuantity::from).collect())
}

/// Extracts `Quantity` objects with granular `SourceMetadata` for each string in `texts`.
#[pyfunction]
#[pyo3(signature = (texts, lang="en_US"))]
fn parse_many_with_metadata(
    py: Python<'_>,
    texts: &Bound<'_, PyAny>,
    lang: &str,
) -> PyResult<Vec<Vec<PyQuantity>>> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    let mut arena = String::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for item in texts.try_iter()? {
        if spans.len() >= MAX_BATCH_TEXTS {
            return Err(PyMemoryError::new_err(format!(
                "batch exceeds maximum allowed length of {MAX_BATCH_TEXTS} texts"
            )));
        }
        let obj = item?;
        let s: &str = obj.extract()?;
        let start = arena.len();
        arena.push_str(s);
        spans.push((start, arena.len()));
    }
    let batch = py
        .detach(
            || -> Result<Vec<Vec<RustAnnotatedQuantity>>, QuantulumError> {
                let mut out = Vec::with_capacity(spans.len());
                for &(start, end) in &spans {
                    out.push(quantulum_rs::parse_with_metadata(&arena[start..end])?);
                }
                Ok(out)
            },
        )
        .map_err(map_quantulum_err)?;
    Ok(batch
        .iter()
        .map(|qs| qs.iter().map(PyQuantity::from).collect())
        .collect())
}

/// Inserts `{<spoken>}` annotations after each extracted quantity span.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn inline_parse(py: Python<'_>, text: &str, lang: &str) -> PyResult<String> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    py.detach(|| quantulum_rs::inline_parse(text))
        .map_err(map_quantulum_err)
}

/// Replaces each extracted quantity span with its spoken representation.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn inline_parse_and_replace(py: Python<'_>, text: &str, lang: &str) -> PyResult<String> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    py.detach(|| quantulum_rs::inline_parse_and_replace(text))
        .map_err(map_quantulum_err)
}

/// Replaces each extracted quantity span with its spoken representation.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn inline_parse_and_expand(py: Python<'_>, text: &str, lang: &str) -> PyResult<String> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    py.detach(|| quantulum_rs::inline_parse_and_expand(text))
        .map_err(map_quantulum_err)
}

/// A range endpoint pairing a primary quantity with an optional equivalent-unit quantity.
#[pyclass(
    name = "RangeEndpoint",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyRangeEndpoint {
    #[pyo3(get)]
    pub primary: PyQuantity,
    #[pyo3(get)]
    pub equivalent: Option<PyQuantity>,
}

impl From<&RustRangeEndpoint> for PyRangeEndpoint {
    fn from(ep: &RustRangeEndpoint) -> Self {
        Self {
            primary: PyQuantity::from(&ep.primary),
            equivalent: ep.equivalent.as_ref().map(PyQuantity::from),
        }
    }
}

#[pymethods]
impl PyRangeEndpoint {
    fn __repr__(&self) -> String {
        format!(
            "RangeEndpoint(primary={:?}, equivalent={:?})",
            self.primary, self.equivalent
        )
    }
}

/// An interval pairing two endpoints that may carry parenthesized equivalent-unit annotations.
#[pyclass(
    name = "EquivalentRange",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyEquivalentRange {
    #[pyo3(get)]
    pub low: PyRangeEndpoint,
    #[pyo3(get)]
    pub high: PyRangeEndpoint,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustEquivalentRange> for PyEquivalentRange {
    fn from(r: &RustEquivalentRange) -> Self {
        Self {
            low: PyRangeEndpoint::from(&r.low),
            high: PyRangeEndpoint::from(&r.high),
            surface: r.surface.clone(),
            span: r.span,
        }
    }
}

#[pymethods]
impl PyEquivalentRange {
    fn __repr__(&self) -> String {
        format!(
            "EquivalentRange(surface={:?}, span={:?})",
            self.surface, self.span
        )
    }
}

/// A vague lexical quantity expression (e.g., "a couple hundred years").
#[pyclass(
    name = "VagueQuantity",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyVagueQuantity {
    #[pyo3(get)]
    pub lexical_expression: String,
    #[pyo3(get)]
    pub precision: String,
    #[pyo3(get)]
    pub approximate_value: Option<f64>,
    #[pyo3(get)]
    pub bounds: Option<(f64, f64)>,
    #[pyo3(get)]
    pub unit: PyUnit,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustVagueQuantity> for PyVagueQuantity {
    fn from(v: &RustVagueQuantity) -> Self {
        let precision = match v.precision {
            RustVaguePrecision::Approximate => "approximate".to_string(),
            RustVaguePrecision::Indeterminate => "indeterminate".to_string(),
        };
        Self {
            lexical_expression: v.lexical_expression.clone(),
            precision,
            approximate_value: v.approximate_value,
            bounds: v.bounds,
            unit: PyUnit::from(&v.unit),
            surface: v.surface.clone(),
            span: v.span,
        }
    }
}

#[pymethods]
impl PyVagueQuantity {
    fn __repr__(&self) -> String {
        format!(
            "VagueQuantity(lexical_expression={:?}, precision={:?}, unit={:?}, span={:?})",
            self.lexical_expression, self.precision, self.unit.name, self.span
        )
    }
}

/// A single axis in a multi-axis geometric dimension expression.
#[pyclass(
    name = "DimensionAxis",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyDimensionAxis {
    #[pyo3(get)]
    pub value: f64,
    #[pyo3(get)]
    pub unit: PyUnit,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustDimensionAxis> for PyDimensionAxis {
    fn from(a: &RustDimensionAxis) -> Self {
        Self {
            value: a.value,
            unit: PyUnit::from(&a.unit),
            surface: a.surface.clone(),
            span: a.span,
        }
    }
}

#[pymethods]
impl PyDimensionAxis {
    fn __repr__(&self) -> String {
        format!(
            "DimensionAxis(value={}, unit={:?}, span={:?})",
            self.value, self.unit.name, self.span
        )
    }
}

/// A multi-axis geometric measurement (e.g., "16 x 18 inches", "10 x 20 x 30 cm").
#[pyclass(
    name = "GeometricDimension",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyGeometricDimension {
    #[pyo3(get)]
    pub axes: Vec<PyDimensionAxis>,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustGeometricDimension> for PyGeometricDimension {
    fn from(g: &RustGeometricDimension) -> Self {
        Self {
            axes: g.axes.iter().map(PyDimensionAxis::from).collect(),
            surface: g.surface.clone(),
            span: g.span,
        }
    }
}

#[pymethods]
impl PyGeometricDimension {
    fn __repr__(&self) -> String {
        format!(
            "GeometricDimension(axes={}, surface={:?}, span={:?})",
            self.axes.len(),
            self.surface,
            self.span
        )
    }
}

/// A unit recognized without an explicit numerical value in measurement context (`GH #226`).
#[pyclass(
    name = "BareUnit",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyBareUnit {
    #[pyo3(get)]
    pub unit: PyUnit,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustBareUnit> for PyBareUnit {
    fn from(b: &RustBareUnit) -> Self {
        Self {
            unit: PyUnit::from(&b.unit),
            surface: b.surface.clone(),
            span: b.span,
        }
    }
}

#[pymethods]
impl PyBareUnit {
    fn __repr__(&self) -> String {
        format!(
            "BareUnit(unit={:?}, surface={:?}, span={:?})",
            self.unit.name, self.surface, self.span
        )
    }
}

/// A defensible unit-first construction (`GH #168`), e.g. "on day 5", "week 3".
#[pyclass(
    name = "PrecedingUnit",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyPrecedingUnit {
    #[pyo3(get)]
    pub unit: PyUnit,
    #[pyo3(get)]
    pub index: f64,
    #[pyo3(get)]
    pub kind: String,
    #[pyo3(get)]
    pub unit_surface: String,
    #[pyo3(get)]
    pub number_surface: String,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustPrecedingUnit> for PyPrecedingUnit {
    fn from(p: &RustPrecedingUnit) -> Self {
        let kind = match p.kind {
            RustPrecedingUnitKind::TemporalIndex => "temporal_index".to_string(),
        };
        Self {
            unit: PyUnit::from(&p.unit),
            index: p.index,
            kind,
            unit_surface: p.unit_surface.clone(),
            number_surface: p.number_surface.clone(),
            surface: p.surface.clone(),
            span: p.span,
        }
    }
}

#[pymethods]
impl PyPrecedingUnit {
    fn __repr__(&self) -> String {
        format!(
            "PrecedingUnit(unit={:?}, index={}, kind={:?}, surface={:?}, span={:?})",
            self.unit.name, self.index, self.kind, self.surface, self.span
        )
    }
}

/// A conservatively extracted counted noun (`GH #25`), e.g. "50 cars", "200 people".
#[pyclass(
    name = "CountedEntity",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyCountedEntity {
    #[pyo3(get)]
    pub value: f64,
    #[pyo3(get)]
    pub noun: String,
    #[pyo3(get)]
    pub surface: String,
    #[pyo3(get)]
    pub span: (usize, usize),
}

impl From<&RustCountedEntity> for PyCountedEntity {
    fn from(c: &RustCountedEntity) -> Self {
        Self {
            value: c.value,
            noun: c.noun.clone(),
            surface: c.surface.clone(),
            span: c.span,
        }
    }
}

#[pymethods]
impl PyCountedEntity {
    fn __repr__(&self) -> String {
        format!(
            "CountedEntity(value={}, noun={:?}, surface={:?}, span={:?})",
            self.value, self.noun, self.surface, self.span
        )
    }
}

/// Opt-in structured extraction result combining ordinary quantities with
/// equivalent-unit ranges, vague lexical expressions, geometric dimensions,
/// bare units, preceding units, and counted entities.
#[pyclass(
    name = "StructuredExtraction",
    frozen,
    from_py_object,
    module = "quantulum_rs"
)]
#[derive(Debug, Clone)]
pub struct PyStructuredExtraction {
    #[pyo3(get)]
    pub quantities: Vec<PyQuantity>,
    #[pyo3(get)]
    pub equivalent_ranges: Vec<PyEquivalentRange>,
    #[pyo3(get)]
    pub vague_quantities: Vec<PyVagueQuantity>,
    #[pyo3(get)]
    pub geometric_dimensions: Vec<PyGeometricDimension>,
    #[pyo3(get)]
    pub bare_units: Vec<PyBareUnit>,
    #[pyo3(get)]
    pub preceding_units: Vec<PyPrecedingUnit>,
    #[pyo3(get)]
    pub counted_entities: Vec<PyCountedEntity>,
}

impl From<&RustStructuredExtraction> for PyStructuredExtraction {
    fn from(s: &RustStructuredExtraction) -> Self {
        Self {
            quantities: s.quantities.iter().map(PyQuantity::from).collect(),
            equivalent_ranges: s
                .equivalent_ranges
                .iter()
                .map(PyEquivalentRange::from)
                .collect(),
            vague_quantities: s
                .vague_quantities
                .iter()
                .map(PyVagueQuantity::from)
                .collect(),
            geometric_dimensions: s
                .geometric_dimensions
                .iter()
                .map(PyGeometricDimension::from)
                .collect(),
            bare_units: s.bare_units.iter().map(PyBareUnit::from).collect(),
            preceding_units: s
                .preceding_units
                .iter()
                .map(PyPrecedingUnit::from)
                .collect(),
            counted_entities: s
                .counted_entities
                .iter()
                .map(PyCountedEntity::from)
                .collect(),
        }
    }
}

#[pymethods]
impl PyStructuredExtraction {
    fn __repr__(&self) -> String {
        format!(
            "StructuredExtraction(quantities={}, equivalent_ranges={}, vague_quantities={}, geometric_dimensions={})",
            self.quantities.len(),
            self.equivalent_ranges.len(),
            self.vague_quantities.len(),
            self.geometric_dimensions.len(),
        )
    }
}

/// Extracts structured measurements (quantities, equivalent-unit ranges,
/// vague lexical expressions, and geometric dimensions) from `text`.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn parse_structured(py: Python<'_>, text: &str, lang: &str) -> PyResult<PyStructuredExtraction> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    let extraction = py
        .detach(|| quantulum_rs::parse_structured(text))
        .map_err(map_quantulum_err)?;
    Ok(PyStructuredExtraction::from(&extraction))
}

/// Ranked candidate entry in `DisambiguationDiagnostic`.
#[pyclass(name = "DisambiguationCandidateScore", module = "quantulum_rs._native", from_py_object)]
#[derive(Clone)]
struct PyDisambiguationCandidateScore {
    #[pyo3(get)]
    name: String,
    #[pyo3(get)]
    entity: String,
    #[pyo3(get)]
    relative_score: f64,
    #[pyo3(get)]
    dataset_overlap_count: usize,
}

impl From<&RustCandidateScore> for PyDisambiguationCandidateScore {
    fn from(s: &RustCandidateScore) -> Self {
        Self {
            name: s.name.clone(),
            entity: s.entity.clone(),
            relative_score: s.relative_score,
            dataset_overlap_count: s.dataset_overlap_count,
        }
    }
}

#[pymethods]
impl PyDisambiguationCandidateScore {
    fn __repr__(&self) -> String {
        format!(
            "DisambiguationCandidateScore(name={:?}, entity={:?}, relative_score={})",
            self.name, self.entity, self.relative_score
        )
    }
}

/// Opt-in diagnostic trace for a single disambiguated `Quantity`.
#[pyclass(name = "DisambiguationDiagnostic", module = "quantulum_rs._native", from_py_object)]
#[derive(Clone)]
struct PyDisambiguationDiagnostic {
    #[pyo3(get)]
    surface: String,
    #[pyo3(get)]
    span: (usize, usize),
    #[pyo3(get)]
    selected_unit: String,
    #[pyo3(get)]
    selected_entity: String,
    #[pyo3(get)]
    backend: String,
    #[pyo3(get)]
    used_fallback: bool,
    #[pyo3(get)]
    evidence_tokens: Vec<String>,
    #[pyo3(get)]
    unit_candidates: Vec<PyDisambiguationCandidateScore>,
    #[pyo3(get)]
    entity_candidates: Vec<PyDisambiguationCandidateScore>,
}

impl From<&RustDiagnostic> for PyDisambiguationDiagnostic {
    fn from(d: &RustDiagnostic) -> Self {
        Self {
            surface: d.surface.clone(),
            span: d.span,
            selected_unit: d.selected_unit.clone(),
            selected_entity: d.selected_entity.clone(),
            backend: d.backend.clone(),
            used_fallback: d.used_fallback,
            evidence_tokens: d.evidence_tokens.clone(),
            unit_candidates: d
                .unit_candidates
                .iter()
                .map(PyDisambiguationCandidateScore::from)
                .collect(),
            entity_candidates: d
                .entity_candidates
                .iter()
                .map(PyDisambiguationCandidateScore::from)
                .collect(),
        }
    }
}

#[pymethods]
impl PyDisambiguationDiagnostic {
    fn __repr__(&self) -> String {
        format!(
            "DisambiguationDiagnostic(selected_unit={:?}, backend={:?}, used_fallback={})",
            self.selected_unit, self.backend, self.used_fallback
        )
    }
}

/// Parses `text` and returns `(quantities, diagnostics)` using the shared `en_US` registry.
#[pyfunction]
#[pyo3(signature = (text, lang="en_US"))]
fn parse_with_diagnostics(
    py: Python<'_>,
    text: &str,
    lang: &str,
) -> PyResult<(Vec<PyQuantity>, Vec<PyDisambiguationDiagnostic>)> {
    if lang != "en_US" {
        return Err(PyValueError::new_err(format!(
            "unsupported language {lang:?}; only \"en_US\" is supported"
        )));
    }
    let (quantities, diagnostics) = py
        .detach(|| quantulum_rs::parse_with_diagnostics(text))
        .map_err(map_quantulum_err)?;
    Ok((
        quantities.iter().map(PyQuantity::from).collect(),
        diagnostics
            .iter()
            .map(PyDisambiguationDiagnostic::from)
            .collect(),
    ))
}

/// Returns the list of production-supported language identifiers.
#[pyfunction]
fn supported_languages() -> Vec<&'static str> {
    quantulum_rs::supported_languages().to_vec()
}

/// Converts numeric `value` from `from_unit` to `to_unit` using the shared `en_US` registry.
#[pyfunction]
fn convert_value(value: f64, from_unit: &str, to_unit: &str) -> PyResult<f64> {
    quantulum_rs::convert_value(value, from_unit, to_unit).map_err(map_conversion_err)
}

/// Converts a temperature difference `delta` between temperature units using the shared `en_US` registry.
#[pyfunction]
fn convert_temperature_difference(delta: f64, from_unit: &str, to_unit: &str) -> PyResult<f64> {
    quantulum_rs::convert_temperature_difference(delta, from_unit, to_unit)
        .map_err(map_conversion_err)
}

/// Returns `True` if `from_unit` and `to_unit` are convertible within the shared `en_US` registry.
#[pyfunction]
fn can_convert(from_unit: &str, to_unit: &str) -> bool {
    quantulum_rs::can_convert(from_unit, to_unit)
}

/// Converts `quantity` to `to_unit` using the shared `en_US` registry.
#[pyfunction]
fn convert_quantity(quantity: &PyQuantity, to_unit: &str) -> PyResult<PyQuantity> {
    let converted = quantulum_rs::convert_quantity(&RustQuantity::from(quantity), to_unit)
        .map_err(map_conversion_err)?;
    Ok(PyQuantity::from(&converted))
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("POTION_AVAILABLE", cfg!(feature = "potion"))?;
    m.add_class::<PyPotionBackend>()?;
    m.add_class::<PyDimension>()?;
    m.add_class::<PyEntity>()?;
    m.add_class::<PyUnit>()?;
    m.add_class::<PySourceMetadata>()?;
    m.add_class::<PyQuantity>()?;
    m.add_class::<PyRangeEndpoint>()?;
    m.add_class::<PyEquivalentRange>()?;
    m.add_class::<PyVagueQuantity>()?;
    m.add_class::<PyDimensionAxis>()?;
    m.add_class::<PyGeometricDimension>()?;
    m.add_class::<PyBareUnit>()?;
    m.add_class::<PyPrecedingUnit>()?;
    m.add_class::<PyCountedEntity>()?;
    m.add_class::<PyStructuredExtraction>()?;
    m.add_class::<PyRegistryLimits>()?;
    m.add_class::<PyCommonWordsLimits>()?;
    m.add_class::<PyContextDatasetLimits>()?;
    m.add_class::<PyUnitPreferenceLimits>()?;
    m.add_class::<PyDisambiguationCandidateScore>()?;
    m.add_class::<PyDisambiguationDiagnostic>()?;
    m.add_class::<PyQuantulumParser>()?;
    m.add_function(wrap_pyfunction!(is_potion_available, m)?)?;
    m.add_function(wrap_pyfunction!(supported_languages, m)?)?;
    m.add_function(wrap_pyfunction!(convert_value, m)?)?;
    m.add_function(wrap_pyfunction!(convert_temperature_difference, m)?)?;
    m.add_function(wrap_pyfunction!(can_convert, m)?)?;
    m.add_function(wrap_pyfunction!(convert_quantity, m)?)?;
    m.add_function(wrap_pyfunction!(parse, m)?)?;
    m.add_function(wrap_pyfunction!(parse_many, m)?)?;
    m.add_function(wrap_pyfunction!(parse_with_metadata, m)?)?;
    m.add_function(wrap_pyfunction!(parse_many_with_metadata, m)?)?;
    m.add_function(wrap_pyfunction!(parse_structured, m)?)?;
    m.add_function(wrap_pyfunction!(parse_with_diagnostics, m)?)?;
    m.add_function(wrap_pyfunction!(inline_parse, m)?)?;
    m.add_function(wrap_pyfunction!(inline_parse_and_replace, m)?)?;
    m.add_function(wrap_pyfunction!(inline_parse_and_expand, m)?)?;
    Ok(())
}
