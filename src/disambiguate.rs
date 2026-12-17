//! Deterministic contextual disambiguation (`HeuristicDisambiguator` and
//! optional external `ContextDataset` loader).
//!
//! No restricted datasets (`wiki.json`, `usage.json`, `model.onnx`) are embedded.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::Deserialize;

use crate::entity::Entity;
use crate::error::QuantulumError;
use crate::measurement::Disambiguator;
use crate::registry::Registry;
use crate::unit::Unit;

/// Maximum context tokens inspected on each side of a measurement span.
const WINDOW_RADIUS_TOKENS: usize = 48;

/// Immediate-context distance threshold (in tokens) receiving highest lexical weight.
const IMMEDIATE_RADIUS_TOKENS: usize = 3;

/// Local-context distance threshold (in tokens) receiving medium lexical weight.
const LOCAL_RADIUS_TOKENS: usize = 8;

/// Ranked candidate entry in [`DisambiguationDiagnostic`].
#[derive(Debug, Clone, PartialEq)]
pub struct DisambiguationCandidateScore {
    /// Candidate unit or entity name.
    pub name: String,
    /// Associated entity name.
    pub entity: String,
    /// Relative heuristic/dataset ranking score (not a calibrated probability).
    pub relative_score: f64,
    /// Number of overlapping tokens when an external [`ContextDataset`] is attached.
    pub dataset_overlap_count: usize,
}

/// Opt-in diagnostic trace for a single disambiguated quantity (`Stage 27.3`).
#[derive(Debug, Clone, PartialEq)]
pub struct DisambiguationDiagnostic {
    /// Original matched surface string.
    pub surface: String,
    /// Unicode scalar half-open span `(start, end)`.
    pub span: (usize, usize),
    /// Winning unit name.
    pub selected_unit: String,
    /// Winning entity name.
    pub selected_entity: String,
    /// Disambiguation backend identifier (`"heuristic"`, `"potion"`, or `"custom"`).
    pub backend: String,
    /// True if selection relied on preference/alphabetical fallback because contextual evidence tied.
    pub used_fallback: bool,
    /// Matched contextual cue or dataset tokens in the context window.
    pub evidence_tokens: Vec<String>,
    /// Ranked unit candidates (highest-ranked first).
    pub unit_candidates: Vec<DisambiguationCandidateScore>,
    /// Ranked entity candidates (highest-ranked first).
    pub entity_candidates: Vec<DisambiguationCandidateScore>,
}

/// Resource limits for externally supplied [`ContextDataset`] JSON files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextDatasetLimits {
    /// Maximum JSON byte length (default: 10 MiB).
    pub max_json_bytes: usize,
    /// Maximum number of training/context entries (default: 50,000).
    pub max_entries: usize,
    /// Maximum tokens retained per entry (default: 2,048).
    pub max_tokens_per_entry: usize,
}

impl Default for ContextDatasetLimits {
    fn default() -> Self {
        Self {
            max_json_bytes: 10 * 1024 * 1024,
            max_entries: 50_000,
            max_tokens_per_entry: 2_048,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawContextEntry {
    unit: String,
    text: String,
}

/// Resource limits for user-configured [`UnitPreferences`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitPreferenceLimits {
    /// Maximum number of surface-scoped preference entries (default: 4,096).
    pub max_entries: usize,
    /// Maximum number of preferred unit names per entry or global list (default: 64).
    pub max_units_per_entry: usize,
    /// Maximum UTF-8 byte length of a surface key or preferred unit name (default: 256).
    pub max_name_bytes: usize,
}

impl Default for UnitPreferenceLimits {
    fn default() -> Self {
        Self {
            max_entries: 4_096,
            max_units_per_entry: 64,
            max_name_bytes: 256,
        }
    }
}

/// Ordered user preferences for ambiguous unit disambiguation (`GH #151`).
///
/// Preferences act as tie-breaking and fallback guidance after contextual evidence
/// (`ContextDataset` overlap and lexical cues) and before alphabetical fallback.
/// They never introduce candidates that were not recognized by the scanner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitPreferences {
    by_surface: HashMap<String, Vec<String>>,
    global: Vec<String>,
    limits: UnitPreferenceLimits,
}

impl UnitPreferences {
    /// Creates empty [`UnitPreferences`] with [`UnitPreferenceLimits::default`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates empty [`UnitPreferences`] with explicit [`UnitPreferenceLimits`].
    #[must_use]
    pub fn with_limits(limits: UnitPreferenceLimits) -> Self {
        Self {
            by_surface: HashMap::new(),
            global: Vec::new(),
            limits,
        }
    }

    /// Returns the configured [`UnitPreferenceLimits`].
    #[must_use]
    pub fn limits(&self) -> UnitPreferenceLimits {
        self.limits
    }

    /// Returns `true` if neither surface-scoped nor global preferences are configured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_surface.is_empty() && self.global.is_empty()
    }

    fn normalize_unit_list(&self, units: &[&str]) -> Result<Vec<String>, QuantulumError> {
        if units.len() > self.limits.max_units_per_entry {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "unit preferences per entry",
                limit: self.limits.max_units_per_entry,
                actual: units.len(),
            });
        }
        let mut out = Vec::with_capacity(units.len());
        let mut seen = HashSet::with_capacity(units.len());
        for &u in units {
            if u.is_empty() {
                return Err(QuantulumError::InvalidUnitPreference {
                    reason: "preferred unit name must not be empty",
                });
            }
            if u.len() > self.limits.max_name_bytes {
                return Err(QuantulumError::ResourceLimitExceeded {
                    kind: "unit preference name bytes",
                    limit: self.limits.max_name_bytes,
                    actual: u.len(),
                });
            }
            if seen.insert(u) {
                out.push(u.to_string());
            }
        }
        Ok(out)
    }

    /// Sets ordered preferred unit names for a specific unit `surface` or symbol (e.g. `"\""` or `"F"`).
    /// Duplicate unit names are deduplicated preserving first occurrence.
    pub fn prefer_for_surface(
        &mut self,
        surface: impl Into<String>,
        units: &[&str],
    ) -> Result<&mut Self, QuantulumError> {
        let surface = surface.into();
        if surface.is_empty() {
            return Err(QuantulumError::InvalidUnitPreference {
                reason: "surface key must not be empty",
            });
        }
        if surface.len() > self.limits.max_name_bytes {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "unit preference key bytes",
                limit: self.limits.max_name_bytes,
                actual: surface.len(),
            });
        }
        if !self.by_surface.contains_key(&surface)
            && self.by_surface.len() >= self.limits.max_entries
        {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "unit preference entries",
                limit: self.limits.max_entries,
                actual: self.by_surface.len() + 1,
            });
        }
        let deduped = self.normalize_unit_list(units)?;
        self.by_surface.insert(surface, deduped);
        Ok(self)
    }

    /// Sets global ordered preferred unit names applied when no surface-specific preference matches.
    /// Duplicate unit names are deduplicated preserving first occurrence.
    pub fn prefer_units(&mut self, units: &[&str]) -> Result<&mut Self, QuantulumError> {
        self.global = self.normalize_unit_list(units)?;
        Ok(self)
    }

    /// Validates that every configured preferred unit name exists in `registry`.
    pub fn validate_against(&self, registry: &Registry) -> Result<(), QuantulumError> {
        for u in &self.global {
            if !registry.units.names.contains_key(u) {
                return Err(QuantulumError::UnknownPreferredUnit { unit: u.clone() });
            }
        }
        for list in self.by_surface.values() {
            for u in list {
                if !registry.units.names.contains_key(u) {
                    return Err(QuantulumError::UnknownPreferredUnit { unit: u.clone() });
                }
            }
        }
        Ok(())
    }

    /// Returns `(tier, index)` rank for `(surface, unit_name)`, where lower is preferred:
    /// tier `0` = surface-specific preference, tier `1` = global preference, `None` = unpreferred.
    #[must_use]
    pub fn rank_for(&self, surface: &str, unit_name: &str) -> Option<(u8, usize)> {
        if let Some(list) = self.by_surface.get(surface) {
            if let Some(idx) = list.iter().position(|u| u == unit_name) {
                return Some((0, idx));
            }
        }
        self.global
            .iter()
            .position(|u| u == unit_name)
            .map(|idx| (1, idx))
    }

    /// Returns the configured surface-scoped preference map.
    #[must_use]
    pub fn by_surface(&self) -> &HashMap<String, Vec<String>> {
        &self.by_surface
    }

    /// Returns the configured global preference list.
    #[must_use]
    pub fn global(&self) -> &[String] {
        &self.global
    }
}

/// Optional externally supplied context dataset for word-overlap disambiguation.
///
/// Matches the `[{"unit": "<name>", "text": "<sentence>"}]` JSON schema.
#[derive(Debug, Clone, Default)]
pub struct ContextDataset {
    /// `label -> (unique_lower_words, total_text_char_len)`
    by_label: HashMap<String, (HashSet<String>, usize)>,
}

impl ContextDataset {
    /// Creates an empty [`ContextDataset`].
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Loads a [`ContextDataset`] from JSON using [`ContextDatasetLimits::default`].
    pub fn from_json(json_str: &str) -> Result<Self, QuantulumError> {
        Self::from_json_with_limits(json_str, ContextDatasetLimits::default())
    }

    /// Loads a [`ContextDataset`] from JSON with explicit resource limits.
    pub fn from_json_with_limits(
        json_str: &str,
        limits: ContextDatasetLimits,
    ) -> Result<Self, QuantulumError> {
        if json_str.len() > limits.max_json_bytes {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "context dataset JSON bytes",
                limit: limits.max_json_bytes,
                actual: json_str.len(),
            });
        }
        let entries: Vec<RawContextEntry> = serde_json::from_str(json_str)?;
        if entries.len() > limits.max_entries {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "context dataset entries",
                limit: limits.max_entries,
                actual: entries.len(),
            });
        }

        let mut by_label: HashMap<String, (HashSet<String>, usize)> = HashMap::new();
        for entry in entries {
            let slot = by_label.entry(entry.unit).or_default();
            slot.1 = slot.1.saturating_add(entry.text.chars().count());
            for tok in tokenize_unicode_words(&entry.text)
                .into_iter()
                .take(limits.max_tokens_per_entry)
            {
                slot.0.insert(tok);
            }
        }
        Ok(Self { by_label })
    }

    /// Returns `true` if no entries are loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_label.is_empty()
    }
}

/// Pre-tokenized document words for O(log n) context-window extraction per measurement.
#[derive(Debug, Clone)]
pub struct DocumentTokens {
    tokens: Vec<(usize, String)>, // (char_start, lowercased_word)
}

impl DocumentTokens {
    /// Tokenizes `text` once in O(n) time into Unicode word tokens.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut tokens = Vec::new();
        let mut current = String::new();
        let mut cur_start_char = 0usize;

        for (char_pos, ch) in text.chars().enumerate() {
            if ch.is_alphanumeric() || ch == '_' {
                if current.is_empty() {
                    cur_start_char = char_pos;
                }
                for lc in ch.to_lowercase() {
                    current.push(lc);
                }
            } else if !current.is_empty() {
                tokens.push((cur_start_char, std::mem::take(&mut current)));
            }
        }
        if !current.is_empty() {
            tokens.push((cur_start_char, current));
        }

        Self { tokens }
    }

    /// Extracts a slice of lowercased context words within `±WINDOW_RADIUS_TOKENS` of `span`.
    #[must_use]
    pub fn window_words(&self, span: Option<(usize, usize)>) -> Vec<&str> {
        if self.tokens.is_empty() {
            return Vec::new();
        }
        let (lo, hi) = match span {
            Some((s, e)) => {
                let first_in = self.tokens.partition_point(|(pos, _)| *pos < s);
                let first_after = self.tokens.partition_point(|(pos, _)| *pos < e);
                let lo = first_in.saturating_sub(WINDOW_RADIUS_TOKENS);
                let hi = (first_after + WINDOW_RADIUS_TOKENS).min(self.tokens.len());
                (lo, hi)
            }
            None => (0, self.tokens.len().min(WINDOW_RADIUS_TOKENS * 2)),
        };
        self.tokens[lo..hi]
            .iter()
            .map(|(_, w)| w.as_str())
            .collect()
    }

    /// Extracts `(word, token_distance)` pairs within `±WINDOW_RADIUS_TOKENS` of `span`,
    /// where `token_distance == 0` for tokens overlapping `span` and increases outward.
    #[must_use]
    pub fn window_words_with_distances(&self, span: Option<(usize, usize)>) -> Vec<(&str, usize)> {
        if self.tokens.is_empty() {
            return Vec::new();
        }
        let (first_in, first_after, lo, hi) = match span {
            Some((s, e)) => {
                let first_in = self.tokens.partition_point(|(pos, _)| *pos < s);
                let first_after = self.tokens.partition_point(|(pos, _)| *pos < e);
                let lo = first_in.saturating_sub(WINDOW_RADIUS_TOKENS);
                let hi = (first_after + WINDOW_RADIUS_TOKENS).min(self.tokens.len());
                (first_in, first_after, lo, hi)
            }
            None => {
                let hi = self.tokens.len().min(WINDOW_RADIUS_TOKENS * 2);
                (0, hi, 0, hi)
            }
        };
        let mut next_clause_start: Option<usize> = None;
        for idx in first_after..hi {
            let w = self.tokens[idx].1.as_str();
            if matches!(
                w,
                "at" | "near" | "with" | "beside" | "versus" | "vs" | "around"
            ) && ((idx + 1)..hi).any(|j| self.tokens[j].1.chars().any(|c| c.is_ascii_digit()))
            {
                next_clause_start = Some(idx);
                break;
            }
        }
        (lo..hi)
            .map(|idx| {
                let mut dist = if idx < first_in {
                    first_in - idx
                } else if idx >= first_after {
                    idx - first_after + 1
                } else {
                    0
                };
                if let Some(boundary) = next_clause_start {
                    if idx >= boundary {
                        dist = dist.max(LOCAL_RADIUS_TOKENS + 1);
                    }
                }
                (self.tokens[idx].1.as_str(), dist)
            })
            .collect()
    }
}

fn tokenize_unicode_words(text: &str) -> Vec<String> {
    DocumentTokens::new(text)
        .tokens
        .into_iter()
        .map(|(_, w)| w)
        .collect()
}

/// Independently authored, MIT-safe domain cue words for common English ambiguities.
pub(crate) fn domain_cues_for_entity(entity_name: &str) -> &'static [&'static str] {
    match entity_name {
        "currency" => &[
            "cost", "costs", "price", "priced", "paid", "pay", "spend", "spent", "buy", "bought",
            "sell", "sold", "worth", "budget", "revenue", "raised", "ticket", "dollar", "dollars",
            "pound", "pounds", "sterling", "money", "cash", "bill", "fee", "salary", "centavo",
            "centavos", "peso", "pesos", "coin",
        ],
        "mass" => &[
            "weigh", "weighs", "weighed", "weight", "mass", "heavy", "heavier", "package",
            "parcel", "cargo", "freight", "payload", "shipping", "haul", "hauled", "tonnage",
            "scale", "load", "kilogram", "gram", "ounce", "stone", "ton", "coal", "ore", "steel",
            "grain", "flour", "sugar", "butter", "cheese", "meat", "steak", "gold", "silver",
            "solid", "powder",
        ],
        "volume" => &[
            "volume", "liquid", "fluid", "pour", "poured", "pouring", "drink", "cup", "cups",
            "bottle", "glass", "milk", "water", "juice", "coffee", "tea", "broth", "oil", "wine",
            "beer", "ml", "litre", "litres", "liter", "liters",
        ],
        "temperature" => &[
            "temperature",
            "temperatures",
            "temp",
            "ambient",
            "heat",
            "heated",
            "heating",
            "hot",
            "cold",
            "warm",
            "cool",
            "cooled",
            "cooling",
            "boil",
            "boiling",
            "freeze",
            "freezing",
            "melted",
            "weather",
            "climate",
            "thermal",
            "fever",
            "oven",
            "bake",
            "baking",
            "roast",
            "preheat",
            "thermostat",
            "furnace",
            "kiln",
            "incubator",
            "chiller",
            "celsius",
            "fahrenheit",
            "kelvin",
        ],
        "capacitance" => &[
            "capacitance",
            "capacitive",
            "capacitor",
            "capacitors",
            "farad",
            "farads",
            "microfarad",
            "nanofarad",
            "picofarad",
            "supercapacitor",
            "dielectric",
            "electrode",
            "electrostatic",
            "decoupling",
            "electrolytic",
            "ceramic",
            "tantalum",
            "reactance",
            "bypass",
        ],
        "inductance" => &[
            "inductance",
            "inductive",
            "inductor",
            "inductors",
            "henry",
            "henries",
            "solenoid",
            "choke",
            "transformer",
            "winding",
        ],
        "electrical resistance" => &[
            "resistance",
            "resistor",
            "resistors",
            "ohm",
            "ohms",
            "impedance",
        ],
        "electric potential" => &["voltage", "potential", "volt", "volts", "rail", "supply"],
        "current" => &[
            "current", "ampere", "amperes", "amperage", "draw", "draws", "motor",
        ],
        "length" => &[
            "length",
            "long",
            "wide",
            "width",
            "tall",
            "height",
            "distance",
            "depth",
            "span",
            "radius",
            "diameter",
            "altitude",
            "elevation",
            "perimeter",
            "wavelength",
            "board",
            "plank",
            "lumber",
        ],
        "radiation absorbed dose" => &[
            "radiation",
            "absorbed",
            "dose",
            "gray",
            "sievert",
            "dosimetry",
            "radiotherapy",
            "ionizing",
        ],
        "angle" => &[
            "angle",
            "angles",
            "rotate",
            "rotated",
            "rotation",
            "turn",
            "arc",
            "triangle",
            "circle",
            "shaft",
            "bearing",
            "latitude",
            "longitude",
            "azimuth",
            "compass",
            "geometry",
            "radian",
            "radians",
            "slope",
            "tilt",
            "field",
        ],
        "time" => &[
            "time", "duration", "lasted", "took", "wait", "waited", "race", "hour", "hours",
            "minute", "minutes", "second", "seconds", "day", "days", "clock", "timer", "elapsed",
            "latency", "timeout", "interval", "period", "delay", "runtime",
        ],
        "speed" => &[
            "speed",
            "velocity",
            "cruise",
            "cruised",
            "cruising",
            "ship",
            "vessel",
            "boat",
            "aircraft",
            "plane",
            "wind",
            "knot",
            "knots",
            "sail",
            "sailing",
            "airspeed",
            "groundspeed",
            "gust",
            "gusts",
            "headwind",
            "tailwind",
            "maritime",
            "nautical",
            "frigate",
            "destroyer",
        ],
        "energy" => &[
            "energy",
            "yield",
            "blast",
            "detonation",
            "nuclear",
            "warhead",
            "explosive",
            "explosion",
            "tnt",
            "seismic",
            "joule",
            "joules",
            "kilojoule",
            "megajoule",
            "kilowatt",
            "calorie",
            "calories",
        ],
        "data storage" => &[
            "byte", "bytes", "bit", "bits", "memory", "ram", "disk", "ssd", "hdd", "storage",
            "mbps", "gbps", "kilobyte", "megabyte", "gigabyte", "kibibyte", "mebibyte", "gibibyte",
        ],
        "sound level" => &[
            "sound",
            "noise",
            "loudness",
            "acoustic",
            "audio",
            "decibel",
            "decibels",
            "spl",
            "amplifier",
            "speaker",
        ],
        "charge" => &[
            "battery",
            "charge",
            "charged",
            "discharged",
            "capacity",
            "ampere",
            "current",
            "electric",
            "electrical",
            "cell",
            "coulomb",
            "coulombs",
            "electrostatic",
            "ampere-hour",
        ],
        "density" => &[
            "density", "dense", "specific", "gravity", "earth", "metal", "rock",
        ],
        "concentration" => &[
            "concentration",
            "brine",
            "salt",
            "saline",
            "solution",
            "dissolved",
            "solute",
        ],
        _ => &[],
    }
}

/// Independently authored, MIT-safe Spanish domain cue words for common `es_ES` ambiguities.
pub(crate) fn domain_cues_for_entity_es(entity_name: &str) -> &'static [&'static str] {
    match entity_name {
        "currency" => &[
            "costo",
            "coste",
            "precio",
            "cuesta",
            "cuestan",
            "pago",
            "pagó",
            "pagar",
            "gasto",
            "gastó",
            "compra",
            "compró",
            "venta",
            "vendió",
            "presupuesto",
            "ingresos",
            "salario",
            "sueldo",
            "dinero",
            "efectivo",
            "factura",
            "tarifa",
            "euro",
            "euros",
            "dólar",
            "dólares",
            "dolar",
            "dolares",
            "peso",
            "pesos",
            "libra",
            "libras",
            "moneda",
            "centavo",
            "centavos",
            "céntimo",
            "céntimos",
        ],
        "mass" => &[
            "pesa",
            "pesar",
            "pesado",
            "peso",
            "masa",
            "paquete",
            "carga",
            "cargamento",
            "tonelaje",
            "báscula",
            "bascula",
            "kilogramo",
            "gramo",
            "onza",
            "tonelada",
            "carbón",
            "acero",
            "harina",
            "azúcar",
            "azucar",
            "mantequilla",
            "queso",
            "carne",
            "oro",
            "plata",
            "polvo",
            "sólido",
            "solido",
        ],
        "volume" => &[
            "volumen",
            "líquido",
            "liquido",
            "fluido",
            "verter",
            "beber",
            "taza",
            "botella",
            "vaso",
            "leche",
            "agua",
            "jugo",
            "zumo",
            "café",
            "cafe",
            "aceite",
            "vino",
            "cerveza",
            "litro",
            "litros",
            "mililitro",
            "mililitros",
        ],
        "temperature" => &[
            "temperatura",
            "temperaturas",
            "temp",
            "ambiente",
            "calor",
            "caliente",
            "calentar",
            "frío",
            "frio",
            "tibio",
            "enfriar",
            "hervir",
            "ebullición",
            "congelar",
            "clima",
            "tiempo",
            "térmico",
            "termico",
            "fiebre",
            "horno",
            "hornear",
            "termostato",
            "celsius",
            "centígrados",
            "centigrados",
            "fahrenheit",
            "kelvin",
        ],
        "capacitance" => &[
            "capacitancia",
            "capacitivo",
            "condensador",
            "capacitor",
            "faradio",
            "faradios",
            "microfaradio",
            "nanofaradio",
            "picofaradio",
            "dieléctrico",
            "electrodo",
        ],
        "inductance" => &[
            "inductancia",
            "inductivo",
            "inductor",
            "bobina",
            "henrio",
            "henrios",
            "solenoide",
            "transformador",
            "devanado",
        ],
        "electrical resistance" => &["resistencia", "resistor", "ohmio", "ohmios", "impedancia"],
        "electric potential" => &[
            "voltaje",
            "tensión",
            "tension",
            "potencial",
            "voltio",
            "voltios",
        ],
        "current" => &[
            "corriente",
            "intensidad",
            "amperio",
            "amperios",
            "amperaje",
            "motor",
        ],
        "length" => &[
            "longitud",
            "largo",
            "ancho",
            "anchura",
            "alto",
            "altura",
            "distancia",
            "profundidad",
            "radio",
            "diámetro",
            "diametro",
            "altitud",
            "elevación",
            "perímetro",
            "perimetro",
            "estatura",
            "mide",
        ],
        "angle" => &[
            "ángulo",
            "angulo",
            "ángulos",
            "angulos",
            "rotar",
            "rotación",
            "giro",
            "arco",
            "triángulo",
            "triangulo",
            "círculo",
            "circulo",
            "latitud",
            "longitud",
            "brújula",
            "geometría",
            "geometria",
            "radián",
            "radian",
            "radianes",
            "pendiente",
            "inclinación",
        ],
        "time" => &[
            "tiempo",
            "duración",
            "duracion",
            "duró",
            "duro",
            "tardó",
            "tardo",
            "espera",
            "carrera",
            "hora",
            "horas",
            "minuto",
            "minutos",
            "segundo",
            "segundos",
            "día",
            "días",
            "dias",
            "reloj",
            "temporizador",
            "intervalo",
            "período",
            "periodo",
            "retraso",
        ],
        "speed" => &[
            "velocidad",
            "rapidez",
            "crucero",
            "barco",
            "buque",
            "avión",
            "avion",
            "coche",
            "auto",
            "viento",
            "nudo",
            "nudos",
            "navegar",
            "navegación",
            "ráfaga",
            "marítimo",
        ],
        "energy" => &[
            "energía",
            "energia",
            "julio",
            "julios",
            "kilojulio",
            "megajulio",
            "kilovatio",
            "caloría",
            "caloria",
            "calorías",
            "calorias",
            "explosión",
            "potencia",
        ],
        "data storage" => &[
            "byte",
            "bytes",
            "bit",
            "bits",
            "memoria",
            "ram",
            "disco",
            "almacenamiento",
            "kilobyte",
            "megabyte",
            "gigabyte",
            "terabyte",
            "archivo",
            "datos",
        ],
        "sound level" => &[
            "sonido",
            "ruido",
            "volumen",
            "acústico",
            "acustico",
            "audio",
            "decibelio",
            "decibelios",
            "altavoz",
            "amplificador",
        ],
        "charge" => &[
            "batería",
            "bateria",
            "carga",
            "cargado",
            "capacidad",
            "amperio",
            "corriente",
            "eléctrico",
            "electrico",
            "celda",
            "culombio",
            "culombios",
        ],
        "density" => &["densidad", "denso", "gravedad", "metal", "roca"],
        "concentration" => &[
            "concentración",
            "concentracion",
            "sal",
            "salino",
            "solución",
            "solucion",
            "disuelto",
            "soluto",
        ],
        _ => &[],
    }
}

/// Independently authored, MIT-safe Russian domain cue words for common `ru_RU` ambiguities.
pub(crate) fn domain_cues_for_entity_ru(entity_name: &str) -> &'static [&'static str] {
    match entity_name {
        "currency" => &[
            "цена",
            "стоимость",
            "стоит",
            "оплата",
            "оплатил",
            "заплатил",
            "купил",
            "продал",
            "бюджет",
            "доход",
            "зарплата",
            "деньги",
            "наличные",
            "счёт",
            "счет",
            "тариф",
            "рубль",
            "рубля",
            "рублей",
            "доллар",
            "доллара",
            "долларов",
            "евро",
            "фунт",
            "фунтов",
            "копейка",
            "копеек",
        ],
        "mass" => &[
            "весит",
            "вес",
            "масса",
            "тяжёлый",
            "тяжелый",
            "посылка",
            "груз",
            "багаж",
            "тоннаж",
            "весы",
            "килограмм",
            "грамм",
            "унция",
            "тонна",
            "уголь",
            "руда",
            "сталь",
            "мука",
            "сахар",
            "масло",
            "сыр",
            "мясо",
            "золото",
            "серебро",
            "порошок",
        ],
        "volume" => &[
            "объём",
            "объем",
            "жидкость",
            "налить",
            "пить",
            "чашка",
            "бутылка",
            "стакан",
            "молоко",
            "вода",
            "сок",
            "кофе",
            "чай",
            "масло",
            "вино",
            "пиво",
            "литр",
            "литра",
            "литров",
            "миллилитр",
        ],
        "temperature" => &[
            "температура",
            "температуры",
            "температуре",
            "нагрев",
            "нагревается",
            "жарко",
            "холодно",
            "тепло",
            "охлаждение",
            "кипение",
            "замерзание",
            "погода",
            "климат",
            "лихорадка",
            "духовка",
            "печь",
            "термостат",
            "цельсий",
            "цельсия",
            "фаренгейт",
            "фаренгейта",
            "кельвин",
            "кельвина",
            "градус",
            "градусов",
        ],
        "capacitance" => &[
            "ёмкость",
            "емкость",
            "конденсатор",
            "конденсатора",
            "фарад",
            "микрофарад",
            "нанофарад",
            "пикофарад",
            "диэлектрик",
            "электрод",
        ],
        "inductance" => &[
            "индуктивность",
            "катушка",
            "дроссель",
            "генри",
            "соленоид",
            "трансформатор",
            "обмотка",
        ],
        "electrical resistance" => &["сопротивление", "резистор", "ом", "ома", "омов", "импеданс"],
        "electric potential" => &[
            "напряжение",
            "потенциал",
            "вольт",
            "вольта",
            "вольтов",
            "питание",
        ],
        "current" => &[
            "ток",
            "тока",
            "ампер",
            "ампера",
            "амперов",
            "двигатель",
            "мотор",
        ],
        "length" => &[
            "длина",
            "ширина",
            "высота",
            "глубина",
            "расстояние",
            "дистанция",
            "радиус",
            "диаметр",
            "периметр",
            "рост",
            "метр",
            "метра",
            "метров",
            "километр",
            "сантиметр",
        ],
        "angle" => &[
            "угол",
            "углы",
            "поворот",
            "вращение",
            "дуга",
            "треугольник",
            "круг",
            "широта",
            "долгота",
            "компас",
            "геометрия",
            "радиан",
            "наклон",
        ],
        "time" => &[
            "время",
            "длительность",
            "длился",
            "заняло",
            "ожидание",
            "час",
            "часа",
            "часов",
            "минута",
            "минуты",
            "минут",
            "секунда",
            "секунды",
            "секунд",
            "день",
            "дня",
            "дней",
            "неделя",
            "таймер",
            "интервал",
            "период",
            "задержка",
        ],
        "speed" => &[
            "скорость",
            "быстрота",
            "корабль",
            "судно",
            "лодка",
            "самолёт",
            "самолет",
            "автомобиль",
            "машина",
            "поезд",
            "ветер",
            "узел",
            "узлов",
            "парус",
            "порыв",
        ],
        "energy" => &[
            "энергия",
            "энергии",
            "джоуль",
            "джоулей",
            "килоджоуль",
            "калория",
            "калорий",
            "киловатт",
            "мощность",
            "взрыв",
        ],
        "data storage" => &[
            "байт",
            "байтов",
            "бит",
            "битов",
            "память",
            "озу",
            "диск",
            "накопитель",
            "файл",
            "данные",
            "килобайт",
            "мегабайт",
            "гигабайт",
            "терабайт",
        ],
        "sound level" => &[
            "звук",
            "шум",
            "громкость",
            "акустика",
            "аудио",
            "децибел",
            "динамик",
            "усилитель",
        ],
        "charge" => &[
            "батарея",
            "аккумулятор",
            "заряд",
            "заряжен",
            "ёмкость",
            "ток",
            "электрический",
            "кулон",
            "кулонов",
        ],
        "density" => &["плотность", "плотный", "металл", "камень"],
        "concentration" => &["концентрация", "раствор", "соль", "растворённый"],
        _ => &[],
    }
}

fn domain_cues_for_lang(entity_name: &str, language: &str) -> &'static [&'static str] {
    if matches!(language, "es_ES" | "es-ES" | "es") {
        domain_cues_for_entity_es(entity_name)
    } else if matches!(language, "ru_RU" | "ru-RU" | "ru") {
        domain_cues_for_entity_ru(entity_name)
    } else {
        domain_cues_for_entity(entity_name)
    }
}

/// Deterministic, licensing-safe lexical heuristic disambiguator.
///
/// Supports both an independently authored default lexical heuristic and optional
/// externally supplied [`ContextDataset`] word-overlap scoring.
#[derive(Debug, Clone)]
pub struct HeuristicDisambiguator {
    dataset: Option<Arc<ContextDataset>>,
    preferences: Option<Arc<UnitPreferences>>,
    language: &'static str,
}

impl Default for HeuristicDisambiguator {
    fn default() -> Self {
        Self::new()
    }
}

impl HeuristicDisambiguator {
    /// Creates a default [`HeuristicDisambiguator`] with no external dataset or preferences.
    #[must_use]
    pub fn new() -> Self {
        Self {
            dataset: None,
            preferences: None,
            language: "en_US",
        }
    }

    /// Creates a [`HeuristicDisambiguator`] configured for a supported language (`"en_US"`, `"es_ES"`, or `"ru_RU"`).
    #[must_use]
    pub fn for_language(lang: &str) -> Self {
        let language = if matches!(lang.trim(), "es_ES" | "es-ES" | "es") {
            "es_ES"
        } else if matches!(lang.trim(), "ru_RU" | "ru-RU" | "ru") {
            "ru_RU"
        } else {
            "en_US"
        };
        Self {
            dataset: None,
            preferences: None,
            language,
        }
    }

    /// Sets the cue language on this [`HeuristicDisambiguator`].
    #[must_use]
    pub fn with_language(mut self, lang: &str) -> Self {
        self.language = if matches!(lang.trim(), "es_ES" | "es-ES" | "es") {
            "es_ES"
        } else if matches!(lang.trim(), "ru_RU" | "ru-RU" | "ru") {
            "ru_RU"
        } else {
            "en_US"
        };
        self
    }

    /// Creates a [`HeuristicDisambiguator`] backed by an external [`ContextDataset`].
    #[must_use]
    pub fn with_context_dataset(dataset: Arc<ContextDataset>) -> Self {
        Self {
            dataset: Some(dataset),
            preferences: None,
            language: "en_US",
        }
    }

    /// Creates a [`HeuristicDisambiguator`] with ordered [`UnitPreferences`].
    #[must_use]
    pub fn with_preferences(preferences: Arc<UnitPreferences>) -> Self {
        Self {
            dataset: None,
            preferences: Some(preferences),
            language: "en_US",
        }
    }

    /// Attaches ordered [`UnitPreferences`] to this [`HeuristicDisambiguator`].
    #[must_use]
    pub fn with_unit_preferences(mut self, preferences: Arc<UnitPreferences>) -> Self {
        self.preferences = Some(preferences);
        self
    }

    fn score_with_dataset(&self, label_name: &str, window_words: &[&str]) -> (f64, usize) {
        let Some(ds) = &self.dataset else {
            return (0.0, 0);
        };
        let Some((words, total_chars)) = ds.by_label.get(label_name) else {
            return (0.0, 0);
        };
        if *total_chars == 0 {
            return (0.0, 0);
        }
        let count = window_words.iter().filter(|w| words.contains(**w)).count();
        ((count as f64) / (*total_chars as f64), count)
    }

    fn score_unit_lexical(&self, unit: &Unit, surface: &str, window_words: &[&str]) -> f64 {
        let mut score = 0.0f64;

        // 1. Domain cue overlap for the unit's entity
        let cues = domain_cues_for_lang(&unit.entity.name, self.language);
        for w in window_words {
            if cues.contains(w) {
                score += 2.0;
            }
        }

        // 2. Candidate name & entity name word overlap
        let name_lower = unit.name.to_lowercase();
        let ent_lower = unit.entity.name.to_lowercase();
        for w in window_words {
            if w.len() >= 3
                && (name_lower.split_whitespace().any(|p| p == *w)
                    || ent_lower.split_whitespace().any(|p| p == *w))
            {
                score += 1.5;
            }
        }

        // 3. Exact surface/symbol case-sensitive match bonus (small tie-breaker)
        if !surface.is_empty()
            && (unit.surfaces.iter().any(|s| s == surface)
                || unit.symbols.iter().any(|s| s == surface))
        {
            score += 0.25;
        }

        score
    }

    fn score_unit_lexical_weighted(
        &self,
        unit: &Unit,
        surface: &str,
        window: &[(&str, usize)],
        collect_evidence: Option<&mut Vec<String>>,
    ) -> f64 {
        let mut score = 0.0f64;
        let mut ev = collect_evidence;
        let cues = domain_cues_for_lang(&unit.entity.name, self.language);
        let name_lower = unit.name.to_lowercase();
        let ent_lower = unit.entity.name.to_lowercase();

        for &(w, dist) in window {
            let (cue_w, name_w) = if dist <= IMMEDIATE_RADIUS_TOKENS {
                (4.0, 2.5)
            } else if dist <= LOCAL_RADIUS_TOKENS {
                (2.5, 1.5)
            } else {
                (1.0, 0.75)
            };
            if cues.contains(&w) {
                score += cue_w;
                if let Some(list) = ev.as_deref_mut() {
                    if !list.iter().any(|x| x == w) {
                        list.push(w.to_string());
                    }
                }
            }
            if w.len() >= 3
                && (name_lower.split_whitespace().any(|p| p == w)
                    || ent_lower.split_whitespace().any(|p| p == w))
            {
                score += name_w;
                if let Some(list) = ev.as_deref_mut() {
                    if !list.iter().any(|x| x == w) {
                        list.push(w.to_string());
                    }
                }
            }
        }

        if !surface.is_empty()
            && (unit.surfaces.iter().any(|s| s == surface)
                || unit.symbols.iter().any(|s| s == surface))
        {
            score += 0.25;
        }

        score
    }

    fn score_entity_lexical(&self, entity: &Entity, window_words: &[&str]) -> f64 {
        let mut score = 0.0f64;
        let cues = domain_cues_for_lang(&entity.name, self.language);
        for w in window_words {
            if cues.contains(w) {
                score += 2.0;
            }
        }
        let ent_lower = entity.name.to_lowercase();
        for w in window_words {
            if w.len() >= 3 && ent_lower.split_whitespace().any(|p| p == *w) {
                score += 1.5;
            }
        }
        score
    }

    fn score_entity_lexical_weighted(
        &self,
        entity: &Entity,
        window: &[(&str, usize)],
        collect_evidence: Option<&mut Vec<String>>,
    ) -> f64 {
        let mut score = 0.0f64;
        let mut ev = collect_evidence;
        let cues = domain_cues_for_lang(&entity.name, self.language);
        let ent_lower = entity.name.to_lowercase();
        for &(w, dist) in window {
            let (cue_w, name_w) = if dist <= IMMEDIATE_RADIUS_TOKENS {
                (4.0, 2.5)
            } else if dist <= LOCAL_RADIUS_TOKENS {
                (2.5, 1.5)
            } else {
                (1.0, 0.75)
            };
            if cues.contains(&w) {
                score += cue_w;
                if let Some(list) = ev.as_deref_mut() {
                    if !list.iter().any(|x| x == w) {
                        list.push(w.to_string());
                    }
                }
            }
            if w.len() >= 3 && ent_lower.split_whitespace().any(|p| p == w) {
                score += name_w;
                if let Some(list) = ev.as_deref_mut() {
                    if !list.iter().any(|x| x == w) {
                        list.push(w.to_string());
                    }
                }
            }
        }
        score
    }

    /// Distance-weighted unit disambiguation using pre-tokenized `(word, distance)` pairs.
    #[must_use]
    pub fn choose_unit_weighted(
        &self,
        surface: &str,
        candidates: &[Arc<Unit>],
        window: &[(&str, usize)],
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }
        let has_dataset = self.dataset.as_ref().is_some_and(|d| !d.is_empty());
        let plain_words: Vec<&str> = if has_dataset {
            window.iter().map(|&(w, _)| w).collect()
        } else {
            Vec::new()
        };
        let prefs = self.preferences.as_deref().filter(|p| !p.is_empty());

        let mut best_idx = 0usize;
        let mut best_rel = f64::NEG_INFINITY;
        let mut best_count = 0usize;
        let mut best_lex = f64::NEG_INFINITY;
        let mut best_pref: Option<(u8, usize)> = None;
        let mut best_known = false;
        let mut best_name = "";

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if has_dataset {
                self.score_with_dataset(&cand.name, &plain_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_unit_lexical_weighted(cand, surface, window, None);
            let pref = prefs.and_then(|p| p.rank_for(surface, &cand.name));
            let is_known = cand.entity.name != "unknown";

            let is_better = if idx == 0 {
                true
            } else if has_dataset {
                (rel > best_rel)
                    || (rel == best_rel && count > best_count)
                    || (rel == best_rel && count == best_count && lex > best_lex)
                    || (rel == best_rel
                        && count == best_count
                        && lex == best_lex
                        && unit_tie_is_better(
                            pref,
                            best_pref,
                            is_known,
                            best_known,
                            cand.name.as_str(),
                            best_name,
                        ))
            } else {
                (lex > best_lex)
                    || (lex == best_lex
                        && unit_tie_is_better(
                            pref,
                            best_pref,
                            is_known,
                            best_known,
                            cand.name.as_str(),
                            best_name,
                        ))
            };

            if is_better {
                best_idx = idx;
                best_rel = rel;
                best_count = count;
                best_lex = lex;
                best_pref = pref;
                best_known = is_known;
                best_name = cand.name.as_str();
            }
        }
        best_idx
    }

    /// Distance-weighted entity disambiguation using pre-tokenized `(word, distance)` pairs.
    #[must_use]
    pub fn choose_entity_weighted(
        &self,
        candidates: &[Arc<Entity>],
        window: &[(&str, usize)],
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }
        let has_dataset = self.dataset.as_ref().is_some_and(|d| !d.is_empty());
        let plain_words: Vec<&str> = if has_dataset {
            window.iter().map(|&(w, _)| w).collect()
        } else {
            Vec::new()
        };

        let mut best_idx = 0usize;
        let mut best_rel = f64::NEG_INFINITY;
        let mut best_count = 0usize;
        let mut best_lex = f64::NEG_INFINITY;
        let mut best_name = "";

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if has_dataset {
                self.score_with_dataset(&cand.name, &plain_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_entity_lexical_weighted(cand, window, None);

            let tie_better = (cand.name == "unknown" && best_name == "radiation absorbed dose")
                || (!(cand.name == "radiation absorbed dose" && best_name == "unknown")
                    && cand.name.as_str() < best_name);
            let is_better = if has_dataset {
                rel > best_rel
                    || (rel == best_rel && count > best_count)
                    || (rel == best_rel && count == best_count && lex > best_lex)
                    || (rel == best_rel && count == best_count && lex == best_lex && tie_better)
            } else {
                lex > best_lex || (lex == best_lex && tie_better)
            };

            if idx == 0 || is_better {
                best_idx = idx;
                best_rel = rel;
                best_count = count;
                best_lex = lex;
                best_name = cand.name.as_str();
            }
        }
        best_idx
    }

    /// Produces ranked unit diagnostic scores and matched evidence tokens for opt-in diagnostics.
    #[must_use]
    pub(crate) fn diagnose_unit_weighted(
        &self,
        surface: &str,
        candidates: &[Arc<Unit>],
        window: &[(&str, usize)],
    ) -> (usize, bool, Vec<String>, Vec<DisambiguationCandidateScore>) {
        if candidates.is_empty() {
            return (0, false, Vec::new(), Vec::new());
        }
        let has_dataset = self.dataset.as_ref().is_some_and(|d| !d.is_empty());
        let plain_words: Vec<&str> = if has_dataset {
            window.iter().map(|&(w, _)| w).collect()
        } else {
            Vec::new()
        };
        let mut evidence = Vec::new();
        let chosen_idx = self.choose_unit_weighted(surface, candidates, window);
        let mut scores = Vec::with_capacity(candidates.len());
        let mut max_contextual = 0.0_f64;

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if has_dataset {
                self.score_with_dataset(&cand.name, &plain_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_unit_lexical_weighted(
                cand,
                surface,
                window,
                if idx == chosen_idx {
                    Some(&mut evidence)
                } else {
                    None
                },
            );
            let combined = rel * 100.0 + lex;
            if lex > 0.25 || count > 0 {
                max_contextual = max_contextual.max(combined);
            }
            scores.push((
                idx,
                DisambiguationCandidateScore {
                    name: cand.name.clone(),
                    entity: cand.entity.name.clone(),
                    relative_score: combined,
                    dataset_overlap_count: count,
                },
            ));
        }
        let used_fallback = candidates.len() > 1 && max_contextual <= 0.0;
        // Order candidates: selected first, then descending score, then name
        scores.sort_by(|(ia, sa), (ib, sb)| {
            (*ib == chosen_idx)
                .cmp(&(*ia == chosen_idx))
                .then_with(|| sb.relative_score.total_cmp(&sa.relative_score))
                .then_with(|| sa.name.cmp(&sb.name))
        });
        let ranked = scores.into_iter().map(|(_, s)| s).collect();
        (chosen_idx, used_fallback, evidence, ranked)
    }

    /// Produces ranked entity diagnostic scores and matched evidence tokens for opt-in diagnostics.
    #[must_use]
    pub(crate) fn diagnose_entity_weighted(
        &self,
        candidates: &[Arc<Entity>],
        window: &[(&str, usize)],
    ) -> (usize, Vec<String>, Vec<DisambiguationCandidateScore>) {
        if candidates.is_empty() {
            return (0, Vec::new(), Vec::new());
        }
        let has_dataset = self.dataset.as_ref().is_some_and(|d| !d.is_empty());
        let plain_words: Vec<&str> = if has_dataset {
            window.iter().map(|&(w, _)| w).collect()
        } else {
            Vec::new()
        };
        let mut evidence = Vec::new();
        let chosen_idx = self.choose_entity_weighted(candidates, window);
        let mut scores = Vec::with_capacity(candidates.len());

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if has_dataset {
                self.score_with_dataset(&cand.name, &plain_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_entity_lexical_weighted(
                cand,
                window,
                if idx == chosen_idx {
                    Some(&mut evidence)
                } else {
                    None
                },
            );
            let combined = rel * 100.0 + lex;
            scores.push((
                idx,
                DisambiguationCandidateScore {
                    name: cand.name.clone(),
                    entity: cand.name.clone(),
                    relative_score: combined,
                    dataset_overlap_count: count,
                },
            ));
        }
        scores.sort_by(|(ia, sa), (ib, sb)| {
            (*ib == chosen_idx)
                .cmp(&(*ia == chosen_idx))
                .then_with(|| sb.relative_score.total_cmp(&sa.relative_score))
                .then_with(|| sa.name.cmp(&sb.name))
        });
        let ranked = scores.into_iter().map(|(_, s)| s).collect();
        (chosen_idx, evidence, ranked)
    }
}

fn unit_tie_is_better(
    cand_pref: Option<(u8, usize)>,
    best_pref: Option<(u8, usize)>,
    cand_known: bool,
    best_known: bool,
    cand_name: &str,
    best_name: &str,
) -> bool {
    match (cand_pref, best_pref) {
        (Some(cp), Some(bp)) => {
            cp < bp
                || (cp == bp
                    && ((cand_known && !best_known)
                        || (cand_known == best_known && cand_name < best_name)))
        }
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => {
            (cand_known && !best_known) || (cand_known == best_known && cand_name < best_name)
        }
    }
}

fn pref_is_better(
    cand_pref: Option<(u8, usize)>,
    best_pref: Option<(u8, usize)>,
    cand_name: &str,
    best_name: &str,
) -> bool {
    match (cand_pref, best_pref) {
        (Some(cp), Some(bp)) => cp < bp || (cp == bp && cand_name < best_name),
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => cand_name < best_name,
    }
}

impl Disambiguator for HeuristicDisambiguator {
    fn choose_unit(
        &self,
        surface: &str,
        text: &str,
        candidates: &[Arc<Unit>],
        span: Option<(usize, usize)>,
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }
        let doc_tokens = DocumentTokens::new(text);
        let window = doc_tokens.window_words_with_distances(span);
        self.choose_unit_weighted(surface, candidates, &window)
    }

    fn choose_entity(
        &self,
        text: &str,
        candidates: &[Arc<Entity>],
        span: Option<(usize, usize)>,
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }
        let doc_tokens = DocumentTokens::new(text);
        let window = doc_tokens.window_words_with_distances(span);
        self.choose_entity_weighted(candidates, &window)
    }

    fn backend_name(&self) -> &'static str {
        "heuristic"
    }

    fn as_heuristic(&self) -> Option<&HeuristicDisambiguator> {
        Some(self)
    }

    fn choose_unit_windowed(
        &self,
        surface: &str,
        _text: &str,
        candidates: &[Arc<Unit>],
        _span: Option<(usize, usize)>,
        window_words: &[&str],
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }

        let mut best_idx = 0usize;
        let mut best_rel = f64::NEG_INFINITY;
        let mut best_count = 0usize;
        let mut best_lex = f64::NEG_INFINITY;
        let mut best_pref: Option<(u8, usize)> = None;
        let mut best_name = "";

        let has_dataset = self.dataset.as_ref().is_some_and(|d| !d.is_empty());
        let prefs = self.preferences.as_deref().filter(|p| !p.is_empty());

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if has_dataset {
                self.score_with_dataset(&cand.name, window_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_unit_lexical(cand, surface, window_words);
            let pref = prefs.and_then(|p| p.rank_for(surface, &cand.name));

            let is_better = if idx == 0 {
                true
            } else if has_dataset {
                (rel > best_rel)
                    || (rel == best_rel && count > best_count)
                    || (rel == best_rel && count == best_count && lex > best_lex)
                    || (rel == best_rel
                        && count == best_count
                        && lex == best_lex
                        && pref_is_better(pref, best_pref, cand.name.as_str(), best_name))
            } else {
                (lex > best_lex)
                    || (lex == best_lex
                        && pref_is_better(pref, best_pref, cand.name.as_str(), best_name))
            };

            if is_better {
                best_idx = idx;
                best_rel = rel;
                best_count = count;
                best_lex = lex;
                best_pref = pref;
                best_name = cand.name.as_str();
            }
        }

        best_idx
    }

    fn choose_entity_windowed(
        &self,
        _text: &str,
        candidates: &[Arc<Entity>],
        _span: Option<(usize, usize)>,
        window_words: &[&str],
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }

        let mut best_idx = 0usize;
        let mut best_rel = f64::NEG_INFINITY;
        let mut best_count = 0usize;
        let mut best_lex = f64::NEG_INFINITY;
        let mut best_name = "";

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if self.dataset.as_ref().is_some_and(|d| !d.is_empty()) {
                self.score_with_dataset(&cand.name, window_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_entity_lexical(cand, window_words);

            let is_better = if self.dataset.as_ref().is_some_and(|d| !d.is_empty()) {
                rel > best_rel
                    || (rel == best_rel && count > best_count)
                    || (rel == best_rel && count == best_count && lex > best_lex)
                    || (rel == best_rel
                        && count == best_count
                        && lex == best_lex
                        && cand.name.as_str() < best_name)
            } else {
                lex > best_lex || (lex == best_lex && cand.name.as_str() < best_name)
            };

            if idx == 0 || is_better {
                best_idx = idx;
                best_rel = rel;
                best_count = count;
                best_lex = lex;
                best_name = cand.name.as_str();
            }
        }

        best_idx
    }
}
