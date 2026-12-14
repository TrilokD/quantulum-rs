//! `Quantity`, `AnnotatedQuantity`, and `SourceMetadata` data models (e.g. `"42.5 km"`).

use serde::{Deserialize, Serialize};

use crate::unit::Unit;

/// Granular source-text metadata for an [`AnnotatedQuantity`], preserving original
/// numeric and unit fragments using half-open Unicode code-point (`char`) spans.
///
/// For single contiguous fragments, only [`raw_unit`](Self::raw_unit),
/// [`numeric_surface`](Self::numeric_surface), [`numeric_span`](Self::numeric_span),
/// and [`unit_span`](Self::unit_span) are populated, avoiding redundant `String` or
/// `Vec` allocations. Multi-component vectors (`numeric_spans`, `numeric_surfaces`,
/// `unit_spans`, `raw_units`) are populated only when fragments are non-contiguous or
/// repeated (e.g. `"between 1 and 2 million dollars"`, `"2in-100in"`, `"$5/kg"`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceMetadata {
    /// Raw unit text as it appeared in the original input (`None` for dimensionless,
    /// synthetic, or non-contiguous unit fragments).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_unit: Option<String>,
    /// Raw numeric surface as it appeared in the original input (`None` when numeric
    /// fragments are non-contiguous, such as in multi-part ranges).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric_surface: Option<String>,
    /// Half-open `[start, end)` Unicode code-point span of the contiguous numeric fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric_span: Option<(usize, usize)>,
    /// Half-open `[start, end)` Unicode code-point span of the contiguous unit fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_span: Option<(usize, usize)>,
    /// Multi-part numeric component spans in the original input (empty when single/contiguous).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numeric_spans: Vec<(usize, usize)>,
    /// Multi-part numeric component surfaces corresponding 1-to-1 with [`Self::numeric_spans`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numeric_surfaces: Vec<String>,
    /// Multi-part unit component spans in the original input (empty when single/contiguous).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unit_spans: Vec<(usize, usize)>,
    /// Multi-part unit component surfaces corresponding 1-to-1 with [`Self::unit_spans`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_units: Vec<String>,
    /// `true` when the unit was inherited from a coordinated quantity (e.g. `"10"` in `"10 and 20 kg"`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unit_inherited: bool,
    /// `true` when the unit was synthesized by a modifier rule (e.g. `"absolute 20"` -> kelvin).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unit_synthetic: bool,
}

impl SourceMetadata {
    /// Returns all numeric `(span, surface)` components (either the single contiguous
    /// component or the multi-part component list).
    #[must_use]
    pub fn numeric_components(&self) -> Vec<((usize, usize), &str)> {
        if !self.numeric_spans.is_empty() {
            self.numeric_spans
                .iter()
                .copied()
                .zip(self.numeric_surfaces.iter().map(String::as_str))
                .collect()
        } else if let (Some(sp), Some(surf)) = (self.numeric_span, self.numeric_surface.as_deref())
        {
            vec![(sp, surf)]
        } else {
            Vec::new()
        }
    }

    /// Returns all unit `(span, raw_unit)` components (either the single contiguous
    /// component or the multi-part component list).
    #[must_use]
    pub fn unit_components(&self) -> Vec<((usize, usize), &str)> {
        if !self.unit_spans.is_empty() {
            self.unit_spans
                .iter()
                .copied()
                .zip(self.raw_units.iter().map(String::as_str))
                .collect()
        } else if let (Some(sp), Some(surf)) = (self.unit_span, self.raw_unit.as_deref()) {
            vec![(sp, surf)]
        } else {
            Vec::new()
        }
    }

    /// Estimates the number of significant digits from the original contiguous
    /// [`Self::numeric_surface`], returning `None` when precision cannot be
    /// determined reliably.
    ///
    /// # Semantics & Limitations
    /// - Derived strictly from the original surface text, never from the parsed `f64` value.
    /// - Preserves trailing decimal zeros (`"1.200"` -> `Some(4)`, `"1200.0"` -> `Some(5)`).
    /// - Ignores leading insignificant zeros (`"0.00450"` -> `Some(3)`).
    /// - Supports signed values, valid thousands separators (`"1,200.0"` -> `Some(5)`),
    ///   and scientific notation (`"1.20e3"` -> `Some(3)`, `"1.20 × 10^3"` -> `Some(3)`).
    /// - Zero convention: `"0"` -> `Some(1)`, `"0.0"` -> `Some(1)`, `"0.00"` -> `Some(2)`.
    /// - Returns `None` for ambiguous integer trailing zeros (`"1200"` -> `None`),
    ///   fractions/mixed numbers (`"1/2"`, `"1 1/2"`), spelled-out numbers (`"five"`),
    ///   unstripped scale words (`"1.5 million"`), ranges/uncertainties with non-contiguous
    ///   or compound surfaces, and missing metadata.
    #[must_use]
    pub fn significant_digits(&self) -> Option<usize> {
        if !self.numeric_spans.is_empty() {
            return None;
        }
        let surface = self.numeric_surface.as_deref()?;
        count_significant_digits(surface)
    }
}

fn normalize_sigfig_char(ch: char) -> char {
    match ch {
        '０'..='９' => char::from_u32(('0' as u32) + (ch as u32 - '０' as u32)).unwrap_or(ch),
        '．' => '.',
        '，' => ',',
        '＋' => '+',
        '－' | '−' => '-',
        _ => ch,
    }
}

fn is_superscript_digit_or_sign(ch: char) -> bool {
    matches!(
        ch,
        '⁰' | '¹' | '²' | '³' | '⁴' | '⁵' | '⁶' | '⁷' | '⁸' | '⁹' | '⁺' | '⁻'
    )
}

fn is_valid_grouped_int(s: &str, sep: char) -> bool {
    let mut parts = s.split(sep);
    let Some(first) = parts.next() else {
        return false;
    };
    if first.is_empty() || first.len() > 3 || !first.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let mut count = 0usize;
    for group in parts {
        if group.len() != 3 || !group.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        count += 1;
    }
    count > 0
}

fn is_valid_int_part(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if s.contains(',') {
        !s.contains(' ') && is_valid_grouped_int(s, ',')
    } else if s.contains(' ') {
        is_valid_grouped_int(s, ' ')
    } else {
        s.bytes().all(|b| b.is_ascii_digit())
    }
}

fn is_valid_ascii_exp(exp: &str) -> bool {
    let digits = exp.strip_prefix(['+', '-']).unwrap_or(exp);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn is_valid_ten_power_suffix(after_op: &str) -> bool {
    let after = after_op.trim_start();
    let Some(rest) = after.strip_prefix("10") else {
        return false;
    };
    if let Some(exp) = rest.strip_prefix('^') {
        return is_valid_ascii_exp(exp);
    }
    let mut chars = rest.chars().peekable();
    if matches!(chars.peek(), Some('⁺' | '⁻')) {
        chars.next();
    }
    let mut has_digit = false;
    for ch in chars {
        if is_superscript_digit_or_sign(ch) && !matches!(ch, '⁺' | '⁻') {
            has_digit = true;
        } else {
            return false;
        }
    }
    has_digit
}

fn count_significant_digits(surface: &str) -> Option<usize> {
    let trimmed = surface.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return None;
    }

    let norm: String = trimmed.chars().map(normalize_sigfig_char).collect();
    let unsigned = norm.strip_prefix(['+', '-']).unwrap_or(&norm);
    if unsigned.is_empty() || unsigned.starts_with(['+', '-']) {
        return None;
    }

    // Split optional scientific notation suffix
    let mantissa = if let Some(pos) = unsigned.find(['e', 'E']) {
        let exp = &unsigned[pos + 1..];
        if !is_valid_ascii_exp(exp) {
            return None;
        }
        unsigned[..pos].trim_end()
    } else if let Some(pos) = unsigned.find(['×', '·', '*', 'x', 'X']) {
        let ch = unsigned[pos..].chars().next()?;
        let after_op = &unsigned[pos + ch.len_utf8()..];
        if !is_valid_ten_power_suffix(after_op) {
            return None;
        }
        unsigned[..pos].trim_end()
    } else {
        unsigned
    };

    if mantissa.is_empty() {
        return None;
    }

    let (int_part, frac_part, has_decimal) = if let Some((int_p, frac_p)) = mantissa.split_once('.')
    {
        if frac_p.contains('.') || !frac_p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if int_p.is_empty() && frac_p.is_empty() {
            return None;
        }
        if !int_p.is_empty() && !is_valid_int_part(int_p) {
            return None;
        }
        (int_p, frac_p, true)
    } else {
        if !is_valid_int_part(mantissa) {
            return None;
        }
        (mantissa, "", false)
    };

    let mut digits = Vec::with_capacity(int_part.len() + frac_part.len());
    for b in int_part.bytes() {
        if b.is_ascii_digit() {
            digits.push(b);
        }
    }
    digits.extend_from_slice(frac_part.as_bytes());
    if digits.is_empty() {
        return None;
    }

    match digits.iter().position(|&b| b != b'0') {
        None => {
            if has_decimal {
                Some(if frac_part.is_empty() {
                    1
                } else {
                    frac_part.len()
                })
            } else if digits.len() == 1 {
                Some(1)
            } else {
                None
            }
        }
        Some(first_nz) => {
            let tail = &digits[first_nz..];
            if has_decimal {
                Some(tail.len())
            } else if tail.len() > 1 && tail.last() == Some(&b'0') {
                None
            } else {
                Some(tail.len())
            }
        }
    }
}

/// Represents an extracted measurement quantity.
///
/// Mirrors `quantulum3.classes.Quantity`.
///
/// # Equality and Hashing
/// Because `value` and `uncertainty` are `f64` (IEEE 754 floating-point), `Quantity`
/// implements [`PartialEq`] (matching upstream `Quantity.__eq__`, which compares
/// `value`, `unit`, `surface`, `span`, and `uncertainty`, ignoring `lang`) and
/// intentionally does **not** implement [`Eq`] or [`std::hash::Hash`].
#[derive(Debug, Clone)]
pub struct Quantity {
    /// Numeric value of the quantity.
    pub value: f64,
    /// Unit of the quantity.
    pub unit: Unit,
    /// Original matched surface substring in the input text.
    pub surface: Option<String>,
    /// Half-open `[start, end)` **Unicode code-point** span in the original text.
    pub span: Option<(usize, usize)>,
    /// Optional uncertainty (e.g., `0.5` for `"5 +/- 0.5 kg"` or `"1-2 kg"`).
    pub uncertainty: Option<f64>,
    /// Language code (default `"en_US"`).
    pub lang: String,
}

impl Quantity {
    /// Creates a new [`Quantity`] with `"en_US"` as the default language.
    #[must_use]
    pub fn new(value: f64, unit: Unit) -> Self {
        Self {
            value,
            unit,
            surface: None,
            span: None,
            uncertainty: None,
            lang: "en_US".to_string(),
        }
    }

    /// Returns a cloned [`Quantity`] with optional field overrides, mirroring `Quantity.with_vals`.
    #[must_use]
    pub fn with_vals(
        &self,
        value: Option<f64>,
        unit: Option<Unit>,
        surface: Option<String>,
        span: Option<(usize, usize)>,
        uncertainty: Option<f64>,
        lang: Option<String>,
    ) -> Self {
        Self {
            value: value.unwrap_or(self.value),
            unit: unit.unwrap_or_else(|| self.unit.clone()),
            surface: surface.or_else(|| self.surface.clone()),
            span: span.or(self.span),
            uncertainty: uncertainty.or(self.uncertainty),
            lang: lang.unwrap_or_else(|| self.lang.clone()),
        }
    }
}

impl PartialEq for Quantity {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
            && self.unit == other.unit
            && self.surface == other.surface
            && self.span == other.span
            && self.uncertainty == other.uncertainty
    }
}

/// An opt-in [`Quantity`] paired with granular [`SourceMetadata`], returned by
/// [`crate::parse_with_metadata`] and [`crate::QuantulumParser::parse_with_metadata`].
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotatedQuantity {
    /// Extracted [`Quantity`].
    pub quantity: Quantity,
    /// Granular numeric and unit source-text metadata.
    pub source_metadata: SourceMetadata,
}

impl AnnotatedQuantity {
    /// Creates a new [`AnnotatedQuantity`].
    #[must_use]
    pub fn new(quantity: Quantity, source_metadata: SourceMetadata) -> Self {
        Self {
            quantity,
            source_metadata,
        }
    }

    /// Returns the raw unit text as it appeared in the input, if contiguous and present.
    #[must_use]
    pub fn raw_unit(&self) -> Option<&str> {
        self.source_metadata.raw_unit.as_deref()
    }

    /// Returns the raw numeric surface as it appeared in the input, if contiguous and present.
    #[must_use]
    pub fn numeric_surface(&self) -> Option<&str> {
        self.source_metadata.numeric_surface.as_deref()
    }

    /// Returns the half-open Unicode code-point span of the contiguous numeric fragment, if any.
    #[must_use]
    pub fn numeric_span(&self) -> Option<(usize, usize)> {
        self.source_metadata.numeric_span
    }

    /// Returns the half-open Unicode code-point span of the contiguous unit fragment, if any.
    #[must_use]
    pub fn unit_span(&self) -> Option<(usize, usize)> {
        self.source_metadata.unit_span
    }

    /// Returns a reference to the underlying [`SourceMetadata`].
    #[must_use]
    pub fn source_metadata(&self) -> &SourceMetadata {
        &self.source_metadata
    }

    /// Consumes this [`AnnotatedQuantity`] and returns the inner [`Quantity`].
    #[must_use]
    pub fn into_quantity(self) -> Quantity {
        self.quantity
    }
}
