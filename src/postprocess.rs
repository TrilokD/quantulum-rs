//! Stage 4 deterministic measurement post-processing, false-positive filtering,
//! and consecutive range/coordination reconciliation (`en_US`).
//!
//! Mirrors `quantulum3._lang.en_US.parser.build_quantity` and
//! `quantulum3.parser.handle_consecutive_quantities` without embedding restricted datasets.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use regex::Regex;

use crate::convert::{convert_within_family, unit_family_factor};
use crate::entity::Entity;
use crate::error::QuantulumError;
use crate::measurement::{
    MeasurementCandidate, extract_measurements_with_scanner_and_lang,
    reconcile_unit_from_dimensions,
};
use crate::numbers::{
    extract_trailing_scale_word_for_lang, has_explicit_scale_or_exp_for_lang,
    midpoint_and_halfwidth,
};
use crate::quantity::SourceMetadata;
use crate::registry::Registry;
use crate::unit::Unit;
use crate::unit_scanner::UnitScanner;

/// Resource limits for externally supplied [`CommonWords`] word lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommonWordsLimits {
    /// Maximum byte length of the input word list (default: 10 MiB).
    pub max_bytes: usize,
    /// Maximum number of non-comment words (default: 500,000).
    pub max_words: usize,
}

impl Default for CommonWordsLimits {
    fn default() -> Self {
        Self {
            max_bytes: 10 * 1024 * 1024,
            max_words: 500_000,
        }
    }
}

/// Optional external common-words dictionary for multi-unit combination pruning.
///
/// `quantulum-rs` does not embed `common-words.txt` in the crate; callers may load
/// an external word list at runtime via [`CommonWords::from_txt`] or [`CommonWords::from_words`].
#[derive(Debug, Clone, Default)]
pub struct CommonWords {
    by_len: HashMap<usize, HashSet<String>>,
}

impl CommonWords {
    /// Creates an empty [`CommonWords`] filter (multi-unit common-word pruning disabled).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Builds a [`CommonWords`] filter from an iterator of words.
    #[must_use]
    pub fn from_words<'a>(words: impl IntoIterator<Item = &'a str>) -> Self {
        let mut by_len: HashMap<usize, HashSet<String>> = HashMap::new();
        for w in words {
            let trimmed = w.trim().to_lowercase();
            if !trimmed.is_empty() {
                by_len
                    .entry(trimmed.chars().count())
                    .or_default()
                    .insert(trimmed);
            }
        }
        Self { by_len }
    }

    /// Parses a newline-delimited word list using [`CommonWordsLimits::default`].
    pub fn from_txt(content: &str) -> Result<Self, QuantulumError> {
        Self::from_txt_with_limits(content, CommonWordsLimits::default())
    }

    /// Parses a newline-delimited word list (ignoring `#` comment lines) with explicit resource limits.
    pub fn from_txt_with_limits(
        content: &str,
        limits: CommonWordsLimits,
    ) -> Result<Self, QuantulumError> {
        if content.len() > limits.max_bytes {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "common-words bytes",
                limit: limits.max_bytes,
                actual: content.len(),
            });
        }
        let mut by_len: HashMap<usize, HashSet<String>> = HashMap::new();
        let mut count = 0usize;
        for line in content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            count += 1;
            if count > limits.max_words {
                return Err(QuantulumError::ResourceLimitExceeded {
                    kind: "common-words entries",
                    limit: limits.max_words,
                    actual: count,
                });
            }
            let lower = line.to_lowercase();
            by_len
                .entry(lower.chars().count())
                .or_default()
                .insert(lower);
        }
        Ok(Self { by_len })
    }

    /// Returns `true` if `word` (case-insensitive) is present.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        let lower = word.to_lowercase();
        let len = lower.chars().count();
        self.by_len.get(&len).is_some_and(|s| s.contains(&lower))
    }

    /// Returns `true` if no words are loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_len.is_empty()
    }
}

fn suffix_multiplier(s: &str) -> Option<f64> {
    match s {
        "k" | "K" => Some(1e3),
        "M" => Some(1e6),
        "B" => Some(1e9),
        "T" => Some(1e12),
        _ => None,
    }
}

static DECADE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[1-2]\d\d0s$").expect("DECADE_RE valid"));
static TWO_DIGIT_DECADE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[1-9]0s$").expect("TWO_DIGIT_DECADE_RE valid"));
static TWO_DIGIT_DECADE_CTX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:['’‘]|\b(?:the|early|mid|late|high|low|upper|lower|my|his|her|their|our|your|its)[\s-])$",
    )
    .expect("TWO_DIGIT_DECADE_CTX_RE valid")
});
static TIME_NUM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:\d|1[0-2])(\.\d\d)?$").expect("TIME_NUM_RE valid"));
static DOTTED_AM_PM_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\.\s?m(?:\.|$|[^a-z0-9_])").expect("DOTTED_AM_PM_TAIL_RE valid")
});
static COLON_AM_PM_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^:[0-5]\d\s*(?:[ap]m(?:$|[^a-z0-9_])|[ap]\.\s?m(?:\.|$|[^a-z0-9_]))")
        .expect("COLON_AM_PM_TAIL_RE valid")
});
static SCI_CAP_E_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[+-]?(?:\d+(?:,\d{3})*(?:\.\d+)?|\.\d+)E[+-]?\d+(?:$|[^a-zA-Z0-9_])")
        .expect("SCI_CAP_E_RE valid")
});
static CODE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+[A-Z]+\d+").expect("CODE_RE valid"));

fn is_english_ordinal_surface(surface: &str) -> bool {
    let s = surface.trim();
    let unsigned = s.strip_prefix(['+', '-', '−']).unwrap_or(s);
    if unsigned.len() < 3 || !unsigned.is_ascii() {
        return false;
    }
    let (digits, suffix) = unsigned.split_at(unsigned.len() - 2);
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let last2: u8 = digits
        .get(digits.len().saturating_sub(2)..)
        .and_then(|d| d.parse().ok())
        .unwrap_or(0);
    let last1 = last2 % 10;
    match suffix {
        "st" => last2 != 11 && last1 == 1,
        "nd" => last2 != 12 && last1 == 2,
        "rd" => last2 != 13 && last1 == 3,
        "th" => matches!(last2, 11..=13) || matches!(last1, 0 | 4..=9),
        _ => false,
    }
}

fn is_alphanumeric_code(surface: &str) -> bool {
    CODE_RE.is_match(surface) && !SCI_CAP_E_RE.is_match(surface.trim())
}
static A_SECOND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\ba second\b").expect("A_SECOND_RE valid"));
static QUOTE_SPAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["'][^ .,:;?!()*+-].*?["']"#).expect("QUOTE_SPAN_RE valid"));
static BETWEEN_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bbetween\s+(?:(?:[^\W\d_]+|approx\.|ca\.)\s+){0,2}$")
        .expect("BETWEEN_TAIL_RE valid")
});
static BETWEEN_TAIL_RE_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bentre\s+(?:(?:[^\W\d_]+|aprox\.|ca\.)\s+){0,2}$")
        .expect("BETWEEN_TAIL_RE_ES valid")
});
static BETWEEN_TAIL_RE_RU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bот\s+(?:(?:[^\W\d_]+|прибл\.|ок\.)\s+){0,2}$")
        .expect("BETWEEN_TAIL_RE_RU valid")
});

fn is_spanish_ordinal_surface(surface: &str) -> bool {
    let s = surface.trim();
    let unsigned = s.strip_prefix(['+', '-', '−']).unwrap_or(s);
    if let Some(prefix) = unsigned.strip_suffix(['º', 'ª']) {
        let digits = prefix.strip_suffix('.').unwrap_or(prefix);
        return !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    }
    if unsigned.len() >= 3 && unsigned.is_ascii() {
        let (digits, suffix) = unsigned.split_at(unsigned.len() - 2);
        if digits.bytes().all(|b| b.is_ascii_digit()) {
            return matches!(
                suffix.to_ascii_lowercase().as_str(),
                "ro" | "do" | "to" | "mo" | "vo" | "no"
            );
        }
    }
    false
}

fn has_context_word(char_idx: &CharIndex<'_>, span: (usize, usize), words: &[&str]) -> bool {
    let before_start = span.0.saturating_sub(64);
    let after_end = (span.1 + 64).min(char_idx.char_len());
    let contains_any = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .any(|w| words.iter().any(|target| w.eq_ignore_ascii_case(target)))
    };
    char_idx
        .slice((before_start, span.0))
        .is_ok_and(contains_any)
        || char_idx.slice((span.1, after_end)).is_ok_and(contains_any)
}

fn is_clock_time_expression(m: &MeasurementCandidate, char_idx: &CharIndex<'_>) -> bool {
    if is_dimensionless(m)
        && m.surface.len() <= 2
        && TIME_NUM_RE.is_match(m.surface.trim())
        && m.span.1 < char_idx.char_len()
        && char_idx
            .slice((m.span.1, (m.span.1 + 16).min(char_idx.char_len())))
            .is_ok_and(|tail| COLON_AM_PM_TAIL_RE.is_match(tail))
    {
        return true;
    }

    if m.dimensions.len() != 1 {
        return false;
    }
    let Some(first_surf) = m
        .original_dimensions
        .as_ref()
        .and_then(|d| d.first())
        .and_then(|d| d.surface.as_deref())
    else {
        return false;
    };

    let is_am_pm_unit = m.entity_candidates.iter().all(|e| e.name == "length")
        && (first_surf.eq_ignore_ascii_case("am") || first_surf.eq_ignore_ascii_case("pm"));
    let is_dotted_am_pm = matches!(first_surf, "a" | "A" | "p" | "P")
        && m.span.1 < char_idx.char_len()
        && char_idx
            .slice((m.span.1, (m.span.1 + 5).min(char_idx.char_len())))
            .is_ok_and(|tail| DOTTED_AM_PM_TAIL_RE.is_match(tail));

    if !is_am_pm_unit && !is_dotted_am_pm {
        return false;
    }

    let num_matches = char_idx
        .slice(m.numeric_span)
        .is_ok_and(|num_surf| TIME_NUM_RE.is_match(num_surf.trim()));
    let preceded_by_colon = m.span.0 > 0
        && char_idx
            .slice((m.span.0 - 1, m.span.0))
            .is_ok_and(|prev| prev == ":");
    if !(num_matches || preceded_by_colon) {
        return false;
    }

    if is_am_pm_unit
        && !preceded_by_colon
        && has_context_word(
            char_idx,
            m.span,
            &[
                "wavelength",
                "attometre",
                "attometres",
                "attometer",
                "attometers",
                "picometre",
                "picometres",
                "picometer",
                "picometers",
                "femtometre",
                "femtometres",
                "nanometre",
                "nanometres",
                "radius",
                "diameter",
                "spacing",
                "thickness",
                "distance",
                "length",
            ],
        )
    {
        return false;
    }

    true
}

fn is_two_digit_decade(m: &MeasurementCandidate, char_idx: &CharIndex<'_>) -> bool {
    if m.surface.len() != 3 || !m.surface.ends_with("0s") || m.span.0 == 0 {
        return false;
    }
    if !TWO_DIGIT_DECADE_RE.is_match(&m.surface) {
        return false;
    }
    let start = m.span.0.saturating_sub(16);
    if !char_idx
        .slice((start, m.span.0))
        .is_ok_and(|prefix| TWO_DIGIT_DECADE_CTX_RE.is_match(prefix))
    {
        return false;
    }
    if m.span.1 < char_idx.char_len() {
        let tail_end = (m.span.1 + 24).min(char_idx.char_len());
        if let Ok(tail) = char_idx.slice((m.span.1, tail_end)) {
            if let Some(next_word) = tail
                .split(|c: char| !c.is_alphanumeric())
                .find(|w| !w.is_empty())
            {
                if [
                    "interval", "timeout", "delay", "wait", "cooldown", "window", "duration",
                    "timer", "period", "limit", "pause", "sleep", "backoff", "ttl", "mark",
                ]
                .iter()
                .any(|d| next_word.eq_ignore_ascii_case(d))
                {
                    return false;
                }
            }
        }
    }
    true
}

fn clear_unit_metadata(m: &mut MeasurementCandidate, synthetic: bool) {
    m.unit_span = None;
    if let Some(meta) = m.source_metadata.as_mut() {
        meta.raw_unit = None;
        meta.unit_span = None;
        meta.unit_spans.clear();
        meta.raw_units.clear();
        if synthetic {
            meta.unit_synthetic = true;
        }
    }
}

fn sync_truncated_unit_span(m: &mut MeasurementCandidate, char_idx: &CharIndex<'_>) {
    if m.original_dimensions.as_ref().is_some_and(Vec::is_empty) {
        clear_unit_metadata(m, false);
        return;
    }
    if let Some((u_start, u_end)) = m.unit_span {
        let new_end = u_end.min(m.span.1);
        if u_start < new_end {
            m.unit_span = Some((u_start, new_end));
            if let Some(meta) = m.source_metadata.as_mut() {
                meta.unit_span = Some((u_start, new_end));
                meta.raw_unit = char_idx.slice((u_start, new_end)).ok().map(str::to_string);
                if let Some(last_s) = meta.unit_spans.last_mut() {
                    *last_s = (u_start, new_end);
                }
                if let Some(last_r) = meta.raw_units.last_mut() {
                    *last_r = meta.raw_unit.clone().unwrap_or_default();
                }
            }
        } else {
            clear_unit_metadata(m, false);
        }
    }
}

fn trim_leading_unit_suffix(m: &mut MeasurementCandidate, suffix: &str, char_idx: &CharIndex<'_>) {
    if let Some((u_start, u_end)) = m.unit_span {
        let mut new_start = u_start + suffix.chars().count();
        while new_start < u_end
            && char_idx
                .slice((new_start, new_start + 1))
                .ok()
                .is_some_and(|s| s == " ")
        {
            new_start += 1;
        }
        if new_start < u_end {
            m.unit_span = Some((new_start, u_end));
            if let Some(meta) = m.source_metadata.as_mut() {
                meta.unit_span = Some((new_start, u_end));
                meta.raw_unit = char_idx.slice((new_start, u_end)).ok().map(str::to_string);
                meta.unit_spans.clear();
                meta.raw_units.clear();
            }
        } else {
            clear_unit_metadata(m, false);
        }
    }
}

fn is_dimensionless(m: &MeasurementCandidate) -> bool {
    m.unit_candidates
        .first()
        .is_some_and(|u| u.name == "dimensionless")
}

fn set_dimensionless(m: &mut MeasurementCandidate, registry: &Registry) {
    let dimless = registry
        .units
        .get("dimensionless")
        .cloned()
        .unwrap_or_else(|| {
            Arc::new(Unit::new(
                "dimensionless",
                Entity::new("dimensionless", vec![], None),
            ))
        });
    let ent = Arc::new(dimless.entity.clone());
    m.dimensions = dimless.dimensions.clone();
    m.unit_candidates = vec![dimless];
    m.entity_candidates = vec![ent];
    m.original_dimensions = None;
}

/// Lightweight zero-allocation (for ASCII) / single-pass char-to-byte index for original text slicing.
struct CharIndex<'a> {
    text: &'a str,
    char_to_byte: Option<Vec<usize>>,
}

impl<'a> CharIndex<'a> {
    fn new(text: &'a str) -> Self {
        let char_to_byte = if text.is_ascii() {
            None
        } else {
            let mut v: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
            v.push(text.len());
            Some(v)
        };
        Self { text, char_to_byte }
    }

    #[inline]
    fn char_len(&self) -> usize {
        match &self.char_to_byte {
            None => self.text.len(),
            Some(v) => v.len() - 1,
        }
    }

    #[inline]
    fn char_to_byte_offset(&self, c: usize) -> Option<usize> {
        match &self.char_to_byte {
            None => (c <= self.text.len()).then_some(c),
            Some(v) => v.get(c).copied(),
        }
    }

    #[inline]
    fn slice(&self, char_span: (usize, usize)) -> Result<&'a str, QuantulumError> {
        let len = self.char_len();
        let (s, e) = char_span;
        if s > e || e > len {
            return Err(QuantulumError::InvalidSpan {
                start: s,
                end: e,
                len,
                reason: "char span out of bounds",
            });
        }
        let b_s = self.char_to_byte_offset(s).unwrap();
        let b_e = self.char_to_byte_offset(e).unwrap();
        Ok(&self.text[b_s..b_e])
    }
}

/// Applies Stage 4 `en_US` post-processing rules (`build_quantity` equivalent)
/// to extracted [`MeasurementCandidate`]s.
pub fn postprocess_measurements(
    orig_text: &str,
    candidates: Vec<MeasurementCandidate>,
    registry: &Registry,
    common_words: &CommonWords,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    postprocess_measurements_with_index_and_lang(
        orig_text,
        candidates,
        registry,
        common_words,
        &CharIndex::new(orig_text),
        "en_US",
    )
}

fn postprocess_measurements_with_index_and_lang(
    orig_text: &str,
    candidates: Vec<MeasurementCandidate>,
    registry: &Registry,
    common_words: &CommonWords,
    char_idx: &CharIndex<'_>,
    lang: &str,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    let quote_char_spans: Vec<(usize, usize)> = if QUOTE_SPAN_RE.is_match(orig_text) {
        let mut out_q = Vec::new();
        let mut prev_b = 0usize;
        let mut prev_c = 0usize;
        for mat in QUOTE_SPAN_RE.find_iter(orig_text) {
            prev_c += orig_text[prev_b..mat.start()].chars().count();
            let s_c = prev_c;
            let len_c = orig_text[mat.start()..mat.end()].chars().count();
            prev_c += len_c;
            prev_b = mat.end();
            let matched = mat.as_str();
            if matched.len() >= 2 && matched.as_bytes().first() == matched.as_bytes().last() {
                out_q.push((s_c, s_c + len_c));
            }
        }
        out_q
    } else {
        Vec::new()
    };

    let mut out = Vec::with_capacity(candidates.len());

    for mut m in candidates {
        let mut dimension_change = false;

        // 1. "absolute " modifier before dimensionless -> kelvin
        let abs_prefix = "absolute ";
        let abs_chars = 9usize;
        if is_dimensionless(&m) && m.span.0 >= abs_chars {
            if let Ok(before) = char_idx.slice((m.span.0 - abs_chars, m.span.0)) {
                if before == abs_prefix {
                    if let Some(kelvin) = registry.units.get("kelvin") {
                        m.unit_candidates = vec![Arc::clone(kelvin)];
                        m.entity_candidates = vec![Arc::new(kelvin.entity.clone())];
                        m.dimensions = kelvin.dimensions.clone();
                        m.original_dimensions = Some(kelvin.dimensions.clone());
                        m.span = (m.span.0 - abs_chars, m.span.1);
                        m.surface = format!("{abs_prefix}{}", m.surface);
                        clear_unit_metadata(&mut m, true);
                    }
                }
            }
        }

        // 2. Magnitude suffixes (k, M, B, T) e.g. "$3T", "5k miles"
        let has_entity_dims = m
            .entity_candidates
            .first()
            .is_some_and(|e| !e.dimensions.is_empty());
        if has_entity_dims {
            if let Some(orig_dims) = m.original_dimensions.clone() {
                let first_is_currency = m
                    .entity_candidates
                    .first()
                    .and_then(|e| e.dimensions.first())
                    .is_some_and(|d| d.base == "currency");

                if orig_dims.len() > 1 && first_is_currency {
                    if let Some(surf1) = orig_dims[1].surface.as_deref() {
                        if let Some(mult) = suffix_multiplier(surf1) {
                            let scaled = m.value * mult;
                            if scaled.is_finite() {
                                m.value = scaled;
                                if let Some(u) = m.uncertainty {
                                    m.uncertainty = Some(u * mult);
                                }
                                let mut new_dims = Vec::with_capacity(orig_dims.len() - 1);
                                new_dims.push(orig_dims[0].clone());
                                new_dims.extend_from_slice(&orig_dims[2..]);
                                m.original_dimensions = Some(new_dims);
                                dimension_change = true;
                                if let Some(meta) = m.source_metadata.as_mut() {
                                    if meta.unit_spans.len() >= 2 {
                                        meta.unit_spans.pop();
                                        meta.raw_units.pop();
                                        if meta.unit_spans.len() == 1 {
                                            let only_span = meta.unit_spans[0];
                                            m.unit_span = Some(only_span);
                                            meta.unit_span = Some(only_span);
                                            meta.raw_unit = meta.raw_units.first().cloned();
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if !orig_dims.is_empty() {
                    if let Some(surf0) = orig_dims[0].surface.as_deref() {
                        if let Some(mult) = suffix_multiplier(surf0) {
                            let attached_lower_k = surf0 == "k"
                                && m.unit_span.is_some_and(|us| us.0 == m.numeric_span.1);
                            let symbolic = !attached_lower_k
                                && orig_dims[1..].iter().all(|d| {
                                    d.surface.as_deref().is_some_and(|s| {
                                        registry
                                            .units
                                            .get(&d.base)
                                            .is_some_and(|u| u.symbols.iter().any(|sym| sym == s))
                                    })
                                });
                            if !symbolic {
                                let scaled = m.value * mult;
                                if scaled.is_finite() {
                                    m.value = scaled;
                                    if let Some(u) = m.uncertainty {
                                        m.uncertainty = Some(u * mult);
                                    }
                                    m.original_dimensions = Some(orig_dims[1..].to_vec());
                                    dimension_change = true;
                                    trim_leading_unit_suffix(&mut m, surf0, char_idx);
                                }
                            }
                        }
                    }
                }
            }
        } else if DECADE_RE.is_match(&m.surface) || is_two_digit_decade(&m, char_idx) {
            // 3. Decade filter ("1990s" -> "1990", "the 60s" -> "60" dimensionless)
            m.original_dimensions = Some(Vec::new());
            dimension_change = true;
            m.surface.pop();
            m.span.1 = m.span.1.saturating_sub(1);
            clear_unit_metadata(&mut m, false);
        }

        // 4. Time expressions "1am", "10 AM", "5.12 pm", "6 p.m.", "11 A.M."
        if is_clock_time_expression(&m, char_idx) {
            continue;
        }

        // 6. Common-word pruning ("in", "my", "time", and optional CommonWords)
        loop {
            let mut pruned = false;
            let next_char = if m.span.1 < char_idx.char_len() {
                char_idx
                    .slice((m.span.1, m.span.1 + 1))
                    .ok()
                    .and_then(|s| s.chars().next())
            } else {
                None
            };
            let followed_by_range_sep = char_idx
                .slice((m.span.1, (m.span.1 + 8).min(char_idx.char_len())))
                .ok()
                .is_some_and(|tail| {
                    let t = tail.trim_start();
                    if let Some(first) = t.chars().next() {
                        if matches!(first, '-' | '–' | '−') {
                            return t[first.len_utf8()..]
                                .trim_start()
                                .starts_with(|c: char| c.is_ascii_digit());
                        }
                    }
                    tail.starts_with(" to ")
                        && tail[4..]
                            .trim_start()
                            .starts_with(|c: char| c.is_ascii_digit())
                });
            let followed_by_punct_or_eof = next_char
                .is_none_or(|c| matches!(c, '.' | ',' | '?' | '!'))
                || followed_by_range_sep;

            if let Some(dims) = m.original_dimensions.as_mut() {
                // Dotted initialism guard: single uppercase letter [A-Z] followed by .[A-Z].
                // e.g. "21 U.S.C.", "500 B.C.", "1066 A.D." (preserves "26 y.o." and "21 U").
                let is_dotted_initialism = dims
                    .last()
                    .and_then(|d| d.surface.as_deref())
                    .filter(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase())
                    .and_then(|letter| {
                        let tail_ok = m.span.1 + 3 <= char_idx.char_len()
                            && char_idx.slice((m.span.1, m.span.1 + 3)).is_ok_and(|t| {
                                let b = t.as_bytes();
                                b.len() == 3
                                    && b[0] == b'.'
                                    && b[1].is_ascii_uppercase()
                                    && b[2] == b'.'
                            });
                        if !tail_ok || !m.surface.ends_with(letter) {
                            return None;
                        }
                        let prefix = &m.surface[..m.surface.len() - 1];
                        if prefix.ends_with(|c: char| c.is_whitespace() || c == '-') {
                            Some(2usize)
                        } else if prefix.ends_with(|c: char| c.is_ascii_digit()) {
                            Some(1usize)
                        } else {
                            None
                        }
                    });

                let is_trailing_in_or_my = !dims.is_empty()
                    && !m.surface.contains('/')
                    && !followed_by_punct_or_eof
                    && ((dims.last().is_some_and(|d| d.base == "inch")
                        && m.surface.ends_with(" in"))
                        || (dims.last().is_some_and(|d| d.base == "megayear")
                            && m.surface.ends_with(" my")));
                // A1 / Stage 18: trailing lowercase " at" (ampere-turn) in prose
                // (e.g. "450 km/h at altitude...", "nine at halftime"), while preserving
                // "5 at.", "5 at" at EOF, and capitalized "5 At magnetomotive force".
                let is_trailing_at = !dims.is_empty()
                    && !followed_by_punct_or_eof
                    && dims.last().is_some_and(|d| d.base == "ampere-turn")
                    && m.surface.ends_with(" at")
                    && !(dims.len() == 1
                        && has_context_word(
                            char_idx,
                            m.span,
                            &[
                                "coil",
                                "winding",
                                "windings",
                                "magnetomotive",
                                "mmf",
                                "solenoid",
                                "inductor",
                                "flux",
                                "magnetic",
                                "ampere",
                            ],
                        ));
                if let Some(cut_bytes) = is_dotted_initialism {
                    dims.pop();
                    let new_len = m.surface.len() - cut_bytes;
                    m.surface.truncate(new_len);
                    m.span.1 -= cut_bytes;
                    sync_truncated_unit_span(&mut m, char_idx);
                    dimension_change = true;
                    pruned = true;
                } else if is_trailing_in_or_my || is_trailing_at {
                    dims.pop();
                    let new_len = m.surface.len() - 3;
                    m.surface.truncate(new_len);
                    m.span.1 -= 3;
                    sync_truncated_unit_span(&mut m, char_idx);
                    dimension_change = true;
                    pruned = true;
                } else if dims.len() >= 2 {
                    'cw: for start in 0..dims.len() {
                        for end in (start + 2..=dims.len()).rev() {
                            if !dims[start..end].iter().all(|d| d.power == 1) {
                                continue;
                            }
                            let comb: String = dims[start..end]
                                .iter()
                                .filter_map(|d| d.surface.as_deref())
                                .collect();
                            let is_builtin_en_word = !is_es
                                && !is_ru
                                && matches!(
                                    comb.as_str(),
                                    "try"
                                        | "unit"
                                        | "units"
                                        | "the"
                                        | "for"
                                        | "and"
                                        | "not"
                                        | "but"
                                        | "can"
                                        | "had"
                                        | "has"
                                        | "was"
                                        | "are"
                                        | "use"
                                        | "may"
                                        | "say"
                                        | "set"
                                        | "put"
                                        | "run"
                                        | "get"
                                        | "let"
                                        | "see"
                                        | "pay"
                                );
                            if comb.is_empty()
                                || !m.surface.contains(&comb)
                                || (!is_builtin_en_word
                                    && (common_words.is_empty() || !common_words.contains(&comb)))
                            {
                                continue;
                            }
                            let pat = format!(r"[-\s]{}\b", regex::escape(&comb));
                            if let Ok(re) = Regex::new(&pat) {
                                if let Some(mat) = re.find(&m.surface) {
                                    let cut_chars = m.surface[..mat.start()].chars().count();
                                    m.surface.truncate(mat.start());
                                    m.span.1 = m.span.0 + cut_chars;
                                    dims.truncate(start);
                                    sync_truncated_unit_span(&mut m, char_idx);
                                    dimension_change = true;
                                    pruned = true;
                                    break 'cw;
                                }
                            }
                        }
                    }
                }
            }

            if !pruned {
                break;
            }
        }

        // 7. Quote artifact trimming
        if quote_char_spans
            .iter()
            .any(|&(_, q_end)| m.span.0 < q_end && q_end <= m.span.1)
            && m.surface.ends_with(['"', '\''])
        {
            m.surface.pop();
            m.span.1 = m.span.1.saturating_sub(1);
            if let Some(dims) = m.original_dimensions.as_mut() {
                if dims
                    .last()
                    .is_some_and(|d| d.surface.as_deref() == Some("\""))
                {
                    dims.pop();
                    sync_truncated_unit_span(&mut m, char_idx);
                    dimension_change = true;
                }
            }
        }

        // 8. " time" pruning when compound includes trailing "count"
        if m.surface.ends_with(" time") {
            if let Some(dims) = m.original_dimensions.as_mut() {
                if dims.len() > 1 && dims.last().is_some_and(|d| d.base == "count") {
                    dims.pop();
                    let new_len = m.surface.len() - 5;
                    m.surface.truncate(new_len);
                    m.span.1 -= 5;
                    sync_truncated_unit_span(&mut m, char_idx);
                    dimension_change = true;
                }
            }
        }

        // 9. Reconcile if dimensions changed
        if dimension_change {
            let orig_dims = m.original_dimensions.clone().unwrap_or_default();
            if orig_dims.is_empty() {
                set_dimensionless(&mut m, registry);
                clear_unit_metadata(&mut m, false);
            } else {
                let mut rec = reconcile_unit_from_dimensions(&orig_dims, registry)?;
                if orig_dims.len() == 1 && orig_dims[0].power == 1 {
                    if let Some(surf) = orig_dims[0].surface.as_deref() {
                        let cands = crate::unit_scanner::UnitScanner::lookup_candidates(
                            &registry.units,
                            surf,
                        );
                        if cands.len() > 1 {
                            rec.units = cands;
                        }
                    }
                }
                m.unit_candidates = rec.units;
                m.entity_candidates = rec.entities;
                m.dimensions = rec.dimensions;
            }
        }

        // A2: Re-check clock time filter AFTER preposition pruning (e.g. "5 pm in Chennai")
        if is_clock_time_expression(&m, char_idx) {
            continue;
        }

        // 5. Accounting negative currency: "($99.99)" and "($42.5M)" -> -99.99 / -42.5e6
        // Placed after Rule 9 so magnitude-suffixed currencies (e.g. "$42.5M") have
        // already been reconciled back to entity "currency".
        if m.uncertainty.is_none()
            && m.entity_candidates.iter().any(|e| e.name == "currency")
            && m.value >= 0.0
            && m.span.0 > 0
            && m.span.1 < char_idx.char_len()
        {
            let before = char_idx.slice((m.span.0 - 1, m.span.0))?;
            let after = char_idx.slice((m.span.1, m.span.1 + 1))?;
            if before == "(" && after == ")" {
                m.span = (m.span.0 - 1, m.span.1 + 1);
                m.surface = format!("({})", m.surface);
                m.value = -m.value;
            }
        }

        // 10. Discard meaningless quantities (cardinals, ordinals, codes, "a second", "upon a time")
        let lower_surf = m.surface.to_lowercase();
        let is_ord = if is_es {
            is_spanish_ordinal_surface(&m.surface)
                || is_english_ordinal_surface(&m.surface)
                || (is_dimensionless(&m)
                    && char_idx
                        .slice((m.span.1, (m.span.1 + 2).min(char_idx.char_len())))
                        .ok()
                        .is_some_and(|tail| {
                            tail.starts_with(".º")
                                || tail.starts_with(".ª")
                                || tail.starts_with('º')
                                || tail.starts_with('ª')
                        }))
        } else if is_ru {
            is_dimensionless(&m)
                && char_idx
                    .slice((m.span.1, (m.span.1 + 4).min(char_idx.char_len())))
                    .ok()
                    .is_some_and(|tail| {
                        let lt = tail.to_lowercase();
                        [
                            "-й", "-я", "-е", "-х", "-м", "-го", "-му", "-ом", "-ой", "-ый", "-ий",
                            "-ая", "-ое", "-ые",
                        ]
                        .iter()
                        .any(|suf| lt.starts_with(suf))
                    })
        } else {
            is_english_ordinal_surface(&m.surface)
                || (is_dimensionless(&m)
                    && char_idx
                        .slice((m.span.0, (m.span.1 + 2).min(char_idx.char_len())))
                        .ok()
                        .is_some_and(|ext| {
                            let tail_start = (m.span.1 + 2).min(char_idx.char_len());
                            let tail_end = (m.span.1 + 3).min(char_idx.char_len());
                            let next_is_word = char_idx
                                .slice((tail_start, tail_end))
                                .ok()
                                .and_then(|s| s.chars().next())
                                .is_some_and(|c| c.is_alphanumeric() || c == '_');
                            !next_is_word && is_english_ordinal_surface(ext)
                        }))
        };
        let is_es_article =
            is_es && is_dimensionless(&m) && matches!(lower_surf.as_str(), "un" | "una");
        let is_es_decade = is_es
            && is_dimensionless(&m)
            && ((m.value >= 20.0 && m.value <= 90.0 && (m.value % 10.0) == 0.0)
                || (m.value >= 1920.0 && m.value <= 2020.0 && (m.value % 10.0) == 0.0))
            && m.span.0 >= 5
            && char_idx
                .slice((m.span.0.saturating_sub(12), m.span.0))
                .ok()
                .is_some_and(|pref| {
                    let lp = pref.to_lowercase();
                    lp.ends_with("años ") || lp.ends_with("los ")
                });
        if matches!(lower_surf.as_str(), "a" | "an" | "one")
            || is_es_article
            || is_es_decade
            || is_ord
            || is_alphanumeric_code(&m.surface)
            || A_SECOND_RE.is_match(&m.surface)
            || (is_dimensionless(&m)
                && m.surface.contains(['e', 'E'])
                && m.span.1 < char_idx.char_len()
                && char_idx
                    .slice((m.span.1, m.span.1 + 1))?
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_'))
        {
            continue;
        }
        if lower_surf == "a time"
            && m.unit_candidates.len() == 1
            && m.unit_candidates[0].name == "count"
        {
            continue;
        }

        out.push(m);
    }

    Ok(out)
}

fn is_ranged(
    q1: &MeasurementCandidate,
    q2: &MeasurementCandidate,
    orig_text: &str,
    char_idx: &CharIndex<'_>,
    lang: &str,
) -> Option<((usize, usize), f64)> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    if q1.span.1 > q2.span.0 {
        return None;
    }
    // Accounting-parenthesized negative currency (e.g. "fell by (£18.5K) to £410K")
    // is an asymmetric financial delta, not a range lower bound.
    if q1.value < 0.0
        && q1.surface.starts_with('(')
        && q1.surface.ends_with(')')
        && !q2.surface.starts_with('(')
    {
        return None;
    }
    let same_unit = q1.unit_candidates.first().map(|u| u.name.as_str())
        == q2.unit_candidates.first().map(|u| u.name.as_str());
    let connective = char_idx.slice((q1.span.1, q2.span.0)).ok()?.trim();

    // Issue #126: adjacent repeated-unit hyphen/en-dash range where q2 absorbed '-' as sign (e.g. "2in-100in", "10 kg–20 kg")
    if q1.span.1 == q2.span.0
        && same_unit
        && !is_dimensionless(q1)
        && q1.value >= 0.0
        && q2.value < 0.0
        && q2.surface.starts_with(['-', '–', '−'])
    {
        return Some(((q1.span.0, q2.span.1), -q2.value));
    }

    if connective.eq_ignore_ascii_case("to")
        || (is_es
            && (connective.eq_ignore_ascii_case("a") || connective.eq_ignore_ascii_case("hasta")))
        || (is_ru && connective.to_lowercase() == "до")
    {
        if is_ru && connective.to_lowercase() == "до" {
            const BETWEEN_LOOKBACK_CHARS: usize = 40;
            let win_start_c = q1.span.0.saturating_sub(BETWEEN_LOOKBACK_CHARS);
            if let Ok(prefix_slice) = char_idx.slice((win_start_c, q1.span.0)) {
                let search_offset_b = if win_start_c > 0 {
                    prefix_slice.chars().next().map_or(0, char::len_utf8)
                } else {
                    0
                };
                if let Some(mat) = BETWEEN_TAIL_RE_RU.find(&prefix_slice[search_offset_b..]) {
                    let mat_start_b = search_offset_b + mat.start();
                    let start_char = win_start_c + prefix_slice[..mat_start_b].chars().count();
                    return Some(((start_char, q2.span.1), q2.value));
                }
            }
        }
        return Some(((q1.span.0, q2.span.1), q2.value));
    }
    if matches!(connective, "-" | "–" | "−")
        && (same_unit || is_dimensionless(q1))
        && q2.value >= q1.value
    {
        return Some(((q1.span.0, q2.span.1), q2.value));
    }
    if connective.eq_ignore_ascii_case("and") || (is_es && connective.eq_ignore_ascii_case("y")) {
        // Bound regex scan to at most 160 chars before q1.span.0 (O(1) instead of O(N)),
        // leaving 1 char margin before the window so `\bbetween` preserves its word boundary.
        const BETWEEN_LOOKBACK_CHARS: usize = 160;
        let win_start_c = q1.span.0.saturating_sub(BETWEEN_LOOKBACK_CHARS);
        let prefix_slice = char_idx.slice((win_start_c, q1.span.0)).ok()?;
        let search_offset_b = if win_start_c > 0 {
            prefix_slice.chars().next().map_or(0, char::len_utf8)
        } else {
            0
        };
        let between_re = if is_es && connective.eq_ignore_ascii_case("y") {
            &*BETWEEN_TAIL_RE_ES
        } else {
            &*BETWEEN_TAIL_RE
        };
        if let Some(mat) = between_re.find(&prefix_slice[search_offset_b..]) {
            let mat_start_b = search_offset_b + mat.start();
            let matched = &prefix_slice[mat_start_b..mat_start_b + mat.as_str().len()];
            // Reject clause-internal "between ... is/are/was/were ..."
            let lower_m = matched.to_lowercase();
            if lower_m
                .split_whitespace()
                .any(|w| matches!(w, "is" | "are" | "was" | "were"))
            {
                return None;
            }
            // Reject hyphenated "in-between" / "in‑between" ((?<!\w[-\u2010\u2011]))
            let before_match = &prefix_slice[..mat_start_b];
            let mut chars_rev = before_match.chars().rev();
            if let (Some(c1), Some(c2)) = (chars_rev.next(), chars_rev.next()) {
                if matches!(c1, '-' | '\u{2010}' | '\u{2011}')
                    && (c2.is_alphanumeric() || c2 == '_')
                {
                    return None;
                }
            } else if win_start_c > 0 {
                let extra_s = win_start_c.saturating_sub(2);
                if let Ok(full_before) = char_idx.slice((extra_s, win_start_c)) {
                    let combined = format!("{full_before}{before_match}");
                    let mut c_rev = combined.chars().rev();
                    if let (Some(c1), Some(c2)) = (c_rev.next(), c_rev.next()) {
                        if matches!(c1, '-' | '\u{2010}' | '\u{2011}')
                            && (c2.is_alphanumeric() || c2 == '_')
                        {
                            return None;
                        }
                    }
                }
            }
            let start_char = win_start_c + prefix_slice[..mat_start_b].chars().count();
            let _ = orig_text;
            return Some(((start_char, q2.span.1), q2.value));
        }
    }
    None
}

fn is_coordinated(
    q1: &MeasurementCandidate,
    q2: &MeasurementCandidate,
    char_idx: &CharIndex<'_>,
    lang: &str,
) -> bool {
    if q1.span.1 > q2.span.0 {
        return false;
    }
    let Ok(connective) = char_idx.slice((q1.span.1, q2.span.0)) else {
        return false;
    };
    let trimmed = connective.trim();
    trimmed.eq_ignore_ascii_case("and")
        || trimmed.eq_ignore_ascii_case("or")
        || trimmed.eq_ignore_ascii_case("but")
        || (matches!(lang, "es_ES" | "es-ES" | "es")
            && (trimmed.eq_ignore_ascii_case("y")
                || trimmed.eq_ignore_ascii_case("o")
                || trimmed.eq_ignore_ascii_case("pero")))
        || (matches!(lang, "ru_RU" | "ru-RU" | "ru")
            && matches!(trimmed.to_lowercase().as_str(), "и" | "или" | "но"))
}

fn collect_numeric_parts(
    q: &MeasurementCandidate,
    char_idx: &CharIndex<'_>,
    spans: &mut Vec<(usize, usize)>,
    surfaces: &mut Vec<String>,
) {
    if let Some(meta) = &q.source_metadata {
        if !meta.numeric_spans.is_empty() {
            spans.extend_from_slice(&meta.numeric_spans);
            surfaces.extend(meta.numeric_surfaces.iter().cloned());
            return;
        }
    }
    spans.push(q.numeric_span);
    surfaces.push(
        char_idx
            .slice(q.numeric_span)
            .map(str::to_string)
            .unwrap_or_default(),
    );
}

fn collect_unit_parts(
    q: &MeasurementCandidate,
    char_idx: &CharIndex<'_>,
    spans: &mut Vec<(usize, usize)>,
    surfaces: &mut Vec<String>,
) {
    if let Some(meta) = &q.source_metadata {
        if !meta.unit_spans.is_empty() {
            spans.extend_from_slice(&meta.unit_spans);
            surfaces.extend(meta.raw_units.iter().cloned());
            return;
        }
    }
    if let Some(us) = q.unit_span {
        spans.push(us);
        surfaces.push(char_idx.slice(us).map(str::to_string).unwrap_or_default());
    }
}

fn merge_range_metadata(
    q1: &MeasurementCandidate,
    q2: &MeasurementCandidate,
    char_idx: &CharIndex<'_>,
) -> SourceMetadata {
    let mut numeric_spans = Vec::with_capacity(2);
    let mut numeric_surfaces = Vec::with_capacity(2);
    collect_numeric_parts(q1, char_idx, &mut numeric_spans, &mut numeric_surfaces);
    collect_numeric_parts(q2, char_idx, &mut numeric_spans, &mut numeric_surfaces);

    let (unit_spans, raw_units) = if q1.unit_span.is_some()
        || q1
            .source_metadata
            .as_ref()
            .is_some_and(|m| !m.unit_spans.is_empty())
    {
        let mut spans = Vec::with_capacity(2);
        let mut units = Vec::with_capacity(2);
        collect_unit_parts(q1, char_idx, &mut spans, &mut units);
        collect_unit_parts(q2, char_idx, &mut spans, &mut units);
        (spans, units)
    } else {
        (Vec::new(), Vec::new())
    };

    let unit_span = q2
        .source_metadata
        .as_ref()
        .and_then(|m| m.unit_span)
        .or(q2.unit_span);
    let raw_unit = q2
        .source_metadata
        .as_ref()
        .and_then(|m| m.raw_unit.clone())
        .or_else(|| unit_span.and_then(|us| char_idx.slice(us).ok().map(str::to_string)));
    let unit_synthetic = q2
        .source_metadata
        .as_ref()
        .is_some_and(|m| m.unit_synthetic);

    SourceMetadata {
        raw_unit,
        numeric_surface: None,
        numeric_span: None,
        unit_span,
        numeric_spans,
        numeric_surfaces,
        unit_spans,
        raw_units,
        unit_inherited: false,
        unit_synthetic,
    }
}

/// Reconciles consecutive ranged (`between X and Y`, `X to Y`) and coordinated
/// (`X and/or/but Y`) measurements (`handle_consecutive_quantities` equivalent).
pub fn reconcile_consecutive_quantities(
    orig_text: &str,
    quantities: Vec<MeasurementCandidate>,
) -> Vec<MeasurementCandidate> {
    if quantities.len() <= 1 {
        return quantities;
    }
    reconcile_consecutive_quantities_with_index_and_lang(
        orig_text,
        quantities,
        &CharIndex::new(orig_text),
        "en_US",
    )
}

fn reconcile_consecutive_quantities_with_index_and_lang(
    _orig_text: &str,
    quantities: Vec<MeasurementCandidate>,
    char_idx: &CharIndex<'_>,
    lang: &str,
) -> Vec<MeasurementCandidate> {
    if quantities.len() <= 1 {
        return quantities;
    }
    let mut results = Vec::with_capacity(quantities.len());
    let mut i = 0usize;

    while i < quantities.len() {
        if i + 1 < quantities.len() {
            let q1 = &quantities[i];
            let q2 = &quantities[i + 1];

            let min_start = results
                .last()
                .map_or(0, |prev: &MeasurementCandidate| prev.span.1);
            if let Some((range_span, eff_v2)) = is_ranged(q1, q2, _orig_text, char_idx, lang)
                .filter(|(span, _)| span.0 >= min_start)
            {
                let same_unit = q1.unit_candidates.first().map(|u| u.name.as_str())
                    == q2.unit_candidates.first().map(|u| u.name.as_str());
                if (same_unit || is_dimensionless(q1))
                    && q1.uncertainty.is_none()
                    && q2.uncertainty.is_none()
                    && q1.value != eff_v2
                {
                    let mut eff_v1 = q1.value;
                    if eff_v1 >= 0.0 {
                        if let (Ok(n1), Ok(n2)) = (
                            char_idx.slice(q1.numeric_span),
                            char_idx.slice(q2.numeric_span),
                        ) {
                            let q1_has_suffix = matches!(
                                char_idx.slice(q1.span).ok().and_then(|s| s.chars().last()),
                                Some('k' | 'M' | 'B' | 'T')
                            );
                            if !q1_has_suffix && !has_explicit_scale_or_exp_for_lang(n1, lang) {
                                let rhs_scale = extract_trailing_scale_word_for_lang(n2, lang)
                                    .or_else(|| {
                                        match char_idx
                                            .slice(q2.span)
                                            .ok()
                                            .and_then(|s| s.chars().last())
                                        {
                                            Some('k') => Some(1e3),
                                            Some('M') => Some(1e6),
                                            Some('B') => Some(1e9),
                                            Some('T') => Some(1e12),
                                            _ => None,
                                        }
                                    });
                                if let Some(scale) = rhs_scale {
                                    let scaled = eff_v1 * scale;
                                    if scaled.is_finite() && eff_v2 >= scaled {
                                        eff_v1 = scaled;
                                    }
                                }
                            }
                        }
                    }

                    if let Some((value, uncertainty)) = midpoint_and_halfwidth(eff_v1, eff_v2) {
                        if let Ok(surface) = char_idx.slice(range_span) {
                            let mut merged = q1.clone();
                            merged.value = value;
                            merged.uncertainty = Some(uncertainty);
                            merged.unit_candidates = q2.unit_candidates.clone();
                            merged.entity_candidates = q2.entity_candidates.clone();
                            merged.dimensions = q2.dimensions.clone();
                            merged.original_dimensions = q2.original_dimensions.clone();
                            merged.span = range_span;
                            merged.unit_span = q2.unit_span;
                            merged.surface = surface.to_string();
                            if q1.source_metadata.is_some() || q2.source_metadata.is_some() {
                                merged.source_metadata =
                                    Some(merge_range_metadata(q1, q2, char_idx));
                            }
                            results.push(merged);
                            i += 2;
                            continue;
                        }
                    }
                }
            } else if is_coordinated(q1, q2, char_idx, lang) && is_dimensionless(q1) {
                let mut updated = q1.clone();
                updated.unit_candidates = q2.unit_candidates.clone();
                updated.entity_candidates = q2.entity_candidates.clone();
                updated.dimensions = q2.dimensions.clone();
                updated.original_dimensions = q2.original_dimensions.clone();
                updated.unit_span = q2.unit_span;
                if let Some(meta) = updated.source_metadata.as_mut() {
                    if let Some(q2_meta) = &q2.source_metadata {
                        meta.unit_span = q2_meta.unit_span;
                        meta.raw_unit = q2_meta.raw_unit.clone();
                        meta.unit_spans = q2_meta.unit_spans.clone();
                        meta.raw_units = q2_meta.raw_units.clone();
                        meta.unit_synthetic = q2_meta.unit_synthetic;
                    }
                    meta.unit_inherited = true;
                }
                results.push(updated);
                i += 1;
                continue;
            }
        }
        results.push(quantities[i].clone());
        i += 1;
    }

    results
}

/// Full Stage 4 deterministic extraction pipeline (normalization -> numeric extraction ->
/// unit scanning -> dimensional reconciliation -> post-processing -> consecutive reconciliation).
///
/// Preserves ambiguous unit and entity candidates for Stage 5 contextual disambiguation.
pub fn parse_candidates(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    common_words: Option<&CommonWords>,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    parse_candidates_with_options(text, registry, scanner, common_words, false, false)
}

pub(crate) fn parse_candidates_with_options(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    common_words: Option<&CommonWords>,
    collect_metadata: bool,
    strict_compound_delimiters: bool,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    parse_candidates_with_full_options(
        text,
        registry,
        scanner,
        common_words,
        collect_metadata,
        strict_compound_delimiters,
        false,
    )
}

pub(crate) fn parse_candidates_with_full_options(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    common_words: Option<&CommonWords>,
    collect_metadata: bool,
    strict_compound_delimiters: bool,
    aggregate_compounds: bool,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    parse_candidates_with_full_options_and_lang(
        text,
        registry,
        scanner,
        common_words,
        collect_metadata,
        strict_compound_delimiters,
        aggregate_compounds,
        "en_US",
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn parse_candidates_with_full_options_and_lang(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    common_words: Option<&CommonWords>,
    collect_metadata: bool,
    strict_compound_delimiters: bool,
    aggregate_compounds: bool,
    lang: &str,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    let raw = extract_measurements_with_scanner_and_lang(
        text,
        registry,
        scanner,
        collect_metadata,
        strict_compound_delimiters,
        aggregate_compounds,
        lang,
    )?;
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let empty_cw = CommonWords::empty();
    let cw = common_words.unwrap_or(&empty_cw);
    let char_idx = CharIndex::new(text);
    let post =
        postprocess_measurements_with_index_and_lang(text, raw, registry, cw, &char_idx, lang)?;
    let reconciled =
        reconcile_consecutive_quantities_with_index_and_lang(text, post, &char_idx, lang);
    let reconciled = if matches!(lang, "es_ES" | "es-ES" | "es") {
        attach_spanish_de_units(
            text,
            reconciled,
            registry,
            scanner,
            strict_compound_delimiters,
            &char_idx,
        )
    } else if matches!(lang, "ru_RU" | "ru-RU" | "ru") {
        expand_russian_ot_do_ranges(reconciled, &char_idx)
    } else {
        reconciled
    };
    if aggregate_compounds {
        Ok(aggregate_compatible_compounds_with_lang(
            reconciled, &char_idx, lang,
        ))
    } else {
        Ok(reconciled)
    }
}

fn attach_spanish_de_units(
    text: &str,
    mut quantities: Vec<MeasurementCandidate>,
    registry: &Registry,
    scanner: &UnitScanner,
    strict_compound_delimiters: bool,
    char_idx: &CharIndex<'_>,
) -> Vec<MeasurementCandidate> {
    for q in &mut quantities {
        if !is_dimensionless(q) {
            continue;
        }
        let last_word = q
            .surface
            .split(|c: char| !c.is_alphabetic())
            .rfind(|w| !w.is_empty())
            .map(str::to_lowercase);
        let is_scale_or_frac = last_word.as_deref().is_some_and(|w| {
            matches!(
                w,
                "millón"
                    | "millon"
                    | "millones"
                    | "millardo"
                    | "millardos"
                    | "billón"
                    | "billon"
                    | "billones"
                    | "trillón"
                    | "trillon"
                    | "trillones"
                    | "cuarto"
                    | "cuartos"
                    | "tercio"
                    | "tercios"
                    | "medio"
                    | "media"
                    | "medios"
                    | "medias"
            )
        });
        if !is_scale_or_frac {
            continue;
        }
        let Ok(tail) = char_idx.slice((q.span.1, char_idx.char_len())) else {
            continue;
        };
        let Some(after_de) = tail
            .strip_prefix(" de ")
            .or_else(|| tail.strip_prefix(" DE "))
        else {
            continue;
        };
        let de_offset_b = text.len() - after_de.len();
        let scanned = scanner.scan_after_number_with_full_options(
            text,
            de_offset_b,
            de_offset_b,
            &registry.units,
            strict_compound_delimiters,
            false,
        );
        if scanned.parts.is_empty() {
            continue;
        }
        let dims: Vec<crate::dimension::Dimension> = scanned
            .parts
            .iter()
            .filter_map(|p| {
                p.candidates.first().map(|u| {
                    crate::dimension::Dimension::with_surface(
                        u.name.clone(),
                        p.power,
                        p.unit_surface.clone(),
                    )
                })
            })
            .collect();
        if dims.is_empty() {
            continue;
        }
        let unit_cands = scanned.parts[0].candidates.clone();
        if let Ok(rec) = reconcile_unit_from_dimensions(&dims, registry) {
            if !rec.units.is_empty() {
                q.unit_candidates = rec.units;
                q.entity_candidates = rec.entities;
                q.dimensions = q.unit_candidates[0].dimensions.clone();
                q.original_dimensions = Some(dims);
                continue;
            }
        }
        if !unit_cands.is_empty() {
            q.unit_candidates = unit_cands;
            q.entity_candidates = q
                .unit_candidates
                .iter()
                .map(|u| Arc::new(u.entity.clone()))
                .collect();
            q.dimensions = q.unit_candidates[0].dimensions.clone();
            q.original_dimensions = Some(dims);
        }
    }
    quantities
}

fn expand_russian_ot_do_ranges(
    mut quantities: Vec<MeasurementCandidate>,
    char_idx: &CharIndex<'_>,
) -> Vec<MeasurementCandidate> {
    for q in &mut quantities {
        if q.uncertainty.is_none() || q.span.0 < 3 {
            continue;
        }
        let win_start = q.span.0.saturating_sub(24);
        let Ok(prefix) = char_idx.slice((win_start, q.span.0)) else {
            continue;
        };
        let search_off = if win_start > 0 {
            prefix.chars().next().map_or(0, char::len_utf8)
        } else {
            0
        };
        if let Some(mat) = BETWEEN_TAIL_RE_RU.find(&prefix[search_off..]) {
            if q.surface.contains(" до ") {
                let start_c = win_start + prefix[..search_off + mat.start()].chars().count();
                if let Ok(full_surf) = char_idx.slice((start_c, q.span.1)) {
                    q.span.0 = start_c;
                    q.surface = full_surf.to_string();
                }
            }
        }
    }
    quantities
}

const MAX_AGGREGATE_COMPONENTS: usize = 4;

fn is_aggregation_delimiter(between: &str, lang: &str) -> bool {
    if between.is_empty() || between.chars().all(|c| c == ' ' || c == '\t') {
        return true;
    }
    let trimmed = between.trim();
    let ws_trimmed = between.trim_matches(|c: char| c == ' ' || c == '\t');
    trimmed.eq_ignore_ascii_case("and")
        || ws_trimmed.eq_ignore_ascii_case(", and")
        || (matches!(lang, "es_ES" | "es-ES" | "es")
            && (trimmed.eq_ignore_ascii_case("y") || ws_trimmed.eq_ignore_ascii_case(", y")))
        || (matches!(lang, "ru_RU" | "ru-RU" | "ru")
            && (trimmed.to_lowercase() == "и" || ws_trimmed.to_lowercase() == ", и"))
}

type CompatiblePairMatch = (crate::convert::UnitFamily, Arc<Unit>, f64, Arc<Unit>, f64);

fn select_compatible_pair(
    u1_cands: &[Arc<Unit>],
    u2_cands: &[Arc<Unit>],
) -> Option<(Arc<Unit>, f64, Arc<Unit>, f64)> {
    let mut best: Option<CompatiblePairMatch> = None;
    for u1 in u1_cands {
        let Some((fam1, f1)) = unit_family_factor(&u1.name) else {
            continue;
        };
        for u2 in u2_cands {
            let Some((fam2, f2)) = unit_family_factor(&u2.name) else {
                continue;
            };
            if fam1 == fam2 && f1 > f2 {
                match &best {
                    None => {
                        best = Some((fam1, Arc::clone(u1), f1, Arc::clone(u2), f2));
                    }
                    Some((prev_fam, _, _, _, _)) => {
                        if *prev_fam != fam1 {
                            // Prime/double-prime (`6'2"`) matches both (foot, inch) and (minute, second);
                            // prefer Length for prime notation.
                            let is_prime_pair = u1.symbols.iter().any(|s| s == "'")
                                && u2.symbols.iter().any(|s| s == "\"");
                            if is_prime_pair
                                && *prev_fam == crate::convert::UnitFamily::Length
                                && fam1 == crate::convert::UnitFamily::Duration
                            {
                                continue;
                            } else if is_prime_pair
                                && *prev_fam == crate::convert::UnitFamily::Duration
                                && fam1 == crate::convert::UnitFamily::Length
                            {
                                best = Some((fam1, Arc::clone(u1), f1, Arc::clone(u2), f2));
                            } else {
                                return None;
                            }
                        }
                    }
                }
            }
        }
    }
    best.map(|(_, u1, f1, u2, f2)| (u1, f1, u2, f2))
}

fn merge_aggregation_metadata(
    agg: &MeasurementCandidate,
    next: &MeasurementCandidate,
    char_idx: &CharIndex<'_>,
) -> SourceMetadata {
    let mut meta = agg.source_metadata.clone().unwrap_or_default();
    if meta.numeric_spans.is_empty() {
        meta.numeric_spans.push(agg.numeric_span);
        if let Some(ns) = meta.numeric_surface.clone() {
            meta.numeric_surfaces.push(ns);
        } else if let Ok(s) = char_idx.slice(agg.numeric_span) {
            meta.numeric_surfaces.push(s.to_string());
        }
    }
    if meta.unit_spans.is_empty() {
        if let Some(us) = agg.unit_span {
            meta.unit_spans.push(us);
            if let Some(ru) = meta.raw_unit.clone() {
                meta.raw_units.push(ru);
            } else if let Ok(s) = char_idx.slice(us) {
                meta.raw_units.push(s.to_string());
            }
        }
    }

    meta.numeric_spans.push(next.numeric_span);
    if let Some(nm) = &next.source_metadata {
        if let Some(ns) = &nm.numeric_surface {
            meta.numeric_surfaces.push(ns.clone());
        } else if let Ok(s) = char_idx.slice(next.numeric_span) {
            meta.numeric_surfaces.push(s.to_string());
        }
    } else if let Ok(s) = char_idx.slice(next.numeric_span) {
        meta.numeric_surfaces.push(s.to_string());
    }

    if let Some(us) = next.unit_span {
        meta.unit_spans.push(us);
        if let Some(ru) = next
            .source_metadata
            .as_ref()
            .and_then(|m| m.raw_unit.as_ref())
        {
            meta.raw_units.push(ru.clone());
        } else if let Ok(s) = char_idx.slice(us) {
            meta.raw_units.push(s.to_string());
        }
    }

    meta.numeric_surface = None;
    meta.numeric_span = None;
    meta.unit_span = None;
    meta.raw_unit = None;
    meta
}

fn aggregate_compatible_compounds_with_lang(
    quantities: Vec<MeasurementCandidate>,
    char_idx: &CharIndex<'_>,
    lang: &str,
) -> Vec<MeasurementCandidate> {
    let mut results = Vec::with_capacity(quantities.len());
    let mut i = 0usize;
    while i < quantities.len() {
        let mut agg = quantities[i].clone();
        if agg.uncertainty.is_some()
            || !agg.value.is_finite()
            || agg.value < 0.0
            || is_dimensionless(&agg)
        {
            results.push(agg);
            i += 1;
            continue;
        }

        let mut base_unit: Option<Arc<Unit>> = None;
        let mut base_factor = 0.0_f64;
        let mut prev_factor = 0.0_f64;
        let mut comp_count = 1usize;

        while comp_count < MAX_AGGREGATE_COMPONENTS && i + comp_count < quantities.len() {
            let next = &quantities[i + comp_count];
            if next.uncertainty.is_some()
                || !next.value.is_finite()
                || next.value < 0.0
                || agg.span.1 > next.span.0
            {
                break;
            }
            let Ok(between) = char_idx.slice((agg.span.1, next.span.0)) else {
                break;
            };
            if !is_aggregation_delimiter(between, lang) {
                break;
            }
            // Spanish fractional continuation: e.g. "un litro y medio", "una hora y media", "un kilo y cuarto"
            if is_dimensionless(next) {
                let is_es_frac = matches!(lang, "es_ES" | "es-ES" | "es")
                    && between.trim().eq_ignore_ascii_case("y")
                    && next.value > 0.0
                    && next.value < 1.0
                    && matches!(
                        next.surface.trim().to_lowercase().as_str(),
                        "medio" | "media" | "cuarto" | "un cuarto" | "tres cuartos" | "tercio"
                    );
                if is_es_frac {
                    let sum = agg.value + next.value;
                    if sum.is_finite() {
                        agg.value = sum;
                        agg.span = (agg.span.0, next.span.1);
                        if let Ok(full_surf) = char_idx.slice(agg.span) {
                            agg.surface = full_surf.to_string();
                        }
                        if agg.source_metadata.is_some() || next.source_metadata.is_some() {
                            agg.source_metadata =
                                Some(merge_aggregation_metadata(&agg, next, char_idx));
                        }
                        comp_count += 1;
                        continue;
                    }
                }
                break;
            }

            let Some((u1, f1, _u2, f2)) = (if comp_count == 1 {
                select_compatible_pair(&agg.unit_candidates, &next.unit_candidates)
            } else if let Some(bu) = &base_unit {
                select_compatible_pair(std::slice::from_ref(bu), &next.unit_candidates)
                    .filter(|&(_, _, _, next_f)| next_f < prev_factor)
            } else {
                None
            }) else {
                break;
            };

            let eff_base = if comp_count == 1 { f1 } else { base_factor };
            let Some(delta) = convert_within_family(next.value, f2, eff_base) else {
                break;
            };
            let new_val = agg.value + delta;
            if !new_val.is_finite() {
                break;
            }

            let new_span = (agg.span.0, next.span.1);
            let Ok(new_surface) = char_idx.slice(new_span) else {
                break;
            };
            let new_surface = new_surface.to_string();

            if agg.source_metadata.is_some() || next.source_metadata.is_some() {
                agg.source_metadata = Some(merge_aggregation_metadata(&agg, next, char_idx));
            }
            if comp_count == 1 {
                base_unit = Some(Arc::clone(&u1));
                base_factor = f1;
                agg.unit_candidates = vec![Arc::clone(&u1)];
                agg.entity_candidates = vec![Arc::new(u1.entity.clone())];
                agg.dimensions = u1.dimensions.clone();
                agg.original_dimensions = None;
            }
            agg.value = new_val;
            agg.span = new_span;
            agg.surface = new_surface;
            agg.unit_span = None;
            prev_factor = f2;
            comp_count += 1;
        }

        results.push(agg);
        i += comp_count;
    }
    results
}
