//! Deterministic, ReDoS-free unit and compound-operator scanner (`en_US`).
//!
//! Replaces upstream's monolithic `units_regex` with a two-stage longest-match
//! scanner using deterministic `(Reverse(len), key)` ordering, eliminating
//! `PYTHONHASHSEED` nondeterminism (`GH #212`) and backtracking (`Audit-03`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use crate::dimension::RationalPower;
use crate::registry::UnitRegistry;
use crate::unit::Unit;

/// Maximum number of `(operator, unit)` components in a compound expression (upstream = 4).
pub const MAX_COMPOUND_UNITS: usize = 4;

/// Maximum parenthesis nesting depth for grouped compound unit expressions.
pub const MAX_GROUP_DEPTH: usize = 4;

/// Maximum absolute exponent power allowed on a single unit component.
pub const MAX_UNIT_POWER: i64 = 12;

/// Multiplication operators in upstream `en_US` (`regex.py:160`, `_lang/en_US/regex.py:63`).
const MULTIPLICATION_OPERATORS: &[&str] = &[" times ", "*", " ", "·", "x"];

/// Division operators in upstream `en_US` (`regex.py:172`, `_lang/en_US/regex.py:65`).
const DIVISION_OPERATORS: &[&str] = &[" per ", " a ", "/"];

/// Multiplication operators in `es_ES`.
const MULTIPLICATION_OPERATORS_ES: &[&str] = &["*", " ", "·", "x"];

/// Division operators in `es_ES`.
const DIVISION_OPERATORS_ES: &[&str] = &[" por ", " a ", "/"];

/// Multiplication operators in `ru_RU`.
const MULTIPLICATION_OPERATORS_RU: &[&str] = &["*", " ", "·", "x"];

/// Division operators in `ru_RU`.
const DIVISION_OPERATORS_RU: &[&str] = &[" в ", " на ", " за ", "/"];

/// Colloquial numeric suffixes (`_lang/en_US/regex.py:61`).
const SUFFIXES: &[&str] = &["k", "K", "M", "B", "T"];

/// A single parsed unit token in a compound expression.
#[derive(Debug, Clone)]
pub struct ScannedUnitPart {
    /// Matched unit surface/symbol (with `.` stripped and exponent removed, matching `parse_unit`).
    pub unit_surface: String,
    /// Parsed exponent power (negative if preceded by a division operator).
    pub power: RationalPower,
    /// Half-open UTF-8 byte span of this unit token inside the scanned buffer.
    pub byte_span: (usize, usize),
    /// Deterministic, sorted candidate units from the registry.
    pub candidates: Vec<Arc<Unit>>,
}

/// Result of scanning a currency prefix and/or trailing compound unit expression
/// around a numeric candidate in cleaned/substituted text.
#[derive(Debug, Clone)]
pub struct ScannedUnitExpr {
    /// Optional currency prefix matched immediately before the number.
    pub prefix: Option<ScannedUnitPart>,
    /// Up to `MAX_COMPOUND_UNITS` unit parts matched after the number.
    pub parts: Vec<ScannedUnitPart>,
    /// Total byte end in the scanned buffer (at least `num_end_b`).
    pub end_byte: usize,
    /// Total byte start in the scanned buffer (at `prefix` start if present, else `num_start_b`).
    pub start_byte: usize,
}

/// A single node in the lowercase-char unit Trie for O(L_match) longest-match scanning.
#[derive(Debug, Clone, Default)]
struct TrieNode {
    children: Vec<(char, u32)>,
    is_terminal: bool,
}

/// Precomputed deterministic lookup table for unit scanning, tied to a [`UnitRegistry`].
#[derive(Debug, Clone)]
pub struct UnitScanner {
    /// Trie over lowercased unit surfaces & symbols.
    trie: Vec<TrieNode>,
    /// Currency prefix symbols sorted by `(Reverse(char_len), symbol)`.
    prefix_symbols: Vec<String>,
    /// Exact-case ISO currency codes (`Unit::currency_code`) -> deterministic candidate units.
    currency_codes: HashMap<String, Vec<Arc<Unit>>>,
    /// All operators sorted deterministically by `(Reverse(char_len), op)`.
    all_operators: Vec<(&'static str, bool)>, // (op, is_division)
    /// Whether Spanish-specific stopword filtering applies.
    is_es: bool,
    /// Whether Russian-specific stopword and case-sensitive Cyrillic symbol filtering applies.
    is_ru: bool,
}

impl UnitScanner {
    /// Builds a deterministic [`UnitScanner`] from an immutable [`UnitRegistry`].
    #[must_use]
    pub fn from_registry(registry: &UnitRegistry) -> Self {
        Self::from_registry_with_language(registry, "en_US")
    }

    /// Builds a [`UnitScanner`] from the active [`UnitRegistry`] and language identifier.
    #[must_use]
    pub fn from_registry_with_language(registry: &UnitRegistry, lang: &str) -> Self {
        let mut keys_set: BTreeSet<String> = BTreeSet::new();
        for k in registry.surfaces_lower.keys() {
            if !k.is_empty() {
                keys_set.insert(k.clone());
            }
        }
        for k in registry.symbols_lower.keys() {
            if !k.is_empty() {
                keys_set.insert(k.clone());
            }
        }
        for k in registry.symbols.keys() {
            if !k.is_empty() {
                keys_set.insert(k.to_lowercase());
            }
        }

        let mut trie = vec![TrieNode::default()];
        for key in &keys_set {
            let mut node_idx = 0usize;
            for ch in key.chars() {
                let child_idx = match trie[node_idx]
                    .children
                    .binary_search_by_key(&ch, |&(c, _)| c)
                {
                    Ok(pos) => trie[node_idx].children[pos].1 as usize,
                    Err(pos) => {
                        let new_idx = trie.len() as u32;
                        trie.push(TrieNode::default());
                        trie[node_idx].children.insert(pos, (ch, new_idx));
                        new_idx as usize
                    }
                };
                node_idx = child_idx;
            }
            trie[node_idx].is_terminal = true;
        }

        let mut prefix_set: BTreeSet<String> = BTreeSet::new();
        for k in registry.prefix_symbols.keys() {
            if !k.is_empty() {
                prefix_set.insert(k.clone());
            }
        }
        let mut prefix_symbols: Vec<String> = prefix_set.into_iter().collect();
        prefix_symbols.sort_by(|a, b| {
            Reverse(a.chars().count())
                .cmp(&Reverse(b.chars().count()))
                .then_with(|| a.cmp(b))
        });

        let mut raw_cc: HashMap<String, BTreeMap<String, Arc<Unit>>> = HashMap::new();
        for unit in registry.names.values() {
            if unit.entity.name == "currency" {
                if let Some(cc) = unit
                    .currency_code
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    raw_cc
                        .entry(cc.to_string())
                        .or_default()
                        .insert(unit.name.clone(), Arc::clone(unit));
                }
            }
        }
        let mut currency_codes: HashMap<String, Vec<Arc<Unit>>> =
            HashMap::with_capacity(raw_cc.len());
        for (code, map) in raw_cc {
            let all: Vec<Arc<Unit>> = map.into_values().collect();
            let explicit: Vec<Arc<Unit>> = all
                .iter()
                .filter(|u| u.symbols.iter().any(|s| s == &code))
                .cloned()
                .collect();
            currency_codes.insert(code, if explicit.is_empty() { all } else { explicit });
        }

        let is_es = matches!(lang, "es_ES" | "es-ES" | "es");
        let is_ru = matches!(lang, "ru_RU" | "ru-RU" | "ru");
        let mut ops: Vec<(&'static str, bool)> = Vec::new();
        let (mul_ops, div_ops) = if is_es {
            (MULTIPLICATION_OPERATORS_ES, DIVISION_OPERATORS_ES)
        } else if is_ru {
            (MULTIPLICATION_OPERATORS_RU, DIVISION_OPERATORS_RU)
        } else {
            (MULTIPLICATION_OPERATORS, DIVISION_OPERATORS)
        };
        for &op in mul_ops {
            ops.push((op, false));
        }
        for &op in div_ops {
            ops.push((op, true));
        }
        ops.sort_by(|a, b| {
            Reverse(a.0.chars().count())
                .cmp(&Reverse(b.0.chars().count()))
                .then_with(|| a.0.cmp(b.0))
        });

        Self {
            trie,
            prefix_symbols,
            currency_codes,
            all_operators: ops,
            is_es,
            is_ru,
        }
    }

    #[inline]
    fn trie_step(&self, node_idx: usize, ch: char) -> Option<usize> {
        let children = &self.trie[node_idx].children;
        let idx = if children.len() <= 8 {
            children.iter().position(|&(c, _)| c == ch)?
        } else {
            children.binary_search_by_key(&ch, |&(c, _)| c).ok()?
        };
        Some(children[idx].1 as usize)
    }

    /// Resolves candidate units using exact upstream `disambiguate_unit` precedence:
    /// `surfaces` -> `symbols` -> `surfaces_lower` -> `symbols_lower`.
    #[must_use]
    pub fn lookup_candidates(registry: &UnitRegistry, surface: &str) -> Vec<Arc<Unit>> {
        if !registry.surfaces.get(surface).is_none_or(Vec::is_empty) {
            return registry.lookup_surface(surface).to_vec();
        }
        if !registry.symbols.get(surface).is_none_or(Vec::is_empty) {
            return registry.lookup_symbol(surface).to_vec();
        }
        let lower = surface.to_lowercase();
        if let Some(v) = registry.surfaces_lower.get(&lower) {
            if !v.is_empty() {
                return v.clone();
            }
        }
        if let Some(v) = registry.symbols_lower.get(&lower) {
            return v.clone();
        }
        Vec::new()
    }

    /// Checks if a currency prefix symbol or whitespace-separated ISO currency code
    /// immediately precedes `num_start_b` in `text`.
    /// Enforces `(?<!\w)` before prefix and `(?![a-zA-Z])` after prefix.
    #[must_use]
    pub fn match_prefix(
        &self,
        text: &str,
        num_start_b: usize,
        registry: &UnitRegistry,
    ) -> Option<ScannedUnitPart> {
        if num_start_b == 0 {
            return None;
        }
        let before = &text[..num_start_b];
        for sym in &self.prefix_symbols {
            if before.ends_with(sym.as_str()) {
                let p_start = num_start_b - sym.len();
                // Check (?<!\w) before prefix
                if p_start > 0 {
                    if let Some(prev) = text[..p_start].chars().next_back() {
                        if is_word_char(prev) {
                            continue;
                        }
                    }
                }
                // Check (?![a-zA-Z]) after prefix
                if let Some(next) = text[num_start_b..].chars().next() {
                    if next.is_ascii_alphabetic() {
                        continue;
                    }
                }
                let candidates = registry.lookup_prefix_symbol(sym).to_vec();
                if !candidates.is_empty() {
                    return Some(ScannedUnitPart {
                        unit_surface: sym.clone(),
                        power: RationalPower::ONE,
                        byte_span: (p_start, num_start_b),
                        candidates,
                    });
                }
            }
        }

        // Fast-path: only check whitespace-separated ISO currency codes when the byte
        // immediately preceding the number is horizontal ASCII whitespace or non-ASCII (Unicode ws).
        let prev_b = before.as_bytes()[num_start_b - 1];
        if prev_b == b' ' || prev_b == b'\t' || prev_b >= 0x80 {
            let ws_trimmed =
                before.trim_end_matches(|c: char| c.is_whitespace() && !matches!(c, '\n' | '\r'));
            if ws_trimmed.len() < num_start_b {
                let tok_start = ws_trimmed
                    .char_indices()
                    .rev()
                    .find(|&(_, c)| !is_word_char(c))
                    .map_or(0, |(idx, c)| idx + c.len_utf8());
                let token = &ws_trimmed[tok_start..];
                if let Some(candidates) = self.currency_codes.get(token) {
                    if !candidates.is_empty() {
                        return Some(ScannedUnitPart {
                            unit_surface: token.to_string(),
                            power: RationalPower::ONE,
                            byte_span: (tok_start, ws_trimmed.len()),
                            candidates: candidates.clone(),
                        });
                    }
                }
            }
        }
        None
    }

    fn is_currency_prefix_for_next_number(&self, unit_surface: &str, tail: &str) -> bool {
        if !self.currency_codes.contains_key(unit_surface) {
            return false;
        }
        let trimmed =
            tail.trim_start_matches(|c: char| c.is_whitespace() && !matches!(c, '\n' | '\r'));
        if trimmed.len() == tail.len() {
            return false;
        }
        let mut chars = trimmed.chars();
        match chars.next() {
            Some(c) if c.is_ascii_digit() || c == '.' => true,
            Some('+' | '-' | '−') => chars.next().is_some_and(|c| c.is_ascii_digit() || c == '.'),
            _ => false,
        }
    }

    /// Scans up to `MAX_COMPOUND_UNITS` `(operator, unit + exponent)` pairs starting at `num_end_b`.
    #[must_use]
    pub fn scan_after_number(
        &self,
        text: &str,
        num_start_b: usize,
        num_end_b: usize,
        registry: &UnitRegistry,
    ) -> ScannedUnitExpr {
        self.scan_after_number_with_options(text, num_start_b, num_end_b, registry, false)
    }

    /// Scans up to `MAX_COMPOUND_UNITS` `(operator, unit + exponent)` pairs starting at `num_end_b`,
    /// optionally requiring explicit operators between compound unit tokens (`strict_compound_delimiters`).
    #[must_use]
    pub fn scan_after_number_with_options(
        &self,
        text: &str,
        num_start_b: usize,
        num_end_b: usize,
        registry: &UnitRegistry,
        strict_compound_delimiters: bool,
    ) -> ScannedUnitExpr {
        self.scan_after_number_with_full_options(
            text,
            num_start_b,
            num_end_b,
            registry,
            strict_compound_delimiters,
            false,
        )
    }

    /// Scans up to `MAX_COMPOUND_UNITS` `(operator, unit + exponent)` pairs starting at `num_end_b`,
    /// with full options for `strict_compound_delimiters` and `aggregate_compounds`.
    #[must_use]
    pub(crate) fn scan_after_number_with_full_options(
        &self,
        text: &str,
        num_start_b: usize,
        num_end_b: usize,
        registry: &UnitRegistry,
        strict_compound_delimiters: bool,
        aggregate_compounds: bool,
    ) -> ScannedUnitExpr {
        let prefix = self.match_prefix(text, num_start_b, registry);
        let start_byte = prefix.as_ref().map_or(num_start_b, |p| p.byte_span.0);

        let mut parts = Vec::new();
        let mut cursor = num_end_b;
        let mut slash = false;
        let mut mul_op: Option<&'static str> = None;
        let mut last_valid: Option<(usize, usize)> = None;

        // Optional trailing '-' after number in upstream `(?P<value>%s)-?`
        if text[cursor..].starts_with('-') {
            // Only consume '-' if followed by a unit
            if self
                .match_unit_with_exp_opts(text, cursor + 1, false, registry, aggregate_compounds)
                .is_some()
            {
                cursor += 1;
            }
        }

        for idx in 0..MAX_COMPOUND_UNITS {
            let (op_opt, after_op_b) = self.match_operator(text, cursor);
            // At idx == 0 (between number and first unit), only division operators ("per", "a", "/")
            // or pure whitespace may precede the first unit; never multiplication operators like
            // " times " (so "four times per week" parses "times" as unit "count").
            let (op_opt, after_op_b) = match op_opt {
                Some((op_str, is_div))
                    if idx == 0 && !is_div && !op_str.chars().all(|c| c.is_whitespace()) =>
                {
                    if text[cursor..].starts_with(' ') {
                        (Some((" ", false)), cursor + 1)
                    } else {
                        (None, cursor)
                    }
                }
                other => (other, after_op_b),
            };

            if let Some((op_str, is_div)) = op_opt {
                if !is_div {
                    // Enforce multiplication operator consistency (upstream parser.py:375-405)
                    let is_first_space = idx == 0 && op_str.chars().all(|c| c.is_whitespace());
                    if !is_first_space {
                        match mul_op {
                            None => mul_op = Some(op_str),
                            Some(prev) if prev != op_str => break,
                            _ => {}
                        }
                    }
                } else if !slash {
                    slash = true;
                }

                // Issue #6: grouped compound expressions such as `W/(m*k)`, `kg/(m*(s^2))`, `kg/(m/s)`, `kg*(m/s)`
                if text[after_op_b..].starts_with('(') {
                    let allow_chain = idx == 0;
                    if let Some((g_parts, end_b)) = self.scan_grouped_expr(
                        text,
                        after_op_b,
                        is_div,
                        MAX_COMPOUND_UNITS - parts.len(),
                        allow_chain,
                        strict_compound_delimiters,
                        registry,
                    ) {
                        if is_valid_unit_end(&text[end_b..]) {
                            parts.extend(g_parts);
                            cursor = end_b;
                            last_valid = Some((parts.len(), cursor));
                        }
                    }
                    break;
                }

                if let Some(part) = self.match_unit_with_exp_opts(
                    text,
                    after_op_b,
                    slash,
                    registry,
                    aggregate_compounds,
                ) {
                    if prefix.is_some()
                        && !slash
                        && part.power == 1
                        && self.is_currency_prefix_for_next_number(
                            &part.unit_surface,
                            &text[part.byte_span.1..],
                        )
                    {
                        break;
                    }
                    cursor = part.byte_span.1;
                    parts.push(part);
                    if is_valid_unit_end_opts(&text[cursor..], aggregate_compounds) {
                        last_valid = Some((parts.len(), cursor));
                    }
                } else {
                    break;
                }
            } else {
                // No explicit operator: allowed at idx == 0 (e.g. "10km", "100kWh", "20°C"),
                // or in non-strict mode when multiplication operator is still unset (e.g. "20 Wh/m²").
                let allow_implicit = idx == 0 || (!strict_compound_delimiters && mul_op.is_none());
                if allow_implicit {
                    if idx == 0 && text[cursor..].starts_with('(') {
                        if let Some((g_parts, end_b)) = self.scan_grouped_expr(
                            text,
                            cursor,
                            false,
                            MAX_COMPOUND_UNITS - parts.len(),
                            true,
                            strict_compound_delimiters,
                            registry,
                        ) {
                            if is_valid_unit_end(&text[end_b..]) {
                                parts.extend(g_parts);
                                cursor = end_b;
                                last_valid = Some((parts.len(), cursor));
                            }
                        }
                        break;
                    }
                    if let Some(part) = self.match_unit_with_exp_opts(
                        text,
                        cursor,
                        slash,
                        registry,
                        aggregate_compounds,
                    ) {
                        if idx > 0 {
                            mul_op = Some("");
                        }
                        cursor = part.byte_span.1;
                        parts.push(part);
                        if is_valid_unit_end_opts(&text[cursor..], aggregate_compounds) {
                            last_valid = Some((parts.len(), cursor));
                        }
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
        }

        // Roll back to the longest prefix of matched unit parts that satisfies (?!\w)
        if let Some((valid_len, valid_cursor)) = last_valid {
            parts.truncate(valid_len);
            cursor = valid_cursor;
        } else {
            parts.clear();
            cursor = num_end_b;
        }

        // Suppress unused constant warning if SUFFIXES is used by caller
        let _ = SUFFIXES;

        ScannedUnitExpr {
            prefix,
            parts,
            start_byte,
            end_byte: if cursor > num_end_b {
                cursor
            } else {
                num_end_b
            },
        }
    }

    /// Scans a bounded grouped compound unit expression starting at `'('`.
    /// Supports nested parentheses (up to [`MAX_GROUP_DEPTH`]), grouped numerators/denominators,
    /// multiplication and division inside groups, and integer/superscript group exponents.
    #[allow(clippy::too_many_arguments)]
    fn scan_grouped_expr(
        &self,
        text: &str,
        open_paren_b: usize,
        initial_inv: bool,
        max_slots: usize,
        allow_chain: bool,
        strict: bool,
        registry: &UnitRegistry,
    ) -> Option<(Vec<ScannedUnitPart>, usize)> {
        let (mut parts, mut cur) = self.parse_group_term(
            text,
            open_paren_b,
            1,
            initial_inv,
            max_slots,
            strict,
            registry,
        )?;
        if !allow_chain {
            return Some((parts, cur));
        }

        let mut last_valid: Option<(usize, usize)> =
            is_valid_unit_end(&text[cur..]).then_some((parts.len(), cur));
        let mut mul_op: Option<&'static str> = None;
        while parts.len() < max_slots {
            let (op_opt, after_op_b) = self.match_operator(text, cur);
            let Some((op_str, is_div)) = op_opt else {
                break;
            };
            if !is_div {
                match mul_op {
                    None => mul_op = Some(op_str),
                    Some(prev) if prev != op_str => break,
                    _ => {}
                }
            }
            if after_op_b <= cur {
                break;
            }
            let remaining = max_slots - parts.len();
            if text[after_op_b..].starts_with('(') {
                let Some((term_parts, next_cur)) =
                    self.parse_group_term(text, after_op_b, 1, is_div, remaining, strict, registry)
                else {
                    break;
                };
                parts.extend(term_parts);
                cur = next_cur;
            } else if let Some(part) = self.match_unit_with_exp(text, after_op_b, is_div, registry)
            {
                cur = part.byte_span.1;
                parts.push(part);
            } else {
                break;
            }
            if is_valid_unit_end(&text[cur..]) {
                last_valid = Some((parts.len(), cur));
            }
        }

        let (valid_len, valid_cur) = last_valid?;
        parts.truncate(valid_len);
        Some((parts, valid_cur))
    }

    /// Parses a single parenthesized group `(<expr>)<exp?>` at `depth <= MAX_GROUP_DEPTH`.
    #[allow(clippy::too_many_arguments)]
    fn parse_group_term(
        &self,
        text: &str,
        open_paren_b: usize,
        depth: usize,
        inv: bool,
        max_slots: usize,
        strict: bool,
        registry: &UnitRegistry,
    ) -> Option<(Vec<ScannedUnitPart>, usize)> {
        if depth > MAX_GROUP_DEPTH || max_slots == 0 || !text[open_paren_b..].starts_with('(') {
            return None;
        }
        let mut cur = open_paren_b + 1;
        while text[cur..].starts_with(' ') {
            cur += 1;
        }
        if text[cur..].starts_with(')') {
            return None;
        }

        let mut parts = Vec::new();
        let mut term_inv = false;
        let mut mul_op: Option<&'static str> = None;

        loop {
            if parts.len() >= max_slots {
                return None;
            }
            let prev_cur = cur;
            let remaining = max_slots - parts.len();
            if text[cur..].starts_with('(') {
                let (sub_parts, next_cur) = self.parse_group_term(
                    text,
                    cur,
                    depth + 1,
                    term_inv,
                    remaining,
                    strict,
                    registry,
                )?;
                parts.extend(sub_parts);
                cur = next_cur;
            } else {
                let part = self.match_unit_with_exp(text, cur, term_inv, registry)?;
                cur = part.byte_span.1;
                parts.push(part);
            }
            if cur <= prev_cur {
                return None;
            }

            let mut ws_end = cur;
            while text[ws_end..].starts_with(' ') {
                ws_end += 1;
            }
            if text[ws_end..].starts_with(')') {
                cur = ws_end + 1;
                break;
            }
            if text[ws_end..].starts_with('(') && !strict && mul_op.is_none() {
                mul_op = Some("");
                term_inv = false;
                cur = ws_end;
                continue;
            }

            let (op_opt, after_op_b) = self.match_operator(text, cur);
            match op_opt {
                Some((op_str, is_div)) => {
                    if !is_div {
                        match mul_op {
                            None => mul_op = Some(op_str),
                            Some(prev) if prev != op_str => return None,
                            _ => {}
                        }
                    }
                    term_inv = is_div;
                    cur = after_op_b;
                }
                None => {
                    if !strict && mul_op.is_none() {
                        mul_op = Some("");
                        term_inv = false;
                    } else {
                        return None;
                    }
                }
            }
        }

        if parts.is_empty() {
            return None;
        }

        let (exp_len, exp_power) = parse_group_exponent(&text[cur..])?;
        cur += exp_len;

        let total_mul = if inv {
            exp_power.checked_neg()?
        } else {
            exp_power
        };
        if total_mul != 1 {
            for p in &mut parts {
                let new_pow = p.power.checked_mul(total_mul)?;
                if new_pow.to_f64().abs() > MAX_UNIT_POWER as f64 {
                    return None;
                }
                p.power = new_pow;
            }
        }

        Some((parts, cur))
    }

    /// Matches an operator at `pos`, including spaced division `" / "` (`GH #212`)
    /// or spaced multiplication (`" * "`, `" · "`, `" x "`).
    fn match_operator(&self, text: &str, pos: usize) -> (Option<(&'static str, bool)>, usize) {
        let rest = &text[pos..];
        // Check spaced symbolic operators first: " / ", " /", "/ ", " * ", " · ", " x "
        for &(op, is_div) in &self.all_operators {
            if op.len() == 1 && op != " " {
                // Optional leading space before single-char symbolic operator, and optional trailing space
                let trimmed = rest.strip_prefix(' ').unwrap_or(rest);
                let lead_len = rest.len() - trimmed.len();
                if let Some(after) = trimmed.strip_prefix(op) {
                    let trail_len = if after.starts_with(' ') { 1 } else { 0 };
                    let rest_after = &text[pos + lead_len + op.len() + trail_len..];
                    // Verify a unit or grouped expression actually follows
                    if rest_after.starts_with('(') || self.peek_unit_start(rest_after) {
                        return (Some((op, is_div)), pos + lead_len + op.len() + trail_len);
                    }
                }
            }
        }

        // Exact longest-match operator (e.g. " per ", " a ", " times ", " ")
        for &(op, is_div) in &self.all_operators {
            let matches_op = if op == " a " {
                // Keep division operator " a " lowercase-only so uppercase SI unit "A"
                // (ampere, e.g. "17.0 A at startup.") is not misparsed as division.
                rest.starts_with(op)
            } else {
                starts_with_ci_ascii_or_utf8(rest, op)
            };
            if matches_op {
                let next_pos = pos + op.len();
                let rest_after = &text[next_pos..];
                if self.is_es && op == " por " {
                    let lower_head: String = rest_after
                        .chars()
                        .take(10)
                        .collect::<String>()
                        .to_lowercase();
                    if [
                        "la ", "el ", "los ", "las ", "un ", "una ", "unos ", "unas ", "eso ",
                        "esta ", "este ", "lo ", "su ", "mi ", "tu ",
                    ]
                    .iter()
                    .any(|p| lower_head.starts_with(p))
                    {
                        continue;
                    }
                }
                if rest_after.starts_with('(') || self.peek_unit_start(rest_after) {
                    return (Some((op, is_div)), next_pos);
                }
            }
        }

        (None, pos)
    }

    fn peek_unit_start(&self, rest: &str) -> bool {
        if rest.is_empty() {
            return false;
        }
        let mut node_idx = 0usize;
        for ch in rest.chars() {
            for lc in ch.to_lowercase() {
                let Some(next) = self.trie_step(node_idx, lc) else {
                    return false;
                };
                node_idx = next;
            }
            if self.trie[node_idx].is_terminal {
                return true;
            }
        }
        false
    }

    fn match_unit_with_exp(
        &self,
        text: &str,
        pos: usize,
        slash: bool,
        registry: &UnitRegistry,
    ) -> Option<ScannedUnitPart> {
        self.match_unit_with_exp_opts(text, pos, slash, registry, false)
    }

    fn match_unit_with_exp_opts(
        &self,
        text: &str,
        pos: usize,
        slash: bool,
        registry: &UnitRegistry,
        aggregate_compounds: bool,
    ) -> Option<ScannedUnitPart> {
        let rest = &text[pos..];
        if rest.is_empty() {
            return None;
        }

        // Collect all matching terminal byte lengths in ascending order; iterating in
        // reverse checks longest match first (equivalent to (Reverse(char_len), key)).
        let mut matched_ends: Vec<usize> = Vec::new();
        let mut node_idx = 0usize;
        'walk: for (b_idx, ch) in rest.char_indices() {
            for lc in ch.to_lowercase() {
                let Some(next) = self.trie_step(node_idx, lc) else {
                    break 'walk;
                };
                node_idx = next;
            }
            if self.trie[node_idx].is_terminal {
                matched_ends.push(b_idx + ch.len_utf8());
            }
        }

        for &key_len in matched_ends.iter().rev() {
            let raw_surface = &rest[..key_len];
            let after_unit = &rest[key_len..];

            let Ok((mut exp_len, mut exp_power)) = parse_unit_exponent_rational(after_unit) else {
                continue;
            };
            if aggregate_compounds
                && exp_len > 0
                && after_unit
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_digit)
                && after_unit[exp_len..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '\'' | '"' | '′' | '″'))
            {
                exp_len = 0;
                exp_power = RationalPower::ONE;
            }
            let total_end = pos + key_len + exp_len;

            let power = if slash {
                let Some(neg) = exp_power.checked_neg() else {
                    continue;
                };
                neg
            } else {
                exp_power
            };
            if power.to_f64().abs() > MAX_UNIT_POWER as f64 {
                continue;
            }

            let cleaned_surface = if raw_surface.contains('.') {
                raw_surface.replace('.', "")
            } else {
                raw_surface.to_string()
            };
            // In Spanish, never treat lowercase function/conjunction words (`y`, `o`, `la`, `el`, `en`, `de`, `es`, `un`, `por`)
            // as standalone unit symbols (e.g. `y` = year, `la` = lambert).
            if self.is_es
                && exp_len == 0
                && matches!(
                    cleaned_surface.as_str(),
                    "y" | "o" | "e" | "u" | "la" | "el" | "en" | "de" | "es" | "un" | "por"
                )
            {
                continue;
            }
            // In Russian, prevent lowercase function words and lowercase forms of uppercase-only
            // Cyrillic unit symbols (`В` volt, `А` ampere, `К` kelvin, `Н` newton, `Ф` farad)
            // from matching ordinary Russian prose (`в`, `а`, `к`, `на`, `за`, `от`, `до`, `и`, etc.).
            if self.is_ru
                && exp_len == 0
                && matches!(
                    cleaned_surface.as_str(),
                    "в" | "а"
                        | "к"
                        | "н"
                        | "ф"
                        | "и"
                        | "о"
                        | "у"
                        | "на"
                        | "за"
                        | "от"
                        | "до"
                        | "по"
                        | "из"
                        | "со"
                        | "не"
                        | "но"
                        | "да"
                        | "же"
                        | "ли"
                )
            {
                continue;
            }
            let candidates = Self::lookup_candidates(registry, &cleaned_surface);
            if candidates.is_empty() {
                continue;
            }

            return Some(ScannedUnitPart {
                unit_surface: cleaned_surface,
                power,
                byte_span: (pos, total_end),
                candidates,
            });
        }
        None
    }
}

/// Checks case-insensitive prefix match without allocating a lowercase copy of `haystack`.
#[inline]
fn starts_with_ci_ascii_or_utf8(haystack: &str, lower_needle: &str) -> bool {
    if lower_needle.is_ascii() {
        return haystack
            .get(..lower_needle.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(lower_needle));
    }
    let mut h_chars = haystack.chars().flat_map(|c| c.to_lowercase());
    for nc in lower_needle.chars() {
        if h_chars.next() != Some(nc) {
            return false;
        }
    }
    true
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn is_valid_unit_end_opts(rest: &str, aggregate_compounds: bool) -> bool {
    if aggregate_compounds && rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        let digit_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if rest[digit_len..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '\'' | '"' | '′' | '″'))
        {
            return true;
        }
    }
    is_valid_unit_end(rest)
}

fn is_valid_unit_end(rest: &str) -> bool {
    if rest.chars().next().is_some_and(is_word_char) {
        return false;
    }
    if let Some(after_hyphen) = rest.strip_prefix('-') {
        if after_hyphen.chars().next().is_some_and(char::is_alphabetic) {
            return false;
        }
    }
    true
}

fn superscript_digit_or_sign(ch: char) -> Option<char> {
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
        _ => None,
    }
}

/// Parses an optional group exponent after `')'`, supporting integers, decimals (`^0.5`),
/// and parenthesized rationals (`^(1/2)`), while rejecting malformed `^`, overflow, or chained exponents (`^2^3`).
fn parse_group_exponent(s: &str) -> Option<(usize, RationalPower)> {
    let (exp_len, exp_power) = parse_unit_exponent_rational(s).ok()?;
    if s.starts_with('^') && exp_len == 0 {
        return None;
    }
    let after = &s[exp_len..];
    if exp_len > 0 && after.starts_with('^') {
        return None;
    }
    if after.starts_with('.') && after[1..].starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some((exp_len, exp_power))
}

/// Parses an optional unit exponent (`^?-?[0-9⁰-⁹⁻]+`, `^-?\d+\.\d+`, `^(-?\d+/\d+)`, or ` squared`/` cubed`).
/// Returns `Ok((consumed_bytes, power))`, or `Err(())` when explicit fractional/parenthesized
/// `^` exponent syntax is malformed (so callers do not partially consume the base unit).
fn parse_unit_exponent_rational(s: &str) -> Result<(usize, RationalPower), ()> {
    if let Some(head) = s.get(..8) {
        if head.eq_ignore_ascii_case(" squared") {
            let after = &s[8..];
            if after.is_empty() || !after.chars().next().is_some_and(is_word_char) {
                return Ok((8, RationalPower::from_int(2)));
            }
        }
    }
    if let Some(head) = s.get(..6) {
        if head.eq_ignore_ascii_case(" cubed") {
            let after = &s[6..];
            if after.is_empty() || !after.chars().next().is_some_and(is_word_char) {
                return Ok((6, RationalPower::from_int(3)));
            }
        }
    }

    // Parenthesized rational / decimal exponent: `^(1/2)`, `^(-1/2)`, `^(0.5)`
    if let Some(after_caret) = s.strip_prefix("^(") {
        let Some(close_idx) = after_caret.find(')') else {
            return Err(());
        };
        let inner = &after_caret[..close_idx];
        if inner.contains('(') || inner.contains('^') {
            return Err(());
        }
        let trimmed = inner.trim();
        let rp = if let Some((n_str, d_str)) = trimmed.split_once('/') {
            let n_t = n_str.trim();
            let d_t = d_str.trim();
            if d_t.starts_with('-') || d_t.starts_with('+') {
                return Err(());
            }
            if n_t.len() > 8 || d_t.len() > 6 {
                return Err(());
            }
            let n_body = n_t.strip_prefix('-').unwrap_or(n_t);
            if n_body.is_empty()
                || d_t.is_empty()
                || !n_body.bytes().all(|b| b.is_ascii_digit())
                || !d_t.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(());
            }
            let n = n_t.parse::<i64>().map_err(|_| ())?;
            let d = d_t.parse::<i64>().map_err(|_| ())?;
            RationalPower::new(n, d).ok_or(())?
        } else {
            RationalPower::from_decimal_str(trimmed).ok_or(())?
        };
        if rp.to_f64().abs() > MAX_UNIT_POWER as f64 {
            return Err(());
        }
        let consumed = 2 + close_idx + 1;
        if s[consumed..].starts_with('^') {
            return Err(());
        }
        return Ok((consumed, rp));
    }

    // Decimal exponent with explicit caret: `^0.5`, `^-0.5`
    if let Some(after_caret) = s.strip_prefix('^') {
        if after_caret.starts_with('.') || after_caret.starts_with("-.") {
            return Err(());
        }
        let mut idx = 0usize;
        if after_caret.starts_with('-') {
            idx = 1;
        }
        let int_digits = after_caret[idx..]
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if int_digits > 0 && after_caret[idx + int_digits..].starts_with('.') {
            let frac_start = idx + int_digits + 1;
            let frac_digits = after_caret[frac_start..]
                .bytes()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let total_body = frac_start + frac_digits;
            // Reject `^0.`, `^0.5.5`, `^0.5^2`, or overly long decimals
            if frac_digits == 0
                || after_caret[total_body..].starts_with('.')
                || after_caret[total_body..].starts_with('^')
            {
                return Err(());
            }
            let rp = RationalPower::from_decimal_str(&after_caret[..total_body]).ok_or(())?;
            if rp.to_f64().abs() > MAX_UNIT_POWER as f64 {
                return Err(());
            }
            return Ok((1 + total_body, rp));
        }
    }

    let mut idx = 0usize;
    if s.starts_with('^') {
        idx = 1;
    }

    let rest = &s[idx..];
    let mut digits = String::new();
    let mut consumed = 0usize;
    for (i, ch) in rest.char_indices() {
        if i == 0 && (ch == '-' || ch == '⁻') {
            digits.push('-');
            consumed = i + ch.len_utf8();
        } else if ch.is_ascii_digit() {
            digits.push(ch);
            consumed = i + ch.len_utf8();
        } else if let Some(d) = superscript_digit_or_sign(ch) {
            if d == '-' && !digits.is_empty() {
                break;
            }
            digits.push(d);
            consumed = i + ch.len_utf8();
        } else {
            break;
        }
    }

    if consumed == 0 || digits == "-" {
        return Ok((0, RationalPower::ONE));
    }

    match digits.parse::<i64>() {
        Ok(p) if p.abs() <= MAX_UNIT_POWER => Ok((idx + consumed, RationalPower::from_int(p))),
        _ => Ok((0, RationalPower::ONE)),
    }
}
