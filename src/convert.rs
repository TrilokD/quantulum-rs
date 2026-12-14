//! Auditable, exact unit conversion-factor tables for compatible unit families.
//!
//! Designed for Stage 26.1 compound measurement aggregation (`GH #134`, `PR #280`)
//! and extensible for future Stage 27.2 unit-conversion APIs.
//!
//! Sources:
//! - BIPM SI Brochure (9th ed.): exact SI decimal factors (`km`, `m`, `cm`, `mm`, `kg`, `g`, etc.)
//! - 1959 International Yard and Pound Agreement: `1 inch = 0.0254 m`, `1 foot = 0.3048 m`,
//!   `1 yard = 0.9144 m`, `1 mile = 1609.344 m`, `1 lb = 0.45359237 kg`, `1 oz = 28.349523125 g`
//! - Exact calendar month ratios (`1 year = 12 months`); calendar years and months are kept
//!   strictly separate from fixed-second durations (`hour`, `minute`, `second`).

/// Supported unit family for exact compatible aggregation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UnitFamily {
    Length,
    Duration,
    Calendar,
    Mass,
}

/// Exact scale factor `(family, factor_in_family_base)` for a canonical unit name.
#[must_use]
pub(crate) fn unit_family_factor(unit_name: &str) -> Option<(UnitFamily, f64)> {
    match unit_name {
        // Length (base: metre = 1.0)
        "nautical mile" => Some((UnitFamily::Length, 1852.0)),
        "mile" => Some((UnitFamily::Length, 1609.344)),
        "kilometre" => Some((UnitFamily::Length, 1000.0)),
        "hectometre" => Some((UnitFamily::Length, 100.0)),
        "decametre" => Some((UnitFamily::Length, 10.0)),
        "metre" => Some((UnitFamily::Length, 1.0)),
        "yard" => Some((UnitFamily::Length, 0.9144)),
        "foot" => Some((UnitFamily::Length, 0.3048)),
        "decimetre" => Some((UnitFamily::Length, 0.1)),
        "inch" => Some((UnitFamily::Length, 0.0254)),
        "centimetre" => Some((UnitFamily::Length, 0.01)),
        "millimetre" => Some((UnitFamily::Length, 0.001)),
        "micrometre" => Some((UnitFamily::Length, 1e-6)),
        "nanometre" => Some((UnitFamily::Length, 1e-9)),

        // Duration (base: second = 1.0; excludes calendar months/years)
        "week" => Some((UnitFamily::Duration, 604_800.0)),
        "day" => Some((UnitFamily::Duration, 86_400.0)),
        "hour" => Some((UnitFamily::Duration, 3600.0)),
        "minute" => Some((UnitFamily::Duration, 60.0)),
        "second" => Some((UnitFamily::Duration, 1.0)),
        "millisecond" => Some((UnitFamily::Duration, 1e-3)),
        "microsecond" => Some((UnitFamily::Duration, 1e-6)),
        "nanosecond" => Some((UnitFamily::Duration, 1e-9)),

        // Calendar (base: month = 1.0)
        "millennium" => Some((UnitFamily::Calendar, 12_000.0)),
        "century" => Some((UnitFamily::Calendar, 1200.0)),
        "decade" => Some((UnitFamily::Calendar, 120.0)),
        "year" => Some((UnitFamily::Calendar, 12.0)),
        "month" => Some((UnitFamily::Calendar, 1.0)),

        // Mass (base: gram = 1.0)
        "long ton" => Some((UnitFamily::Mass, 1_016_046.908_8)),
        "tonne" => Some((UnitFamily::Mass, 1_000_000.0)),
        "short ton" => Some((UnitFamily::Mass, 907_184.74)),
        "kilogram" => Some((UnitFamily::Mass, 1000.0)),
        "pound-mass" => Some((UnitFamily::Mass, 453.59237)),
        "hectogram" => Some((UnitFamily::Mass, 100.0)),
        "ounce" => Some((UnitFamily::Mass, 28.349523125)),
        "gram" => Some((UnitFamily::Mass, 1.0)),
        "milligram" => Some((UnitFamily::Mass, 1e-3)),
        "microgram" => Some((UnitFamily::Mass, 1e-6)),

        _ => None,
    }
}

/// Converts `value` from `from_factor` to `to_factor` within the same [`UnitFamily`],
/// returning `None` if the result is non-finite.
#[must_use]
pub(crate) fn convert_within_family(value: f64, from_factor: f64, to_factor: f64) -> Option<f64> {
    if !value.is_finite() || !from_factor.is_finite() || !to_factor.is_finite() || to_factor <= 0.0
    {
        return None;
    }
    let ratio = from_factor / to_factor;
    let out = value * ratio;
    out.is_finite().then_some(out)
}
