//! Utilities for converting between UTF-8 byte offsets and Python-compatible
//! Unicode code-point (`char`) half-open spans `[start, end)`.

use crate::error::QuantulumError;

/// Converts a half-open UTF-8 byte span `(start_byte, end_byte)` into a half-open
/// Unicode code-point (`char`) span `(start_char, end_char)`.
///
/// Returns [`QuantulumError::InvalidSpan`] if `start_byte > end_byte`, `end_byte > text.len()`,
/// or either offset does not lie on a valid UTF-8 character boundary.
pub fn byte_span_to_char_span(
    text: &str,
    byte_span: (usize, usize),
) -> Result<(usize, usize), QuantulumError> {
    let (start_b, end_b) = byte_span;
    let len = text.len();
    if start_b > end_b {
        return Err(QuantulumError::InvalidSpan {
            start: start_b,
            end: end_b,
            len,
            reason: "start byte offset exceeds end byte offset",
        });
    }
    if end_b > len {
        return Err(QuantulumError::InvalidSpan {
            start: start_b,
            end: end_b,
            len,
            reason: "end byte offset out of bounds",
        });
    }
    if !text.is_char_boundary(start_b) || !text.is_char_boundary(end_b) {
        return Err(QuantulumError::InvalidSpan {
            start: start_b,
            end: end_b,
            len,
            reason: "offset does not lie on a UTF-8 character boundary",
        });
    }

    let start_c = text[..start_b].chars().count();
    let mid_c = text[start_b..end_b].chars().count();
    Ok((start_c, start_c + mid_c))
}

/// Converts a half-open Unicode code-point (`char`) span `(start_char, end_char)` into
/// a half-open UTF-8 byte span `(start_byte, end_byte)`.
///
/// Returns [`QuantulumError::InvalidSpan`] if `start_char > end_char` or `end_char` exceeds
/// the number of Unicode scalar values in `text`.
pub fn char_span_to_byte_span(
    text: &str,
    char_span: (usize, usize),
) -> Result<(usize, usize), QuantulumError> {
    let (start_c, end_c) = char_span;
    if start_c > end_c {
        let char_len = text.chars().count();
        return Err(QuantulumError::InvalidSpan {
            start: start_c,
            end: end_c,
            len: char_len,
            reason: "start char offset exceeds end char offset",
        });
    }

    let mut start_b = None;
    let mut end_b = None;
    let mut count = 0usize;

    for (byte_idx, _) in text.char_indices() {
        if count == start_c {
            start_b = Some(byte_idx);
        }
        if count == end_c {
            end_b = Some(byte_idx);
            break;
        }
        count += 1;
    }

    if count == start_c && start_b.is_none() {
        start_b = Some(text.len());
    }
    if count == end_c && end_b.is_none() {
        end_b = Some(text.len());
    }

    match (start_b, end_b) {
        (Some(s), Some(e)) => Ok((s, e)),
        _ => Err(QuantulumError::InvalidSpan {
            start: start_c,
            end: end_c,
            len: count,
            reason: "char offset out of bounds",
        }),
    }
}

/// Slices `text` using a half-open Unicode code-point span `(start_char, end_char)`.
pub fn slice_char_span(text: &str, char_span: (usize, usize)) -> Result<&str, QuantulumError> {
    let (s, e) = char_span_to_byte_span(text, char_span)?;
    Ok(&text[s..e])
}
