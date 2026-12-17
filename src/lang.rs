//! Extensible language and regional numeric locale abstractions (Stage 28.1).
//!
//! Separates:
//! - **Language resources** ([`LanguagePack`]): lexical number/magnitude/fraction words,
//!   connectors, compound delimiters, contextual cues, inflection mode, and common-word rules.
//! - **Regional numeric formatting** ([`LocaleFormat`]): decimal and grouping separators,
//!   validated independently of language identity.
//!
//! Only `en_US` and `es_ES` (`GH #156`) are production-supported today; Russian (`GH #94`)
//! remains scheduled for a later stage and is explicitly rejected until its evaluation
//! requirements are satisfied.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use crate::error::QuantulumError;
use crate::normalize::OffsetMapBuilder;

/// Production-supported language identifiers.
pub const SUPPORTED_LANGUAGES: &[&str] = &["en_US", "es_ES", "ru_RU"];

/// Returns the list of production-supported language identifiers.
#[must_use]
pub fn supported_languages() -> &'static [&'static str] {
    SUPPORTED_LANGUAGES
}

/// Validates and canonicalizes a requested production language identifier.
///
/// Never silently falls back to English for unsupported languages.
pub fn validate_language_id(lang: &str) -> Result<&'static str, QuantulumError> {
    let trimmed = lang.trim();
    match trimmed {
        "en_US" | "en-US" => Ok("en_US"),
        "es_ES" | "es-ES" | "es" => Ok("es_ES"),
        "ru_RU" | "ru-RU" | "ru" => Ok("ru_RU"),
        _ => Err(QuantulumError::UnsupportedLanguage(lang.to_string())),
    }
}

/// Inflection / pluralization strategy for a [`LanguagePack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InflectionMode {
    /// Standard `en_US` pluralization (`pluralize_en_us`).
    English,
    /// Standard `es_ES` pluralization (`pluralize_es_es`).
    Spanish,
    /// Explicit Russian case/number inflection tables (`ru_RU_units.json` + prefix propagation).
    Russian,
    /// No automatic morphological pluralization (explicit unit surfaces only).
    Identity,
    /// Future/custom morphological rule table.
    Custom,
}

/// Decimal separator convention for numeric parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecimalSeparator {
    /// Period decimal point (`.`, e.g. `12.5`).
    Dot,
    /// Comma decimal mark (`,`, e.g. `12,5`).
    Comma,
}

impl DecimalSeparator {
    /// Returns the character representation of this decimal separator.
    #[must_use]
    pub const fn as_char(self) -> char {
        match self {
            Self::Dot => '.',
            Self::Comma => ',',
        }
    }
}

/// Thousands / digit grouping separator convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupingSeparator {
    /// Comma grouping (`,`, e.g. `1,000`).
    Comma,
    /// Period grouping (`.`, e.g. `1.000`).
    Dot,
    /// ASCII space grouping (` `, e.g. `1 000`).
    Space,
    /// Non-breaking space grouping (`\u{00A0}` / `\u{202F}`, e.g. `1\u{00A0}000`).
    Nbsp,
    /// No grouping separator permitted.
    None,
}

/// Regional numeric formatting conventions, separated from linguistic word lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct LocaleFormat {
    /// Decimal separator (`.` or `,`).
    pub decimal_separator: DecimalSeparator,
    /// Primary grouping separator.
    pub grouping_separator: GroupingSeparator,
    /// Whether ASCII space digit grouping (`10 000`) is also accepted.
    pub allow_space_grouping: bool,
    /// Whether non-breaking space digit grouping (`10\u{00A0}000`) is also accepted.
    pub allow_nbsp_grouping: bool,
}

impl Default for LocaleFormat {
    fn default() -> Self {
        Self::en_us()
    }
}

impl LocaleFormat {
    /// Default `en_US` numeric format (`.` decimal, `,` grouping, optional space grouping).
    #[must_use]
    pub const fn en_us() -> Self {
        Self {
            decimal_separator: DecimalSeparator::Dot,
            grouping_separator: GroupingSeparator::Comma,
            allow_space_grouping: true,
            allow_nbsp_grouping: true,
        }
    }

    /// Standard Spanish (`es_ES`) numeric format (`,` decimal, `.` grouping, space/NBSP allowed).
    #[must_use]
    pub const fn es_es() -> Self {
        Self {
            decimal_separator: DecimalSeparator::Comma,
            grouping_separator: GroupingSeparator::Dot,
            allow_space_grouping: true,
            allow_nbsp_grouping: true,
        }
    }

    /// Standard Russian (`ru_RU`) numeric format (`,` decimal, NBSP/space grouping).
    #[must_use]
    pub const fn ru_ru() -> Self {
        Self {
            decimal_separator: DecimalSeparator::Comma,
            grouping_separator: GroupingSeparator::Nbsp,
            allow_space_grouping: true,
            allow_nbsp_grouping: true,
        }
    }

    /// Creates a custom [`LocaleFormat`] and validates separator consistency.
    pub fn new(
        decimal_separator: DecimalSeparator,
        grouping_separator: GroupingSeparator,
        allow_space_grouping: bool,
        allow_nbsp_grouping: bool,
    ) -> Result<Self, QuantulumError> {
        let fmt = Self {
            decimal_separator,
            grouping_separator,
            allow_space_grouping,
            allow_nbsp_grouping,
        };
        fmt.validate()?;
        Ok(fmt)
    }

    /// Validates that decimal and grouping separators do not conflict.
    pub fn validate(&self) -> Result<(), QuantulumError> {
        match (self.decimal_separator, self.grouping_separator) {
            (DecimalSeparator::Dot, GroupingSeparator::Dot) => {
                Err(QuantulumError::InvalidLocaleFormat {
                    reason: "decimal_separator and grouping_separator cannot both be '.'",
                })
            }
            (DecimalSeparator::Comma, GroupingSeparator::Comma) => {
                Err(QuantulumError::InvalidLocaleFormat {
                    reason: "decimal_separator and grouping_separator cannot both be ','",
                })
            }
            _ => Ok(()),
        }
    }

    /// Parses a standalone numeric token according to this [`LocaleFormat`].
    ///
    /// Rejects mixed/ambiguous separator conventions (e.g. `1,234.56` under a comma-decimal
    /// locale, or `1.234,56` under a dot-decimal locale) and invalid 3-digit group widths.
    #[must_use]
    pub fn parse_number_str(&self, raw: &str) -> Option<f64> {
        if self.validate().is_err() {
            return None;
        }
        let s = raw.trim();
        if s.is_empty() || s.len() > 128 {
            return None;
        }
        let (sign, body) = if let Some(rest) = s.strip_prefix('-') {
            ("-", rest)
        } else if let Some(rest) = s.strip_prefix('+') {
            ("", rest)
        } else {
            ("", s)
        };
        if body.is_empty() {
            return None;
        }
        let dec_ch = self.decimal_separator.as_char();
        let dec_count = body.matches(dec_ch).count();
        if dec_count > 1 {
            return None;
        }
        let (int_part, frac_part) = match body.split_once(dec_ch) {
            Some((i, f)) => {
                if i.is_empty() || f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                (i, Some(f))
            }
            None => (body, None),
        };

        // Validate integer grouping
        let group_ch: Option<char> = match self.grouping_separator {
            GroupingSeparator::Comma => Some(','),
            GroupingSeparator::Dot => Some('.'),
            GroupingSeparator::Space => Some(' '),
            GroupingSeparator::Nbsp => Some('\u{00A0}'),
            GroupingSeparator::None => None,
        };
        let mut clean_int = String::with_capacity(int_part.len());
        let mut has_group_sep = false;
        let mut active_sep: Option<char> = None;
        for ch in int_part.chars() {
            if ch.is_ascii_digit() {
                clean_int.push(ch);
                continue;
            }
            let is_allowed_sep = group_ch == Some(ch)
                || (self.allow_space_grouping && ch == ' ')
                || (self.allow_nbsp_grouping && matches!(ch, '\u{00A0}' | '\u{202F}'));
            if !is_allowed_sep {
                return None;
            }
            // Do not allow mixing incompatible grouping separators inside one number
            if let Some(prev) = active_sep {
                if prev != ch {
                    return None;
                }
            } else {
                active_sep = Some(ch);
            }
            has_group_sep = true;
            clean_int.push('\0'); // mark boundary for 3-digit validation
        }
        if has_group_sep {
            let groups: Vec<&str> = clean_int.split('\0').collect();
            if groups.is_empty()
                || groups[0].is_empty()
                || groups[0].len() > 3
                || groups[1..].iter().any(|g| g.len() != 3)
            {
                return None;
            }
            clean_int = groups.concat();
        }
        if clean_int.is_empty() {
            return None;
        }

        let mut normalized = String::with_capacity(sign.len() + clean_int.len() + 16);
        normalized.push_str(sign);
        normalized.push_str(&clean_int);
        if let Some(f) = frac_part {
            normalized.push('.');
            normalized.push_str(f);
        }
        let val = normalized.parse::<f64>().ok()?;
        val.is_finite().then_some(val)
    }
}

/// Pre-normalizes locale-formatted numeric tokens (e.g. `12,5` / `1.234,56`) into canonical
/// dot-decimal ASCII form for non-`en_US` locales while preserving an exact [`crate::OffsetMap`].
pub(crate) fn normalize_locale_numbers(
    text: &str,
    locale: LocaleFormat,
) -> Result<(String, crate::normalize::OffsetMap), QuantulumError> {
    locale.validate()?;
    let mut builder = OffsetMapBuilder::new(text);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0usize;

    while i < chars.len() {
        let (start_b, ch) = chars[i];
        if !ch.is_ascii_digit() {
            builder.push_unchanged_char(i, ch);
            i += 1;
            continue;
        }
        // Only start at a token boundary (not mid-identifier like `x86_64`)
        let prev_is_ident = i > 0
            && (chars[i - 1].1.is_alphanumeric() || matches!(chars[i - 1].1, '_' | '.' | ','));
        if prev_is_ident {
            builder.push_unchanged_char(i, ch);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() {
            let c = chars[j].1;
            if c.is_ascii_digit() {
                j += 1;
                continue;
            }
            let next_is_digit = j + 1 < chars.len() && chars[j + 1].1.is_ascii_digit();
            if next_is_digit
                && (c == locale.decimal_separator.as_char()
                    || (locale.grouping_separator == GroupingSeparator::Dot && c == '.')
                    || (locale.grouping_separator == GroupingSeparator::Comma && c == ',')
                    || (locale.allow_space_grouping && c == ' ')
                    || (locale.allow_nbsp_grouping && matches!(c, '\u{00A0}' | '\u{202F}')))
            {
                j += 1;
                continue;
            }
            break;
        }
        let end_b = if j < chars.len() {
            chars[j].0
        } else {
            text.len()
        };
        let slice = &text[start_b..end_b];
        if (slice.contains(',')
            || slice.contains('.')
            || slice.contains(' ')
            || slice.contains('\u{00A0}')
            || slice.contains('\u{202F}'))
            && locale.parse_number_str(slice).is_some()
        {
            // Replace grouping separators with nothing and decimal comma with '.'
            let mut replacement = String::with_capacity(slice.len());
            for sc in slice.chars() {
                if sc.is_ascii_digit() {
                    replacement.push(sc);
                } else if sc == locale.decimal_separator.as_char() {
                    replacement.push('.');
                }
            }
            if replacement != slice {
                builder.push_segment(i, j, &replacement);
            } else {
                for (k, &(_, c)) in chars[i..j].iter().enumerate() {
                    builder.push_unchanged_char(i + k, c);
                }
            }
        } else {
            for (k, &(_, c)) in chars[i..j].iter().enumerate() {
                builder.push_unchanged_char(i + k, c);
            }
        }
        i = j;
    }

    Ok(builder.finish())
}

/// Immutable, thread-safe (`Send + Sync`) language resource pack.
///
/// Separates language-specific lexical resources from the shared physical [`crate::Registry`]
/// and from regional numeric formatting ([`LocaleFormat`]).
#[derive(Debug, Clone)]
pub struct LanguagePack {
    /// Canonical language identifier (e.g. `"en_US"` or `"xx_TEST"`).
    pub id: String,
    /// Default regional numeric formatting for this language.
    pub default_locale: LocaleFormat,
    /// Morphological inflection strategy for unit surfaces.
    pub inflection_mode: InflectionMode,
    /// Genitive/possessive suffixes stripped during normalization (e.g. `["'s", "s'"]`).
    pub genitive_suffixes: Vec<String>,
    /// Cardinal / ordinal number words (e.g. `"zero"`, `"one"`, `"twenty"`).
    pub number_words: Vec<String>,
    /// Magnitude words (e.g. `"hundred"`, `"thousand"`, `"million"`).
    pub magnitude_words: Vec<String>,
    /// Fractional words (e.g. `"half"`, `"quarter"`, `"third"`).
    pub fraction_words: Vec<String>,
    /// Range connectors (e.g. `"to"`, `"or"`, `"and"`, `"between"`).
    pub range_connectors: Vec<String>,
    /// Compound aggregation connectors (e.g. `"and"`).
    pub aggregation_connectors: Vec<String>,
    /// Explicit multiplication compound delimiters (e.g. `"*"`, `"·"`).
    pub compound_delimiters_mul: Vec<String>,
    /// Explicit division compound delimiters (e.g. `"/"`, `"per"`).
    pub compound_delimiters_div: Vec<String>,
    /// Ordinal suffixes (e.g. `"st"`, `"nd"`, `"rd"`, `"th"`).
    pub ordinal_suffixes: Vec<String>,
    /// Vague quantity lexical prefixes (e.g. `"a couple"`, `"several"`).
    pub vague_prefixes: Vec<String>,
    /// Bare unit contextual anchor phrases (e.g. `"measured in"`, `"expressed in"`).
    pub bare_unit_anchors: Vec<String>,
    /// Entity -> domain-specific contextual cue words.
    pub contextual_cues: HashMap<String, Vec<String>>,
}

/// Builder for custom/synthetic [`LanguagePack`] instances.
#[derive(Debug, Clone)]
pub struct LanguagePackBuilder {
    pack: LanguagePack,
}

impl LanguagePackBuilder {
    /// Starts a new [`LanguagePackBuilder`] with [`InflectionMode::Identity`].
    pub fn new(
        id: impl Into<String>,
        default_locale: LocaleFormat,
    ) -> Result<Self, QuantulumError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(QuantulumError::InvalidLanguageConfig {
                reason: "language identifier must not be empty",
            });
        }
        default_locale.validate()?;
        Ok(Self {
            pack: LanguagePack {
                id,
                default_locale,
                inflection_mode: InflectionMode::Identity,
                genitive_suffixes: Vec::new(),
                number_words: Vec::new(),
                magnitude_words: Vec::new(),
                fraction_words: Vec::new(),
                range_connectors: Vec::new(),
                aggregation_connectors: Vec::new(),
                compound_delimiters_mul: vec!["*".into(), "·".into()],
                compound_delimiters_div: vec!["/".into()],
                ordinal_suffixes: Vec::new(),
                vague_prefixes: Vec::new(),
                bare_unit_anchors: Vec::new(),
                contextual_cues: HashMap::new(),
            },
        })
    }

    /// Sets [`InflectionMode`].
    #[must_use]
    pub fn inflection_mode(mut self, mode: InflectionMode) -> Self {
        self.pack.inflection_mode = mode;
        self
    }

    /// Sets number words.
    #[must_use]
    pub fn number_words(mut self, words: &[&str]) -> Self {
        self.pack.number_words = words.iter().map(|s| (*s).to_string()).collect();
        self
    }

    /// Sets magnitude words.
    #[must_use]
    pub fn magnitude_words(mut self, words: &[&str]) -> Self {
        self.pack.magnitude_words = words.iter().map(|s| (*s).to_string()).collect();
        self
    }

    /// Sets range connectors.
    #[must_use]
    pub fn range_connectors(mut self, words: &[&str]) -> Self {
        self.pack.range_connectors = words.iter().map(|s| (*s).to_string()).collect();
        self
    }

    /// Sets compound division delimiters.
    #[must_use]
    pub fn compound_delimiters_div(mut self, delims: &[&str]) -> Self {
        self.pack.compound_delimiters_div = delims.iter().map(|s| (*s).to_string()).collect();
        self
    }

    /// Sets bare unit anchor phrases.
    #[must_use]
    pub fn bare_unit_anchors(mut self, anchors: &[&str]) -> Self {
        self.pack.bare_unit_anchors = anchors.iter().map(|s| (*s).to_string()).collect();
        self
    }

    /// Adds contextual cue words for an entity name.
    #[must_use]
    pub fn with_entity_cues(mut self, entity: &str, cues: &[&str]) -> Self {
        self.pack.contextual_cues.insert(
            entity.to_string(),
            cues.iter().map(|s| (*s).to_string()).collect(),
        );
        self
    }

    /// Builds an immutable, shareable [`Arc<LanguagePack>`].
    #[must_use]
    pub fn build(self) -> Arc<LanguagePack> {
        Arc::new(self.pack)
    }
}

static EN_US_LANGUAGE_PACK: LazyLock<Arc<LanguagePack>> = LazyLock::new(|| {
    let mut contextual_cues = HashMap::new();
    for entity in [
        "currency",
        "mass",
        "volume",
        "temperature",
        "capacitance",
        "inductance",
        "electrical resistance",
        "electric potential",
        "current",
        "length",
        "angle",
        "time",
        "speed",
        "energy",
        "data storage",
        "sound level",
        "charge",
        "density",
        "concentration",
    ] {
        let cues = crate::disambiguate::domain_cues_for_entity(entity);
        if !cues.is_empty() {
            contextual_cues.insert(
                entity.to_string(),
                cues.iter().map(|s| (*s).to_string()).collect(),
            );
        }
    }

    let to_vec =
        |items: &[&str]| -> Vec<String> { items.iter().map(|s| (*s).to_string()).collect() };

    Arc::new(LanguagePack {
        id: "en_US".to_string(),
        default_locale: LocaleFormat::en_us(),
        inflection_mode: InflectionMode::English,
        genitive_suffixes: to_vec(&["'s", "s'"]),
        number_words: to_vec(&[
            "zero",
            "one",
            "two",
            "three",
            "four",
            "five",
            "six",
            "seven",
            "eight",
            "nine",
            "ten",
            "eleven",
            "twelve",
            "thirteen",
            "fourteen",
            "fifteen",
            "sixteen",
            "seventeen",
            "eighteen",
            "nineteen",
            "twenty",
            "thirty",
            "forty",
            "fifty",
            "sixty",
            "seventy",
            "eighty",
            "ninety",
        ]),
        magnitude_words: to_vec(&["hundred", "thousand", "million", "billion", "trillion"]),
        fraction_words: to_vec(&[
            "half", "third", "quarter", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
            "tenth",
        ]),
        range_connectors: to_vec(&["to", "or", "and", "between"]),
        aggregation_connectors: to_vec(&["and"]),
        compound_delimiters_mul: to_vec(&["*", "·", " "]),
        compound_delimiters_div: to_vec(&["/", "per"]),
        ordinal_suffixes: to_vec(&["st", "nd", "rd", "th"]),
        vague_prefixes: to_vec(&[
            "a couple",
            "a few",
            "several",
            "dozens of",
            "hundreds of",
            "thousands of",
            "millions of",
            "billions of",
        ]),
        bare_unit_anchors: to_vec(&["measured in", "expressed in", "units:"]),
        contextual_cues,
    })
});

static ES_ES_LANGUAGE_PACK: LazyLock<Arc<LanguagePack>> = LazyLock::new(|| {
    let mut contextual_cues = HashMap::new();
    for entity in [
        "currency",
        "mass",
        "volume",
        "temperature",
        "capacitance",
        "inductance",
        "electrical resistance",
        "electric potential",
        "current",
        "length",
        "angle",
        "time",
        "speed",
        "energy",
        "data storage",
        "sound level",
        "charge",
        "density",
        "concentration",
    ] {
        let cues = crate::disambiguate::domain_cues_for_entity_es(entity);
        if !cues.is_empty() {
            contextual_cues.insert(
                entity.to_string(),
                cues.iter().map(|s| (*s).to_string()).collect(),
            );
        }
    }

    let to_vec =
        |items: &[&str]| -> Vec<String> { items.iter().map(|s| (*s).to_string()).collect() };

    Arc::new(LanguagePack {
        id: "es_ES".to_string(),
        default_locale: LocaleFormat::es_es(),
        inflection_mode: InflectionMode::Spanish,
        genitive_suffixes: Vec::new(),
        number_words: to_vec(&[
            "cero",
            "uno",
            "una",
            "un",
            "dos",
            "tres",
            "cuatro",
            "cinco",
            "seis",
            "siete",
            "ocho",
            "nueve",
            "diez",
            "once",
            "doce",
            "trece",
            "catorce",
            "quince",
            "dieciséis",
            "dieciseis",
            "diecisiete",
            "dieciocho",
            "diecinueve",
            "veinte",
            "veintiuno",
            "veintiuna",
            "veintiún",
            "veintiun",
            "veintidós",
            "veintidos",
            "veintitrés",
            "veintitres",
            "veinticuatro",
            "veinticinco",
            "veintiséis",
            "veintiseis",
            "veintisiete",
            "veintiocho",
            "veintinueve",
            "treinta",
            "cuarenta",
            "cincuenta",
            "sesenta",
            "setenta",
            "ochenta",
            "noventa",
        ]),
        magnitude_words: to_vec(&[
            "cien",
            "ciento",
            "doscientos",
            "doscientas",
            "trescientos",
            "trescientas",
            "cuatrocientos",
            "cuatrocientas",
            "quinientos",
            "quinientas",
            "seiscientos",
            "seiscientas",
            "setecientos",
            "setecientas",
            "ochocientos",
            "ochocientas",
            "novecientos",
            "novecientas",
            "mil",
            "millón",
            "millon",
            "millones",
            "millardo",
            "millardos",
            "billón",
            "billon",
            "billones",
        ]),
        fraction_words: to_vec(&[
            "medio", "media", "medios", "medias", "tercio", "tercios", "cuarto", "cuartos",
            "quinto", "quintos", "sexto", "sextos", "séptimo", "septimo", "octavo", "noveno",
            "décimo", "decimo",
        ]),
        range_connectors: to_vec(&["a", "o", "y", "entre", "de", "hasta"]),
        aggregation_connectors: to_vec(&["y"]),
        compound_delimiters_mul: to_vec(&["*", "·", " "]),
        compound_delimiters_div: to_vec(&["/", "por"]),
        ordinal_suffixes: to_vec(&["º", "ª", "ro", "do", "to", "mo", "vo", "no"]),
        vague_prefixes: to_vec(&[
            "un par de",
            "unos cuantos",
            "varios",
            "varias",
            "decenas de",
            "cientos de",
            "miles de",
            "millones de",
        ]),
        bare_unit_anchors: to_vec(&[
            "medido en",
            "medida en",
            "expresado en",
            "expresada en",
            "en grados",
            "unidades:",
        ]),
        contextual_cues,
    })
});

static RU_RU_LANGUAGE_PACK: LazyLock<Arc<LanguagePack>> = LazyLock::new(|| {
    let mut contextual_cues = HashMap::new();
    for entity in [
        "currency",
        "mass",
        "volume",
        "temperature",
        "capacitance",
        "inductance",
        "electrical resistance",
        "electric potential",
        "current",
        "length",
        "angle",
        "time",
        "speed",
        "energy",
        "data storage",
        "sound level",
        "charge",
        "density",
        "concentration",
    ] {
        let cues = crate::disambiguate::domain_cues_for_entity_ru(entity);
        if !cues.is_empty() {
            contextual_cues.insert(
                entity.to_string(),
                cues.iter().map(|s| (*s).to_string()).collect(),
            );
        }
    }

    let to_vec =
        |items: &[&str]| -> Vec<String> { items.iter().map(|s| (*s).to_string()).collect() };

    Arc::new(LanguagePack {
        id: "ru_RU".to_string(),
        default_locale: LocaleFormat::ru_ru(),
        inflection_mode: InflectionMode::Russian,
        genitive_suffixes: Vec::new(),
        number_words: to_vec(&[
            "ноль",
            "нуль",
            "один",
            "одна",
            "одно",
            "два",
            "две",
            "три",
            "четыре",
            "пять",
            "шесть",
            "семь",
            "восемь",
            "девять",
            "десять",
            "одиннадцать",
            "двенадцать",
            "тринадцать",
            "четырнадцать",
            "пятнадцать",
            "шестнадцать",
            "семнадцать",
            "восемнадцать",
            "девятнадцать",
            "двадцать",
            "тридцать",
            "сорок",
            "пятьдесят",
            "шестьдесят",
            "семьдесят",
            "восемьдесят",
            "девяносто",
        ]),
        magnitude_words: to_vec(&[
            "сто",
            "двести",
            "триста",
            "четыреста",
            "пятьсот",
            "шестьсот",
            "семьсот",
            "восемьсот",
            "девятьсот",
            "тысяча",
            "тысячи",
            "тысяч",
            "миллион",
            "миллиона",
            "миллионов",
            "миллиард",
            "миллиарда",
            "миллиардов",
            "триллион",
            "триллиона",
            "триллионов",
        ]),
        fraction_words: to_vec(&[
            "половина",
            "половины",
            "половину",
            "полтора",
            "полторы",
            "треть",
            "трети",
            "четверть",
            "четверти",
        ]),
        range_connectors: to_vec(&["до", "или", "и", "от"]),
        aggregation_connectors: to_vec(&["и"]),
        compound_delimiters_mul: to_vec(&["*", "·", " "]),
        compound_delimiters_div: to_vec(&["/", "в", "на", "за"]),
        ordinal_suffixes: to_vec(&["-й", "-я", "-е", "-й", "-ой", "-ый", "-ий", "-ая", "-ое"]),
        vague_prefixes: to_vec(&[
            "пара",
            "пару",
            "несколько",
            "десятки",
            "сотни",
            "тысячи",
            "миллионы",
        ]),
        bare_unit_anchors: to_vec(&["измеряется в", "выражается в", "температура в", "единицы:"]),
        contextual_cues,
    })
});

impl LanguagePack {
    /// Returns the shared, one-time-initialized `en_US` [`LanguagePack`].
    #[must_use]
    pub fn en_us() -> Arc<Self> {
        Arc::clone(&EN_US_LANGUAGE_PACK)
    }

    /// Returns the shared, one-time-initialized `es_ES` [`LanguagePack`].
    #[must_use]
    pub fn es_es() -> Arc<Self> {
        Arc::clone(&ES_ES_LANGUAGE_PACK)
    }

    /// Returns the shared, one-time-initialized `ru_RU` [`LanguagePack`].
    #[must_use]
    pub fn ru_ru() -> Arc<Self> {
        Arc::clone(&RU_RU_LANGUAGE_PACK)
    }

    /// Starts building a custom/synthetic [`LanguagePack`] (e.g. for testing extensibility).
    pub fn builder(
        id: impl Into<String>,
        default_locale: LocaleFormat,
    ) -> Result<LanguagePackBuilder, QuantulumError> {
        LanguagePackBuilder::new(id, default_locale)
    }

    /// Resolves a production-supported language pack by identifier (`"en_US"`, `"es_ES"`, `"ru_RU"`).
    ///
    /// Returns `Err(QuantulumError::UnsupportedLanguage)` for unsupported languages.
    pub fn for_language(lang: &str) -> Result<Arc<Self>, QuantulumError> {
        match validate_language_id(lang)? {
            "en_US" => Ok(Self::en_us()),
            "es_ES" => Ok(Self::es_es()),
            "ru_RU" => Ok(Self::ru_ru()),
            _ => Err(QuantulumError::UnsupportedLanguage(lang.to_string())),
        }
    }
}
