//! Deterministic numeric tokenization, spelled-out number extraction, and
//! range/uncertainty/exponent/fraction parsing (`en_US`).
//!
//! Operates independently of unit and entity extraction (Stage 3).

use std::sync::LazyLock;

use regex::Regex;

use crate::normalize::{OffsetMap, OffsetMapBuilder, clean_text};

/// A spelled-out number replacement in cleaned text (analogous to `extract_spellout_values` items).
#[derive(Debug, Clone, PartialEq)]
pub struct SpelloutReplacement {
    /// Original matched substring in cleaned text.
    pub old_surface: String,
    /// Half-open Unicode scalar (`char`) span in cleaned text.
    pub old_span: (usize, usize),
    /// Replacement decimal string (e.g. `"105.0"`).
    pub new_surface: String,
    /// Parsed numeric value.
    pub value: f64,
}

/// An extracted numeric candidate with value, optional uncertainty, and original source span.
#[derive(Debug, Clone, PartialEq)]
pub struct NumericCandidate {
    /// Parsed numeric value (or midpoint for ranges).
    pub value: f64,
    /// Optional uncertainty (half-width for ranges, or explicit `+/-` / `±` error).
    pub uncertainty: Option<f64>,
    /// Original matched slice in the input text.
    pub surface: String,
    /// Half-open Unicode scalar (`char`) span in the original input text.
    pub span: (usize, usize),
}

const UNITS: &[&str] = &[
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
];

const TENS: &[&str] = &[
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

const SCALES: &[&str] = &["hundred", "thousand", "million", "billion", "trillion"];

const DECIMALS: &[(&str, &str, f64)] = &[
    ("half", "halves", 0.5),
    ("third", "thirds", 1.0 / 3.0),
    ("fourth", "fourths", 0.25),
    ("quarter", "quarters", 0.25),
    ("fifth", "fifths", 0.2),
    ("sixth", "sixths", 1.0 / 6.0),
    ("seventh", "sevenths", 1.0 / 7.0),
    ("eighth", "eighths", 1.0 / 8.0),
    ("ninth", "ninths", 1.0 / 9.0),
];

fn lookup_digit_word(w: &str) -> Option<char> {
    match w {
        "zero" | "oh" => Some('0'),
        "one" => Some('1'),
        "two" => Some('2'),
        "three" => Some('3'),
        "four" => Some('4'),
        "five" => Some('5'),
        "six" => Some('6'),
        "seven" => Some('7'),
        "eight" => Some('8'),
        "nine" => Some('9'),
        _ => None,
    }
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

#[derive(Clone, Copy)]
enum ExactOrFloat {
    Rational(i128, i128),
    Float(f64),
}

impl ExactOrFloat {
    fn from_int(n: i128) -> Self {
        Self::Rational(n, 1)
    }

    fn from_rational(num: i128, den: i128) -> Self {
        if den == 0 {
            return Self::Float(f64::NAN);
        }
        let g = gcd_i128(num, den);
        let sign = if den < 0 { -1 } else { 1 };
        Self::Rational((num / g) * sign, (den / g) * sign)
    }

    fn to_f64(self) -> f64 {
        match self {
            Self::Rational(n, d) => n as f64 / d as f64,
            Self::Float(f) => f,
        }
    }

    fn add(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Rational(n1, d1), Self::Rational(n2, d2)) => {
                if let (Some(a), Some(b), Some(d)) =
                    (n1.checked_mul(d2), n2.checked_mul(d1), d1.checked_mul(d2))
                {
                    if let Some(num) = a.checked_add(b) {
                        return Self::from_rational(num, d);
                    }
                }
                Self::Float(self.to_f64() + rhs.to_f64())
            }
            _ => Self::Float(self.to_f64() + rhs.to_f64()),
        }
    }

    fn mul(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Rational(n1, d1), Self::Rational(n2, d2)) => {
                if let (Some(num), Some(den)) = (n1.checked_mul(n2), d1.checked_mul(d2)) {
                    return Self::from_rational(num, den);
                }
                Self::Float(self.to_f64() * rhs.to_f64())
            }
            _ => Self::Float(self.to_f64() * rhs.to_f64()),
        }
    }
}

/// Returns `(scale, increment)` for an English number word.
fn lookup_numberword_exact(w: &str) -> Option<(ExactOrFloat, ExactOrFloat)> {
    match w {
        "&" | "and" => return Some((ExactOrFloat::from_int(1), ExactOrFloat::from_int(0))),
        "a" | "an" => return Some((ExactOrFloat::from_int(1), ExactOrFloat::from_int(1))),
        "minus" | "negative" => {
            return Some((ExactOrFloat::from_int(-1), ExactOrFloat::from_int(0)));
        }
        _ => {}
    }
    if let Some(idx) = UNITS.iter().position(|&u| u == w) {
        return Some((
            ExactOrFloat::from_int(1),
            ExactOrFloat::from_int(idx as i128),
        ));
    }
    if let Some(idx) = TENS.iter().position(|&t| !t.is_empty() && t == w) {
        return Some((
            ExactOrFloat::from_int(1),
            ExactOrFloat::from_int((idx * 10) as i128),
        ));
    }
    if let Some(idx) = SCALES.iter().position(|&s| s == w) {
        let scale = if idx == 0 {
            100i128
        } else {
            10i128.pow((idx * 3) as u32)
        };
        return Some((ExactOrFloat::from_int(scale), ExactOrFloat::from_int(0)));
    }
    for (idx, &(sing, plur, _)) in DECIMALS.iter().enumerate() {
        if w == sing || w == plur {
            let den = match idx {
                0 => 2,
                1 => 3,
                2 | 3 => 4,
                4 => 5,
                5 => 6,
                6 => 7,
                7 => 8,
                _ => 9,
            };
            return Some((
                ExactOrFloat::from_rational(1, den),
                ExactOrFloat::from_int(0),
            ));
        }
    }
    None
}

fn is_decimal_word(w: &str) -> bool {
    DECIMALS.iter().any(|&(s, p, _)| w == s || w == p)
}

fn format_python_float(v: f64) -> String {
    if v == 0.0 {
        return "0.0".to_string();
    }
    let s = format!("{v:?}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

fn unicode_fraction_value(ch: char) -> Option<(f64, &'static str)> {
    match ch {
        '¼' => Some((0.25, "1/4")),
        '½' => Some((0.5, "1/2")),
        '¾' => Some((0.75, "3/4")),
        '⅐' => Some((1.0 / 7.0, "1/7")),
        '⅑' => Some((1.0 / 9.0, "1/9")),
        '⅒' => Some((0.1, "1/10")),
        '⅓' => Some((1.0 / 3.0, "1/3")),
        '⅔' => Some((2.0 / 3.0, "2/3")),
        '⅕' => Some((0.2, "1/5")),
        '⅖' => Some((0.4, "2/5")),
        '⅗' => Some((0.6, "3/5")),
        '⅘' => Some((0.8, "4/5")),
        '⅙' => Some((1.0 / 6.0, "1/6")),
        '⅚' => Some((5.0 / 6.0, "5/6")),
        '⅛' => Some((0.125, "1/8")),
        '⅜' => Some((0.375, "3/8")),
        '⅝' => Some((0.625, "5/8")),
        '⅞' => Some((0.75 + 0.125, "7/8")),
        _ => None,
    }
}

fn superscript_to_ascii(ch: char) -> Option<char> {
    match ch {
        '⁰' => Some('0'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁴' => Some('4'),
        '⁵' => Some('5'),
        '⁶' => Some('6'),
        '⁷' => Some('7'),
        '⁸' => Some('8'),
        '⁹' => Some('9'),
        '⁻' => Some('-'),
        '⁺' => Some('+'),
        _ => None,
    }
}

// Compiled linear-time DFA regexes (no lookarounds, no catastrophic backtracking)

const DIGIT_NUM_CORE: &str = r"(?:[+-]?(?:(?:\d{1,3}(?:,\d{3})+|\d{1,3}(?: \d{3})+\b|\d+)(?:\.\d+)?|\.\d+|[¼½¾⅐⅑⅒⅓⅔⅕⅖⅗⅘⅙⅚⅛⅜⅝⅞])(?:(?:\s*[*·xX]\s*(?:(?:[eE]|10)\^?[+-]?(?:\d+|[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+)|\d+\^[+-]?(?:\d+|[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+)|\d+[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+))|(?:[eE]|\^)[+-]?(?:\d+|[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+)|[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+)?(?:\s+\d+/\d+|\s?[¼½¾⅐⅑⅒⅓⅔⅕⅖⅗⅘⅙⅚⅛⅜⅝⅞]|/\d+)?)";

static NUM_RANGE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(
        r"(?P<first>{DIGIT_NUM_CORE})(?:\s?(?P<sep>(?:-\s)?(?:-|to|\+/-|±|plus\s+or\s+minus|plus\s+minus))\s?(?P<second>{DIGIT_NUM_CORE}))?"
    );
    Regex::new(&pattern).expect("NUM_RANGE_REGEX is valid")
});

static NUM_RANGE_REGEX_ES: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(
        r"(?i)(?P<first>{DIGIT_NUM_CORE})(?:\s?(?P<sep>(?:-\s)?(?:-|\+/-|±))\s?(?P<second>{DIGIT_NUM_CORE})|\s+(?P<word_sep>a|más\s+o\s+menos|mas\s+o\s+menos)\s+(?P<word_second>{DIGIT_NUM_CORE}))?"
    );
    Regex::new(&pattern).expect("NUM_RANGE_REGEX_ES is valid")
});

static NUM_RANGE_REGEX_RU: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(
        r"(?i)(?P<first>{DIGIT_NUM_CORE})(?:\s?(?P<sep>(?:-\s)?(?:-|\+/-|±))\s?(?P<second>{DIGIT_NUM_CORE})|\s+(?P<word_sep>до|плюс-минус|плюс\s+минус)\s+(?P<word_second>{DIGIT_NUM_CORE}))?"
    );
    Regex::new(&pattern).expect("NUM_RANGE_REGEX_RU is valid")
});

static SPELLOUT_TEXT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    let numwords = concat!(
        r"(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|",
        r"eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|",
        r"twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|",
        r"hundred|thousand|million|billion|trillion|",
        r"halves|half|thirds|third|fourths|fourth|quarters|quarter|",
        r"fifths|fifth|sixths|sixth|sevenths|seventh|eighths|eighth|ninths|ninth|",
        r"minus|negative|and|&|an|a)"
    );
    let digit_words = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|oh)";
    let point_frac = format!(r"\bpoint(?:[ \t]+{digit_words}\b)+");
    let number_word = format!(r"(?:\b{numwords}[ \t]+{point_frac}|\b{numwords}\b|&)");
    // Bounded prefix digit-number + 1+ number words
    let pattern = format!(
        r"(?i)(?:(?P<prefix_num>[+-]?(?:\d+(?:,\d{{3}})*|\.\d+)(?:\.\d+)?)[, ]?)?{number_word}(?:[, -]*{number_word})*"
    );
    Regex::new(&pattern).expect("SPELLOUT_TEXT_REGEX is valid")
});

static WORD_OR_POINT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    let digit_words = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|oh)";
    let pattern = format!(r"(?i)(?P<fraction>\bpoint(?:[ \t]+{digit_words}\b)+)|[A-Za-z0-9_]+|&");
    Regex::new(&pattern).expect("WORD_OR_POINT_REGEX is valid")
});

static TOKEN_OR_POINT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    let digit_words = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|oh)";
    let pattern = format!(r"(?i)(?P<fraction>\bpoint(?:[ \t]+{digit_words}\b)+)|\S+");
    Regex::new(&pattern).expect("TOKEN_OR_POINT_REGEX is valid")
});

fn is_disallowed_prefix_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '+' | '.' | '-')
}

/// Extracts a trailing scale multiplier (`hundred`, `thousand`, `million`, `billion`, `trillion`
/// or Spanish `mil`, `millón`/`millones`, `millardo`, `billón`/`billones`)
/// from an original numeric surface string (e.g. `"2 million"` -> `Some(1e6)`).
pub(crate) fn extract_trailing_scale_word_for_lang(surface: &str, lang: &str) -> Option<f64> {
    let last_word = surface
        .split(|c: char| !c.is_alphabetic())
        .rfind(|w| !w.is_empty())?;
    let lower = last_word.to_lowercase();
    if matches!(lang, "es_ES" | "es-ES" | "es") {
        match lower.as_str() {
            "cien" | "ciento" => Some(1e2),
            "mil" => Some(1e3),
            "millón" | "millon" | "millones" => Some(1e6),
            "millardo" | "millardos" => Some(1e9),
            "billón" | "billon" | "billones" => Some(1e12),
            "trillón" | "trillon" | "trillones" => Some(1e18),
            _ => None,
        }
    } else if matches!(lang, "ru_RU" | "ru-RU" | "ru") {
        match lower.as_str() {
            "сто" => Some(1e2),
            "тысяча" | "тысячи" | "тысяч" => Some(1e3),
            "миллион" | "миллиона" | "миллионов" => Some(1e6),
            "миллиард" | "миллиарда" | "миллиардов" => Some(1e9),
            "триллион" | "триллиона" | "триллионов" => Some(1e12),
            _ => None,
        }
    } else {
        match lower.as_str() {
            "hundred" => Some(1e2),
            "thousand" => Some(1e3),
            "million" => Some(1e6),
            "billion" => Some(1e9),
            "trillion" => Some(1e12),
            _ => None,
        }
    }
}

/// Returns `true` if `surface` already carries an explicit scale word, scientific notation,
/// or exponentiation operator (`e`, `^`, superscripts, or `*10`).
pub(crate) fn has_explicit_scale_or_exp_for_lang(surface: &str, lang: &str) -> bool {
    if extract_trailing_scale_word_for_lang(surface, lang).is_some() {
        return true;
    }
    surface.contains('^')
        || surface
            .chars()
            .any(|c| matches!(c, 'e' | 'E' | '×' | '·') || superscript_to_ascii(c).is_some())
}

fn words_before_byte_pos(text: &str, byte_pos: usize, k: usize) -> Vec<String> {
    if byte_pos == 0 {
        return Vec::new();
    }
    let prefix = &text[..byte_pos];
    let mut words: Vec<String> = prefix
        .split_whitespace()
        .rev()
        .take(k)
        .map(|w| w.to_lowercase())
        .collect();
    words.reverse();
    words
}

fn clean_spellout_surface(
    surface: &str,
    mut span: (usize, usize),
) -> Option<(String, (usize, usize))> {
    let mut s = surface.replace('-', " ");
    let no_start = ["and", " "];
    let no_end = [" ", " &", " and", " a", " an"];

    loop {
        let mut changed = false;
        for w in no_start {
            if s.to_lowercase().starts_with(w) {
                let w_chars = w.chars().count();
                s = s[w.len()..].to_string();
                span.0 += w_chars;
                changed = true;
            }
        }
        for w in no_end {
            if s.to_lowercase().ends_with(w) {
                let w_chars = w.chars().count();
                s.truncate(s.len() - w.len());
                span.1 = span.1.saturating_sub(w_chars);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    if s.is_empty() {
        return None;
    }

    let split: Vec<&str> = s.split_whitespace().collect();
    if split.len() > 1 {
        let first_low = split[0].to_lowercase();
        let second_low = split[1].to_lowercase();
        let first_is_misc = matches!(first_low.as_str(), "&" | "and" | "a" | "an");
        let second_is_unit_or_ten = UNITS.contains(&second_low.as_str())
            || TENS.iter().any(|&t| !t.is_empty() && t == second_low);
        if first_is_misc && second_is_unit_or_ten {
            let first_chars = split[0].chars().count();
            if let Some(pos) = s.find(split[1]) {
                s = s[pos..].to_string();
                span.0 += first_chars + 1;
            }
        }
    }

    if s.is_empty() { None } else { Some((s, span)) }
}

fn split_spellout_sequence(
    seq_text: &str,
    start_char_offset: usize,
) -> Vec<(String, (usize, usize))> {
    #[derive(Clone)]
    struct Tok {
        word: String,
        is_fraction: bool,
        rank: usize,
        start_c: usize,
        end_c: usize,
        start_b: usize,
        end_b: usize,
    }

    let mut toks = Vec::new();
    for caps in WORD_OR_POINT_REGEX.captures_iter(seq_text) {
        let m = caps.get(0).unwrap();
        let is_fraction = caps.name("fraction").is_some();
        let word = m.as_str().to_lowercase();
        let rank = if UNITS.contains(&word.as_str()) {
            1
        } else if TENS.iter().any(|&t| !t.is_empty() && t == word) {
            2
        } else if let Some(idx) = SCALES.iter().position(|&s| s == word) {
            3 + idx
        } else {
            0
        };
        let start_c = seq_text[..m.start()].chars().count();
        let end_c = start_c + m.as_str().chars().count();
        toks.push(Tok {
            word,
            is_fraction,
            rank,
            start_c,
            end_c,
            start_b: m.start(),
            end_b: m.end(),
        });
    }

    let mut out = Vec::new();
    let mut prev_word_rank = 0usize;
    let mut prev_scale = 0usize;
    let mut saw_and_since_prev = false;
    let mut last_number_end_b = 0usize;
    let mut last_number_end_c = 0usize;
    let mut last_span_start_b = 0usize;
    let mut last_span_start_c = 0usize;

    for (idx, tok) in toks.iter().enumerate() {
        let is_negative = tok.word == "minus" || tok.word == "negative";

        // GH #40: keep "<unit> and <unit> <decimal>" (e.g. "one and one-half") together
        let is_mixed_fraction_continuation = prev_word_rank == 1
            && tok.rank == 1
            && saw_and_since_prev
            && toks
                .get(idx + 1)
                .is_some_and(|next| is_decimal_word(&next.word));

        let mut should_split = is_negative
            || (prev_word_rank == 1
                && (tok.rank == 1 || tok.rank == 2)
                && !is_mixed_fraction_continuation)
            || (prev_word_rank == 2 && tok.rank == 2);
        if !should_split && tok.rank >= 3 && tok.rank == prev_scale {
            should_split = true;
            prev_scale = tok.rank;
        }

        if should_split && last_number_end_b > last_span_start_b {
            out.push((
                seq_text[last_span_start_b..last_number_end_b].to_string(),
                (
                    last_span_start_c + start_char_offset,
                    last_number_end_c + start_char_offset,
                ),
            ));
            last_span_start_b = tok.start_b;
            last_span_start_c = tok.start_c;
        }

        if tok.rank >= 3 {
            prev_scale = tok.rank;
        }
        if tok.word != "and" && tok.word != "&" {
            prev_word_rank = if tok.is_fraction || is_decimal_word(&tok.word) {
                1
            } else {
                tok.rank
            };
            last_number_end_b = tok.end_b;
            last_number_end_c = tok.end_c;
            saw_and_since_prev = false;
        } else {
            saw_and_since_prev = true;
        }
    }

    let total_c = seq_text.chars().count();
    out.push((
        seq_text[last_span_start_b..].to_string(),
        (
            last_span_start_c + start_char_offset,
            total_c + start_char_offset,
        ),
    ));
    out
}

/// Language-dispatched spelled-out number extraction (`"en_US"`, `"es_ES"`, or `"ru_RU"`).
#[must_use]
pub fn extract_spellout_values_for_lang(
    cleaned_text: &str,
    lang: &str,
) -> Vec<SpelloutReplacement> {
    if matches!(lang, "es_ES" | "es-ES" | "es") {
        extract_spellout_values_es(cleaned_text)
    } else if matches!(lang, "ru_RU" | "ru-RU" | "ru") {
        extract_spellout_values_ru(cleaned_text)
    } else {
        extract_spellout_values(cleaned_text)
    }
}

static SPELLOUT_TEXT_REGEX_RU: LazyLock<Regex> = LazyLock::new(|| {
    let numwords = concat!(
        r"(?:ноль|нуль|один|одна|одно|одну|одного|одной|два|две|двух|три|тр[её]х|",
        r"четыре|четыр[её]х|пять|шесть|семь|восемь|девять|десять|",
        r"одиннадцать|двенадцать|тринадцать|четырнадцать|пятнадцать|",
        r"шестнадцать|семнадцать|восемнадцать|девятнадцать|",
        r"двадцать|тридцать|сорок|пятьдесят|шестьдесят|семьдесят|восемьдесят|девяносто|",
        r"сто|двести|триста|четыреста|пятьсот|шестьсот|семьсот|восемьсот|девятьсот|",
        r"тысяча|тысячи|тысяч|миллион|миллиона|миллионов|миллиард|миллиарда|миллиардов|",
        r"триллион|триллиона|триллионов|",
        r"полтора|полторы|половина|половины|половину|половиной|треть|трети|четверть|четверти|",
        r"минус|с)"
    );
    let number_word = format!(r"\b{numwords}\b");
    let pattern = format!(
        r"(?i)(?:(?P<prefix_num>[+-]?(?:\d+(?:,\d{{3}})*|\.\d+)(?:\.\d+)?)[, ]?)?{number_word}(?:[, -]*{number_word})*"
    );
    Regex::new(&pattern).expect("SPELLOUT_TEXT_REGEX_RU is valid")
});

static WORD_REGEX_RU: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)[\p{L}0-9_]+").expect("WORD_REGEX_RU is valid"));

fn lookup_numberword_ru(word: &str) -> Option<(ExactOrFloat, ExactOrFloat)> {
    let int_pair =
        |s: i128, inc: i128| Some((ExactOrFloat::from_int(s), ExactOrFloat::from_int(inc)));
    let frac_pair = |num: i128, den: i128| {
        Some((
            ExactOrFloat::from_rational(num, den),
            ExactOrFloat::from_int(0),
        ))
    };
    match word {
        "минус" => int_pair(-1, 0),
        "ноль" | "нуль" => int_pair(1, 0),
        "один" | "одна" | "одно" | "одну" | "одного" | "одной" => {
            int_pair(1, 1)
        }
        "два" | "две" | "двух" => int_pair(1, 2),
        "три" | "трёх" | "трех" => int_pair(1, 3),
        "четыре" | "четырёх" | "четырех" => int_pair(1, 4),
        "пять" => int_pair(1, 5),
        "шесть" => int_pair(1, 6),
        "семь" => int_pair(1, 7),
        "восемь" => int_pair(1, 8),
        "девять" => int_pair(1, 9),
        "десять" => int_pair(1, 10),
        "одиннадцать" => int_pair(1, 11),
        "двенадцать" => int_pair(1, 12),
        "тринадцать" => int_pair(1, 13),
        "четырнадцать" => int_pair(1, 14),
        "пятнадцать" => int_pair(1, 15),
        "шестнадцать" => int_pair(1, 16),
        "семнадцать" => int_pair(1, 17),
        "восемнадцать" => int_pair(1, 18),
        "девятнадцать" => int_pair(1, 19),
        "двадцать" => int_pair(1, 20),
        "тридцать" => int_pair(1, 30),
        "сорок" => int_pair(1, 40),
        "пятьдесят" => int_pair(1, 50),
        "шестьдесят" => int_pair(1, 60),
        "семьдесят" => int_pair(1, 70),
        "восемьдесят" => int_pair(1, 80),
        "девяносто" => int_pair(1, 90),
        "сто" => int_pair(1, 100),
        "двести" => int_pair(1, 200),
        "триста" => int_pair(1, 300),
        "четыреста" => int_pair(1, 400),
        "пятьсот" => int_pair(1, 500),
        "шестьсот" => int_pair(1, 600),
        "семьсот" => int_pair(1, 700),
        "восемьсот" => int_pair(1, 800),
        "девятьсот" => int_pair(1, 900),
        "тысяча" | "тысячи" | "тысяч" => int_pair(1_000, 0),
        "миллион" | "миллиона" | "миллионов" => int_pair(1_000_000, 0),
        "миллиард" | "миллиарда" | "миллиардов" => {
            int_pair(1_000_000_000, 0)
        }
        "триллион" | "триллиона" | "триллионов" => {
            int_pair(1_000_000_000_000, 0)
        }
        "полтора" | "полторы" => {
            Some((ExactOrFloat::from_int(1), ExactOrFloat::from_rational(3, 2)))
        }
        "половина" | "половины" | "половину" | "половиной" => {
            frac_pair(1, 2)
        }
        "треть" | "трети" => frac_pair(1, 3),
        "четверть" | "четверти" => frac_pair(1, 4),
        _ => None,
    }
}

fn ru_word_rank(w: &str) -> usize {
    if matches!(
        w,
        "ноль"
            | "нуль"
            | "один"
            | "одна"
            | "одно"
            | "одну"
            | "одного"
            | "одной"
            | "два"
            | "две"
            | "двух"
            | "три"
            | "трёх"
            | "трех"
            | "четыре"
            | "четырёх"
            | "четырех"
            | "пять"
            | "шесть"
            | "семь"
            | "восемь"
            | "девять"
            | "десять"
            | "одиннадцать"
            | "двенадцать"
            | "тринадцать"
            | "четырнадцать"
            | "пятнадцать"
            | "шестнадцать"
            | "семнадцать"
            | "восемнадцать"
            | "девятнадцать"
            | "полтора"
            | "полторы"
    ) {
        1
    } else if matches!(
        w,
        "двадцать"
            | "тридцать"
            | "сорок"
            | "пятьдесят"
            | "шестьдесят"
            | "семьдесят"
            | "восемьдесят"
            | "девяносто"
    ) {
        2
    } else if matches!(
        w,
        "сто"
            | "двести"
            | "триста"
            | "четыреста"
            | "пятьсот"
            | "шестьсот"
            | "семьсот"
            | "восемьсот"
            | "девятьсот"
    ) {
        3
    } else if matches!(w, "тысяча" | "тысячи" | "тысяч") {
        4
    } else if matches!(w, "миллион" | "миллиона" | "миллионов") {
        5
    } else if matches!(w, "миллиард" | "миллиарда" | "миллиардов") {
        6
    } else if matches!(w, "триллион" | "триллиона" | "триллионов") {
        7
    } else {
        0
    }
}

fn is_ru_fraction_word(w: &str) -> bool {
    matches!(
        w,
        "половина"
            | "половины"
            | "половину"
            | "половиной"
            | "треть"
            | "трети"
            | "четверть"
            | "четверти"
    )
}

fn split_spellout_sequence_ru(
    seq_text: &str,
    start_char_offset: usize,
) -> Vec<(String, (usize, usize))> {
    #[derive(Clone)]
    struct Tok {
        word: String,
        rank: usize,
        start_c: usize,
        end_c: usize,
        start_b: usize,
        end_b: usize,
    }

    let mut toks = Vec::new();
    for m in WORD_REGEX_RU.find_iter(seq_text) {
        let word = m.as_str().to_lowercase();
        let rank = ru_word_rank(&word);
        let start_c = seq_text[..m.start()].chars().count();
        let end_c = start_c + m.as_str().chars().count();
        toks.push(Tok {
            word,
            rank,
            start_c,
            end_c,
            start_b: m.start(),
            end_b: m.end(),
        });
    }

    let mut out = Vec::new();
    let mut prev_word_rank = 0usize;
    let mut prev_scale = 0usize;
    let mut saw_s_since_prev = false;
    let mut last_number_end_b = 0usize;
    let mut last_number_end_c = 0usize;
    let mut last_span_start_b = 0usize;
    let mut last_span_start_c = 0usize;

    for (idx, tok) in toks.iter().enumerate() {
        // Skip leading "с" without a preceding number
        if prev_word_rank == 0 && tok.word == "с" {
            if let Some(next_tok) = toks.get(idx + 1) {
                last_span_start_b = next_tok.start_b;
                last_span_start_c = next_tok.start_c;
            }
            continue;
        }
        let is_negative = tok.word == "минус";
        let is_s_fraction = saw_s_since_prev && is_ru_fraction_word(&tok.word);

        let mut should_split = is_negative
            || (saw_s_since_prev && !is_s_fraction)
            || (prev_word_rank == 1
                && (tok.rank == 1 || tok.rank == 2)
                && !is_ru_fraction_word(&tok.word))
            || (prev_word_rank == 2 && tok.rank == 2)
            || (prev_word_rank == 3 && tok.rank == 3);
        if !should_split && tok.rank >= 4 && tok.rank == prev_scale {
            should_split = true;
            prev_scale = tok.rank;
        }

        if should_split && last_number_end_b > last_span_start_b {
            out.push((
                seq_text[last_span_start_b..last_number_end_b].to_string(),
                (
                    last_span_start_c + start_char_offset,
                    last_number_end_c + start_char_offset,
                ),
            ));
            last_span_start_b = tok.start_b;
            last_span_start_c = tok.start_c;
        }

        if tok.rank >= 4 {
            prev_scale = tok.rank;
        }
        if tok.word != "с" {
            prev_word_rank = if is_ru_fraction_word(&tok.word) {
                1
            } else {
                tok.rank
            };
            last_number_end_b = tok.end_b;
            last_number_end_c = tok.end_c;
            saw_s_since_prev = false;
        } else {
            saw_s_since_prev = true;
        }
    }

    let total_c = seq_text.chars().count();
    if last_span_start_b < seq_text.len() {
        out.push((
            seq_text[last_span_start_b..].to_string(),
            (
                last_span_start_c + start_char_offset,
                total_c + start_char_offset,
            ),
        ));
    }
    out
}

fn extract_spellout_values_ru(cleaned_text: &str) -> Vec<SpelloutReplacement> {
    let mut values = Vec::new();
    let mut candidates = Vec::new();

    let mut prev_b = 0usize;
    let mut prev_c = 0usize;

    for caps in SPELLOUT_TEXT_REGEX_RU.captures_iter(cleaned_text) {
        let full = caps.get(0).unwrap();
        let mut match_start_b = full.start();
        let match_end_b = full.end();

        if caps.name("prefix_num").is_some() && match_start_b > 0 {
            if cleaned_text[match_start_b..].starts_with('-')
                && cleaned_text[..match_start_b]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_digit())
            {
                match_start_b += 1;
            } else if let Some(prev) = cleaned_text[..match_start_b].chars().next_back() {
                if is_disallowed_prefix_char(prev)
                    || matches!(prev, '^' | '×' | '·' | '/' | '⁻' | '⁺')
                {
                    continue;
                }
            }
        }
        let matched_slice = &cleaned_text[match_start_b..match_end_b];
        let trimmed_lead = matched_slice.trim_start_matches([' ', ',']);
        match_start_b += matched_slice.len() - trimmed_lead.len();
        if match_start_b >= match_end_b {
            continue;
        }

        let trailing = &cleaned_text[match_end_b..];
        let after_ws = trailing.trim_start_matches(' ');
        if after_ws.starts_with(|c: char| c.is_ascii_digit() || unicode_fraction_value(c).is_some())
        {
            continue;
        }

        prev_c += cleaned_text[prev_b..match_start_b].chars().count();
        prev_b = match_start_b;
        let start_c = prev_c;
        for (seq, span) in
            split_spellout_sequence_ru(&cleaned_text[match_start_b..match_end_b], start_c)
        {
            candidates.push((seq, span, match_start_b));
        }
    }

    for (seq, span, approx_byte_pos) in candidates {
        let trimmed_seq = seq.trim().to_lowercase();
        if trimmed_seq == "с" || trimmed_seq.is_empty() {
            continue;
        }
        // Reject vague "несколько сот/тысяч" or "пара литров"
        let prev_words = words_before_byte_pos(cleaned_text, approx_byte_pos, 3);
        if prev_words
            .iter()
            .any(|w| matches!(w.as_str(), "несколько" | "пара" | "пару"))
        {
            continue;
        }

        let Some((surface, clean_span)) = clean_spellout_surface(&seq, span) else {
            continue;
        };

        let mut is_negative = false;
        let mut curr = ExactOrFloat::from_int(0);
        let mut result = ExactOrFloat::from_int(0);
        let mut first_number = true;
        let mut parse_ok = true;
        let mut saw_s = false;

        let lower = surface.to_lowercase();
        for m in WORD_REGEX_RU.find_iter(&lower) {
            let word = m.as_str();
            if word == "с" {
                saw_s = true;
                continue;
            }
            let stripped_num = word.trim_end_matches('-').replace([',', ' '], "");
            let (mut scale, mut increment) = if let Ok(v) = stripped_num.parse::<i128>() {
                (ExactOrFloat::from_int(1), ExactOrFloat::from_int(v))
            } else if let Ok(v) = stripped_num.parse::<f64>() {
                if !v.is_finite() {
                    parse_ok = false;
                    break;
                }
                (ExactOrFloat::from_int(1), ExactOrFloat::Float(v))
            } else if let Some(pair) = lookup_numberword_ru(&stripped_num) {
                pair
            } else {
                parse_ok = false;
                break;
            };

            let scale_f = scale.to_f64();
            let inc_f = increment.to_f64();
            if scale_f < 0.0 {
                is_negative = true;
                continue;
            }
            if saw_s && scale_f > 0.0 && scale_f < 1.0 && inc_f == 0.0 {
                // "два с половиной" -> 2 + 0.5
                curr = curr.add(scale);
                saw_s = false;
                first_number = false;
                continue;
            }
            saw_s = false;
            if first_number && scale_f > 0.0 && scale_f != 1.0 && inc_f == 0.0 {
                increment = scale;
                scale = ExactOrFloat::from_int(0);
            }
            first_number = false;
            let res_f = result.to_f64();
            if scale_f > res_f && res_f > 0.0 {
                curr = curr.add(result);
                result = ExactOrFloat::from_int(0);
            }
            curr = curr.mul(scale).add(increment);
            if scale_f > 100.0 {
                result = result.add(curr);
                curr = ExactOrFloat::from_int(0);
            }
        }

        if !parse_ok || saw_s {
            continue;
        }
        let mut value = result.add(curr).to_f64();
        if is_negative {
            value = -value;
        }
        if !value.is_finite()
            || (value == 0.0
                && !lower.contains("ноль")
                && !lower.contains("нуль")
                && !lower.contains('0'))
        {
            continue;
        }

        values.push(SpelloutReplacement {
            old_surface: surface,
            old_span: clean_span,
            new_surface: format_python_float(value),
            value,
        });
    }

    values.sort_by_key(|v| v.old_span.0);
    values
}

static SPELLOUT_TEXT_REGEX_ES: LazyLock<Regex> = LazyLock::new(|| {
    let numwords = concat!(
        r"(?:cero|uno|una|un|dos|tres|cuatro|cinco|seis|siete|ocho|nueve|diez|",
        r"once|doce|trece|catorce|quince|diecis[eé]is|diecisiete|dieciocho|diecinueve|",
        r"veinte|veinti[uú]n|veintiuno|veintiuna|veintid[oó]s|veintitr[eé]s|veinticuatro|",
        r"veinticinco|veintis[eé]is|veintisiete|veintiocho|veintinueve|",
        r"treinta|cuarenta|cincuenta|sesenta|setenta|ochenta|noventa|",
        r"cien|ciento|doscient[oa]s|trescient[oa]s|cuatrocient[oa]s|quinient[oa]s|",
        r"seiscient[oa]s|setecient[oa]s|ochocient[oa]s|novecient[oa]s|",
        r"mil|mill[oó]n|millones|millardo|millardos|bill[oó]n|billones|trill[oó]n|trillones|",
        r"medios|media|medio|tercios|tercio|cuartos|cuarto|quintos|quinto|sextos|sexto|",
        r"s[eé]ptimos|s[eé]ptimo|octavos|octavo|novenos|noveno|d[eé]cimos|d[eé]cimo|",
        r"menos|coma|punto|y)"
    );
    let digit_words = r"(?:cero|uno|dos|tres|cuatro|cinco|seis|siete|ocho|nueve)";
    let point_frac = format!(r"\b(?:coma|punto)(?:[ \t]+{digit_words}\b)+");
    let number_word = format!(r"(?:\b{numwords}[ \t]+{point_frac}|\b{numwords}\b)");
    let pattern = format!(
        r"(?i)(?:(?P<prefix_num>[+-]?(?:\d+(?:,\d{{3}})*|\.\d+)(?:\.\d+)?)[, ]?)?{number_word}(?:[, -]*{number_word})*"
    );
    Regex::new(&pattern).expect("SPELLOUT_TEXT_REGEX_ES is valid")
});

static WORD_OR_POINT_REGEX_ES: LazyLock<Regex> = LazyLock::new(|| {
    let digit_words = r"(?:cero|uno|dos|tres|cuatro|cinco|seis|siete|ocho|nueve)";
    let pattern =
        format!(r"(?i)(?P<fraction>\b(?:coma|punto)(?:[ \t]+{digit_words}\b)+)|[\p{{L}}0-9_]+");
    Regex::new(&pattern).expect("WORD_OR_POINT_REGEX_ES is valid")
});

static TOKEN_OR_POINT_REGEX_ES: LazyLock<Regex> = LazyLock::new(|| {
    let digit_words = r"(?:cero|uno|dos|tres|cuatro|cinco|seis|siete|ocho|nueve)";
    let pattern = format!(r"(?i)(?P<fraction>\b(?:coma|punto)(?:[ \t]+{digit_words}\b)+)|\S+");
    Regex::new(&pattern).expect("TOKEN_OR_POINT_REGEX_ES is valid")
});

fn lookup_numberword_es(word: &str) -> Option<(ExactOrFloat, ExactOrFloat)> {
    let int_pair =
        |s: i128, inc: i128| Some((ExactOrFloat::from_int(s), ExactOrFloat::from_int(inc)));
    let frac_pair = |num: i128, den: i128| {
        Some((
            ExactOrFloat::from_rational(num, den),
            ExactOrFloat::from_int(0),
        ))
    };
    match word {
        "menos" => int_pair(-1, 0),
        "y" => int_pair(1, 0),
        "cero" => int_pair(1, 0),
        "uno" | "una" | "un" => int_pair(1, 1),
        "dos" => int_pair(1, 2),
        "tres" => int_pair(1, 3),
        "cuatro" => int_pair(1, 4),
        "cinco" => int_pair(1, 5),
        "seis" => int_pair(1, 6),
        "siete" => int_pair(1, 7),
        "ocho" => int_pair(1, 8),
        "nueve" => int_pair(1, 9),
        "diez" => int_pair(1, 10),
        "once" => int_pair(1, 11),
        "doce" => int_pair(1, 12),
        "trece" => int_pair(1, 13),
        "catorce" => int_pair(1, 14),
        "quince" => int_pair(1, 15),
        "dieciséis" | "dieciseis" => int_pair(1, 16),
        "diecisiete" => int_pair(1, 17),
        "dieciocho" => int_pair(1, 18),
        "diecinueve" => int_pair(1, 19),
        "veinte" => int_pair(1, 20),
        "veintiún" | "veintiun" | "veintiuno" | "veintiuna" => int_pair(1, 21),
        "veintidós" | "veintidos" => int_pair(1, 22),
        "veintitrés" | "veintitres" => int_pair(1, 23),
        "veinticuatro" => int_pair(1, 24),
        "veinticinco" => int_pair(1, 25),
        "veintiséis" | "veintiseis" => int_pair(1, 26),
        "veintisiete" => int_pair(1, 27),
        "veintiocho" => int_pair(1, 28),
        "veintinueve" => int_pair(1, 29),
        "treinta" => int_pair(1, 30),
        "cuarenta" => int_pair(1, 40),
        "cincuenta" => int_pair(1, 50),
        "sesenta" => int_pair(1, 60),
        "setenta" => int_pair(1, 70),
        "ochenta" => int_pair(1, 80),
        "noventa" => int_pair(1, 90),
        "cien" | "ciento" => int_pair(1, 100),
        "doscientos" | "doscientas" => int_pair(1, 200),
        "trescientos" | "trescientas" => int_pair(1, 300),
        "cuatrocientos" | "cuatrocientas" => int_pair(1, 400),
        "quinientos" | "quinientas" => int_pair(1, 500),
        "seiscientos" | "seiscientas" => int_pair(1, 600),
        "setecientos" | "setecientas" => int_pair(1, 700),
        "ochocientos" | "ochocientas" => int_pair(1, 800),
        "novecientos" | "novecientas" => int_pair(1, 900),
        "mil" => int_pair(1_000, 0),
        "millón" | "millon" | "millones" => int_pair(1_000_000, 0),
        "millardo" | "millardos" => int_pair(1_000_000_000, 0),
        "billón" | "billon" | "billones" => int_pair(1_000_000_000_000, 0),
        "trillón" | "trillon" | "trillones" => int_pair(1_000_000_000_000_000_000, 0),
        "medio" | "media" | "medios" | "medias" => frac_pair(1, 2),
        "tercio" | "tercios" => frac_pair(1, 3),
        "cuarto" | "cuartos" => frac_pair(1, 4),
        "quinto" | "quintos" => frac_pair(1, 5),
        "sexto" | "sextos" => frac_pair(1, 6),
        "séptimo" | "septimo" | "séptimos" | "septimos" => frac_pair(1, 7),
        "octavo" | "octavos" => frac_pair(1, 8),
        "noveno" | "novenos" => frac_pair(1, 9),
        "décimo" | "decimo" | "décimos" | "decimos" => frac_pair(1, 10),
        _ => None,
    }
}

fn es_word_rank(w: &str) -> usize {
    if matches!(
        w,
        "cero"
            | "uno"
            | "una"
            | "un"
            | "dos"
            | "tres"
            | "cuatro"
            | "cinco"
            | "seis"
            | "siete"
            | "ocho"
            | "nueve"
            | "diez"
            | "once"
            | "doce"
            | "trece"
            | "catorce"
            | "quince"
            | "dieciséis"
            | "dieciseis"
            | "diecisiete"
            | "dieciocho"
            | "diecinueve"
            | "veinte"
            | "veintiún"
            | "veintiun"
            | "veintiuno"
            | "veintiuna"
            | "veintidós"
            | "veintidos"
            | "veintitrés"
            | "veintitres"
            | "veinticuatro"
            | "veinticinco"
            | "veintiséis"
            | "veintiseis"
            | "veintisiete"
            | "veintiocho"
            | "veintinueve"
    ) {
        1
    } else if matches!(
        w,
        "treinta" | "cuarenta" | "cincuenta" | "sesenta" | "setenta" | "ochenta" | "noventa"
    ) {
        2
    } else if matches!(
        w,
        "cien"
            | "ciento"
            | "doscientos"
            | "doscientas"
            | "trescientos"
            | "trescientas"
            | "cuatrocientos"
            | "cuatrocientas"
            | "quinientos"
            | "quinientas"
            | "seiscientos"
            | "seiscientas"
            | "setecientos"
            | "setecientas"
            | "ochocientos"
            | "ochocientas"
            | "novecientos"
            | "novecientas"
    ) {
        3
    } else if w == "mil" {
        4
    } else if matches!(w, "millón" | "millon" | "millones") {
        5
    } else if matches!(w, "millardo" | "millardos") {
        6
    } else if matches!(w, "billón" | "billon" | "billones") {
        7
    } else if matches!(w, "trillón" | "trillon" | "trillones") {
        8
    } else {
        0
    }
}

fn is_es_fraction_word(w: &str) -> bool {
    matches!(
        w,
        "medio"
            | "media"
            | "medios"
            | "medias"
            | "tercio"
            | "tercios"
            | "cuarto"
            | "cuartos"
            | "quinto"
            | "quintos"
            | "sexto"
            | "sextos"
            | "séptimo"
            | "septimo"
            | "séptimos"
            | "septimos"
            | "octavo"
            | "octavos"
            | "noveno"
            | "novenos"
            | "décimo"
            | "decimo"
            | "décimos"
            | "decimos"
    )
}

fn is_es_1_to_9(w: &str) -> bool {
    matches!(
        w,
        "uno"
            | "una"
            | "un"
            | "dos"
            | "tres"
            | "cuatro"
            | "cinco"
            | "seis"
            | "siete"
            | "ocho"
            | "nueve"
    )
}

fn split_spellout_sequence_es(
    seq_text: &str,
    start_char_offset: usize,
) -> Vec<(String, (usize, usize))> {
    #[derive(Clone)]
    struct Tok {
        word: String,
        is_fraction: bool,
        rank: usize,
        start_c: usize,
        end_c: usize,
        start_b: usize,
        end_b: usize,
    }

    let mut toks = Vec::new();
    for caps in WORD_OR_POINT_REGEX_ES.captures_iter(seq_text) {
        let m = caps.get(0).unwrap();
        let is_fraction = caps.name("fraction").is_some();
        let word = m.as_str().to_lowercase();
        let rank = es_word_rank(&word);
        let start_c = seq_text[..m.start()].chars().count();
        let end_c = start_c + m.as_str().chars().count();
        toks.push(Tok {
            word,
            is_fraction,
            rank,
            start_c,
            end_c,
            start_b: m.start(),
            end_b: m.end(),
        });
    }

    let mut out = Vec::new();
    let mut prev_word_rank = 0usize;
    let mut prev_scale = 0usize;
    let mut saw_y_since_prev = false;
    let mut last_number_end_b = 0usize;
    let mut last_number_end_c = 0usize;
    let mut last_span_start_b = 0usize;
    let mut last_span_start_c = 0usize;

    for (idx, tok) in toks.iter().enumerate() {
        // Skip leading "y" / "coma" / "punto" before any number token
        if prev_word_rank == 0 && matches!(tok.word.as_str(), "y" | "coma" | "punto") {
            if let Some(next_tok) = toks.get(idx + 1) {
                last_span_start_b = next_tok.start_b;
                last_span_start_c = next_tok.start_c;
            }
            continue;
        }
        let is_negative = tok.word == "menos";

        // Keep "treinta y cinco" (tens + y + 1..9) together
        let is_tens_y_unit = prev_word_rank == 2 && saw_y_since_prev && is_es_1_to_9(&tok.word);
        // Keep "<num> y medio/media" or "<num> y un cuarto" together
        let is_mixed_fraction = saw_y_since_prev
            && (is_es_fraction_word(&tok.word)
                || (matches!(tok.word.as_str(), "un" | "una" | "tres" | "dos")
                    && toks
                        .get(idx + 1)
                        .is_some_and(|next| is_es_fraction_word(&next.word))));

        let mut should_split = is_negative
            || (saw_y_since_prev && !is_tens_y_unit && !is_mixed_fraction)
            || (prev_word_rank == 1
                && (tok.rank == 1 || tok.rank == 2)
                && !is_es_fraction_word(&tok.word))
            || (prev_word_rank == 2 && tok.rank == 2)
            || (prev_word_rank == 3 && tok.rank == 3);
        if !should_split && tok.rank >= 4 && tok.rank == prev_scale {
            should_split = true;
            prev_scale = tok.rank;
        }

        if should_split && last_number_end_b > last_span_start_b {
            out.push((
                seq_text[last_span_start_b..last_number_end_b].to_string(),
                (
                    last_span_start_c + start_char_offset,
                    last_number_end_c + start_char_offset,
                ),
            ));
            last_span_start_b = tok.start_b;
            last_span_start_c = tok.start_c;
        }

        if tok.rank >= 4 {
            prev_scale = tok.rank;
        }
        if tok.word != "y" {
            prev_word_rank = if tok.is_fraction || is_es_fraction_word(&tok.word) {
                1
            } else {
                tok.rank
            };
            last_number_end_b = tok.end_b;
            last_number_end_c = tok.end_c;
            saw_y_since_prev = false;
        } else {
            saw_y_since_prev = true;
        }
    }

    let total_c = seq_text.chars().count();
    out.push((
        seq_text[last_span_start_b..].to_string(),
        (
            last_span_start_c + start_char_offset,
            total_c + start_char_offset,
        ),
    ));
    out
}

fn lookup_es_digit_word(w: &str) -> Option<char> {
    match w {
        "cero" => Some('0'),
        "uno" => Some('1'),
        "dos" => Some('2'),
        "tres" => Some('3'),
        "cuatro" => Some('4'),
        "cinco" => Some('5'),
        "seis" => Some('6'),
        "siete" => Some('7'),
        "ocho" => Some('8'),
        "nueve" => Some('9'),
        _ => None,
    }
}

fn extract_spellout_values_es(cleaned_text: &str) -> Vec<SpelloutReplacement> {
    let mut values = Vec::new();
    let mut candidates = Vec::new();

    let mut prev_b = 0usize;
    let mut prev_c = 0usize;

    for caps in SPELLOUT_TEXT_REGEX_ES.captures_iter(cleaned_text) {
        let full = caps.get(0).unwrap();
        let mut match_start_b = full.start();
        let match_end_b = full.end();

        if caps.name("prefix_num").is_some() && match_start_b > 0 {
            if cleaned_text[match_start_b..].starts_with('-')
                && cleaned_text[..match_start_b]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_digit())
            {
                match_start_b += 1;
            } else if let Some(prev) = cleaned_text[..match_start_b].chars().next_back() {
                if is_disallowed_prefix_char(prev)
                    || matches!(prev, '^' | '×' | '·' | '/' | '⁻' | '⁺')
                {
                    continue;
                }
            }
        }
        let matched_slice = &cleaned_text[match_start_b..match_end_b];
        let trimmed_lead = matched_slice.trim_start_matches([' ', ',']);
        match_start_b += matched_slice.len() - trimmed_lead.len();
        if match_start_b >= match_end_b {
            continue;
        }

        let trailing = &cleaned_text[match_end_b..];
        let after_ws = trailing.trim_start_matches(' ');
        if after_ws.starts_with(|c: char| c.is_ascii_digit() || unicode_fraction_value(c).is_some())
        {
            continue;
        }

        prev_c += cleaned_text[prev_b..match_start_b].chars().count();
        prev_b = match_start_b;
        let start_c = prev_c;
        for (seq, span) in
            split_spellout_sequence_es(&cleaned_text[match_start_b..match_end_b], start_c)
        {
            candidates.push((seq, span, match_start_b));
        }
    }

    for (seq, span, approx_byte_pos) in candidates {
        let trimmed_seq = seq.trim().to_lowercase();
        // Skip standalone conjunction "y" or "coma"/"punto"
        if matches!(trimmed_seq.as_str(), "y" | "coma" | "punto") {
            continue;
        }
        // Skip "un"/"una" when part of vague phrase "un par de" or "unos cuantos"
        if matches!(trimmed_seq.as_str(), "un" | "una") {
            let after_end_b = approx_byte_pos
                .saturating_add(seq.len())
                .min(cleaned_text.len());
            // Find exact slice in cleaned_text around span
            let after_lower = cleaned_text
                .chars()
                .skip(span.1)
                .take(20)
                .collect::<String>()
                .to_lowercase();
            let after_trimmed = after_lower.trim_start();
            if after_trimmed.starts_with("par de ") || after_trimmed.starts_with("par\t") {
                continue;
            }
            let _ = after_end_b;
        }
        let prev_words = words_before_byte_pos(cleaned_text, approx_byte_pos, 3);
        if prev_words
            .iter()
            .any(|w| matches!(w.as_str(), "varios" | "varias" | "par"))
        {
            continue;
        }

        let Some((surface, clean_span)) = clean_spellout_surface(&seq, span) else {
            continue;
        };

        // Also skip if clean_surface is just "y", "coma", "punto"
        let lower_clean = surface.trim().to_lowercase();
        if matches!(lower_clean.as_str(), "y" | "coma" | "punto") {
            continue;
        }

        let mut is_negative = false;
        let mut curr = ExactOrFloat::from_int(0);
        let mut result = ExactOrFloat::from_int(0);
        let mut first_number = true;
        let mut parse_ok = true;

        let lower = surface.to_lowercase();
        for caps in TOKEN_OR_POINT_REGEX_ES.captures_iter(&lower) {
            let word = caps.get(0).unwrap().as_str();

            if caps.name("fraction").is_some() {
                let mut num: i128 = 0;
                let mut den: i128 = 1;
                for w in word.split_whitespace().skip(1) {
                    if let Some(d) = lookup_es_digit_word(w) {
                        if let (Some(n), Some(dn)) = (
                            num.checked_mul(10)
                                .and_then(|v| v.checked_add((d as u8 - b'0') as i128)),
                            den.checked_mul(10),
                        ) {
                            num = n;
                            den = dn;
                        } else {
                            parse_ok = false;
                            break;
                        }
                    }
                }
                if !parse_ok {
                    break;
                }
                curr = curr.add(ExactOrFloat::from_rational(num, den));
                continue;
            }

            let stripped_num = word.trim_end_matches('-').replace([',', ' '], "");
            let (mut scale, mut increment) = if let Ok(v) = stripped_num.parse::<i128>() {
                (ExactOrFloat::from_int(1), ExactOrFloat::from_int(v))
            } else if let Ok(v) = stripped_num.parse::<f64>() {
                if !v.is_finite() {
                    parse_ok = false;
                    break;
                }
                (ExactOrFloat::from_int(1), ExactOrFloat::Float(v))
            } else if let Some(pair) = lookup_numberword_es(&stripped_num) {
                pair
            } else {
                parse_ok = false;
                break;
            };

            let scale_f = scale.to_f64();
            let inc_f = increment.to_f64();
            if scale_f < 0.0 {
                is_negative = true;
                continue;
            }
            if first_number && scale_f > 0.0 && scale_f != 1.0 && inc_f == 0.0 {
                increment = scale;
                scale = ExactOrFloat::from_int(0);
            } else if scale_f > 0.0 && scale_f < 1.0 && inc_f == 0.0 && curr.to_f64() == 0.0 {
                // e.g. "dos y medio": "y" flushed curr=2 to result, so curr is 0 before "medio" (1/2)
                increment = scale;
                scale = ExactOrFloat::from_int(0);
            }
            first_number = false;
            let res_f = result.to_f64();
            if scale_f > res_f && res_f > 0.0 {
                curr = curr.add(result);
                result = ExactOrFloat::from_int(0);
            }
            curr = curr.mul(scale).add(increment);
            if scale_f > 100.0 || word == "y" {
                result = result.add(curr);
                curr = ExactOrFloat::from_int(0);
            }
        }

        if !parse_ok {
            continue;
        }
        let mut value = result.add(curr).to_f64();
        if is_negative {
            value = -value;
        }
        if !value.is_finite() || (value == 0.0 && !lower.contains("cero") && !lower.contains('0')) {
            continue;
        }

        values.push(SpelloutReplacement {
            old_surface: surface,
            old_span: clean_span,
            new_surface: format_python_float(value),
            value,
        });
    }

    values.sort_by_key(|v| v.old_span.0);
    values
}

/// Extracts spelled-out English numbers from `cleaned_text` (analogous to
/// `quantulum3._lang.en_US.parser.extract_spellout_values`).
#[must_use]
pub fn extract_spellout_values(cleaned_text: &str) -> Vec<SpelloutReplacement> {
    let mut values = Vec::new();
    let mut candidates = Vec::new();

    let mut prev_b = 0usize;
    let mut prev_c = 0usize;

    for caps in SPELLOUT_TEXT_REGEX.captures_iter(cleaned_text) {
        let full = caps.get(0).unwrap();
        let mut match_start_b = full.start();
        let match_end_b = full.end();

        // Enforce (?<![a-zA-Z0-9+.-]) if prefix_num matched, except allow range hyphen after a digit (e.g. "1-2 billion")
        if caps.name("prefix_num").is_some() && match_start_b > 0 {
            if cleaned_text[match_start_b..].starts_with('-')
                && cleaned_text[..match_start_b]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_digit())
            {
                match_start_b += 1;
            } else if let Some(prev) = cleaned_text[..match_start_b].chars().next_back() {
                if is_disallowed_prefix_char(prev)
                    || matches!(prev, '^' | '×' | '·' | '/' | '⁻' | '⁺')
                {
                    continue;
                }
            }
        }
        // Trim leading whitespace/comma if prefix_num wasn't matched
        let matched_slice = &cleaned_text[match_start_b..match_end_b];
        let trimmed_lead = matched_slice.trim_start_matches([' ', ',']);
        match_start_b += matched_slice.len() - trimmed_lead.len();
        if match_start_b >= match_end_b {
            continue;
        }

        // Disallow being followed by only a digit number or Unicode fraction (e.g. (?!\s?{number_pattern}))
        let trailing = &cleaned_text[match_end_b..];
        let after_ws = trailing.trim_start_matches(' ');
        if after_ws.starts_with(|c: char| c.is_ascii_digit() || unicode_fraction_value(c).is_some())
        {
            continue;
        }

        prev_c += cleaned_text[prev_b..match_start_b].chars().count();
        prev_b = match_start_b;
        let start_c = prev_c;
        for (seq, span) in
            split_spellout_sequence(&cleaned_text[match_start_b..match_end_b], start_c)
        {
            candidates.push((seq, span, match_start_b));
        }
    }

    for (seq, span, approx_byte_pos) in candidates {
        // Standalone "A"/"a" immediately after a numeric/superscript token (e.g. "1.2×10⁻³ A", "5 A")
        // is a unit/operator candidate (ampere / per), never the English article "a" = 1.
        if seq.trim().eq_ignore_ascii_case("a") && approx_byte_pos > 0 {
            let before = cleaned_text[..approx_byte_pos].trim_end_matches([' ', '\t']);
            if before.chars().next_back().is_some_and(|c| {
                c.is_ascii_digit()
                    || superscript_to_ascii(c).is_some()
                    || unicode_fraction_value(c).is_some()
            }) {
                continue;
            }
        }
        let prev_words = words_before_byte_pos(cleaned_text, approx_byte_pos, 3);
        if prev_words
            .iter()
            .any(|w| matches!(w.as_str(), "several" | "couple" | "some"))
        {
            continue;
        }

        let Some((surface, clean_span)) = clean_spellout_surface(&seq, span) else {
            continue;
        };

        let mut is_negative = false;
        let mut curr = ExactOrFloat::from_int(0);
        let mut result = ExactOrFloat::from_int(0);
        let mut first_number = true;
        let mut parse_ok = true;

        let lower = surface.to_lowercase();
        for caps in TOKEN_OR_POINT_REGEX.captures_iter(&lower) {
            let word = caps.get(0).unwrap().as_str();

            if caps.name("fraction").is_some() {
                let mut num: i128 = 0;
                let mut den: i128 = 1;
                for w in word.split_whitespace().skip(1) {
                    if let Some(d) = lookup_digit_word(w) {
                        if let (Some(n), Some(dn)) = (
                            num.checked_mul(10)
                                .and_then(|v| v.checked_add((d as u8 - b'0') as i128)),
                            den.checked_mul(10),
                        ) {
                            num = n;
                            den = dn;
                        } else {
                            parse_ok = false;
                            break;
                        }
                    }
                }
                if !parse_ok {
                    break;
                }
                curr = curr.add(ExactOrFloat::from_rational(num, den));
                continue;
            }

            let stripped_num = word.trim_end_matches('-').replace([',', ' '], "");
            let (mut scale, mut increment) = if let Ok(v) = stripped_num.parse::<i128>() {
                (ExactOrFloat::from_int(1), ExactOrFloat::from_int(v))
            } else if let Ok(v) = stripped_num.parse::<f64>() {
                if !v.is_finite() {
                    parse_ok = false;
                    break;
                }
                (ExactOrFloat::from_int(1), ExactOrFloat::Float(v))
            } else if let Some(pair) = lookup_numberword_exact(&stripped_num) {
                pair
            } else {
                parse_ok = false;
                break;
            };

            let scale_f = scale.to_f64();
            let inc_f = increment.to_f64();
            if scale_f < 0.0 {
                is_negative = true;
                continue;
            }
            if first_number && scale_f > 0.0 && scale_f != 1.0 && inc_f == 0.0 {
                increment = scale;
                scale = ExactOrFloat::from_int(0);
            }
            first_number = false;
            let res_f = result.to_f64();
            if scale_f > res_f && res_f > 0.0 {
                curr = curr.add(result);
                result = ExactOrFloat::from_int(0);
            }
            curr = curr.mul(scale).add(increment);
            if scale_f > 100.0 || word == "and" || word == "&" {
                result = result.add(curr);
                curr = ExactOrFloat::from_int(0);
            }
        }

        if !parse_ok {
            continue;
        }
        let mut value = result.add(curr).to_f64();
        if is_negative {
            value = -value;
        }
        if !value.is_finite() {
            continue;
        }

        values.push(SpelloutReplacement {
            old_surface: surface,
            old_span: clean_span,
            new_surface: format_python_float(value),
            value,
        });
    }

    values.sort_by_key(|v| v.old_span.0);
    values
}

/// Substitutes spelled-out numbers in `cleaned_text` with decimal strings and composes
/// an [`OffsetMap`] back to the original input text.
#[must_use]
pub fn substitute_values(
    cleaned_text: &str,
    clean_map: &OffsetMap,
    replacements: &[SpelloutReplacement],
) -> (String, OffsetMap) {
    if replacements.is_empty() {
        return (cleaned_text.to_string(), clean_map.clone());
    }

    let chars: Vec<char> = cleaned_text.chars().collect();
    let mut sub_builder = OffsetMapBuilder::new(cleaned_text);
    let mut cursor = 0usize;

    for rep in replacements {
        let (s, e) = rep.old_span;
        if s < cursor || e > chars.len() || s >= e {
            continue;
        }
        while cursor < s {
            sub_builder.push_unchanged_char(cursor, chars[cursor]);
            cursor += 1;
        }
        sub_builder.push_segment(s, e, &rep.new_surface);
        cursor = e;
    }

    while cursor < chars.len() {
        sub_builder.push_unchanged_char(cursor, chars[cursor]);
        cursor += 1;
    }

    let (sub_text, sub_map) = sub_builder.finish();
    let composed = clean_map.compose(&sub_map);
    (sub_text, composed)
}

/// Parses a single numeric token (supporting grouping, scientific notation, `base^exp`,
/// Unicode superscripts, mixed fractions, and Unicode vulgar fractions).
fn parse_single_number(raw: &str) -> Option<f64> {
    let mut s = raw.trim().replace(',', "");
    if s.is_empty() {
        return None;
    }

    // Replace Unicode vulgar fractions with " <num>/<den>"
    let mut expanded = String::with_capacity(s.len() + 4);
    for ch in s.chars() {
        if let Some((_, frac_str)) = unicode_fraction_value(ch) {
            if !expanded.is_empty() && !expanded.ends_with(' ') && !expanded.ends_with(['+', '-']) {
                expanded.push(' ');
            }
            expanded.push_str(frac_str);
        } else {
            expanded.push(ch);
        }
    }
    s = expanded;

    // Handle leading sign before a fraction like "-½" -> "- 1/2"
    let sign = if let Some(rest) = s.strip_prefix('-') {
        s = rest.trim_start().to_string();
        -1.0
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.trim_start().to_string();
        1.0
    } else {
        1.0
    };

    // Check for fraction at the end: "<int> <num>/<den>" or "<num>/<den>"
    if let Some(slash_pos) = s.rfind('/') {
        let den_str = s[slash_pos + 1..].trim();
        let before_slash = s[..slash_pos].trim_end();
        let den: f64 = den_str.parse().ok()?;
        if den == 0.0 || !den.is_finite() {
            return None;
        }
        if let Some(space_pos) = before_slash.rfind(' ') {
            let whole_str = before_slash[..space_pos].trim();
            let num_str = before_slash[space_pos + 1..].trim();
            let whole = parse_exponent_or_float(whole_str)?;
            let num: f64 = num_str.parse().ok()?;
            let val = sign * (whole + num / den);
            return val.is_finite().then_some(val);
        } else {
            let num: f64 = before_slash.parse().ok()?;
            let val = sign * (num / den);
            return val.is_finite().then_some(val);
        }
    }

    let val = sign * parse_exponent_or_float(&s)?;
    val.is_finite().then_some(val)
}

fn parse_exponent_or_float(s: &str) -> Option<f64> {
    // Normalize multiplication-exponent forms: "5.5x10^-3", "5.5 * 10^3", "5.5x10⁻³", "8x2^10"
    static MUL_EXP_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(.+?)\s*[*·xX]\s*(?:([eE]|10)\^?([+-]?(?:\d+|[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+))|(\d+)\^([+-]?(?:\d+|[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+))|(\d+)([⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+))$",
        )
        .unwrap()
    });
    if let Some(caps) = MUL_EXP_RE.captures(s) {
        let mantissa: f64 = strip_space_thousands(caps.get(1)?.as_str().trim())
            .parse()
            .ok()?;
        let (base, raw_exp) = if caps.get(2).is_some() {
            (10.0, caps.get(3)?.as_str())
        } else if let Some(b) = caps.get(4) {
            (b.as_str().parse::<f64>().ok()?, caps.get(5)?.as_str())
        } else {
            (
                caps.get(6)?.as_str().parse::<f64>().ok()?,
                caps.get(7)?.as_str(),
            )
        };
        let exp_str = normalize_superscripts(raw_exp);
        let exp: f64 = exp_str.parse().ok()?;
        let val = mantissa * base.powf(exp);
        return val.is_finite().then_some(val);
    }

    // Standalone "base^exp" or "base<superscript>" (GH #87 & Audit-02)
    if let Some((base_s, exp_s)) = s.split_once('^') {
        let base: f64 = strip_space_thousands(base_s.trim()).parse().ok()?;
        let exp_ascii = normalize_superscripts(exp_s.trim());
        let exp: f64 = exp_ascii.parse().ok()?;
        let val = base.powf(exp);
        return val.is_finite().then_some(val);
    }

    // Trailing Unicode superscripts without '^', e.g. "2⁴" or "10⁻³"
    if let Some(first_sup) = s.find(|c: char| superscript_to_ascii(c).is_some()) {
        let base_s = &s[..first_sup];
        let exp_s = normalize_superscripts(&s[first_sup..]);
        if !base_s.is_empty() && !exp_s.is_empty() {
            let base: f64 = strip_space_thousands(base_s).parse().ok()?;
            let exp: f64 = exp_s.parse().ok()?;
            let val = base.powf(exp);
            return val.is_finite().then_some(val);
        }
    }

    let normalized = strip_space_thousands(s);
    let val: f64 = normalized.parse().ok()?;
    val.is_finite().then_some(val)
}

fn strip_space_thousands(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains(' ') {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut parts = s.split(' ');
    let Some(first) = parts.next() else {
        return std::borrow::Cow::Borrowed(s);
    };
    let first_digits = first.trim_start_matches(['+', '-']);
    if !(1..=3).contains(&first_digits.len()) || !first_digits.bytes().all(|b| b.is_ascii_digit()) {
        return std::borrow::Cow::Borrowed(s);
    }
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        return std::borrow::Cow::Borrowed(s);
    }
    let last_idx = rest.len() - 1;
    for (idx, part) in rest.iter().enumerate() {
        let int_part = if idx == last_idx {
            part.split('.').next().unwrap_or("")
        } else {
            part
        };
        if int_part.len() != 3 || !int_part.bytes().all(|b| b.is_ascii_digit()) {
            return std::borrow::Cow::Borrowed(s);
        }
    }
    std::borrow::Cow::Owned(s.replace(' ', ""))
}

fn normalize_superscripts(s: &str) -> String {
    s.chars()
        .map(|c| superscript_to_ascii(c).unwrap_or(c))
        .collect()
}

/// Computes `(midpoint, half_width)` for a range `[a, b]` (`a <= b`) without
/// overflowing `a + b` or `b - a` when endpoints are near `f64::MAX`.
pub(crate) fn midpoint_and_halfwidth(a: f64, b: f64) -> Option<(f64, f64)> {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let diff = hi - lo;
    let (mid, half) = if diff.is_finite() {
        let half = diff / 2.0;
        (lo + half, half)
    } else {
        let half = (hi / 2.0) - (lo / 2.0);
        ((lo / 2.0) + (hi / 2.0), half)
    };
    (mid.is_finite() && half.is_finite()).then_some((mid, half))
}

#[derive(Debug, Clone)]
pub(crate) struct NumericHit {
    pub(crate) candidate: NumericCandidate,
    pub(crate) sub_byte_span: (usize, usize),
}

pub(crate) fn extract_numeric_candidates_with_offsets(
    sub_text: &str,
    orig_text: &str,
    offset_map: &OffsetMap,
) -> Vec<NumericHit> {
    extract_numeric_candidates_with_offsets_for_lang(sub_text, orig_text, offset_map, "en_US")
}

pub(crate) fn extract_numeric_candidates_with_offsets_for_lang(
    sub_text: &str,
    orig_text: &str,
    offset_map: &OffsetMap,
    lang: &str,
) -> Vec<NumericHit> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    let range_regex = if is_es {
        &*NUM_RANGE_REGEX_ES
    } else if is_ru {
        &*NUM_RANGE_REGEX_RU
    } else {
        &*NUM_RANGE_REGEX
    };
    let mut out = Vec::new();
    let mut search_start = 0usize;

    while search_start < sub_text.len() {
        let Some(caps) = range_regex.captures_at(sub_text, search_start) else {
            break;
        };
        let full = caps.get(0).unwrap();
        let match_start = full.start();
        let match_end = full.end();

        // Guard forward progress even on zero-width matches
        if match_end <= search_start {
            search_start += 1;
            continue;
        }

        // Enforce lookbehind (?<![a-zA-Z0-9+.-]) to avoid "Area51" or identifiers
        if match_start > 0 {
            if let Some(prev) = sub_text[..match_start].chars().next_back() {
                if is_disallowed_prefix_char(prev) {
                    search_start = match_end;
                    continue;
                }
            }
        }

        let first_str = caps.name("first").unwrap().as_str();
        let sep_opt = caps.name("sep").or_else(|| caps.name("word_sep"));
        let sec_opt = caps.name("second").or_else(|| caps.name("word_second"));
        let parsed = if let (Some(sep_m), Some(sec_m)) = (sep_opt, sec_opt) {
            let sep = sep_m.as_str().trim().to_lowercase();
            let second_str = sec_m.as_str();
            if let (Some(v1), Some(v2)) = (
                parse_single_number(first_str),
                parse_single_number(second_str),
            ) {
                let is_uncertainty = sep == "+/-"
                    || sep == "±"
                    || sep.starts_with("plus")
                    || sep.starts_with("más")
                    || sep.starts_with("mas")
                    || sep.starts_with("плюс");
                if is_uncertainty {
                    Some((v1, Some(v2.abs())))
                } else {
                    let mut eff_v1 = v1;
                    if let (Ok(orig_f), Ok(orig_s)) = (
                        offset_map.norm_byte_span_to_orig_char_span((
                            caps.name("first").unwrap().start(),
                            caps.name("first").unwrap().end(),
                        )),
                        offset_map.norm_byte_span_to_orig_char_span((sec_m.start(), sec_m.end())),
                    ) {
                        if let (Ok(sf), Ok(ss)) = (
                            offset_map.slice_orig(orig_text, orig_f),
                            offset_map.slice_orig(orig_text, orig_s),
                        ) {
                            if eff_v1 >= 0.0 && !has_explicit_scale_or_exp_for_lang(sf, lang) {
                                if let Some(scale) = extract_trailing_scale_word_for_lang(ss, lang)
                                {
                                    let scaled = eff_v1 * scale;
                                    if scaled.is_finite() && v2 >= scaled {
                                        eff_v1 = scaled;
                                    }
                                }
                            }
                        }
                    }
                    // Range: v2 must be >= eff_v1 (upstream raises ValueError and skips)
                    if v2 < eff_v1 {
                        None
                    } else {
                        midpoint_and_halfwidth(eff_v1, v2).map(|(m, u)| (m, Some(u)))
                    }
                }
            } else {
                None
            }
        } else {
            parse_single_number(first_str).map(|v| (v, None))
        };

        if let Some((value, uncertainty)) = parsed {
            if let Ok(orig_span) =
                offset_map.norm_byte_span_to_orig_char_span((match_start, match_end))
            {
                if let Ok(surface) = offset_map.slice_orig(orig_text, orig_span) {
                    out.push(NumericHit {
                        candidate: NumericCandidate {
                            value,
                            uncertainty,
                            surface: surface.to_string(),
                            span: orig_span,
                        },
                        sub_byte_span: (match_start, match_end),
                    });
                }
            }
        }

        search_start = match_end;
    }

    out
}

/// Extracts numeric candidates (values, uncertainties, and original Unicode code-point spans)
/// from arbitrary UTF-8 input text, independent of unit/entity extraction.
#[must_use]
pub fn extract_numeric_candidates(text: &str) -> Vec<NumericCandidate> {
    let (cleaned, clean_map) = clean_text(text);
    let spellouts = extract_spellout_values(&cleaned);
    let (sub_text, offset_map) = substitute_values(&cleaned, &clean_map, &spellouts);
    extract_numeric_candidates_with_offsets(&sub_text, text, &offset_map)
        .into_iter()
        .map(|h| h.candidate)
        .collect()
}
