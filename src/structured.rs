//! Opt-in structured extraction for interleaved equivalent ranges (`GH #207`),
//! vague lexical quantities (`GH #205`), and multi-axis geometric dimensions (`GH #158`).

use std::sync::LazyLock;

use regex::Regex;

use crate::convert::{UnitFamily, are_approximately_equivalent, unit_family_factor};
use crate::entity::Entity;
use crate::error::QuantulumError;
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

/// Combined result of opt-in structured extraction (`QuantulumParser::parse_structured`).
#[derive(Debug, Clone, PartialEq)]
pub struct StructuredExtraction {
    pub quantities: Vec<AnnotatedQuantity>,
    pub equivalent_ranges: Vec<EquivalentRange>,
    pub vague_quantities: Vec<VagueQuantity>,
    pub geometric_dimensions: Vec<GeometricDimension>,
}

static VAGUE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?P<expr>(?:(?:a\s+)?(?:couple|few)|several)\s+(?:of\s+)?(?:dozen|hundred|thousand|million|billion)?|(?:dozens|hundreds|thousands|millions|billions)\s+of)\s*(?P<tail>[a-zA-Z][a-zA-Z\-]*)\b",
    )
    .expect("VAGUE_RE valid")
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

fn is_range_connector(s: &str) -> bool {
    let t = s.trim();
    t.eq_ignore_ascii_case("to")
        || t.eq_ignore_ascii_case("through")
        || t.eq_ignore_ascii_case("until")
        || matches!(t, "-" | "–" | "—")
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

pub(crate) fn extract_equivalent_ranges(
    text: &str,
    quantities: &[AnnotatedQuantity],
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
                .is_some_and(is_range_connector);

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

pub(crate) fn extract_vague_quantities(text: &str, registry: &Registry) -> Vec<VagueQuantity> {
    let mut out = Vec::new();
    let dimless = registry
        .units
        .get("dimensionless")
        .map(|u| (**u).clone())
        .unwrap_or_else(|| Unit::new("dimensionless", Entity::new("dimensionless", vec![], None)));

    for caps in VAGUE_RE.captures_iter(text) {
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

        let last_scale = tokens.last().and_then(|w| vague_scale_multiplier(w));
        let is_couple = tokens.iter().any(|w| w.eq_ignore_ascii_case("couple"));
        let precision = if is_couple || tokens.iter().any(|w| w.eq_ignore_ascii_case("few")) {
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

fn is_geometric_separator(between: &str) -> bool {
    let t = between.trim();
    t == "×"
        || t.eq_ignore_ascii_case("x")
        || t == "*"
        || (between.contains(' ') && t.eq_ignore_ascii_case("by"))
}

fn is_length_unit(u: &Unit) -> bool {
    unit_family_factor(&u.name).is_some_and(|(fam, _)| fam == UnitFamily::Length)
        || u.entity.name == "length"
}

pub(crate) fn extract_geometric_dimensions(
    text: &str,
    quantities: &[AnnotatedQuantity],
    registry: &Registry,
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
            if !is_geometric_separator(between) {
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
