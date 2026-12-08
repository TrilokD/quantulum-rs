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
use crate::unit::Unit;

/// Maximum context tokens inspected on each side of a measurement span.
const WINDOW_RADIUS_TOKENS: usize = 48;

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
}

fn tokenize_unicode_words(text: &str) -> Vec<String> {
    DocumentTokens::new(text)
        .tokens
        .into_iter()
        .map(|(_, w)| w)
        .collect()
}

/// Independently authored, MIT-safe domain cue words for common English ambiguities.
fn domain_cues_for_entity(entity_name: &str) -> &'static [&'static str] {
    match entity_name {
        "currency" => &[
            "cost", "costs", "price", "priced", "paid", "pay", "spend", "spent", "buy", "bought",
            "sell", "sold", "worth", "budget", "revenue", "raised", "ticket", "dollar", "dollars",
            "pound", "pounds", "sterling", "money", "cash", "bill", "fee", "salary",
        ],
        "mass" => &[
            "weigh", "weighs", "weighed", "weight", "mass", "heavy", "heavier", "package",
            "parcel", "cargo", "scale", "load", "kilogram", "gram", "ounce", "stone", "ton",
        ],
        "temperature" => &[
            "temperature",
            "temperatures",
            "temp",
            "heat",
            "hot",
            "cold",
            "warm",
            "cool",
            "boil",
            "boiling",
            "freeze",
            "freezing",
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
            "minute", "minutes", "second", "seconds", "day", "days", "clock", "timer",
        ],
        "speed" => &[
            "speed", "velocity", "cruise", "cruised", "cruising", "ship", "vessel", "boat",
            "aircraft", "plane", "wind", "knot", "knots", "sail", "sailing",
        ],
        "charge" => &[
            "battery",
            "charge",
            "capacity",
            "ampere",
            "current",
            "electric",
            "electrical",
            "cell",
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

/// Deterministic, licensing-safe lexical heuristic disambiguator.
///
/// Supports both an independently authored default lexical heuristic and optional
/// externally supplied [`ContextDataset`] word-overlap scoring.
#[derive(Debug, Clone, Default)]
pub struct HeuristicDisambiguator {
    dataset: Option<Arc<ContextDataset>>,
}

impl HeuristicDisambiguator {
    /// Creates a default [`HeuristicDisambiguator`] with no external dataset.
    #[must_use]
    pub fn new() -> Self {
        Self { dataset: None }
    }

    /// Creates a [`HeuristicDisambiguator`] backed by an external [`ContextDataset`].
    #[must_use]
    pub fn with_context_dataset(dataset: Arc<ContextDataset>) -> Self {
        Self {
            dataset: Some(dataset),
        }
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
        let cues = domain_cues_for_entity(&unit.entity.name);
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

    fn score_entity_lexical(&self, entity: &Entity, window_words: &[&str]) -> f64 {
        let mut score = 0.0f64;
        let cues = domain_cues_for_entity(&entity.name);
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
        let window = doc_tokens.window_words(span);
        self.choose_unit_windowed(surface, text, candidates, span, &window)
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
        let window = doc_tokens.window_words(span);
        self.choose_entity_windowed(text, candidates, span, &window)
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
        let mut best_name = "";

        for (idx, cand) in candidates.iter().enumerate() {
            let (rel, count) = if self.dataset.as_ref().is_some_and(|d| !d.is_empty()) {
                self.score_with_dataset(&cand.name, window_words)
            } else {
                (0.0, 0)
            };
            let lex = self.score_unit_lexical(cand, surface, window_words);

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
