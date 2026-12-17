//! Opt-in structured extraction for interleaved equivalent ranges (`GH #207`),
//! vague lexical quantities (`GH #205`), and multi-axis geometric dimensions (`GH #158`).

use std::sync::LazyLock;

use regex::Regex;

use crate::convert::{UnitFamily, are_approximately_equivalent, unit_family_factor};
use crate::disambiguate::DocumentTokens;
use crate::entity::Entity;
use crate::error::QuantulumError;
use crate::measurement::{Disambiguator, reconcile_unit_from_dimensions};
use crate::numbers::extract_numeric_candidates;
use crate::quantity::{AnnotatedQuantity, Quantity};
use crate::registry::Registry;
use crate::unit::Unit;
use crate::unit_scanner::UnitScanner;

/// Maximum number of axes supported in a single [`GeometricDimension`].
pub const MAX_GEOMETRIC_AXES: usize = 4;

/// A single endpoint of an [`EquivalentRange`], pairing a primary [`Quantity`]
/// with an optional parenthesized equivalent-unit [`Quantity`].
#[derive(Debug, Clone, PartialEq)]
pub struct RangeEndpoint {
    pub primary: Quantity,
    pub equivalent: Option<Quantity>,
}

/// An interleaved equivalent-unit range (`GH #207`), e.g. `30 °F (−1.1 °C) to 40 °F (4.4 °C)`.
#[derive(Debug, Clone, PartialEq)]
pub struct EquivalentRange {
    pub low: RangeEndpoint,
    pub high: RangeEndpoint,
    pub surface: String,
    pub span: (usize, usize),
}

/// Certainty classification for a [`VagueQuantity`] (`GH #205`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaguePrecision {
    /// Lexical approximation anchored to a small count/scale (e.g. `a couple hundred`, `a few dozen`).
    Approximate,
    /// Genuinely indeterminate magnitude (e.g. `several hundred`, `hundreds of`, `thousands of`).
    Indeterminate,
}

/// A vague or indeterminate lexical quantity (`GH #205`).
#[derive(Debug, Clone, PartialEq)]
pub struct VagueQuantity {
    pub lexical_expression: String,
    pub approximate_value: Option<f64>,
    pub bounds: Option<(f64, f64)>,
    pub precision: VaguePrecision,
    pub unit: Unit,
    pub surface: String,
    pub span: (usize, usize),
}

/// A single axis in a [`GeometricDimension`] (`GH #158`).
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionAxis {
    pub value: f64,
    pub unit: Unit,
    pub surface: String,
    pub span: (usize, usize),
}

/// A multi-axis geometric dimension expression (`GH #158`), e.g. `16 × 18 inches` or `10 × 20 × 30 cm`.
#[derive(Debug, Clone, PartialEq)]
pub struct GeometricDimension {
    pub axes: Vec<DimensionAxis>,
    pub surface: String,
    pub span: (usize, usize),
}

/// A unit recognized without an explicit numerical value in measurement context (`GH #226`),
/// e.g. `measured in kilograms` or `expressed in metres per second`.
#[derive(Debug, Clone, PartialEq)]
pub struct BareUnit {
    pub unit: Unit,
    pub surface: String,
    pub span: (usize, usize),
}

/// Semantic kind for a [`PrecedingUnit`] (`GH #168`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecedingUnitKind {
    /// A temporal index or label (`on day 5`, `week 3`, `month 6`), distinct from an elapsed duration.
    TemporalIndex,
}

/// A defensible unit-first construction (`GH #168`), e.g. `on day 5`, `week 3`, `month 6`.
#[derive(Debug, Clone, PartialEq)]
pub struct PrecedingUnit {
    pub unit: Unit,
    pub index: f64,
    pub kind: PrecedingUnitKind,
    pub unit_surface: String,
    pub number_surface: String,
    pub surface: String,
    pub span: (usize, usize),
}

/// A conservatively extracted counted noun (`GH #25`), e.g. `50 cars`, `200 people`.
///
/// Counted entities preserve the numerical value and noun surface without
/// inserting arbitrary nouns into the physical unit [`Registry`] or fabricating
/// physical dimensions.
#[derive(Debug, Clone, PartialEq)]
pub struct CountedEntity {
    pub value: f64,
    pub noun: String,
    pub surface: String,
    pub span: (usize, usize),
}

/// Combined result of opt-in structured extraction (`QuantulumParser::parse_structured`).
#[derive(Debug, Clone, PartialEq)]
pub struct StructuredExtraction {
    pub quantities: Vec<AnnotatedQuantity>,
    pub equivalent_ranges: Vec<EquivalentRange>,
    pub vague_quantities: Vec<VagueQuantity>,
    pub geometric_dimensions: Vec<GeometricDimension>,
    pub bare_units: Vec<BareUnit>,
    pub preceding_units: Vec<PrecedingUnit>,
    pub counted_entities: Vec<CountedEntity>,
}

static VAGUE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?P<expr>(?:(?:a\s+)?(?:couple|few)|several)\s+(?:of\s+)?(?:dozen|hundred|thousand|million|billion)?|(?:dozens|hundreds|thousands|millions|billions)\s+of)\s*(?P<tail>[a-zA-Z][a-zA-Z\-]*)\b",
    )
    .expect("VAGUE_RE valid")
});

static VAGUE_RE_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?P<expr>(?:un\s+par\s+de|unos\s+cuantos|unas\s+cuantas|varios|varias)\s*(?:docenas?\s+de|cientos?\s+de|miles\s+de|millones\s+de)?|(?:decenas|cientos|centenares|miles|millones|billones)\s+de)\s*(?P<tail>[\p{L}][\p{L}\-]*)\b",
    )
    .expect("VAGUE_RE_ES valid")
});

static VAGUE_RE_RU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?P<expr>(?:пар[ау]|несколько)\s*(?:десятков|сотен|тысяч|миллионов)?|(?:десятки|сотни|тысячи|миллионы))\s+(?P<tail>[\p{L}][\p{L}\-]*)\b",
    )
    .expect("VAGUE_RE_RU valid")
});

fn slice_chars(text: &str, span: (usize, usize)) -> Option<&str> {
    let mut iter = text.char_indices();
    let b_start = if span.0 == 0 {
        0
    } else {
        iter.nth(span.0 - 1)?;
        iter.next().map_or(text.len(), |(idx, _)| idx)
    };
    let rest = &text[b_start..];
    let len = span.1.checked_sub(span.0)?;
    let b_end = if len == 0 {
        b_start
    } else {
        b_start
            + rest
                .char_indices()
                .nth(len)
                .map_or(rest.len(), |(idx, _)| idx)
    };
    text.get(b_start..b_end)
}

fn byte_to_char_offset(text: &str, byte_idx: usize) -> usize {
    text[..byte_idx].chars().count()
}

fn is_range_connector_for_lang(s: &str, lang: &str) -> bool {
    let t = s.trim();
    t.eq_ignore_ascii_case("to")
        || t.eq_ignore_ascii_case("through")
        || t.eq_ignore_ascii_case("until")
        || matches!(t, "-" | "–" | "—")
        || (matches!(lang, "es_ES" | "es-ES" | "es")
            && (t.eq_ignore_ascii_case("a") || t.eq_ignore_ascii_case("hasta")))
        || (matches!(lang, "ru_RU" | "ru-RU" | "ru") && t.to_lowercase() == "до")
}

fn units_compatible_same_entity(u1: &Unit, u2: &Unit) -> bool {
    if u1.name == u2.name {
        return true;
    }
    if let (Some((f1, _)), Some((f2, _))) =
        (unit_family_factor(&u1.name), unit_family_factor(&u2.name))
    {
        return f1 == f2;
    }
    u1.entity.name != "unknown"
        && u1.entity.name != "dimensionless"
        && u1.entity.name == u2.entity.name
}

pub(crate) fn extract_equivalent_ranges_for_lang(
    text: &str,
    quantities: &[AnnotatedQuantity],
    lang: &str,
) -> Vec<EquivalentRange> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 3 < quantities.len() {
        let q0 = &quantities[i].quantity;
        let q1 = &quantities[i + 1].quantity;
        let q2 = &quantities[i + 2].quantity;
        let q3 = &quantities[i + 3].quantity;

        let (Some(s0), Some(s1), Some(s2), Some(s3)) = (q0.span, q1.span, q2.span, q3.span) else {
            i += 1;
            continue;
        };
        if s0.1 > s1.0 || s1.1 > s2.0 || s2.1 > s3.0 {
            i += 1;
            continue;
        }

        let Some(b01) = slice_chars(text, (s0.1, s1.0)) else {
            i += 1;
            continue;
        };
        let Some(b12) = slice_chars(text, (s1.1, s2.0)) else {
            i += 1;
            continue;
        };
        let Some(b23) = slice_chars(text, (s2.1, s3.0)) else {
            i += 1;
            continue;
        };
        let after3 = text.chars().skip(s3.1).take(1).collect::<String>();

        let valid_parens = b01.trim() == "("
            && b23.trim() == "("
            && after3 == ")"
            && b12
                .trim_start()
                .strip_prefix(')')
                .is_some_and(|rest| is_range_connector_for_lang(rest, lang));

        if valid_parens
            && units_compatible_same_entity(&q0.unit, &q2.unit)
            && units_compatible_same_entity(&q1.unit, &q3.unit)
            && are_approximately_equivalent(q0.value, &q0.unit.name, q1.value, &q1.unit.name)
            && are_approximately_equivalent(q2.value, &q2.unit.name, q3.value, &q3.unit.name)
        {
            let full_span = (s0.0, s3.1 + 1);
            if let Some(surface) = slice_chars(text, full_span) {
                out.push(EquivalentRange {
                    low: RangeEndpoint {
                        primary: q0.clone(),
                        equivalent: Some(q1.clone()),
                    },
                    high: RangeEndpoint {
                        primary: q2.clone(),
                        equivalent: Some(q3.clone()),
                    },
                    surface: surface.to_string(),
                    span: full_span,
                });
                i += 4;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn vague_scale_multiplier(word: &str) -> Option<f64> {
    match word.to_ascii_lowercase().as_str() {
        "dozen" | "dozens" => Some(12.0),
        "hundred" | "hundreds" => Some(100.0),
        "thousand" | "thousands" => Some(1_000.0),
        "million" | "millions" => Some(1_000_000.0),
        "billion" | "billions" => Some(1_000_000_000.0),
        _ => None,
    }
}

pub(crate) fn extract_vague_quantities_for_lang(
    text: &str,
    registry: &Registry,
    lang: &str,
) -> Vec<VagueQuantity> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    let vague_re = if is_es {
        &*VAGUE_RE_ES
    } else if is_ru {
        &*VAGUE_RE_RU
    } else {
        &*VAGUE_RE
    };
    let mut out = Vec::new();
    let dimless = registry
        .units
        .get("dimensionless")
        .map(|u| (**u).clone())
        .unwrap_or_else(|| Unit::new("dimensionless", Entity::new("dimensionless", vec![], None)));

    for caps in vague_re.captures_iter(text) {
        let Some(full) = caps.get(0) else { continue };
        let Some(expr_m) = caps.name("expr") else {
            continue;
        };
        let Some(tail_m) = caps.name("tail") else {
            continue;
        };

        let expr_raw = expr_m.as_str().trim_end();
        let tail = tail_m.as_str();
        let tokens: Vec<&str> = expr_raw.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        let last_scale = tokens.last().and_then(|w| {
            vague_scale_multiplier(w).or_else(|| match w.to_lowercase().as_str() {
                "docena" | "docenas" => Some(12.0),
                "decena" | "decenas" | "десятки" | "десятков" => Some(10.0),
                "ciento" | "cientos" | "centenar" | "centenares" | "сотни" | "сотен" => {
                    Some(100.0)
                }
                "mil" | "miles" | "тысячи" | "тысяч" => Some(1_000.0),
                "millón" | "millon" | "millones" | "миллионы" | "миллионов" => {
                    Some(1_000_000.0)
                }
                "billón" | "billon" | "billones" => Some(1_000_000_000_000.0),
                _ => None,
            })
        });
        let is_couple = tokens.iter().any(|w| {
            w.eq_ignore_ascii_case("couple")
                || (is_es && w.eq_ignore_ascii_case("par"))
                || (is_ru && matches!(w.to_lowercase().as_str(), "пара" | "пару"))
        });
        let precision = if is_couple
            || tokens.iter().any(|w| {
                w.eq_ignore_ascii_case("few")
                    || (is_es && matches!(w.to_lowercase().as_str(), "cuantos" | "cuantas"))
                    || (is_ru && w.to_lowercase() == "несколько")
            }) {
            VaguePrecision::Approximate
        } else {
            VaguePrecision::Indeterminate
        };

        let unit_opt = UnitScanner::lookup_candidates(&registry.units, tail)
            .into_iter()
            .find(|u| u.name != "unknown")
            .map(|u| (*u).clone());

        // Require either a valid unit (e.g. "a couple of kilometres") or an explicit
        // scale multiplier ("several hundred people", "a few dozen metres").
        if unit_opt.is_none() && last_scale.is_none() {
            continue;
        }

        let approximate_value = if is_couple {
            Some(2.0 * last_scale.unwrap_or(1.0))
        } else {
            None
        };

        let (unit, end_b) = match unit_opt {
            Some(u) => (u, full.end()),
            None => (dimless.clone(), expr_m.end()),
        };

        let start_b = full.start();
        let span = (
            byte_to_char_offset(text, start_b),
            byte_to_char_offset(text, end_b),
        );
        let surface = text[start_b..end_b].to_string();

        out.push(VagueQuantity {
            lexical_expression: expr_raw.to_string(),
            approximate_value,
            bounds: None,
            precision,
            unit,
            surface,
            span,
        });
    }
    out
}

fn is_geometric_separator_for_lang(between: &str, lang: &str) -> bool {
    let t = between.trim();
    t == "×"
        || t.eq_ignore_ascii_case("x")
        || t == "*"
        || (between.contains(' ')
            && (t.eq_ignore_ascii_case("by")
                || (matches!(lang, "es_ES" | "es-ES" | "es") && t.eq_ignore_ascii_case("por"))
                || (matches!(lang, "ru_RU" | "ru-RU" | "ru") && t.to_lowercase() == "на")))
}

fn is_length_unit(u: &Unit) -> bool {
    unit_family_factor(&u.name).is_some_and(|(fam, _)| fam == UnitFamily::Length)
        || u.entity.name == "length"
}

pub(crate) fn extract_geometric_dimensions_for_lang(
    text: &str,
    quantities: &[AnnotatedQuantity],
    registry: &Registry,
    lang: &str,
) -> Result<Vec<GeometricDimension>, QuantulumError> {
    // Reconstruct raw numeric candidates if needed? Use `quantities` directly, plus
    // handle `"16 by 18 inches"` where `"16 by"` was mis-scanned as `barn year` in non-strict mode!
    let mut items: Vec<(f64, Unit, (usize, usize), String)> = Vec::with_capacity(quantities.len());
    let dimless = registry
        .units
        .get("dimensionless")
        .map(|u| (**u).clone())
        .unwrap_or_else(|| Unit::new("dimensionless", Entity::new("dimensionless", vec![], None)));

    for aq in quantities {
        let q = &aq.quantity;
        let (Some(span), Some(surf)) = (q.span, q.surface.as_ref()) else {
            continue;
        };
        if q.uncertainty.is_some() || !q.value.is_finite() {
            continue;
        }
        // Recover `"16"` from `"16 by"` when `"by"` was mis-parsed as `barn year`.
        if q.unit.name == "barn year" && surf.to_ascii_lowercase().ends_with(" by") {
            let num_end = span.1.saturating_sub(3);
            if let Some(num_surf) = slice_chars(text, (span.0, num_end)) {
                let cands = extract_numeric_candidates(num_surf);
                if cands.len() == 1 {
                    items.push((
                        cands[0].value,
                        dimless.clone(),
                        (span.0, num_end),
                        num_surf.to_string(),
                    ));
                    continue;
                }
            }
        }
        items.push((q.value, q.unit.clone(), span, surf.clone()));
    }

    let mut out = Vec::new();
    let mut i = 0usize;
    while i < items.len() {
        let mut group = vec![items[i].clone()];
        while group.len() < MAX_GEOMETRIC_AXES && i + group.len() < items.len() {
            let prev = &group[group.len() - 1];
            let next = &items[i + group.len()];
            if prev.2.1 > next.2.0 {
                break;
            }
            let Some(between) = slice_chars(text, (prev.2.1, next.2.0)) else {
                break;
            };
            if !is_geometric_separator_for_lang(between, lang) {
                break;
            }
            group.push(next.clone());
        }

        if group.len() >= 2 {
            // Last axis must have a Length unit; earlier axes must be either dimensionless
            // (inheriting the last axis's unit) or also Length units.
            let last_unit = &group[group.len() - 1].1;
            let valid = is_length_unit(last_unit)
                && group[..group.len() - 1]
                    .iter()
                    .all(|(_, u, _, _)| u.name == "dimensionless" || is_length_unit(u));

            if valid {
                let mut axes = Vec::with_capacity(group.len());
                for (val, unit, span, surf) in &group {
                    let eff_unit = if unit.name == "dimensionless" {
                        last_unit.clone()
                    } else {
                        unit.clone()
                    };
                    axes.push(DimensionAxis {
                        value: *val,
                        unit: eff_unit,
                        surface: surf.clone(),
                        span: *span,
                    });
                }
                let full_span = (group[0].2.0, group[group.len() - 1].2.1);
                if let Some(surface) = slice_chars(text, full_span) {
                    out.push(GeometricDimension {
                        axes,
                        surface: surface.to_string(),
                        span: full_span,
                    });
                    i += group.len();
                    continue;
                }
            }
        }
        i += 1;
    }

    Ok(out)
}

static BARE_CONTEXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:measured|expressed|recorded|given|reported|specified|calibrated|rated|weighted|weighed|computed|calculated|estimated|stored|delivered|sold|priced|quoted|listed|defined|converted)\s+in|(?:temperature|capacity|distance|pressure|mass|weight|length|width|height|depth|volume|area|speed|velocity|acceleration|energy|power|voltage|current|resistance|frequency|force|torque|density|concentration|flow|rate|duration|time|size|cost|price|value|units)\s+(?:is\s+|are\s+|was\s+|were\s+)?in|units?\s*:)\s+",
    )
    .expect("BARE_CONTEXT_RE valid")
});

static BARE_CONTEXT_RE_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:medid[oa]|expresad[oa]|registrad[oa]|dad[oa]|especificad[oa]|calibrad[oa]|calculad[oa]|estimad[oa]|almacenad[oa]|vendid[oa]|definid[oa]|convertid[oa]|mide|miden|expresa|expresan)\s+en|(?:temperatura|capacidad|distancia|presi[oó]n|masa|peso|longitud|anchura|altura|profundidad|volumen|[áa]rea|superficie|velocidad|aceleraci[oó]n|energ[ií]a|potencia|voltaje|tensi[oó]n|corriente|resistencia|frecuencia|fuerza|densidad|concentraci[oó]n|duraci[oó]n|tiempo|tama[ñn]o|costo|coste|precio|valor|unidades)\s+(?:es\s+|son\s+|fue\s+|fueron\s+|est[áa]\s+)?en|unidades?\s*:)\s+",
    )
    .expect("BARE_CONTEXT_RE_ES valid")
});

static BARE_PAREN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(([^()\n]{2,48})\)").expect("BARE_PAREN_RE valid"));

static BARE_HEADING_PAREN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:temperature|capacity|distance|pressure|mass|weight|length|width|height|depth|volume|area|speed|velocity|acceleration|energy|power|voltage|current|resistance|frequency|force|torque|density|concentration|flow|rate|duration|time|units?)\s*\(([^()\n]{1,48})\)",
    )
    .expect("BARE_HEADING_PAREN_RE valid")
});

static BARE_HEADING_PAREN_RE_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:temperatura|capacidad|distancia|presi[oó]n|masa|peso|longitud|anchura|altura|profundidad|volumen|[áa]rea|superficie|velocidad|aceleraci[oó]n|energ[ií]a|potencia|voltaje|tensi[oó]n|corriente|resistencia|frecuencia|fuerza|densidad|concentraci[oó]n|duraci[oó]n|tiempo|unidades?)\s*\(([^()\n]{1,48})\)",
    )
    .expect("BARE_HEADING_PAREN_RE_ES valid")
});

static BARE_CONTEXT_RE_RU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:измеряет(?:ся)?|выражает(?:ся)?|записан[ао]?|указан[ао]?|задан[ао]?)\s+в|(?:температура|ёмкость|емкость|расстояние|давление|масса|вес|длина|ширина|высота|глубина|объ[её]м|площадь|скорость|ускорение|энергия|мощность|напряжение|ток|сопротивление|частота|сила|плотность|концентрация|время|длительность|размер|стоимость|цена|единицы)\s+(?:в|—\s*в)|единицы\s*:)\s+",
    )
    .expect("BARE_CONTEXT_RE_RU valid")
});

static BARE_HEADING_PAREN_RE_RU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:температура|ёмкость|емкость|расстояние|давление|масса|вес|длина|ширина|высота|глубина|объ[её]м|площадь|скорость|ускорение|энергия|мощность|напряжение|ток|сопротивление|частота|сила|плотность|концентрация|время|длительность|единицы)\s*\(([^()\n]{1,48})\)",
    )
    .expect("BARE_HEADING_PAREN_RE_RU valid")
});

static PRECEDING_TEMPORAL_RE_RU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<unit>секунда|минута|час|день|неделя|месяц|год|десятилетие|век)[ \t]+(?P<num>[1-9]\d{0,5})\b")
        .expect("PRECEDING_TEMPORAL_RE_RU valid")
});

static PRECEDING_TEMPORAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<unit>second|minute|hour|day|week|month|year|decade|century)[ \t]+(?P<num>[1-9]\d{0,5})\b")
        .expect("PRECEDING_TEMPORAL_RE valid")
});

static PRECEDING_TEMPORAL_RE_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<unit>segundo|minuto|hora|d[ií]a|semana|mes|a[ñn]o|d[eé]cada|siglo)[ \t]+(?P<num>[1-9]\d{0,5})\b")
        .expect("PRECEDING_TEMPORAL_RE_ES valid")
});

fn spans_overlap(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

fn overlaps_bare_quantities(span: (usize, usize), quantities: &[AnnotatedQuantity]) -> bool {
    quantities.iter().any(|aq| {
        let Some(q_span) = aq.quantity.span else {
            return false;
        };
        if !spans_overlap(span, q_span) {
            return false;
        }
        // Allow bare unit to cover an internal dimensionless exponent digit (e.g. `3` in `kg/m^3`).
        !(aq.quantity.unit.name == "dimensionless" && q_span.0 > span.0 && q_span.1 <= span.1)
    })
}

fn is_bare_ambiguous_short_surface(surface: &str, allow_short_heading_symbol: bool) -> bool {
    let trimmed = surface.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.chars().count() == 1 && trimmed.is_ascii() && !allow_short_heading_symbol {
        return true;
    }
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "a" | "an"
            | "the"
            | "in"
            | "at"
            | "on"
            | "by"
            | "to"
            | "or"
            | "of"
            | "as"
            | "is"
            | "it"
            | "us"
            | "am"
            | "pm"
            | "st"
            | "pc"
            | "cc"
            | "cd"
            | "oz"
            | "ha"
            | "hp"
            | "ev"
    )
}

struct BareScanCtx<'a> {
    scanner: &'a UnitScanner,
    registry: &'a Registry,
    disambiguator: &'a dyn Disambiguator,
    doc_tokens: Option<&'a DocumentTokens>,
    strict_compound_delimiters: bool,
    allow_short_heading_symbol: bool,
}

fn resolve_bare_unit_at(
    full_text: &str,
    sub: &str,
    unit_start_b: usize,
    ctx: &BareScanCtx<'_>,
) -> Result<Option<BareUnit>, QuantulumError> {
    let mut scanned = ctx.scanner.scan_after_number_with_full_options(
        sub,
        0,
        0,
        &ctx.registry.units,
        ctx.strict_compound_delimiters,
        false,
    );
    let mut extra_prefix_bytes = 0usize;
    if scanned.parts.is_empty()
        && sub
            .get(..8)
            .is_some_and(|head| head.eq_ignore_ascii_case("degrees "))
    {
        // Support `"degrees Celsius"` / `"degrees Fahrenheit"` where `units.json` defines `"degree ..."`.
        let degree_sub = format!("degree {}", &sub[8..]);
        let retry = ctx.scanner.scan_after_number_with_full_options(
            &degree_sub,
            0,
            0,
            &ctx.registry.units,
            ctx.strict_compound_delimiters,
            false,
        );
        if !retry.parts.is_empty() {
            scanned = retry;
            extra_prefix_bytes = 1; // `"degrees "` is 1 byte longer than `"degree "`
        }
    }
    if scanned.parts.is_empty() {
        return Ok(None);
    }

    let end_b = unit_start_b + scanned.end_byte + extra_prefix_bytes;
    if end_b > full_text.len() || end_b <= unit_start_b {
        return Ok(None);
    }
    // Reject trailing word-character attachment (e.g. `"in metersx"`).
    if let Some(next_ch) = full_text[end_b..].chars().next() {
        if next_ch.is_alphanumeric() || next_ch == '_' {
            return Ok(None);
        }
    }

    let surface = full_text[unit_start_b..end_b].trim_end_matches('.');
    let adj_end_b = unit_start_b + surface.len();
    if surface.is_empty()
        || is_bare_ambiguous_short_surface(surface, ctx.allow_short_heading_symbol)
    {
        return Ok(None);
    }

    let span = (
        byte_to_char_offset(full_text, unit_start_b),
        byte_to_char_offset(full_text, adj_end_b),
    );
    let candidate_units: Vec<std::sync::Arc<Unit>> =
        if scanned.parts.len() == 1 && scanned.parts[0].power == 1 {
            scanned.parts[0].candidates.clone()
        } else {
            let mut dims = Vec::with_capacity(scanned.parts.len());
            for p in &scanned.parts {
                let Some(first) = p.candidates.first() else {
                    return Ok(None);
                };
                dims.push(crate::Dimension {
                    base: first.name.clone(),
                    power: p.power,
                    surface: Some(p.unit_surface.clone()),
                });
            }
            reconcile_unit_from_dimensions(&dims, ctx.registry)?.units
        };
    if candidate_units.is_empty() {
        return Ok(None);
    }

    let chosen_idx = if candidate_units.len() == 1 {
        0
    } else if let Some(dt) = ctx.doc_tokens {
        let win = dt.window_words(Some(span));
        ctx.disambiguator.choose_unit_windowed(
            surface,
            full_text,
            &candidate_units,
            Some(span),
            &win,
        )
    } else {
        ctx.disambiguator
            .choose_unit(surface, full_text, &candidate_units, Some(span))
    };
    let unit = (**candidate_units
        .get(chosen_idx)
        .unwrap_or(&candidate_units[0]))
    .clone();
    if unit.name == "unknown" || unit.name == "dimensionless" {
        return Ok(None);
    }
    Ok(Some(BareUnit {
        unit,
        surface: surface.to_string(),
        span,
    }))
}

pub(crate) fn extract_bare_units_for_lang(
    text: &str,
    quantities: &[AnnotatedQuantity],
    scanner: &UnitScanner,
    registry: &Registry,
    disambiguator: &dyn Disambiguator,
    strict_compound_delimiters: bool,
    lang: &str,
) -> Result<Vec<BareUnit>, QuantulumError> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    let bare_ctx_re = if is_es {
        &*BARE_CONTEXT_RE_ES
    } else if is_ru {
        &*BARE_CONTEXT_RE_RU
    } else {
        &*BARE_CONTEXT_RE
    };
    let bare_heading_re = if is_es {
        &*BARE_HEADING_PAREN_RE_ES
    } else if is_ru {
        &*BARE_HEADING_PAREN_RE_RU
    } else {
        &*BARE_HEADING_PAREN_RE
    };
    let mut out: Vec<BareUnit> = Vec::new();
    let mut dt: Option<DocumentTokens> = None;

    for m in bare_ctx_re.find_iter(text) {
        let unit_start_b = m.end();
        let sub = &text[unit_start_b..];
        if dt.is_none() {
            dt = Some(DocumentTokens::new(text));
        }
        let ctx = BareScanCtx {
            scanner,
            registry,
            disambiguator,
            doc_tokens: dt.as_ref(),
            strict_compound_delimiters,
            allow_short_heading_symbol: false,
        };
        if let Some(bu) = resolve_bare_unit_at(text, sub, unit_start_b, &ctx)? {
            if !overlaps_bare_quantities(bu.span, quantities)
                && !out.iter().any(|b| spans_overlap(b.span, bu.span))
            {
                out.push(bu);
            }
        }
    }

    // Parenthesized explicit compound unit notation such as `"intake (g/day)"`.
    for caps in BARE_PAREN_RE.captures_iter(text) {
        let Some(inner) = caps.get(1) else {
            continue;
        };
        let inner_str = inner.as_str().trim();
        if !(inner_str.contains('/')
            || inner_str.contains('·')
            || inner_str.contains('*')
            || inner_str.contains('^')
            || inner_str.contains('²')
            || inner_str.contains('³')
            || inner_str.to_ascii_lowercase().contains(" per ")
            || (is_es && inner_str.to_ascii_lowercase().contains(" por ")))
        {
            continue;
        }
        let unit_start_b =
            inner.start() + (inner.as_str().len() - inner.as_str().trim_start().len());
        if dt.is_none() {
            dt = Some(DocumentTokens::new(text));
        }
        let ctx = BareScanCtx {
            scanner,
            registry,
            disambiguator,
            doc_tokens: dt.as_ref(),
            strict_compound_delimiters,
            allow_short_heading_symbol: false,
        };
        if let Some(bu) = resolve_bare_unit_at(text, inner_str, unit_start_b, &ctx)? {
            if bu.surface.len() == inner_str.len()
                && !overlaps_bare_quantities(bu.span, quantities)
                && !out.iter().any(|b| spans_overlap(b.span, bu.span))
            {
                out.push(bu);
            }
        }
    }

    // Measurement heading / table-label parenthesized units such as `"Temperature (°C)"`, `"Mass (kg)"`, `"Masa (kg)"`.
    for caps in bare_heading_re.captures_iter(text) {
        let Some(inner) = caps.get(1) else {
            continue;
        };
        let inner_str = inner.as_str().trim();
        let unit_start_b =
            inner.start() + (inner.as_str().len() - inner.as_str().trim_start().len());
        if dt.is_none() {
            dt = Some(DocumentTokens::new(text));
        }
        let ctx = BareScanCtx {
            scanner,
            registry,
            disambiguator,
            doc_tokens: dt.as_ref(),
            strict_compound_delimiters,
            allow_short_heading_symbol: true,
        };
        if let Some(bu) = resolve_bare_unit_at(text, inner_str, unit_start_b, &ctx)? {
            if bu.surface.len() == inner_str.len()
                && !overlaps_bare_quantities(bu.span, quantities)
                && !out.iter().any(|b| spans_overlap(b.span, bu.span))
            {
                out.push(bu);
            }
        }
    }

    out.sort_by_key(|b| b.span);
    Ok(out)
}

fn canonical_preceding_temporal_unit(raw: &str, is_es: bool, is_ru: bool) -> String {
    let lower = raw.to_lowercase();
    if is_es {
        return match lower.as_str() {
            "segundo" => "second".to_string(),
            "minuto" => "minute".to_string(),
            "hora" => "hour".to_string(),
            "día" | "dia" => "day".to_string(),
            "semana" => "week".to_string(),
            "mes" => "month".to_string(),
            "año" | "ano" => "year".to_string(),
            "década" | "decada" => "decade".to_string(),
            "siglo" => "century".to_string(),
            _ => lower,
        };
    }
    if is_ru {
        return match lower.as_str() {
            "секунда" => "second".to_string(),
            "минута" => "minute".to_string(),
            "час" => "hour".to_string(),
            "день" => "day".to_string(),
            "неделя" => "week".to_string(),
            "месяц" => "month".to_string(),
            "год" => "year".to_string(),
            "десятилетие" => "decade".to_string(),
            "век" => "century".to_string(),
            _ => lower,
        };
    }
    lower
}

pub(crate) fn extract_preceding_units_for_lang(
    text: &str,
    quantities: &[AnnotatedQuantity],
    scanner: &UnitScanner,
    registry: &Registry,
    strict_compound_delimiters: bool,
    lang: &str,
) -> Vec<PrecedingUnit> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    let temp_re = if is_es {
        &*PRECEDING_TEMPORAL_RE_ES
    } else if is_ru {
        &*PRECEDING_TEMPORAL_RE_RU
    } else {
        &*PRECEDING_TEMPORAL_RE
    };
    let mut out = Vec::new();
    for caps in temp_re.captures_iter(text) {
        let (Some(full), Some(u_m), Some(n_m)) = (caps.get(0), caps.name("unit"), caps.name("num"))
        else {
            continue;
        };

        // Reject identifier-style prefixes (`ID-day 5`, `foo_day 5`).
        if let Some(prev_ch) = text[..full.start()].chars().next_back() {
            if prev_ch == '-' || prev_ch == '_' {
                continue;
            }
        }
        // Reject serial numbers, calendar dates (`day 5/12/2024`, `month 6, 2024`), or codes (`day 5A`).
        let after = &text[full.end()..];
        if let Some(next_ch) = after.chars().next() {
            if matches!(next_ch, '-' | '_' | '/') || next_ch.is_alphanumeric() {
                continue;
            }
        }
        let after_trim = after.trim_start_matches([' ', '\t']);
        if let Some(rest) = after_trim.strip_prefix(',') {
            let rest_trim = rest.trim_start_matches([' ', '\t']);
            if rest_trim.len() >= 4 && rest_trim[..4].chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
        }
        // Reject if followed by a recognized physical unit (e.g., `"day 5 metres"`).
        if after.starts_with([' ', '\t']) && !after_trim.is_empty() {
            let next_scan = scanner.scan_after_number_with_full_options(
                after,
                0,
                0,
                &registry.units,
                strict_compound_delimiters,
                false,
            );
            if !next_scan.parts.is_empty() {
                continue;
            }
        }

        let span = (
            byte_to_char_offset(text, full.start()),
            byte_to_char_offset(text, full.end()),
        );
        // Skip if any non-dimensionless quantity overlaps this span.
        if quantities.iter().any(|aq| {
            aq.quantity.unit.name != "dimensionless"
                && aq.quantity.span.is_some_and(|qs| spans_overlap(span, qs))
        }) {
            continue;
        }

        let Ok(index) = n_m.as_str().parse::<f64>() else {
            continue;
        };
        if !index.is_finite() {
            continue;
        }

        let unit_canon = canonical_preceding_temporal_unit(u_m.as_str(), is_es, is_ru);
        let Some(unit) = registry.units.get(&unit_canon).map(|u| (**u).clone()) else {
            continue;
        };

        out.push(PrecedingUnit {
            unit,
            index,
            kind: PrecedingUnitKind::TemporalIndex,
            unit_surface: u_m.as_str().to_string(),
            number_surface: n_m.as_str().to_string(),
            surface: full.as_str().to_string(),
            span,
        });
    }
    out
}

fn is_non_entity_word(w: &str) -> bool {
    matches!(
        w,
        "is" | "are"
            | "was"
            | "were"
            | "has"
            | "have"
            | "had"
            | "does"
            | "did"
            | "goes"
            | "makes"
            | "takes"
            | "gives"
            | "comes"
            | "sees"
            | "knows"
            | "gets"
            | "uses"
            | "finds"
            | "tells"
            | "asks"
            | "works"
            | "seems"
            | "feels"
            | "tries"
            | "leaves"
            | "calls"
            | "needs"
            | "wants"
            | "means"
            | "keeps"
            | "lets"
            | "begins"
            | "helps"
            | "shows"
            | "hears"
            | "plays"
            | "runs"
            | "moves"
            | "lives"
            | "believes"
            | "brings"
            | "happens"
            | "writes"
            | "sits"
            | "stands"
            | "loses"
            | "pays"
            | "meets"
            | "includes"
            | "continues"
            | "sets"
            | "learns"
            | "changes"
            | "leads"
            | "understands"
            | "watches"
            | "follows"
            | "stops"
            | "creates"
            | "speaks"
            | "reads"
            | "allows"
            | "adds"
            | "spends"
            | "grows"
            | "opens"
            | "walks"
            | "wins"
            | "offers"
            | "remembers"
            | "loves"
            | "considers"
            | "appears"
            | "buys"
            | "waits"
            | "serves"
            | "dies"
            | "sends"
            | "expects"
            | "builds"
            | "stays"
            | "falls"
            | "cuts"
            | "reaches"
            | "kills"
            | "remains"
            | "times"
            | "plus"
            | "minus"
            | "versus"
            | "always"
            | "sometimes"
            | "perhaps"
            | "besides"
            | "towards"
            | "across"
            | "among"
            | "around"
            | "through"
            | "during"
            | "without"
            | "this"
            | "that"
            | "these"
            | "those"
            | "his"
            | "hers"
            | "its"
            | "ours"
            | "yours"
            | "theirs"
            | "yes"
            | "thus"
            | "less"
            | "more"
            | "most"
            | "least"
            | "unless"
            | "excess"
            | "access"
            | "success"
            | "process"
            | "progress"
            | "address"
            | "express"
            | "impress"
            | "assess"
            | "possess"
            | "discuss"
            | "focus"
            | "status"
            | "bonus"
            | "campus"
            | "virus"
            | "genus"
            | "radius"
            | "basis"
            | "crisis"
            | "thesis"
            | "axis"
            | "analysis"
            | "diagnosis"
            | "synthesis"
            | "hypothesis"
            | "emphasis"
            | "oasis"
            | "parenthesis"
    )
}

fn is_irregular_countable_plural(w: &str) -> bool {
    matches!(
        w,
        "people"
            | "men"
            | "women"
            | "children"
            | "teeth"
            | "mice"
            | "geese"
            | "oxen"
            | "sheep"
            | "deer"
            | "fish"
            | "species"
            | "aircraft"
    )
}

fn is_curated_singular_countable(w: &str) -> bool {
    matches!(
        w,
        "car"
            | "book"
            | "computer"
            | "person"
            | "apple"
            | "machine"
            | "item"
            | "object"
            | "device"
            | "server"
            | "node"
            | "user"
            | "student"
            | "patient"
            | "employee"
            | "worker"
            | "customer"
            | "client"
            | "house"
            | "building"
            | "tree"
            | "dog"
            | "cat"
            | "bird"
            | "box"
            | "chair"
            | "table"
            | "room"
            | "page"
            | "file"
    )
}

fn is_non_modifier_word(w: &str) -> bool {
    w.ends_with("ly")
        || is_non_entity_word(w)
        || matches!(
            w,
            "the"
                | "a"
                | "an"
                | "and"
                | "or"
                | "but"
                | "not"
                | "of"
                | "in"
                | "on"
                | "at"
                | "to"
                | "for"
                | "with"
                | "from"
                | "by"
                | "into"
                | "onto"
                | "over"
                | "under"
                | "between"
                | "after"
                | "before"
                | "about"
                | "against"
                | "went"
                | "came"
                | "made"
                | "took"
                | "gave"
                | "will"
                | "would"
                | "could"
                | "should"
                | "can"
                | "may"
                | "might"
                | "must"
                | "also"
                | "only"
                | "even"
                | "just"
                | "still"
                | "never"
                | "often"
                | "soon"
                | "already"
                | "very"
                | "quite"
                | "rather"
                | "almost"
                | "them"
                | "they"
                | "we"
                | "you"
                | "he"
                | "she"
                | "it"
        )
}

fn is_non_entity_word_es(w: &str) -> bool {
    matches!(
        w,
        "de" | "del"
            | "la"
            | "el"
            | "los"
            | "las"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "y"
            | "o"
            | "en"
            | "por"
            | "para"
            | "con"
            | "sin"
            | "que"
            | "es"
            | "son"
            | "fue"
            | "han"
            | "más"
            | "menos"
            | "muy"
            | "veces"
    )
}

fn is_non_entity_word_ru(w: &str) -> bool {
    matches!(
        w,
        "и" | "в"
            | "на"
            | "с"
            | "по"
            | "за"
            | "от"
            | "до"
            | "из"
            | "у"
            | "к"
            | "о"
            | "об"
            | "для"
            | "без"
            | "при"
            | "под"
            | "над"
            | "или"
            | "но"
            | "а"
            | "что"
            | "как"
            | "это"
            | "были"
            | "было"
            | "есть"
            | "раз"
            | "раза"
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_counted_entities_for_lang(
    text: &str,
    quantities: &[AnnotatedQuantity],
    registry: &Registry,
    preceding_units: &[PrecedingUnit],
    bare_units: &[BareUnit],
    equivalent_ranges: &[EquivalentRange],
    geometric_dimensions: &[GeometricDimension],
    lang: &str,
) -> Vec<CountedEntity> {
    let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
    let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
    let mut out = Vec::new();
    for aq in quantities {
        let q = &aq.quantity;
        if q.unit.name != "dimensionless" || q.uncertainty.is_some() || !q.value.is_finite() {
            continue;
        }
        let Some(q_span) = q.span else {
            continue;
        };
        if preceding_units
            .iter()
            .any(|p| spans_overlap(q_span, p.span))
            || bare_units.iter().any(|b| spans_overlap(q_span, b.span))
            || equivalent_ranges
                .iter()
                .any(|e| spans_overlap(q_span, e.span))
            || geometric_dimensions
                .iter()
                .any(|g| spans_overlap(q_span, g.span))
        {
            continue;
        }

        let Some(q_end_b) = crate::span::char_span_to_byte_span(text, q_span)
            .ok()
            .map(|(_, e)| e)
        else {
            continue;
        };
        let rest = &text[q_end_b..];
        let ws_len = rest
            .char_indices()
            .take_while(|&(_, c)| c == ' ' || c == '\t')
            .last()
            .map_or(0, |(idx, c)| idx + c.len_utf8());
        if ws_len == 0 {
            continue;
        }

        // Collect up to 3 lowercase words (modifiers + head noun).
        let mut words: Vec<(&str, usize, usize)> = Vec::with_capacity(3);
        let mut cursor = ws_len;
        while words.len() < 3 && cursor < rest.len() {
            let sub = &rest[cursor..];
            let w_end = sub
                .char_indices()
                .take_while(|&(_, c)| {
                    if is_es || is_ru {
                        c.is_lowercase()
                    } else {
                        c.is_ascii_lowercase()
                    }
                })
                .last()
                .map_or(0, |(idx, c)| idx + c.len_utf8());
            if !(2..=32).contains(&w_end) {
                break;
            }
            if let Some(next_ch) = sub[w_end..].chars().next() {
                if next_ch.is_alphanumeric() || matches!(next_ch, '_' | '-' | '/') {
                    break;
                }
            }
            let word = &sub[..w_end];
            // Stop before a registered unit or non-modifier stopword.
            if UnitScanner::lookup_candidates(&registry.units, word)
                .into_iter()
                .any(|u| u.name != "unknown" && u.name != "dimensionless")
            {
                break;
            }
            words.push((word, cursor, cursor + w_end));
            let after_w = &sub[w_end..];
            let next_ws = after_w
                .char_indices()
                .take_while(|&(_, c)| c == ' ' || c == '\t')
                .last()
                .map_or(0, |(idx, c)| idx + c.len_utf8());
            if next_ws == 0 {
                break;
            }
            cursor += w_end + next_ws;
        }
        if words.is_empty() {
            continue;
        }

        let is_singular_one = (q.value - 1.0).abs() < 1e-12;
        let is_valid_head = |w: &str| -> bool {
            if is_es {
                if is_non_entity_word_es(w) {
                    return false;
                }
                if is_singular_one {
                    w.chars().count() >= 3
                } else {
                    w.chars().count() >= 3 && w.ends_with('s') && !w.ends_with("ss")
                }
            } else if is_ru {
                if is_non_entity_word_ru(w) || w.chars().count() < 3 {
                    return false;
                }
                // Russian countable nouns in nominative/genitive plural/paucal commonly end in
                // а/я/ы/и/о/е/ов/ев/ей or consonant (e.g. книг, человек, автомобилей, машин, яблок)
                !w.ends_with("ть") && !w.ends_with("ться")
            } else {
                if is_non_entity_word(w) {
                    return false;
                }
                if is_singular_one {
                    is_curated_singular_countable(w)
                } else {
                    is_irregular_countable_plural(w)
                        || (w.len() >= 3
                            && w.ends_with('s')
                            && !w.ends_with("ss")
                            && !w.ends_with("us")
                            && !w.ends_with("is")
                            && !w.ends_with("ous")
                            && !w.ends_with("ics")
                            && !w.ends_with("ness")
                            && !w.ends_with("less")
                            && !w.ends_with("ings"))
                }
            }
        };

        // Pick the longest valid noun phrase (1..=3 words).
        // In Spanish, adjectives are commonly post-nominal ("50 coches eléctricos", "12 libros grandes"),
        // so we also match `[head, post_mod...]` when `words[0]` is a valid countable head.
        let mut matched_end_b = None;
        if is_es && is_valid_head(words[0].0) {
            for take_n in (1..=words.len()).rev() {
                let post_ok = words[1..take_n]
                    .iter()
                    .all(|&(m, _, _)| !is_non_entity_word_es(m) && m.chars().count() <= 24);
                if post_ok {
                    matched_end_b = Some(words[take_n - 1].2);
                    break;
                }
            }
        }
        if matched_end_b.is_none() {
            for take_n in (1..=words.len()).rev() {
                let (head, _, head_end) = words[take_n - 1];
                if !is_valid_head(head) {
                    continue;
                }
                let modifiers_ok = words[..take_n - 1].iter().all(|&(m, _, _)| {
                    if is_es {
                        !is_non_entity_word_es(m) && m.chars().count() <= 24
                    } else if is_ru {
                        !is_non_entity_word_ru(m) && m.chars().count() <= 24
                    } else {
                        !is_non_modifier_word(m) && m.len() <= 24
                    }
                });
                if modifiers_ok {
                    matched_end_b = Some(head_end);
                    break;
                }
            }
        }
        let Some(phrase_rel_end) = matched_end_b else {
            continue;
        };

        let phrase_start_b = q_end_b + words[0].1;
        let full_end_b = q_end_b + phrase_rel_end;
        let noun_phrase = &text[phrase_start_b..full_end_b];
        let full_span = (q_span.0, byte_to_char_offset(text, full_end_b));
        if let Some(surface) = slice_chars(text, full_span) {
            out.push(CountedEntity {
                value: q.value,
                noun: noun_phrase.to_string(),
                surface: surface.to_string(),
                span: full_span,
            });
        }
    }
    out
}
