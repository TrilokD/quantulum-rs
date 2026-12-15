//! Clean-room English (`en_US`) spoken quantity and unit expansion (`to_spoken`).
//!
//! Mirrors `quantulum3.speak` and `quantulum3._lang.en_US.speak` without external
//! runtime dependencies.

use crate::measurement::build_unit_name;
use crate::quantity::Quantity;
use crate::registry::pluralize_en_us;
use crate::unit::Unit;

const ONES: &[&str] = &[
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

const TENS_WORDS: &[&str] = &[
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

const SCALE_WORDS: &[&str] = &[
    "",
    "thousand",
    "million",
    "billion",
    "trillion",
    "quadrillion",
    "quintillion",
    "sextillion",
    "septillion",
    "octillion",
    "nonillion",
    "decillion",
];

fn chunk_to_words(n: u16) -> String {
    let mut parts = Vec::new();
    let hundreds = n / 100;
    let rem = n % 100;
    if hundreds > 0 {
        parts.push(format!("{} hundred", ONES[hundreds as usize]));
    }
    if rem > 0 {
        if rem < 20 {
            parts.push(ONES[rem as usize].to_string());
        } else {
            let t = rem / 10;
            let o = rem % 10;
            if o > 0 {
                parts.push(format!("{}-{}", TENS_WORDS[t as usize], ONES[o as usize]));
            } else {
                parts.push(TENS_WORDS[t as usize].to_string());
            }
        }
    }
    parts.join(" ")
}

fn int_to_words_u128(mut n: u128) -> String {
    if n == 0 {
        return "zero".to_string();
    }
    let mut groups = Vec::new();
    let mut scale_idx = 0usize;
    while n > 0 {
        let chunk = (n % 1000) as u16;
        if chunk > 0 {
            let chunk_str = chunk_to_words(chunk);
            if scale_idx == 0 {
                groups.push(chunk_str);
            } else {
                groups.push(format!("{chunk_str} {}", SCALE_WORDS[scale_idx]));
            }
        }
        n /= 1000;
        scale_idx += 1;
    }
    groups.reverse();
    groups.join(" ")
}

fn format_out_of_range(val: f64) -> String {
    let s = format!("{val:e}");
    // Match Python "{:g}".format(1e100) -> "1e+100"
    if let Some((mant, exp)) = s.split_once('e') {
        if let Ok(e_num) = exp.parse::<i32>() {
            return format!("{mant}e{e_num:+03}");
        }
    }
    s
}

/// Converts a finite `f64` to spoken English words (`en_US`).
#[must_use]
pub fn number_to_words_en(val: f64) -> String {
    if !val.is_finite() {
        return format!("{val}");
    }
    if val == 0.0 {
        return "zero".to_string();
    }
    if val < 0.0 {
        return format!("minus {}", number_to_words_en(-val));
    }
    if val >= 1e36 {
        return format_out_of_range(val);
    }

    let int_part = val.trunc() as u128;
    let frac_part = val - (int_part as f64);

    if frac_part.abs() < 1e-12 {
        return int_to_words_u128(int_part);
    }

    // Format fractional digits cleanly without scientific notation for small values
    let formatted = if val < 1e-4 {
        format!("{val:.12}")
    } else {
        format!("{val}")
    };
    let frac_digits = formatted
        .split_once('.')
        .map(|(_, f)| f.trim_end_matches('0'))
        .unwrap_or("");

    if frac_digits.is_empty() {
        return int_to_words_u128(int_part);
    }

    let mut out = int_to_words_u128(int_part);
    out.push_str(" point");
    for ch in frac_digits.chars() {
        if let Some(d) = ch.to_digit(10) {
            out.push(' ');
            out.push_str(ONES[d as usize]);
        }
    }
    out
}

fn currency_to_words_en(val: f64, code: &str) -> Option<String> {
    let (maj_s, maj_p, min_s, min_p) = match code {
        "USD" => ("dollar", "dollars", "cent", "cents"),
        "EUR" => ("euro", "euros", "cent", "cents"),
        "GBP" => ("pound", "pounds", "penny", "pence"),
        _ => return None,
    };
    if !val.is_finite() || val.abs() >= 1e15 {
        return None;
    }
    let neg = val < 0.0;
    let abs_val = val.abs();
    let total_cents = (abs_val * 100.0).round() as u128;
    let major = total_cents / 100;
    let cents = total_cents % 100;

    let maj_unit = if major == 1 { maj_s } else { maj_p };
    let mut s = format!("{} {maj_unit}", int_to_words_u128(major));
    if cents > 0 {
        let min_unit = if cents == 1 { min_s } else { min_p };
        s.push_str(&format!(", {} {min_unit}", int_to_words_u128(cents)));
    }
    if neg {
        Some(format!("minus {s}"))
    } else {
        Some(s)
    }
}

impl Unit {
    /// Converts this [`Unit`] to its spoken English form, inflected for `count`.
    #[must_use]
    pub fn to_spoken(&self, count: f64) -> String {
        if self.name == "dimensionless" {
            return String::new();
        }
        let is_singular = (count - 1.0).abs() < 1e-12;
        if let Some(first_surface) = self.surfaces.first() {
            if is_singular {
                first_surface.clone()
            } else {
                pluralize_en_us(first_surface)
            }
        } else {
            // Derived unit: pluralize positive-power numerator (upstream _lang/en_US/speak.py:38-45)
            let pos_dims: Vec<_> = self
                .dimensions
                .iter()
                .filter(|d| d.power.is_positive())
                .cloned()
                .collect();
            let num_str = build_unit_name(&pos_dims);
            if num_str.is_empty() {
                self.name.clone()
            } else {
                let plural_num = pluralize_en_us(&num_str);
                self.name.replacen(&num_str, &plural_num, 1)
            }
        }
    }
}

impl Quantity {
    /// Converts this [`Quantity`] to a speakable English string (`Quantity.to_spoken()`).
    #[must_use]
    pub fn to_spoken(&self) -> String {
        if self.unit.entity.name == "currency" {
            if let Some(code) = &self.unit.currency_code {
                if let Some(spoken) = currency_to_words_en(self.value, code) {
                    return spoken;
                }
            }
        }
        let unit_str = self.unit.to_spoken(self.value);
        let num_str = number_to_words_en(self.value);
        if unit_str.is_empty() {
            num_str
        } else {
            format!("{num_str} {unit_str}")
        }
    }
}
