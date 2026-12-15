//! Dimensional representation, bounded rational exponents, and canonical key helpers.

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Maximum denominator allowed for parsed or derived rational unit exponents.
pub const MAX_EXPONENT_DENOM: u32 = 10_000;

/// Maximum numerator magnitude allowed for bounded rational unit exponents (`12 * 10_000`).
pub const MAX_EXPONENT_NUM: i64 = 120_000;

const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Exact, normalized, bounded rational exponent (`num / den`).
///
/// Invariants:
/// - `den >= 1`
/// - `gcd(|num|, den) == 1`
/// - `num == 0` implies `den == 1` (canonical zero)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RationalPower {
    num: i64,
    den: u32,
}

impl RationalPower {
    /// Canonical zero (`0/1`).
    pub const ZERO: Self = Self { num: 0, den: 1 };
    /// Canonical one (`1/1`).
    pub const ONE: Self = Self { num: 1, den: 1 };

    /// Creates an integer [`RationalPower`] (`n/1`).
    #[must_use]
    pub const fn from_int(num: i64) -> Self {
        Self { num, den: 1 }
    }

    /// Creates a reduced [`RationalPower`] from `num / den`, returning `None` if
    /// `den <= 0`, `num` overflows `i64`, or the reduced fraction exceeds
    /// [`MAX_EXPONENT_NUM`] / [`MAX_EXPONENT_DENOM`].
    #[must_use]
    pub fn new(num: i64, den: i64) -> Option<Self> {
        if den <= 0 {
            return None;
        }
        if num == 0 {
            return Some(Self::ZERO);
        }
        let abs_n = num.unsigned_abs() as u128;
        let abs_d = den as u128;
        let g = gcd_u128(abs_n, abs_d);
        let red_n = abs_n / g;
        let red_d = abs_d / g;
        if red_d > MAX_EXPONENT_DENOM as u128 || red_n > MAX_EXPONENT_NUM as u128 {
            return None;
        }
        let signed_n = if num < 0 {
            -(red_n as i64)
        } else {
            red_n as i64
        };
        Some(Self {
            num: signed_n,
            den: red_d as u32,
        })
    }

    /// Parses a decimal string such as `"0.5"`, `"-0.25"`, `"2"`, or `"1.25"` into an
    /// exact [`RationalPower`], rejecting malformed syntax or >6 fractional digits.
    #[must_use]
    pub fn from_decimal_str(s: &str) -> Option<Self> {
        if s.is_empty() || s.len() > 12 {
            return None;
        }
        let (neg, body) = if let Some(rest) = s.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = s.strip_prefix('+') {
            (false, rest)
        } else {
            (false, s)
        };
        if body.is_empty() {
            return None;
        }
        if let Some((int_part, frac_part)) = body.split_once('.') {
            if int_part.is_empty()
                || frac_part.is_empty()
                || frac_part.len() > 6
                || !int_part.bytes().all(|b| b.is_ascii_digit())
                || !frac_part.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let int_val = int_part.parse::<i64>().ok()?;
            let frac_val = frac_part.parse::<i64>().ok()?;
            let scale = 10i64.checked_pow(frac_part.len() as u32)?;
            let mag = int_val.checked_mul(scale)?.checked_add(frac_val)?;
            let signed = if neg { mag.checked_neg()? } else { mag };
            Self::new(signed, scale)
        } else {
            if !body.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let val = body.parse::<i64>().ok()?;
            let signed = if neg { val.checked_neg()? } else { val };
            Self::new(signed, 1)
        }
    }

    /// Parses a rational string `"num/den"` or decimal string.
    #[must_use]
    pub fn parse_str(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        if let Some((n_str, d_str)) = trimmed.split_once('/') {
            if d_str.contains('/') || n_str.is_empty() || d_str.is_empty() {
                return None;
            }
            if !n_str
                .strip_prefix(['-', '+'])
                .unwrap_or(n_str)
                .bytes()
                .all(|b| b.is_ascii_digit())
                || !d_str
                    .strip_prefix(['-', '+'])
                    .unwrap_or(d_str)
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let n = n_str.parse::<i64>().ok()?;
            let d = d_str.parse::<i64>().ok()?;
            Self::new(n, d)
        } else {
            Self::from_decimal_str(trimmed)
        }
    }

    /// Returns the reduced numerator.
    #[must_use]
    pub const fn numerator(self) -> i64 {
        self.num
    }

    /// Returns the positive nonzero reduced denominator.
    #[must_use]
    pub const fn denominator(self) -> u32 {
        self.den
    }

    /// Returns `true` when this exponent is zero (`0/1`).
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.num == 0
    }

    /// Returns `true` when `denominator() == 1`.
    #[must_use]
    pub const fn is_integer(self) -> bool {
        self.den == 1
    }

    /// Returns `Some(num)` if this exponent is an integer, or `None` otherwise.
    #[must_use]
    pub const fn as_i64(self) -> Option<i64> {
        if self.den == 1 { Some(self.num) } else { None }
    }

    /// Converts this exact rational exponent to `f64`.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// Returns `true` if `self < 0`.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.num < 0
    }

    /// Returns `true` if `self > 0`.
    #[must_use]
    pub const fn is_positive(self) -> bool {
        self.num > 0
    }

    /// Returns the absolute value, or `None` on overflow (`i64::MIN`).
    #[must_use]
    pub fn checked_abs(self) -> Option<Self> {
        Some(Self {
            num: self.num.checked_abs()?,
            den: self.den,
        })
    }

    /// Negates this rational exponent, returning `None` on overflow.
    #[must_use]
    pub fn checked_neg(self) -> Option<Self> {
        if self.num == 0 {
            return Some(Self::ZERO);
        }
        Some(Self {
            num: self.num.checked_neg()?,
            den: self.den,
        })
    }

    /// Checked rational addition (`a/b + c/d`), reduced and bounded.
    #[must_use]
    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        if self.den == 1 && rhs.den == 1 {
            let sum = self.num.checked_add(rhs.num)?;
            return Self::new(sum, 1);
        }
        let n = (self.num as i128)
            .checked_mul(rhs.den as i128)?
            .checked_add((rhs.num as i128).checked_mul(self.den as i128)?)?;
        let d = (self.den as i128).checked_mul(rhs.den as i128)?;
        Self::from_i128(n, d)
    }

    /// Checked rational subtraction (`a/b - c/d`), reduced and bounded.
    #[must_use]
    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        let neg_rhs = rhs.checked_neg()?;
        self.checked_add(neg_rhs)
    }

    /// Checked rational multiplication (`(a/b) * (c/d)`), reduced and bounded.
    #[must_use]
    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.num == 0 || rhs.num == 0 {
            return Some(Self::ZERO);
        }
        if self.den == 1 && rhs.den == 1 {
            let prod = self.num.checked_mul(rhs.num)?;
            return Self::new(prod, 1);
        }
        let n = (self.num as i128).checked_mul(rhs.num as i128)?;
        let d = (self.den as i128).checked_mul(rhs.den as i128)?;
        Self::from_i128(n, d)
    }

    fn from_i128(num: i128, den: i128) -> Option<Self> {
        if den <= 0 {
            return None;
        }
        if num == 0 {
            return Some(Self::ZERO);
        }
        let abs_n = num.unsigned_abs();
        let abs_d = den as u128;
        let g = gcd_u128(abs_n, abs_d);
        let red_n = abs_n / g;
        let red_d = abs_d / g;
        if red_d > MAX_EXPONENT_DENOM as u128 || red_n > MAX_EXPONENT_NUM as u128 {
            return None;
        }
        let signed_n = if num < 0 {
            -(red_n as i64)
        } else {
            red_n as i64
        };
        Some(Self {
            num: signed_n,
            den: red_d as u32,
        })
    }
}

impl From<i64> for RationalPower {
    fn from(value: i64) -> Self {
        Self::from_int(value)
    }
}

impl PartialEq<i64> for RationalPower {
    fn eq(&self, other: &i64) -> bool {
        self.den == 1 && self.num == *other
    }
}

impl PartialEq<RationalPower> for i64 {
    fn eq(&self, other: &RationalPower) -> bool {
        other.den == 1 && other.num == *self
    }
}

impl Ord for RationalPower {
    fn cmp(&self, other: &Self) -> Ordering {
        let lhs = (self.num as i128) * (other.den as i128);
        let rhs = (other.num as i128) * (self.den as i128);
        lhs.cmp(&rhs)
    }
}

impl PartialOrd for RationalPower {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for RationalPower {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

impl Serialize for RationalPower {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.den == 1 {
            serializer.serialize_i64(self.num)
        } else {
            serializer.serialize_str(&format!("{}/{}", self.num, self.den))
        }
    }
}

impl<'de> Deserialize<'de> for RationalPower {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let val = serde_json::Value::deserialize(deserializer)?;
        if let Some(i) = val.as_i64() {
            return Ok(Self::from_int(i));
        }
        if let Some(s) = val.as_str() {
            return Self::parse_str(s).ok_or_else(|| {
                serde::de::Error::custom(format!("invalid rational dimension power: {s:?}"))
            });
        }
        if let Some(f) = val.as_f64() {
            if f.is_finite() {
                let s = format!("{f}");
                if let Some(rp) = Self::from_decimal_str(&s) {
                    return Ok(rp);
                }
            }
        }
        Err(serde::de::Error::custom("invalid dimension power"))
    }
}

/// A single dimensional component of a [`crate::Unit`] or [`crate::Entity`].
///
/// Mirrors upstream dictionary entries `{"base": ..., "power": ..., ("surface": ...)}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dimension {
    /// Base unit name (for units) or base entity name (for entities).
    pub base: String,
    /// Exact rational exponent power for this dimension (e.g., `2` for squared, `1/2` for square root, `-1` for per).
    pub power: RationalPower,
    /// Optional matched surface text when extracted from input text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
}

impl Dimension {
    /// Creates a new [`Dimension`] without a surface string.
    #[must_use]
    pub fn new(base: impl Into<String>, power: impl Into<RationalPower>) -> Self {
        Self {
            base: base.into(),
            power: power.into(),
            surface: None,
        }
    }

    /// Creates a new [`Dimension`] with an associated surface string.
    #[must_use]
    pub fn with_surface(
        base: impl Into<String>,
        power: impl Into<RationalPower>,
        surface: impl Into<String>,
    ) -> Self {
        Self {
            base: base.into(),
            power: power.into(),
            surface: Some(surface.into()),
        }
    }
}

/// Canonical ordered key for indexing derived units and entities by dimensionality.
///
/// Mirrors `quantulum3.load.get_key_from_dimensions`, preserving `(base, power)` pairs.
pub type DimensionKey = Vec<(String, RationalPower)>;

/// Converts a slice of [`Dimension`]s into a [`DimensionKey`].
#[must_use]
pub fn key_from_dimensions(dimensions: &[Dimension]) -> DimensionKey {
    dimensions
        .iter()
        .map(|d| (d.base.clone(), d.power))
        .collect()
}
