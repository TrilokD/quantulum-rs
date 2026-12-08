//! Unicode normalization (`clean_text`) and O(n) source offset mapping (`OffsetMap`).

use crate::error::QuantulumError;

/// Maps half-open spans between a normalized text buffer and the original input `&str`.
///
/// Supports 1-to-1, 1-to-many, many-to-1, and deletion transformations while keeping
/// all public spans in **Unicode code-point (`char`)** coordinates of the original text.
#[derive(Debug, Clone)]
pub struct OffsetMap {
    /// Original text byte length (for bounds checks).
    orig_byte_len: usize,
    /// Original text Unicode scalar count.
    orig_char_len: usize,
    /// Maps each original char index `0..=orig_char_len` to its UTF-8 byte offset.
    orig_char_to_byte: Vec<usize>,
    /// Maps each normalized char index `0..=norm_char_len` to its UTF-8 byte offset in `norm_text`.
    norm_char_to_byte: Vec<usize>,
    /// For each normalized char `i`, the inclusive start char index in `orig_text`.
    norm_to_orig_start: Vec<usize>,
    /// For each normalized char `i`, the exclusive end char index in `orig_text`.
    norm_to_orig_end: Vec<usize>,
}

/// Builder for constructing an [`OffsetMap`] in a single linear pass.
#[derive(Debug)]
pub struct OffsetMapBuilder {
    orig_byte_len: usize,
    orig_char_to_byte: Vec<usize>,
    norm_text: String,
    norm_char_to_byte: Vec<usize>,
    norm_to_orig_start: Vec<usize>,
    norm_to_orig_end: Vec<usize>,
}

impl OffsetMapBuilder {
    /// Initializes a builder for `orig_text` in O(n) time.
    #[must_use]
    pub fn new(orig_text: &str) -> Self {
        let mut orig_char_to_byte: Vec<usize> = orig_text.char_indices().map(|(b, _)| b).collect();
        orig_char_to_byte.push(orig_text.len());
        Self {
            orig_byte_len: orig_text.len(),
            orig_char_to_byte,
            norm_text: String::with_capacity(orig_text.len()),
            norm_char_to_byte: vec![0],
            norm_to_orig_start: Vec::with_capacity(orig_text.chars().count()),
            norm_to_orig_end: Vec::with_capacity(orig_text.chars().count()),
        }
    }

    /// Appends a transformed segment replacing `orig_char_start..orig_char_end` with `replacement`.
    pub fn push_segment(
        &mut self,
        orig_char_start: usize,
        orig_char_end: usize,
        replacement: &str,
    ) {
        self.norm_text.push_str(replacement);
        for _ in replacement.chars() {
            self.norm_to_orig_start.push(orig_char_start);
            self.norm_to_orig_end.push(orig_char_end);
            // Updated below per char
        }
        // Record exact byte offsets for each appended char in norm_text
        let prev_len = self.norm_char_to_byte.len() - 1;
        let base_byte = self.norm_char_to_byte[prev_len];
        let mut rel = 0usize;
        for ch in replacement.chars() {
            rel += ch.len_utf8();
            self.norm_char_to_byte.push(base_byte + rel);
        }
    }

    /// Appends an unchanged single character at `orig_char_idx`.
    pub fn push_unchanged_char(&mut self, orig_char_idx: usize, ch: char) {
        self.norm_text.push(ch);
        let prev_byte = *self.norm_char_to_byte.last().unwrap_or(&0);
        self.norm_char_to_byte.push(prev_byte + ch.len_utf8());
        self.norm_to_orig_start.push(orig_char_idx);
        self.norm_to_orig_end.push(orig_char_idx + 1);
    }

    /// Finalizes the normalized text and its [`OffsetMap`].
    #[must_use]
    pub fn finish(self) -> (String, OffsetMap) {
        let orig_char_len = self.orig_char_to_byte.len() - 1;
        // Sentinel for empty spans at the end of norm_text
        let mut norm_to_orig_start = self.norm_to_orig_start;
        norm_to_orig_start.push(orig_char_len);
        let map = OffsetMap {
            orig_byte_len: self.orig_byte_len,
            orig_char_len,
            orig_char_to_byte: self.orig_char_to_byte,
            norm_char_to_byte: self.norm_char_to_byte,
            norm_to_orig_start,
            norm_to_orig_end: self.norm_to_orig_end,
        };
        (self.norm_text, map)
    }
}

impl OffsetMap {
    /// Identity [`OffsetMap`] when no normalization changes were made.
    #[must_use]
    pub fn identity(text: &str) -> Self {
        let mut builder = OffsetMapBuilder::new(text);
        for (idx, ch) in text.chars().enumerate() {
            builder.push_unchanged_char(idx, ch);
        }
        builder.finish().1
    }

    /// Number of Unicode scalar values in the original text.
    #[must_use]
    pub fn orig_char_len(&self) -> usize {
        self.orig_char_len
    }

    /// Number of Unicode scalar values in the normalized text.
    #[must_use]
    pub fn norm_char_len(&self) -> usize {
        self.norm_char_to_byte.len() - 1
    }

    /// Converts a half-open UTF-8 byte span in `norm_text` to a half-open Unicode scalar
    /// (`char`) span in `orig_text` in O(log n) time.
    pub fn norm_byte_span_to_orig_char_span(
        &self,
        norm_byte_span: (usize, usize),
    ) -> Result<(usize, usize), QuantulumError> {
        let norm_char_span = self.norm_byte_span_to_norm_char_span(norm_byte_span)?;
        self.norm_char_span_to_orig_char_span(norm_char_span)
    }

    /// Converts a half-open UTF-8 byte span in `norm_text` to a half-open Unicode scalar
    /// span in `norm_text` in O(log n) time.
    pub fn norm_byte_span_to_norm_char_span(
        &self,
        norm_byte_span: (usize, usize),
    ) -> Result<(usize, usize), QuantulumError> {
        let (s_b, e_b) = norm_byte_span;
        let norm_byte_len = *self.norm_char_to_byte.last().unwrap_or(&0);
        if s_b > e_b {
            return Err(QuantulumError::InvalidSpan {
                start: s_b,
                end: e_b,
                len: norm_byte_len,
                reason: "start byte offset exceeds end byte offset",
            });
        }
        if e_b > norm_byte_len {
            return Err(QuantulumError::InvalidSpan {
                start: s_b,
                end: e_b,
                len: norm_byte_len,
                reason: "end byte offset out of bounds",
            });
        }
        let s_c = self.norm_char_to_byte.binary_search(&s_b).map_err(|_| {
            QuantulumError::InvalidSpan {
                start: s_b,
                end: e_b,
                len: norm_byte_len,
                reason: "start offset is not on a UTF-8 char boundary",
            }
        })?;
        let e_c = self.norm_char_to_byte.binary_search(&e_b).map_err(|_| {
            QuantulumError::InvalidSpan {
                start: s_b,
                end: e_b,
                len: norm_byte_len,
                reason: "end offset is not on a UTF-8 char boundary",
            }
        })?;
        Ok((s_c, e_c))
    }

    /// Converts a half-open Unicode scalar span in `norm_text` to a half-open Unicode scalar
    /// span in `orig_text` in O(1) time.
    pub fn norm_char_span_to_orig_char_span(
        &self,
        norm_char_span: (usize, usize),
    ) -> Result<(usize, usize), QuantulumError> {
        let (ns, ne) = norm_char_span;
        let n_len = self.norm_char_len();
        if ns > ne {
            return Err(QuantulumError::InvalidSpan {
                start: ns,
                end: ne,
                len: n_len,
                reason: "start char offset exceeds end char offset",
            });
        }
        if ne > n_len {
            return Err(QuantulumError::InvalidSpan {
                start: ns,
                end: ne,
                len: n_len,
                reason: "end char offset out of bounds",
            });
        }
        if ns == ne {
            let pos = self.norm_to_orig_start[ns];
            return Ok((pos, pos));
        }
        Ok((self.norm_to_orig_start[ns], self.norm_to_orig_end[ne - 1]))
    }

    /// Slices `orig_text` using a half-open `orig_char_span` in O(1) time.
    pub fn slice_orig<'a>(
        &self,
        orig_text: &'a str,
        orig_char_span: (usize, usize),
    ) -> Result<&'a str, QuantulumError> {
        let (cs, ce) = orig_char_span;
        if cs > ce {
            return Err(QuantulumError::InvalidSpan {
                start: cs,
                end: ce,
                len: self.orig_char_len,
                reason: "start char offset exceeds end char offset",
            });
        }
        if ce > self.orig_char_len || orig_text.len() != self.orig_byte_len {
            return Err(QuantulumError::InvalidSpan {
                start: cs,
                end: ce,
                len: self.orig_char_len,
                reason: "char offset out of bounds",
            });
        }
        let bs = self.orig_char_to_byte[cs];
        let be = self.orig_char_to_byte[ce];
        Ok(&orig_text[bs..be])
    }

    /// Composes this `OffsetMap` (`orig -> mid`) with a second transformation (`mid -> final`)
    /// so that spans in `final` map directly back to `orig` in O(final_chars) time.
    #[must_use]
    pub fn compose(&self, next: &OffsetMap) -> OffsetMap {
        let final_char_len = next.norm_char_len();
        let mut norm_to_orig_start = Vec::with_capacity(final_char_len + 1);
        let mut norm_to_orig_end = Vec::with_capacity(final_char_len);

        for i in 0..final_char_len {
            let ms = next.norm_to_orig_start[i];
            let me = next.norm_to_orig_end[i];
            if ms == me {
                let pos = self.norm_to_orig_start[ms.min(self.norm_char_len())];
                norm_to_orig_start.push(pos);
                norm_to_orig_end.push(pos);
            } else {
                norm_to_orig_start.push(self.norm_to_orig_start[ms]);
                norm_to_orig_end.push(self.norm_to_orig_end[me - 1]);
            }
        }
        norm_to_orig_start.push(self.orig_char_len);

        OffsetMap {
            orig_byte_len: self.orig_byte_len,
            orig_char_len: self.orig_char_len,
            orig_char_to_byte: self.orig_char_to_byte.clone(),
            norm_char_to_byte: next.norm_char_to_byte.clone(),
            norm_to_orig_start,
            norm_to_orig_end,
        }
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Normalizes `text` according to upstream `quantulum3.parser.clean_text` (`en_US`)
/// and returns `(cleaned_text, OffsetMap)`.
///
/// Transformations performed:
/// 1. `'×'` -> `'x'`, `'–'` -> `'-'`, `'−'` -> `'-'`
/// 2. English genitives `(?<=\w)('s\b|s')(?!\w)` -> `"  "` (2 spaces, preserving offsets)
#[must_use]
pub fn clean_text(orig_text: &str) -> (String, OffsetMap) {
    let chars: Vec<char> = orig_text.chars().collect();
    let mut builder = OffsetMapBuilder::new(orig_text);
    let mut i = 0usize;

    while i < chars.len() {
        // Check English genitive: (?<=\w)('s\b|s')(?!\w)
        if i > 0 && is_word_char(chars[i - 1]) && i + 1 < chars.len() {
            let is_genitive = (chars[i] == '\'' && chars[i + 1] == 's')
                || (chars[i] == 's' && chars[i + 1] == '\'');
            let followed_by_non_word = i + 2 >= chars.len() || !is_word_char(chars[i + 2]);
            if is_genitive && followed_by_non_word {
                builder.push_segment(i, i + 2, "  ");
                i += 2;
                continue;
            }
        }

        match chars[i] {
            '×' => builder.push_segment(i, i + 1, "x"),
            '–' | '−' => builder.push_segment(i, i + 1, "-"),
            ch => builder.push_unchanged_char(i, ch),
        }
        i += 1;
    }

    builder.finish()
}
