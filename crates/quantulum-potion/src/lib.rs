//! Optional neural disambiguation backend (`PotionDisambiguator`) for `quantulum-rs`.
//!
//! Mirrors `quantulum3.model_disambiguation.PotionBackend` (`0.11.0`) using
//! `ort` (ONNX Runtime CPU execution provider) and `tokenizers`.
//!
//! # Security & Resource Bounds
//! - Loads artifacts strictly from an explicit local directory (zero network calls).
//! - Enforces bounded file sizes on `config.json`, `labels.json`, `tokenizer.json`,
//!   and `model.onnx` before reading them into memory.
//! - Validates ONNX input/output metadata and finite `logits` outputs.

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use quantulum_rs::{Disambiguator, Entity, HeuristicDisambiguator, Unit};
use serde::Deserialize;
use thiserror::Error;
use tokenizers::Tokenizer;

/// Maximum relative token distance around the quantity span (`PotionBackend.MAX_REL`).
pub const MAX_REL: usize = 48;
/// Maximum quantity token span length (`PotionBackend.MAX_SPAN`).
pub const MAX_SPAN: usize = 16;
/// Maximum character window around the span (`PotionBackend.MAX_CHARS`).
pub const MAX_CHARS: usize = 1500;

const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const MAX_LABELS_BYTES: u64 = 10 * 1024 * 1024;
const MAX_TOKENIZER_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MODEL_BYTES: u64 = 256 * 1024 * 1024;

/// Errors returned while loading or running [`PotionDisambiguator`].
#[derive(Debug, Error)]
pub enum PotionError {
    /// I/O error reading model directory artifacts.
    #[error("I/O error reading {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    /// Artifact exceeds configured safety size limit.
    #[error("artifact {path} exceeds size limit ({size} > {limit} bytes)")]
    FileTooLarge { path: String, size: u64, limit: u64 },

    /// JSON parse error in `config.json` or `labels.json`.
    #[error("invalid JSON in {path}: {source}")]
    Json {
        path: String,
        #[source]
        source: serde_json::Error,
    },

    /// Invalid or unsupported model configuration / labels.
    #[error("invalid potion configuration: {0}")]
    InvalidConfig(String),

    /// Tokenizer loading or encoding error.
    #[error("tokenizer error: {0}")]
    Tokenizer(String),

    /// ONNX Runtime initialization, schema, or inference error.
    #[error("ONNX Runtime error: {0}")]
    Onnx(String),

    /// Model produced non-finite or mismatched logits.
    #[error("invalid model logits output: {0}")]
    InvalidLogits(String),

    /// Empty candidate slice provided to disambiguator.
    #[error("disambiguator called with empty candidate list")]
    EmptyCandidates,
}

/// Parsed `config.json` for a Potion model directory.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct PotionConfig {
    #[serde(default = "default_text_mode")]
    pub text_mode: String,
    #[serde(default = "default_use_case")]
    pub use_case: bool,
    #[serde(default)]
    pub quantized: bool,
}

fn default_text_mode() -> String {
    "raw".to_string()
}

fn default_use_case() -> bool {
    true
}

impl Default for PotionConfig {
    fn default() -> Self {
        Self {
            text_mode: default_text_mode(),
            use_case: default_use_case(),
            quantized: false,
        }
    }
}

/// Policy when [`PotionDisambiguator`] encounters a runtime inference error or
/// non-finite logits while called through the infallible [`Disambiguator`] trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FallbackPolicy {
    /// Fall back deterministically to [`HeuristicDisambiguator`].
    #[default]
    Heuristic,
    /// Fall back deterministically to candidate index `0` (lexical first after upstream sort).
    FirstCandidate,
}

/// Runtime options for [`PotionDisambiguator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PotionOptions {
    /// Intra-op ONNX CPU threads (`PotionBackend(..., threads=4)`).
    pub intra_threads: usize,
    /// Fallback policy for the infallible [`Disambiguator`] trait methods.
    pub fallback_policy: FallbackPolicy,
}

impl Default for PotionOptions {
    fn default() -> Self {
        Self {
            intra_threads: 4,
            fallback_policy: FallbackPolicy::Heuristic,
        }
    }
}

/// Featurized token tensors matching `PotionBackend.featurize`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotionFeatures {
    pub ids: Vec<i64>,
    pub flags: Vec<i64>,
    pub rel: Vec<i64>,
    pub case: Option<Vec<i64>>,
}

/// ONNX + HuggingFace tokenizer disambiguator matching `quantulum3.model_disambiguation.PotionBackend`.
pub struct PotionDisambiguator {
    session: Mutex<Session>,
    tokenizer: Tokenizer,
    labels: Vec<String>,
    label_to_idx: HashMap<String, usize>,
    config: PotionConfig,
    fallback_policy: FallbackPolicy,
    heuristic: HeuristicDisambiguator,
}

impl std::fmt::Debug for PotionDisambiguator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PotionDisambiguator")
            .field("labels", &self.labels.len())
            .field("config", &self.config)
            .field("fallback_policy", &self.fallback_policy)
            .finish()
    }
}

/// Initializes the process-wide ONNX Runtime environment from an explicit shared
/// library path (e.g. `onnxruntime.dll`, `libonnxruntime.so`, `libonnxruntime.dylib`).
///
/// Returns `Ok(true)` if this call initialized ONNX Runtime, `Ok(false)` if an
/// ONNX Runtime environment was already initialized in this process, or an error
/// if the path does not exist or fails to load.
pub fn init_ort_from_path(dylib_path: impl AsRef<Path>) -> Result<bool, PotionError> {
    let path = dylib_path.as_ref();
    if !path.is_file() {
        return Err(PotionError::Onnx(format!(
            "ONNX Runtime library not found at {}",
            path.display()
        )));
    }
    let path_str = path.to_string_lossy();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ort::init_from(path_str.as_ref()).commit()
    }));
    match res {
        Ok(Ok(initialized)) => Ok(initialized),
        Ok(Err(e)) => Err(PotionError::Onnx(e.to_string())),
        Err(payload) => Err(PotionError::Onnx(panic_payload_message(payload))),
    }
}

fn panic_payload_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "ONNX Runtime panicked during initialization".to_string()
    }
}

impl PotionDisambiguator {
    /// Loads a [`PotionDisambiguator`] from a local directory containing
    /// `model.onnx`, `tokenizer.json`, `labels.json`, and optional `config.json`.
    pub fn from_dir(model_dir: impl AsRef<Path>) -> Result<Self, PotionError> {
        Self::from_dir_with_options(model_dir, PotionOptions::default())
    }

    /// Loads a [`PotionDisambiguator`] from a directory with explicit [`PotionOptions`].
    pub fn from_dir_with_options(
        model_dir: impl AsRef<Path>,
        options: PotionOptions,
    ) -> Result<Self, PotionError> {
        let dir = model_dir.as_ref();
        let config_path = dir.join("config.json");
        let labels_path = dir.join("labels.json");
        let tokenizer_path = dir.join("tokenizer.json");
        let model_path = dir.join("model.onnx");
        let cfg = if config_path.exists() {
            Some(config_path.as_path())
        } else {
            None
        };
        Self::from_paths(&model_path, &tokenizer_path, &labels_path, cfg, options)
    }

    /// Loads a [`PotionDisambiguator`] from explicit artifact paths and [`PotionOptions`].
    pub fn from_paths(
        model_path: impl AsRef<Path>,
        tokenizer_path: impl AsRef<Path>,
        labels_path: impl AsRef<Path>,
        config_path: Option<&Path>,
        options: PotionOptions,
    ) -> Result<Self, PotionError> {
        if options.intra_threads == 0 {
            return Err(PotionError::InvalidConfig(
                "intra_threads must be >= 1".to_string(),
            ));
        }

        let model_path = model_path.as_ref();
        let tokenizer_path = tokenizer_path.as_ref();
        let labels_path = labels_path.as_ref();

        let config: PotionConfig = if let Some(cfg_path) = config_path {
            let bytes = read_bounded_bytes(cfg_path, MAX_CONFIG_BYTES)?;
            serde_json::from_slice(&bytes).map_err(|source| PotionError::Json {
                path: cfg_path.display().to_string(),
                source,
            })?
        } else {
            PotionConfig::default()
        };

        if config.text_mode != "raw" {
            return Err(PotionError::InvalidConfig(format!(
                "unsupported text_mode {:?}; expected \"raw\"",
                config.text_mode
            )));
        }

        let labels_bytes = read_bounded_bytes(labels_path, MAX_LABELS_BYTES)?;
        let labels: Vec<String> =
            serde_json::from_slice(&labels_bytes).map_err(|source| PotionError::Json {
                path: labels_path.display().to_string(),
                source,
            })?;
        if labels.is_empty() {
            return Err(PotionError::InvalidConfig(
                "labels.json must not be empty".to_string(),
            ));
        }
        let mut label_to_idx = HashMap::with_capacity(labels.len());
        let mut seen = HashSet::with_capacity(labels.len());
        for (idx, label) in labels.iter().enumerate() {
            if !seen.insert(label.as_str()) {
                return Err(PotionError::InvalidConfig(format!(
                    "duplicate label {:?} in labels.json",
                    label
                )));
            }
            label_to_idx.insert(label.clone(), idx);
        }

        let tok_bytes = read_bounded_bytes(tokenizer_path, MAX_TOKENIZER_BYTES)?;
        let mut tokenizer =
            Tokenizer::from_bytes(&tok_bytes).map_err(|e| PotionError::Tokenizer(e.to_string()))?;
        let _ = tokenizer.with_truncation(None);
        tokenizer.with_padding(None);

        let model_bytes = read_bounded_bytes(model_path, MAX_MODEL_BYTES)?;
        let session = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Session::builder()?
                .with_optimization_level(GraphOptimizationLevel::Level3)?
                .with_intra_threads(options.intra_threads)?
                .with_inter_threads(1)?
                .commit_from_memory(&model_bytes)
        }))
        .map_err(|payload| PotionError::Onnx(panic_payload_message(payload)))?
        .map_err(|e| PotionError::Onnx(e.to_string()))?;

        validate_session_schema(&session, &config, labels.len())?;

        Ok(Self {
            session: Mutex::new(session),
            tokenizer,
            labels,
            label_to_idx,
            config,
            fallback_policy: options.fallback_policy,
            heuristic: HeuristicDisambiguator::new(),
        })
    }

    /// Returns the loaded [`PotionConfig`].
    #[must_use]
    pub fn config(&self) -> &PotionConfig {
        &self.config
    }

    /// Returns the loaded label vocabulary.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Runs featurization and ONNX inference, returning raw `logits` (`len == labels.len()`).
    pub fn predict_logits(
        &self,
        text: &str,
        span: Option<(usize, usize)>,
    ) -> Result<Vec<f32>, PotionError> {
        let feat = featurize(&self.tokenizer, text, span, self.config.use_case, MAX_CHARS)?;
        let seq_len = feat.ids.len();

        let ids_tensor = Tensor::from_array(([1usize, seq_len], feat.ids))
            .map_err(|e| PotionError::Onnx(e.to_string()))?;
        let flags_tensor = Tensor::from_array(([1usize, seq_len], feat.flags))
            .map_err(|e| PotionError::Onnx(e.to_string()))?;
        let rel_tensor = Tensor::from_array(([1usize, seq_len], feat.rel))
            .map_err(|e| PotionError::Onnx(e.to_string()))?;

        let mut session = self
            .session
            .lock()
            .map_err(|_| PotionError::Onnx("ONNX session mutex poisoned".to_string()))?;

        let outputs = if let Some(case_vec) = feat.case {
            let case_tensor = Tensor::from_array(([1usize, seq_len], case_vec))
                .map_err(|e| PotionError::Onnx(e.to_string()))?;
            session
                .run(ort::inputs![
                    "ids" => ids_tensor,
                    "flags" => flags_tensor,
                    "rel" => rel_tensor,
                    "case" => case_tensor,
                ])
                .map_err(|e| PotionError::Onnx(e.to_string()))?
        } else {
            session
                .run(ort::inputs![
                    "ids" => ids_tensor,
                    "flags" => flags_tensor,
                    "rel" => rel_tensor,
                ])
                .map_err(|e| PotionError::Onnx(e.to_string()))?
        };

        let logits_val = outputs
            .get("logits")
            .ok_or_else(|| PotionError::InvalidLogits("missing 'logits' output".to_string()))?;
        let (shape, data) = logits_val
            .try_extract_tensor::<f32>()
            .map_err(|e| PotionError::InvalidLogits(e.to_string()))?;

        if data.len() != self.labels.len() {
            return Err(PotionError::InvalidLogits(format!(
                "expected {} logits, got {} (shape {:?})",
                self.labels.len(),
                data.len(),
                shape
            )));
        }
        if let Some((idx, v)) = data.iter().enumerate().find(|(_, v)| !v.is_finite()) {
            return Err(PotionError::InvalidLogits(format!(
                "non-finite logit {v} at index {idx}"
            )));
        }

        Ok(data.to_vec())
    }

    /// Fallible unit disambiguation returning the chosen index in `candidates`.
    pub fn choose_unit_checked(
        &self,
        text: &str,
        candidates: &[Arc<Unit>],
        span: Option<(usize, usize)>,
    ) -> Result<usize, PotionError> {
        if candidates.is_empty() {
            return Err(PotionError::EmptyCandidates);
        }
        if candidates.len() == 1 {
            return Ok(0);
        }
        let logits = self.predict_logits(text, span)?;
        Ok(score_candidates(
            &logits,
            &self.label_to_idx,
            candidates.iter().map(|c| c.name.as_str()),
        ))
    }

    /// Fallible entity disambiguation returning the chosen index in `candidates`.
    pub fn choose_entity_checked(
        &self,
        text: &str,
        candidates: &[Arc<Entity>],
        span: Option<(usize, usize)>,
    ) -> Result<usize, PotionError> {
        if candidates.is_empty() {
            return Err(PotionError::EmptyCandidates);
        }
        if candidates.len() == 1 {
            return Ok(0);
        }
        let logits = self.predict_logits(text, span)?;
        Ok(score_candidates(
            &logits,
            &self.label_to_idx,
            candidates.iter().map(|c| c.name.as_str()),
        ))
    }
}

impl Disambiguator for PotionDisambiguator {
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
        match self.choose_unit_checked(text, candidates, span) {
            Ok(idx) => idx,
            Err(_) => match self.fallback_policy {
                FallbackPolicy::Heuristic => {
                    self.heuristic.choose_unit(surface, text, candidates, span)
                }
                FallbackPolicy::FirstCandidate => 0,
            },
        }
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
        match self.choose_entity_checked(text, candidates, span) {
            Ok(idx) => idx,
            Err(_) => match self.fallback_policy {
                FallbackPolicy::Heuristic => self.heuristic.choose_entity(text, candidates, span),
                FallbackPolicy::FirstCandidate => 0,
            },
        }
    }

    fn backend_name(&self) -> &'static str {
        "potion"
    }
}

/// Crops `text` around `span` (in Unicode scalar indices) to at most ~`max_chars`,
/// matching `quantulum3.model_disambiguation.window`.
#[must_use]
pub fn window(
    text: &str,
    span: Option<(usize, usize)>,
    max_chars: usize,
) -> (String, Option<(usize, usize)>) {
    let char_offsets: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
    let total_chars = char_offsets.len();
    let slice_chars = |c_start: usize, c_end: usize| -> &str {
        let cs = c_start.min(total_chars);
        let ce = c_end.min(total_chars).max(cs);
        let bs = if cs == total_chars {
            text.len()
        } else {
            char_offsets[cs]
        };
        let be = if ce == total_chars {
            text.len()
        } else {
            char_offsets[ce]
        };
        &text[bs..be]
    };

    let Some((start, end)) = span else {
        if total_chars > max_chars {
            return (slice_chars(0, max_chars).to_string(), None);
        }
        return (text.to_string(), None);
    };

    let start = start.min(total_chars);
    let end = end.min(total_chars).max(start);

    if total_chars > max_chars {
        let half = max_chars.saturating_sub(end - start) / 2;
        let cut = start.saturating_sub(half);
        let win_end = (end + half).min(total_chars);
        let cropped = slice_chars(cut, win_end).to_string();
        (cropped, Some((start - cut, end - cut)))
    } else {
        (text.to_string(), Some((start, end)))
    }
}

/// Computes token casing class matching `quantulum3.model_disambiguation._token_case`:
/// `0` = lower/non-alpha, `1` = Title, `2` = UPPER, `3` = mixed (e.g. `mB`, `kWh`).
#[must_use]
pub fn token_case(s: &str) -> i64 {
    if !s.chars().any(char::is_uppercase) {
        return 0;
    }
    if !s.chars().any(char::is_lowercase) {
        return 2;
    }
    let mut chars = s.chars();
    if let Some(first) = chars.next() {
        let rest: Vec<char> = chars.collect();
        if !rest.is_empty()
            && first.is_uppercase()
            && !rest.iter().any(|c| c.is_uppercase())
            && rest.iter().any(|c| c.is_lowercase())
        {
            return 1;
        }
    }
    3
}

/// Featurizes `text` around `span` (in Unicode scalar indices) into `ids`, `flags`,
/// `rel`, and optional `case`, matching `PotionBackend.featurize`.
pub fn featurize(
    tokenizer: &Tokenizer,
    text: &str,
    span: Option<(usize, usize)>,
    with_case: bool,
    max_chars: usize,
) -> Result<PotionFeatures, PotionError> {
    let (win_text, win_span) = window(text, span, max_chars);
    let enc = tokenizer
        .encode(win_text.as_str(), false)
        .map_err(|e| PotionError::Tokenizer(e.to_string()))?;

    let ids = enc.get_ids();
    let offsets = enc.get_offsets();
    if ids.is_empty() {
        return Ok(PotionFeatures {
            ids: vec![0],
            flags: vec![0],
            rel: vec![MAX_REL as i64],
            case: with_case.then(|| vec![0]),
        });
    }

    // Convert char-based `win_span` to UTF-8 byte span to match `tokenizers` crate offsets.
    let byte_span = win_span.map(|(cs, ce)| char_span_to_byte_span(&win_text, cs, ce));

    let inside: Vec<usize> = match byte_span {
        Some((bs, be)) => offsets
            .iter()
            .enumerate()
            .filter_map(|(i, &(s, e))| (s < be && e > bs).then_some(i))
            .collect(),
        None => Vec::new(),
    };

    let (a, b) = if let (Some(&first), Some(&last)) = (inside.first(), inside.last()) {
        (first, last.min(first + MAX_SPAN - 1))
    } else {
        let mid = ids.len() / 2;
        (mid, mid)
    };

    let lo = a.saturating_sub(MAX_REL);
    let hi = ids.len().min(b + MAX_REL + 1);
    let len = hi - lo;

    let mut out_ids = Vec::with_capacity(len);
    let mut out_flags = Vec::with_capacity(len);
    let mut out_rel = Vec::with_capacity(len);
    let mut out_case = with_case.then(|| Vec::with_capacity(len));

    let has_inside = !inside.is_empty();
    let max_rel_i = MAX_REL as isize;

    for idx in lo..hi {
        out_ids.push(i64::from(ids[idx]));
        let rel = if idx < a {
            idx as isize - a as isize
        } else if idx > b {
            idx as isize - b as isize
        } else {
            0
        };
        out_rel.push((rel.clamp(-max_rel_i, max_rel_i) + max_rel_i) as i64);
        let flag = i64::from(has_inside && idx >= a && idx <= b);
        out_flags.push(flag);

        if let Some(ref mut case_vec) = out_case {
            let (s, e) = offsets[idx];
            let tok_str = win_text.get(s..e).unwrap_or("");
            case_vec.push(token_case(tok_str));
        }
    }

    Ok(PotionFeatures {
        ids: out_ids,
        flags: out_flags,
        rel: out_rel,
        case: out_case,
    })
}

fn char_span_to_byte_span(text: &str, cs: usize, ce: usize) -> (usize, usize) {
    let mut b_start = text.len();
    let mut b_end = text.len();
    for (c_idx, (b_idx, _)) in text.char_indices().enumerate() {
        if c_idx == cs {
            b_start = b_idx;
        }
        if c_idx == ce {
            b_end = b_idx;
            break;
        }
    }
    if b_start > b_end {
        b_start = b_end;
    }
    (b_start, b_end)
}

fn score_candidates<'a>(
    logits: &[f32],
    label_to_idx: &HashMap<String, usize>,
    candidate_names: impl Iterator<Item = &'a str>,
) -> usize {
    let mut best_idx = 0usize;
    let mut best_score = f32::NEG_INFINITY;
    for (i, name) in candidate_names.enumerate() {
        let score = label_to_idx
            .get(name)
            .and_then(|&idx| logits.get(idx).copied())
            .unwrap_or(-1e9f32);
        if i == 0 || score > best_score {
            best_score = score;
            best_idx = i;
        }
    }
    best_idx
}

fn read_bounded_bytes(path: &Path, limit: u64) -> Result<Vec<u8>, PotionError> {
    let meta = fs::metadata(path).map_err(|source| PotionError::Io {
        path: path.display().to_string(),
        source,
    })?;
    if meta.len() > limit {
        return Err(PotionError::FileTooLarge {
            path: path.display().to_string(),
            size: meta.len(),
            limit,
        });
    }
    fs::read(path).map_err(|source| PotionError::Io {
        path: path.display().to_string(),
        source,
    })
}

fn validate_session_schema(
    session: &Session,
    config: &PotionConfig,
    num_labels: usize,
) -> Result<(), PotionError> {
    let input_names: HashSet<&str> = session.inputs.iter().map(|i| i.name.as_str()).collect();
    for required in ["ids", "flags", "rel"] {
        if !input_names.contains(required) {
            return Err(PotionError::Onnx(format!(
                "missing required ONNX input {required:?}"
            )));
        }
    }
    if config.use_case && !input_names.contains("case") {
        return Err(PotionError::Onnx(
            "config.json has use_case=true but ONNX model lacks 'case' input".to_string(),
        ));
    }
    let logits_out = session
        .outputs
        .iter()
        .find(|o| o.name == "logits")
        .ok_or_else(|| PotionError::Onnx("missing required ONNX output 'logits'".to_string()))?;
    if let Some(shape) = logits_out.output_type.tensor_shape() {
        if let Some(&last_dim) = shape.last() {
            if last_dim > 0 && last_dim as usize != num_labels {
                return Err(PotionError::Onnx(format!(
                    "ONNX 'logits' last dimension ({last_dim}) != labels.json length ({num_labels})"
                )));
            }
        }
    }
    Ok(())
}
