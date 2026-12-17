//! Native, registry-aware unit conversion engine (`GH #133`, `GH #3`).
//!
//! Unifies:
//! - Stage 26.1 compound measurement aggregation (`UnitFamily`, exact scale factors)
//! - Stage 26.2 interleaved equivalent-unit range comparison (`are_approximately_equivalent`)
//! - Stage 27.2 linear, affine temperature, temperature-difference, compound, SI/IEC prefixed,
//!   and rational-exponent conversions (`UnitConverter`, `convert_value`, `convert_quantity`).
//!
//! # Authoritative Factor Provenance
//! - **BIPM SI Brochure (9th ed., 2019 / 2022 CGPM Res. 3)**: SI base units, coherent derived units,
//!   and all 24 SI prefixes (`Q` 10^30 .. `q` 10^-30).
//! - **IEC 80000-13:2025**: Binary prefixes (`Ki` 2^10 .. `Qi` 2^100) for digital information.
//! - **1959 International Yard and Pound Agreement**: `1 in = 0.0254 m`, `1 ft = 0.3048 m`,
//!   `1 yd = 0.9144 m`, `1 mi = 1609.344 m`, `1 lb = 0.45359237 kg`, `1 oz = 28.349523125 g`.
//! - **NIST SP 811 / CODATA 2018–2022 / IAU 2012**: `1 cal_th = 4.184 J`, `1 BTU_IT = 1055.05585262 J`,
//!   `1 atm = 101325 Pa`, `1 eV = 1.602176634e-19 J`, `1 au = 149597870700 m`.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, LazyLock, OnceLock};

use thiserror::Error;

use crate::dimension::{Dimension, RationalPower};
use crate::measurement::reconcile_unit_from_dimensions;
use crate::quantity::Quantity;
use crate::registry::{BINARY_PREFIXES, Registry, SI_PREFIXES};
use crate::unit::Unit;
use crate::unit_scanner::UnitScanner;

const MAX_CONVERSION_DEPTH: usize = 4;

/// Typed errors returned by the native unit conversion engine.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ConversionError {
    /// Input value is `NaN` or infinite.
    #[error("non-finite conversion input value: {value}")]
    NonFiniteValue { value: f64 },

    /// Input uncertainty is `NaN`, negative, or infinite.
    #[error("invalid uncertainty magnitude: {value}")]
    InvalidUncertainty { value: f64 },

    /// Conversion produced a non-finite (`NaN` or infinite) result.
    #[error("conversion overflowed or produced a non-finite result")]
    NonFiniteResult,

    /// Unit name or expression could not be resolved in the active registry.
    #[error("unknown unit: '{name}'")]
    UnknownUnit { name: String },

    /// Unit is recognized in the registry but cannot be converted safely (e.g. currency,
    /// logarithmic scale, ambiguous gallon/ton, or unmapped custom unit).
    #[error("unit '{name}' is not supported for conversion: {reason}")]
    UnsupportedUnit { name: String, reason: &'static str },

    /// Custom unit overrides a standard name with incompatible entity or dimensions.
    #[error("custom unit '{name}' has incompatible definition for built-in conversion")]
    IncompatibleCustomUnit { name: String },

    /// Source and target units are dimensionally or semantically incompatible.
    #[error("cannot convert incompatible units '{from}' -> '{to}'")]
    IncompatibleDimensions { from: String, to: String },

    /// Absolute temperature is below physical absolute zero (`0 K`).
    #[error("temperature {value} {unit} is below absolute zero")]
    BelowAbsoluteZero { value: f64, unit: String },

    /// Affine offset temperature unit cannot appear inside a compound expression.
    #[error("affine temperature unit '{unit}' cannot be used in compound conversion")]
    AffineInCompound { unit: String },
}

/// Supported unit family for Stage 26.1 compatible aggregation and Stage 26.2 length checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UnitFamily {
    Length,
    Duration,
    Calendar,
    Mass,
}

/// Canonical semantic base dimensions (distinct from raw `Entity` names so that
/// e.g. `Calendar` vs `Duration`, `Angle` vs `Dimensionless`, `Information` vs `Dimensionless`
/// are never conflated).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(usize)]
enum SemanticBase {
    Length = 0,
    Mass = 1,
    Duration = 2,
    Calendar = 3,
    Current = 4,
    Information = 5,
    Angle = 6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DimSig([RationalPower; 7]);

impl DimSig {
    const ZERO: Self = Self([RationalPower::ZERO; 7]);

    #[inline]
    fn set(&mut self, base: SemanticBase, power: RationalPower) {
        self.0[base as usize] = power;
    }

    fn single_non_zero(self) -> Option<(SemanticBase, RationalPower)> {
        const BASES: [SemanticBase; 7] = [
            SemanticBase::Length,
            SemanticBase::Mass,
            SemanticBase::Duration,
            SemanticBase::Calendar,
            SemanticBase::Current,
            SemanticBase::Information,
            SemanticBase::Angle,
        ];
        let mut found = None;
        for (i, p) in self.0.iter().enumerate() {
            if !p.is_zero() {
                if found.is_some() {
                    return None;
                }
                found = Some((BASES[i], *p));
            }
        }
        found
    }
}

#[derive(Debug, Clone)]
enum ResolvedUnitKind {
    Linear { sig: DimSig, scale: f64 },
    Temperature(TempScale),
}

#[derive(Debug, Clone, Copy)]
enum TempScale {
    Kelvin,
    Celsius,
    Fahrenheit,
    Rankine,
}

impl TempScale {
    fn from_unit_name(name: &str) -> Option<Self> {
        match name {
            "kelvin" => Some(Self::Kelvin),
            "degree Celsius" => Some(Self::Celsius),
            "degree fahrenheit" => Some(Self::Fahrenheit),
            "degree rankine" => Some(Self::Rankine),
            _ => None,
        }
    }

    fn scale_to_kelvin(self) -> f64 {
        match self {
            Self::Kelvin | Self::Celsius => 1.0,
            Self::Fahrenheit | Self::Rankine => 5.0 / 9.0,
        }
    }

    fn to_kelvin(self, value: f64, unit_name: &str) -> Result<f64, ConversionError> {
        let k = match self {
            Self::Kelvin => value,
            Self::Celsius => value + 273.15,
            Self::Fahrenheit => (value - 32.0) * (5.0 / 9.0) + 273.15,
            Self::Rankine => value * (5.0 / 9.0),
        };
        if !k.is_finite() {
            return Err(ConversionError::NonFiniteResult);
        }
        if k < -1e-12 {
            return Err(ConversionError::BelowAbsoluteZero {
                value,
                unit: unit_name.to_string(),
            });
        }
        Ok(k.max(0.0))
    }

    fn kelvin_to_scale(self, kelvin: f64) -> Result<f64, ConversionError> {
        let out = match self {
            Self::Kelvin => kelvin,
            Self::Celsius => kelvin - 273.15,
            Self::Fahrenheit => (kelvin - 273.15) * (9.0 / 5.0) + 32.0,
            Self::Rankine => kelvin * (9.0 / 5.0),
        };
        if !out.is_finite() {
            return Err(ConversionError::NonFiniteResult);
        }
        Ok(out)
    }
}

fn si_prefix_factor(prefix_name: &str) -> Option<f64> {
    match prefix_name {
        "quetta" => Some(1e30),
        "ronna" => Some(1e27),
        "yotta" => Some(1e24),
        "zetta" => Some(1e21),
        "exa" => Some(1e18),
        "peta" => Some(1e15),
        "tera" => Some(1e12),
        "giga" => Some(1e9),
        "mega" => Some(1e6),
        "kilo" => Some(1e3),
        "hecto" => Some(1e2),
        "deca" => Some(1e1),
        "deci" => Some(1e-1),
        "centi" => Some(1e-2),
        "milli" => Some(1e-3),
        "micro" => Some(1e-6),
        "nano" => Some(1e-9),
        "pico" => Some(1e-12),
        "femto" => Some(1e-15),
        "atto" => Some(1e-18),
        "zepto" => Some(1e-21),
        "yocto" => Some(1e-24),
        "ronto" => Some(1e-27),
        "quecto" => Some(1e-30),
        _ => None,
    }
}

fn binary_prefix_factor(prefix_name: &str) -> Option<f64> {
    match prefix_name {
        "kibi" => Some(1024.0),
        "mebi" | "mibi" => Some(1024.0_f64.powi(2)),
        "gibi" => Some(1024.0_f64.powi(3)),
        "tebi" => Some(1024.0_f64.powi(4)),
        "pebi" => Some(1024.0_f64.powi(5)),
        "exbi" => Some(1024.0_f64.powi(6)),
        "zebi" => Some(1024.0_f64.powi(7)),
        "yobi" => Some(1024.0_f64.powi(8)),
        "robi" => Some(1024.0_f64.powi(9)),
        "quebi" => Some(1024.0_f64.powi(10)),
        _ => None,
    }
}

#[inline]
fn single_sig(base: SemanticBase, power: i64) -> DimSig {
    let mut m = DimSig::ZERO;
    m.set(base, RationalPower::from_int(power));
    m
}

#[inline]
fn mech_sig(mass: i64, len: i64, dur: i64) -> DimSig {
    let mut m = DimSig::ZERO;
    if mass != 0 {
        m.set(SemanticBase::Mass, RationalPower::from_int(mass));
    }
    if len != 0 {
        m.set(SemanticBase::Length, RationalPower::from_int(len));
    }
    if dur != 0 {
        m.set(SemanticBase::Duration, RationalPower::from_int(dur));
    }
    m
}

#[inline]
fn elec_sig(mass: i64, len: i64, dur: i64, curr: i64) -> DimSig {
    let mut m = mech_sig(mass, len, dur);
    if curr != 0 {
        m.set(SemanticBase::Current, RationalPower::from_int(curr));
    }
    m
}

/// Authoritative base unit definitions: `(expected_entity, semantic_sig, scale_to_si_base)`.
///
/// SI base units:
/// - `Length`: `metre` (`1.0`)
/// - `Mass`: `kilogram` (`1.0`)
/// - `Duration`: `second` (`1.0`)
/// - `Calendar`: `month` (`1.0`)
/// - `Current`: `ampere` (`1.0`)
/// - `Information`: `bit` (`1.0`)
/// - `Angle`: `radian` (`1.0`)
fn builtin_unit_spec(unit_name: &str) -> Option<(&'static str, DimSig, f64)> {
    use SemanticBase::*;
    let spec = match unit_name {
        // Length (SI base: metre = 1.0)
        "metre" => ("length", single_sig(Length, 1), 1.0),
        "ångström" => ("length", single_sig(Length, 1), 1e-10),
        "inch" => ("length", single_sig(Length, 1), 0.0254),
        "foot" => ("length", single_sig(Length, 1), 0.3048),
        "yard" => ("length", single_sig(Length, 1), 0.9144),
        "mile" => ("length", single_sig(Length, 1), 1609.344),
        "nautical mile" => ("length", single_sig(Length, 1), 1852.0),
        "furlong" => ("length", single_sig(Length, 1), 201.168),
        "fathom" => ("length", single_sig(Length, 1), 1.8288),
        "league" => ("length", single_sig(Length, 1), 4828.032),
        "twip" => ("length", single_sig(Length, 1), 0.0254 / 1440.0),
        "astronomical unit" => ("length", single_sig(Length, 1), 149_597_870_700.0),
        "light-year" => ("length", single_sig(Length, 1), 9_460_730_472_580_800.0),

        // Area (Length^2, base: m^2 = 1.0)
        "square metre" => ("area", single_sig(Length, 2), 1.0),
        "hectare" => ("area", single_sig(Length, 2), 10_000.0),
        "acre" => ("area", single_sig(Length, 2), 4_046.856_422_4),
        "square foot" => ("area", single_sig(Length, 2), 0.3048 * 0.3048),
        "square inch" => ("area", single_sig(Length, 2), 0.0254 * 0.0254),
        "square yard" => ("area", single_sig(Length, 2), 0.9144 * 0.9144),
        "square mile" => ("area", single_sig(Length, 2), 1609.344 * 1609.344),
        "square kilometre" => ("area", single_sig(Length, 2), 1e6),
        "circular mil" => (
            "area",
            single_sig(Length, 2),
            std::f64::consts::PI * (0.001_f64 * 0.0254 / 2.0).powi(2),
        ),

        // Volume (Length^3, base: m^3 = 1.0)
        "cubic metre" => ("volume", single_sig(Length, 3), 1.0),
        "litre" => ("volume", single_sig(Length, 3), 1e-3),
        "stere" => ("volume", single_sig(Length, 3), 1.0),
        "cubic foot" => ("volume", single_sig(Length, 3), 0.3048_f64.powi(3)),
        "cubic inch" => ("volume", single_sig(Length, 3), 0.0254_f64.powi(3)),
        "cubic yard" => ("volume", single_sig(Length, 3), 0.9144_f64.powi(3)),
        "cubic mile" => ("volume", single_sig(Length, 3), 1609.344_f64.powi(3)),
        "acre foot" => ("volume", single_sig(Length, 3), 4_046.856_422_4 * 0.3048),

        // Mass (SI base: kilogram = 1.0)
        "gram" => ("mass", single_sig(Mass, 1), 1e-3),
        "kilogram" => ("mass", single_sig(Mass, 1), 1.0),
        "tonne" => ("mass", single_sig(Mass, 1), 1000.0),
        "quintal" => ("mass", single_sig(Mass, 1), 100.0),
        "carat" => ("mass", single_sig(Mass, 1), 2e-4),
        "pound-mass" => ("mass", single_sig(Mass, 1), 0.45359237),
        "ounce" => ("mass", single_sig(Mass, 1), 0.45359237 / 16.0),
        "short ton" => ("mass", single_sig(Mass, 1), 907.18474),
        "long ton" => ("mass", single_sig(Mass, 1), 1_016.046_908_8),
        "quarter" => ("mass", single_sig(Mass, 1), 12.700_586_36),
        "atomic mass unit" => ("mass", single_sig(Mass, 1), 1.660_539_066_60e-27),
        "solar mass" => ("mass", single_sig(Mass, 1), 1.98847e30),
        "earth mass" => ("mass", single_sig(Mass, 1), 5.9722e24),

        // Fixed duration (SI base: second = 1.0)
        "second" => ("time", single_sig(Duration, 1), 1.0),
        "minute" => ("time", single_sig(Duration, 1), 60.0),
        "hour" => ("time", single_sig(Duration, 1), 3600.0),
        "day" => ("time", single_sig(Duration, 1), 86_400.0),
        "week" => ("time", single_sig(Duration, 1), 604_800.0),
        "fortnight" => ("time", single_sig(Duration, 1), 1_209_600.0),
        "shake" => ("time", single_sig(Duration, 1), 1e-8),

        // Calendar (base: month = 1.0; strictly separated from fixed durations)
        "month" => ("time", single_sig(Calendar, 1), 1.0),
        "year" => ("time", single_sig(Calendar, 1), 12.0),
        "lustrum" => ("time", single_sig(Calendar, 1), 60.0),
        "decade" => ("time", single_sig(Calendar, 1), 120.0),
        "century" => ("time", single_sig(Calendar, 1), 1200.0),
        "millennium" => ("time", single_sig(Calendar, 1), 12_000.0),

        // Speed (Length^1 Duration^-1)
        "metre per second" => ("speed", mech_sig(0, 1, -1), 1.0),
        "metre per hour" => ("speed", mech_sig(0, 1, -1), 1.0 / 3600.0),
        "kilometre per hour" => ("speed", mech_sig(0, 1, -1), 1000.0 / 3600.0),
        "foot per second" => ("speed", mech_sig(0, 1, -1), 0.3048),
        "inch per second" => ("speed", mech_sig(0, 1, -1), 0.0254),
        "mile per hour" => ("speed", mech_sig(0, 1, -1), 1609.344 / 3600.0),
        "knot" => ("speed", mech_sig(0, 1, -1), 1852.0 / 3600.0),
        "speed of light" => ("speed", mech_sig(0, 1, -1), 299_792_458.0),

        // Acceleration (Length^1 Duration^-2)
        "metre per square second" => ("acceleration", mech_sig(0, 1, -2), 1.0),
        "foot per square second" => ("acceleration", mech_sig(0, 1, -2), 0.3048),
        "gal" => ("acceleration", mech_sig(0, 1, -2), 0.01),

        // Force (Mass^1 Length^1 Duration^-2)
        "newton" => ("force", mech_sig(1, 1, -2), 1.0),
        "dyne" => ("force", mech_sig(1, 1, -2), 1e-5),
        "kilogram-force" => ("force", mech_sig(1, 1, -2), 9.80665),
        "gram-force" => ("force", mech_sig(1, 1, -2), 9.80665e-3),
        "pound-force" => ("force", mech_sig(1, 1, -2), 0.45359237 * 9.80665),
        "ounce-force" => ("force", mech_sig(1, 1, -2), 0.45359237 * 9.80665 / 16.0),
        "poundal" => ("force", mech_sig(1, 1, -2), 0.45359237 * 0.3048),
        "kip" => ("force", mech_sig(1, 1, -2), 453.59237 * 9.80665),
        "ton-force" => ("force", mech_sig(1, 1, -2), 907.18474 * 9.80665),

        // Energy & Work (Mass^1 Length^2 Duration^-2)
        "joule" => ("energy", mech_sig(1, 2, -2), 1.0),
        "erg" => ("energy", mech_sig(1, 2, -2), 1e-7),
        "watt second" => ("energy", mech_sig(1, 2, -2), 1.0),
        "kilowatt hour" => ("energy", mech_sig(1, 2, -2), 3_600_000.0),
        "electronvolt" => ("energy", mech_sig(1, 2, -2), 1.602_176_634e-19),
        "calorie" => ("energy", mech_sig(1, 2, -2), 4.184),
        "british thermal unit" => ("energy", mech_sig(1, 2, -2), 1_055.055_852_62),
        "mega british thermal unit" => ("energy", mech_sig(1, 2, -2), 1.055_055_852_62e9),
        "therm" => ("energy", mech_sig(1, 2, -2), 1.055_055_852_62e8),
        "quad" => ("energy", mech_sig(1, 2, -2), 1.055_055_852_62e18),
        "horsepower-hour" => ("energy", mech_sig(1, 2, -2), 745.699_871_582_270_2 * 3600.0),
        "hartree" => ("energy", mech_sig(1, 2, -2), 4.359_744_722_207_1e-18),
        "kiloton" => ("energy", mech_sig(1, 2, -2), 4.184e12),
        "megaton" => ("energy", mech_sig(1, 2, -2), 4.184e15),
        "gigaton" => ("energy", mech_sig(1, 2, -2), 4.184e18),
        "newton metre" => ("torque", mech_sig(1, 2, -2), 1.0),

        // Power (Mass^1 Length^2 Duration^-3)
        "watt" => ("power", mech_sig(1, 2, -3), 1.0),
        "volt-ampere" => ("power", mech_sig(1, 2, -3), 1.0),
        "horsepower" => ("power", mech_sig(1, 2, -3), 745.699_871_582_270_2),
        "ton of refrigeration" => ("power", mech_sig(1, 2, -3), 3_516.852_842_066_667),

        // Pressure (Mass^1 Length^-1 Duration^-2)
        "pascal" => ("pressure", mech_sig(1, -1, -2), 1.0),
        "bar" => ("pressure", mech_sig(1, -1, -2), 1e5),
        "barye" => ("pressure", mech_sig(1, -1, -2), 0.1),
        "standard atmosphere" => ("pressure", mech_sig(1, -1, -2), 101_325.0),
        "technical atmosphere" => ("pressure", mech_sig(1, -1, -2), 98_066.5),
        "torr" => ("pressure", mech_sig(1, -1, -2), 101_325.0 / 760.0),
        "millimeter of mercury" => ("pressure", mech_sig(1, -1, -2), 133.322_387_415),
        "inch of mercury" => ("pressure", mech_sig(1, -1, -2), 3_386.388_640_341),
        "centimeter of water" => ("pressure", mech_sig(1, -1, -2), 98.0665),
        "inch of water" => ("pressure", mech_sig(1, -1, -2), 249.08891),
        "pound per square inch" => (
            "pressure",
            mech_sig(1, -1, -2),
            (0.45359237 * 9.80665) / (0.0254 * 0.0254),
        ),

        // Frequency (Duration^-1)
        "hertz" => ("frequency", mech_sig(0, 0, -1), 1.0),
        "inverse second" => ("frequency", mech_sig(0, 0, -1), 1.0),

        // Electrical: Current, Charge, Voltage, Resistance
        "ampere" => ("current", single_sig(Current, 1), 1.0),
        "coulomb" => ("charge", elec_sig(0, 0, 1, 1), 1.0),
        "ampere-hour" => ("charge", elec_sig(0, 0, 1, 1), 3600.0),
        "faraday" => ("charge", elec_sig(0, 0, 1, 1), 96_485.332_123_310_01),
        "statcoulomb" => ("charge", elec_sig(0, 0, 1, 1), 1.0 / 2_997_924_580.0),
        "volt" => ("electric potential", elec_sig(1, 2, -3, -1), 1.0),
        "statvolt" => ("electric potential", elec_sig(1, 2, -3, -1), 299.792458),
        "ohm" => ("electrical resistance", elec_sig(1, 2, -3, -2), 1.0),
        "statohm" => (
            "electrical resistance",
            elec_sig(1, 2, -3, -2),
            8.987_551_787_368_176e11,
        ),

        // Digital information & storage (base: bit = 1.0)
        "bit" => ("data storage", single_sig(Information, 1), 1.0),
        "nibble" => ("data storage", single_sig(Information, 1), 4.0),
        "byte" => ("data storage", single_sig(Information, 1), 8.0),

        // Plane angle (base: radian = 1.0)
        "radian" => ("angle", single_sig(Angle, 1), 1.0),
        "degree angle" => ("angle", single_sig(Angle, 1), std::f64::consts::PI / 180.0),
        "minute of arc" => (
            "angle",
            single_sig(Angle, 1),
            std::f64::consts::PI / 10_800.0,
        ),
        "second of arc" => (
            "angle",
            single_sig(Angle, 1),
            std::f64::consts::PI / 648_000.0,
        ),

        // Density (Mass^1 Length^-3)
        "kilogram per cubic metre" => ("density", mech_sig(1, -3, 0), 1.0),
        "gram per cubic centimetre" => ("density", mech_sig(1, -3, 0), 1000.0),

        _ => return None,
    };
    Some(spec)
}

fn unsupported_reason(unit: &Unit) -> &'static str {
    if unit.entity.name == "currency" || unit.currency_code.is_some() {
        return "currency conversion requires live exchange rates";
    }
    if unit.entity.name == "sound level" {
        return "logarithmic unit requires reference level";
    }
    if matches!(unit.name.as_str(), "gallon" | "ton") {
        return "ambiguous unit definition (US vs imperial / short vs long)";
    }
    if unit.name == "month"
        || unit.entity.name == "time" && matches!(unit.name.as_str(), "year" | "month")
    {
        return "calendar unit cannot convert to fixed seconds without calendar context";
    }
    "unit lacks an authoritative conversion definition in this registry"
}

fn resolve_prefixed_builtin(unit_name: &str) -> Option<(&'static str, DimSig, f64)> {
    if let Some(spec) = builtin_unit_spec(unit_name) {
        return Some(spec);
    }
    for &(_, p_name) in SI_PREFIXES {
        if let Some(rest) = unit_name.strip_prefix(p_name) {
            if let (Some(pf), Some((ent, sig, base_scale))) =
                (si_prefix_factor(p_name), builtin_unit_spec(rest))
            {
                // For squared/cubed units (`square kilometre`, `cubic centimetre`), prefix lives on inner word;
                // simple prefix strip handles `kilometre`, `milligram`, `kilowatt`, `gigapascal`, etc.
                return Some((ent, sig, pf * base_scale));
            }
        }
    }
    // Check `square <prefix><base>` and `cubic <prefix><base>` (e.g. `square millimetre`, `cubic centimetre`)
    if let Some(rest_sq) = unit_name.strip_prefix("square ") {
        for &(_, p_name) in SI_PREFIXES {
            if let Some(inner) = rest_sq.strip_prefix(p_name) {
                if inner == "metre" {
                    if let Some(pf) = si_prefix_factor(p_name) {
                        return Some(("area", single_sig(SemanticBase::Length, 2), pf * pf));
                    }
                }
            }
        }
    }
    if let Some(rest_cu) = unit_name.strip_prefix("cubic ") {
        for &(_, p_name) in SI_PREFIXES {
            if let Some(inner) = rest_cu.strip_prefix(p_name) {
                if inner == "metre" {
                    if let Some(pf) = si_prefix_factor(p_name) {
                        return Some(("volume", single_sig(SemanticBase::Length, 3), pf * pf * pf));
                    }
                }
            }
        }
    }
    for &(_, p_name) in BINARY_PREFIXES {
        if let Some(rest) = unit_name.strip_prefix(p_name) {
            if let (Some(pf), Some((ent, sig, base_scale))) =
                (binary_prefix_factor(p_name), builtin_unit_spec(rest))
            {
                return Some((ent, sig, pf * base_scale));
            }
        }
    }
    // Embedded `units.json` has historical spelling `"mibibyte"` (`mebibyte` alias)
    if unit_name == "mibibyte" {
        return Some((
            "data storage",
            single_sig(SemanticBase::Information, 1),
            8.0 * 1024.0_f64.powi(2),
        ));
    }
    None
}

fn resolve_unit_spec(
    unit: &Unit,
    registry: &Registry,
    depth: usize,
    visiting: &mut Option<HashSet<String>>,
) -> Result<ResolvedUnitKind, ConversionError> {
    if depth > MAX_CONVERSION_DEPTH {
        return Err(ConversionError::UnsupportedUnit {
            name: unit.name.clone(),
            reason: "exceeded maximum compound conversion depth",
        });
    }

    if let Some(ts) = TempScale::from_unit_name(&unit.name) {
        if unit.entity.name != "temperature" {
            return Err(ConversionError::IncompatibleCustomUnit {
                name: unit.name.clone(),
            });
        }
        return Ok(ResolvedUnitKind::Temperature(ts));
    }

    if unit.name == "dimensionless" {
        return Ok(ResolvedUnitKind::Linear {
            sig: DimSig::ZERO,
            scale: 1.0,
        });
    }

    if let Some((expected_ent, sig, scale)) = resolve_prefixed_builtin(&unit.name) {
        // Guard against custom units that reuse a canonical name with incompatible semantics
        // or overridden dimensions.
        if unit.entity.name != expected_ent && unit.entity.name != "unknown" {
            return Err(ConversionError::IncompatibleCustomUnit {
                name: unit.name.clone(),
            });
        }
        let overridden_dims = Registry::shared_en_us()
            .ok()
            .and_then(|r| {
                r.units
                    .get(&unit.name)
                    .map(|builtin| builtin.dimensions != unit.dimensions)
            })
            .unwrap_or(false);
        if !overridden_dims {
            return Ok(ResolvedUnitKind::Linear { sig, scale });
        }
        if unit.dimensions.is_empty()
            || (unit.dimensions.len() == 1 && unit.dimensions[0].base == unit.name)
        {
            return Err(ConversionError::IncompatibleCustomUnit {
                name: unit.name.clone(),
            });
        }
    }

    // Derived / compound unit resolution via `unit.dimensions`
    if !unit.dimensions.is_empty()
        && !(unit.dimensions.len() == 1 && unit.dimensions[0].base == unit.name)
    {
        let set = visiting.get_or_insert_with(HashSet::new);
        if !set.insert(unit.name.clone()) {
            return Err(ConversionError::UnsupportedUnit {
                name: unit.name.clone(),
                reason: "cyclic unit dimension definition",
            });
        }
        let mut combined_sig = DimSig::ZERO;
        let mut combined_scale = 1.0_f64;

        for dim in &unit.dimensions {
            let Some(sub_unit) = registry.units.get(&dim.base) else {
                if let Some(set) = visiting.as_mut() {
                    set.remove(&unit.name);
                }
                return Err(ConversionError::UnknownUnit {
                    name: dim.base.clone(),
                });
            };
            let resolved = resolve_unit_spec(sub_unit, registry, depth + 1, visiting)?;
            match resolved {
                ResolvedUnitKind::Temperature(_) => {
                    if let Some(set) = visiting.as_mut() {
                        set.remove(&unit.name);
                    }
                    return Err(ConversionError::AffineInCompound {
                        unit: sub_unit.name.clone(),
                    });
                }
                ResolvedUnitKind::Linear { sig, scale } => {
                    let pow_f = dim.power.to_f64();
                    let factor = scale.powf(pow_f);
                    if !factor.is_finite() || factor <= 0.0 {
                        if let Some(set) = visiting.as_mut() {
                            set.remove(&unit.name);
                        }
                        return Err(ConversionError::NonFiniteResult);
                    }
                    combined_scale *= factor;
                    if !combined_scale.is_finite() || combined_scale <= 0.0 {
                        if let Some(set) = visiting.as_mut() {
                            set.remove(&unit.name);
                        }
                        return Err(ConversionError::NonFiniteResult);
                    }
                    for i in 0..7 {
                        let sub_pow = sig.0[i];
                        if sub_pow.is_zero() {
                            continue;
                        }
                        let Some(scaled_pow) = sub_pow.checked_mul(dim.power) else {
                            if let Some(set) = visiting.as_mut() {
                                set.remove(&unit.name);
                            }
                            return Err(ConversionError::NonFiniteResult);
                        };
                        let Some(sum) = combined_sig.0[i].checked_add(scaled_pow) else {
                            if let Some(set) = visiting.as_mut() {
                                set.remove(&unit.name);
                            }
                            return Err(ConversionError::NonFiniteResult);
                        };
                        combined_sig.0[i] = sum;
                    }
                }
            }
        }
        if let Some(set) = visiting.as_mut() {
            set.remove(&unit.name);
        }
        return Ok(ResolvedUnitKind::Linear {
            sig: combined_sig,
            scale: combined_scale,
        });
    }

    Err(ConversionError::UnsupportedUnit {
        name: unit.name.clone(),
        reason: unsupported_reason(unit),
    })
}

/// Resolves a unit name or compound unit expression (e.g. `"kilometre"`, `"m/s"`, `"kg/m^3"`, `"m^(1/2)"`)
/// against `registry`, borrowing from `registry` without cloning when directly named.
fn lookup_or_parse_unit<'a>(
    expr: &str,
    registry: &'a Registry,
    scanner_cell: &OnceLock<Arc<UnitScanner>>,
) -> Result<Cow<'a, Unit>, ConversionError> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err(ConversionError::UnknownUnit {
            name: expr.to_string(),
        });
    }
    if let Some(u) = registry.units.get(trimmed) {
        return Ok(Cow::Borrowed(u.as_ref()));
    }
    let scanner =
        scanner_cell.get_or_init(|| Arc::new(UnitScanner::from_registry(&registry.units)));
    let scanned =
        scanner.scan_after_number_with_full_options(trimmed, 0, 0, &registry.units, false, false);
    if !scanned.parts.is_empty() && scanned.end_byte == trimmed.len() {
        let mut dims = Vec::with_capacity(scanned.parts.len());
        for p in &scanned.parts {
            let Some(first) = p.candidates.first() else {
                return Err(ConversionError::UnknownUnit {
                    name: expr.to_string(),
                });
            };
            dims.push(Dimension::new(first.name.clone(), p.power));
        }
        if let Ok(rec) = reconcile_unit_from_dimensions(&dims, registry) {
            if let Some(u) = rec.units.first() {
                return Ok(Cow::Owned((**u).clone()));
            }
        }
    }
    // Also check exact single-unit surface/symbol lookup
    let cands = UnitScanner::lookup_candidates(&registry.units, trimmed);
    if let Some(first) = cands.into_iter().find(|u| u.name != "unknown") {
        return Ok(Cow::Owned((*first).clone()));
    }
    Err(ConversionError::UnknownUnit {
        name: expr.to_string(),
    })
}

/// Reusable, registry-aware native unit converter (`GH #133`, `GH #3`).
#[derive(Debug, Clone)]
pub struct UnitConverter {
    registry: Arc<Registry>,
    scanner: OnceLock<Arc<UnitScanner>>,
}

impl UnitConverter {
    /// Creates a [`UnitConverter`] bound to `registry`.
    #[must_use]
    pub fn new(registry: Arc<Registry>) -> Self {
        Self {
            registry,
            scanner: OnceLock::new(),
        }
    }

    /// Creates a [`UnitConverter`] reusing an already-built [`UnitScanner`].
    #[must_use]
    pub(crate) fn with_scanner(registry: Arc<Registry>, scanner: Arc<UnitScanner>) -> Self {
        let cell = OnceLock::new();
        let _ = cell.set(scanner);
        Self {
            registry,
            scanner: cell,
        }
    }

    /// Returns the active [`Registry`].
    #[must_use]
    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// Returns `true` if `from_unit` and `to_unit` are convertible within this registry.
    #[must_use]
    pub fn can_convert(&self, from_unit: &str, to_unit: &str) -> bool {
        let Ok(u_from) = lookup_or_parse_unit(from_unit, &self.registry, &self.scanner) else {
            return false;
        };
        let Ok(u_to) = lookup_or_parse_unit(to_unit, &self.registry, &self.scanner) else {
            return false;
        };
        self.can_convert_units(&u_from, &u_to)
    }

    /// Returns `true` if two [`Unit`] values are convertible within this registry.
    #[must_use]
    pub fn can_convert_units(&self, from: &Unit, to: &Unit) -> bool {
        let mut v1 = None;
        let mut v2 = None;
        let (Ok(k1), Ok(k2)) = (
            resolve_unit_spec(from, &self.registry, 0, &mut v1),
            resolve_unit_spec(to, &self.registry, 0, &mut v2),
        ) else {
            return false;
        };
        match (k1, k2) {
            (ResolvedUnitKind::Temperature(_), ResolvedUnitKind::Temperature(_)) => true,
            (
                ResolvedUnitKind::Linear { sig: s1, .. },
                ResolvedUnitKind::Linear { sig: s2, .. },
            ) => s1 == s2,
            _ => false,
        }
    }

    /// Converts numeric `value` from `from_unit` to `to_unit`.
    pub fn convert_value(
        &self,
        value: f64,
        from_unit: &str,
        to_unit: &str,
    ) -> Result<f64, ConversionError> {
        let u_from = lookup_or_parse_unit(from_unit, &self.registry, &self.scanner)?;
        let u_to = lookup_or_parse_unit(to_unit, &self.registry, &self.scanner)?;
        self.convert_unit_value(value, &u_from, &u_to)
    }

    /// Converts numeric `value` between two resolved [`Unit`]s.
    pub fn convert_unit_value(
        &self,
        value: f64,
        from: &Unit,
        to: &Unit,
    ) -> Result<f64, ConversionError> {
        if !value.is_finite() {
            return Err(ConversionError::NonFiniteValue { value });
        }
        let mut v1 = None;
        let mut v2 = None;
        let k1 = resolve_unit_spec(from, &self.registry, 0, &mut v1)?;
        let k2 = resolve_unit_spec(to, &self.registry, 0, &mut v2)?;
        match (k1, k2) {
            (ResolvedUnitKind::Temperature(t1), ResolvedUnitKind::Temperature(t2)) => {
                let k = t1.to_kelvin(value, &from.name)?;
                t2.kelvin_to_scale(k)
            }
            (
                ResolvedUnitKind::Linear {
                    sig: s1,
                    scale: sc1,
                },
                ResolvedUnitKind::Linear {
                    sig: s2,
                    scale: sc2,
                },
            ) => {
                if s1 != s2 {
                    return Err(ConversionError::IncompatibleDimensions {
                        from: from.name.clone(),
                        to: to.name.clone(),
                    });
                }
                if from.name == to.name {
                    return Ok(value);
                }
                convert_within_family(value, sc1, sc2).ok_or(ConversionError::NonFiniteResult)
            }
            _ => Err(ConversionError::IncompatibleDimensions {
                from: from.name.clone(),
                to: to.name.clone(),
            }),
        }
    }

    /// Converts a temperature difference `delta` between temperature units
    /// without applying affine zero-point offsets (`10 °C diff -> 18 °F diff`).
    pub fn convert_temperature_difference(
        &self,
        delta: f64,
        from_unit: &str,
        to_unit: &str,
    ) -> Result<f64, ConversionError> {
        if !delta.is_finite() {
            return Err(ConversionError::NonFiniteValue { value: delta });
        }
        let u_from = lookup_or_parse_unit(from_unit, &self.registry, &self.scanner)?;
        let u_to = lookup_or_parse_unit(to_unit, &self.registry, &self.scanner)?;
        let mut v1 = None;
        let mut v2 = None;
        match (
            resolve_unit_spec(&u_from, &self.registry, 0, &mut v1)?,
            resolve_unit_spec(&u_to, &self.registry, 0, &mut v2)?,
        ) {
            (ResolvedUnitKind::Temperature(t1), ResolvedUnitKind::Temperature(t2)) => {
                let out = delta * (t1.scale_to_kelvin() / t2.scale_to_kelvin());
                if !out.is_finite() {
                    return Err(ConversionError::NonFiniteResult);
                }
                Ok(out)
            }
            _ => Err(ConversionError::IncompatibleDimensions {
                from: u_from.name.clone(),
                to: u_to.name.clone(),
            }),
        }
    }

    /// Converts a parsed [`Quantity`] to `to_unit`, transforming `uncertainty` linearly
    /// (without affine offsets) and preserving `surface`, `span`, and `lang`.
    pub fn convert_quantity(
        &self,
        quantity: &Quantity,
        to_unit: &str,
    ) -> Result<Quantity, ConversionError> {
        let target_unit =
            lookup_or_parse_unit(to_unit, &self.registry, &self.scanner)?.into_owned();
        let new_val = self.convert_unit_value(quantity.value, &quantity.unit, &target_unit)?;
        let new_unc = match quantity.uncertainty {
            Some(u) => {
                if !u.is_finite() || u < 0.0 {
                    return Err(ConversionError::InvalidUncertainty { value: u });
                }
                let mut v1 = None;
                let mut v2 = None;
                let cu = match (
                    resolve_unit_spec(&quantity.unit, &self.registry, 0, &mut v1)?,
                    resolve_unit_spec(&target_unit, &self.registry, 0, &mut v2)?,
                ) {
                    (ResolvedUnitKind::Temperature(t1), ResolvedUnitKind::Temperature(t2)) => {
                        let out = u * (t1.scale_to_kelvin() / t2.scale_to_kelvin());
                        if !out.is_finite() {
                            return Err(ConversionError::NonFiniteResult);
                        }
                        out
                    }
                    (
                        ResolvedUnitKind::Linear { scale: sc1, .. },
                        ResolvedUnitKind::Linear { scale: sc2, .. },
                    ) => convert_within_family(u, sc1, sc2)
                        .ok_or(ConversionError::NonFiniteResult)?,
                    _ => {
                        return Err(ConversionError::IncompatibleDimensions {
                            from: quantity.unit.name.clone(),
                            to: target_unit.name.clone(),
                        });
                    }
                };
                Some(cu)
            }
            None => None,
        };
        Ok(Quantity {
            value: new_val,
            unit: target_unit,
            surface: quantity.surface.clone(),
            span: quantity.span,
            uncertainty: new_unc,
            lang: quantity.lang.clone(),
        })
    }
}

static DEFAULT_CONVERTER: LazyLock<Result<UnitConverter, String>> =
    LazyLock::new(|| match Registry::shared_en_us() {
        Ok(reg) => Ok(UnitConverter::new(reg)),
        Err(e) => Err(e.to_string()),
    });

fn default_converter() -> Result<&'static UnitConverter, ConversionError> {
    DEFAULT_CONVERTER
        .as_ref()
        .map_err(|msg| ConversionError::UnsupportedUnit {
            name: msg.clone(),
            reason: "registry initialization failed",
        })
}

/// Top-level convenience conversion using [`Registry::shared_en_us`].
pub fn convert_value(value: f64, from_unit: &str, to_unit: &str) -> Result<f64, ConversionError> {
    default_converter()?.convert_value(value, from_unit, to_unit)
}

/// Top-level convenience temperature-difference conversion using [`Registry::shared_en_us`].
pub fn convert_temperature_difference(
    delta: f64,
    from_unit: &str,
    to_unit: &str,
) -> Result<f64, ConversionError> {
    default_converter()?.convert_temperature_difference(delta, from_unit, to_unit)
}

/// Top-level convenience compatibility check using [`Registry::shared_en_us`].
#[must_use]
pub fn can_convert(from_unit: &str, to_unit: &str) -> bool {
    default_converter()
        .map(|conv| conv.can_convert(from_unit, to_unit))
        .unwrap_or(false)
}

/// Top-level convenience [`Quantity`] conversion using [`Registry::shared_en_us`].
pub fn convert_quantity(quantity: &Quantity, to_unit: &str) -> Result<Quantity, ConversionError> {
    default_converter()?.convert_quantity(quantity, to_unit)
}

/// Audits built-in registry unit coverage against conversion rules.
#[must_use]
#[allow(dead_code)]
pub(crate) fn unit_family_factor_for_unit(
    unit: &Unit,
    registry: &Registry,
) -> Option<(UnitFamily, f64)> {
    let mut visiting = None;
    let ResolvedUnitKind::Linear { sig, scale } =
        resolve_unit_spec(unit, registry, 0, &mut visiting).ok()?
    else {
        return None;
    };
    let (base, pow) = sig.single_non_zero()?;
    if pow != 1 {
        return None;
    }
    match base {
        SemanticBase::Length => Some((UnitFamily::Length, scale)),
        SemanticBase::Duration => Some((UnitFamily::Duration, scale)),
        SemanticBase::Calendar => Some((UnitFamily::Calendar, scale)),
        // Preserve Stage 26.1 gram-based mass scale (`gram = 1.0`, `kilogram = 1000.0`)
        SemanticBase::Mass => Some((UnitFamily::Mass, scale * 1000.0)),
        _ => None,
    }
}

pub(crate) fn unit_family_factor(unit_name: &str) -> Option<(UnitFamily, f64)> {
    let (_, sig, scale) = resolve_prefixed_builtin(unit_name)?;
    let (base, pow) = sig.single_non_zero()?;
    if pow != 1 {
        return None;
    }
    match base {
        SemanticBase::Length => Some((UnitFamily::Length, scale)),
        SemanticBase::Duration => Some((UnitFamily::Duration, scale)),
        SemanticBase::Calendar => Some((UnitFamily::Calendar, scale)),
        // Preserve Stage 26.1 gram-based mass scale (`gram = 1.0`, `kilogram = 1000.0`)
        SemanticBase::Mass => Some((UnitFamily::Mass, scale * 1000.0)),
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

/// Converts a temperature value between `"degree Celsius"`, `"degree fahrenheit"`,
/// `"degree rankine"`, and `"kelvin"` using exact affine formulas (without clamping
/// negative differences for Stage 26.2 comparison compatibility).
#[must_use]
pub(crate) fn convert_temperature(value: f64, from_unit: &str, to_unit: &str) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let t1 = TempScale::from_unit_name(from_unit)?;
    let t2 = TempScale::from_unit_name(to_unit)?;
    let k = match t1 {
        TempScale::Kelvin => value,
        TempScale::Celsius => value + 273.15,
        TempScale::Fahrenheit => (value - 32.0) * (5.0 / 9.0) + 273.15,
        TempScale::Rankine => value * (5.0 / 9.0),
    };
    t2.kelvin_to_scale(k).ok()
}

/// Checks whether two unit values are approximately equivalent (within generous
/// publication rounding tolerance, e.g. `30 °F` vs `-1.1 °C`, `10 miles` vs `16.1 km`).
#[must_use]
pub(crate) fn are_approximately_equivalent(v1: f64, unit1: &str, v2: f64, unit2: &str) -> bool {
    if unit1 == unit2 || !v1.is_finite() || !v2.is_finite() {
        return false;
    }
    let expected_v2 = if let Some(temp) = convert_temperature(v1, unit1, unit2) {
        temp
    } else if let (Some((fam1, f1)), Some((fam2, f2))) =
        (unit_family_factor(unit1), unit_family_factor(unit2))
    {
        if fam1 != fam2 {
            return false;
        }
        let Some(c) = convert_within_family(v1, f1, f2) else {
            return false;
        };
        c
    } else {
        return false;
    };
    let diff = (expected_v2 - v2).abs();
    let tol = (0.15 * expected_v2.abs()).max(1.0);
    diff <= tol
}
