# DESIGN_DECISIONS.md — Architectural Decision Records (ADRs)

## ADR-001: Single Modular Native Rust Crate (`quantulum-rs` / `quantulum_rs`)
- **Context**: Stage 0 proposed a multi-crate workspace (`quantulum-core`, `quantulum-potion`, `quantulum-py`). Stage 1 approved starting with a single modular native Rust library crate.
- **Decision**: Build `quantulum-rs` (`lib` name `quantulum_rs`, v0.1.0, Edition `2024`, MSRV `1.85.0`, `#![forbid(unsafe_code)]`) with clean internal module boundaries. Separate Python (`PyO3`) and neural (`potion` ONNX) crates may be introduced in later stages.
- **Trade-offs**: Avoids premature multi-crate boilerplate while keeping zero Python or ML dependencies in the core.

## ADR-002: Immutable, Thread-Safe Registries (`Registry` / `RegistryBuilder`)
- **Context**: Upstream `quantulum3` uses module-level globals (`USE_GENERAL_UNITS`, `ADDITIONAL_UNITS`, `_CACHE_DICT`, `_BACKEND`), causing thread-safety issues and cache-invalidation hazards.
- **Decision**: Encapsulate all unit/entity data in immutable, `Send + Sync`, `Arc`-backed `Registry` instances built via `RegistryBuilder`.
- **Trade-offs**: Custom unit modifications require building a new `Registry` rather than mutating global state in-place, guaranteeing zero data races and clean isolation.

## ADR-003: Deterministic Ordering & Insertion-Order Preservation (`indexmap` + `BTreeMap`)
- **Context**: Upstream `GH #212` and `GH #230` demonstrate that Python `set` iteration order (`PYTHONHASHSEED`) causes nondeterministic parsing outputs in `quantulum3 0.11.0`.
- **Decision**: Use `indexmap::IndexMap` (`serde_json/preserve_order`) for registry layer merging and `BTreeMap` for candidate sets so all lookups and future scanner tables are 100% deterministic.
- **Trade-offs**: Slight memory overhead vs. `HashMap` during registry construction; negligible at runtime (~398 units).

## ADR-004: Explicit Equality & No `Eq`/`Hash` on Floating-Point `Quantity`
- **Context**: Upstream `Quantity` holds `f64` `value` and `uncertainty`. Implementing `Eq` or `Hash` over `f64` violates Rust's reflexive/transitivity invariants (`NaN != NaN`).
- **Decision**: Implement `Eq` + `Hash` on `Dimension`, `Entity`, and `Unit` (all integer/string fields), and implement only `PartialEq` on `Quantity`. Require `Unit::dimensions.len()` equality in `Unit::eq` (fixing Python's asymmetric `zip()`).
- **Trade-offs**: `Quantity` cannot be used directly as a `HashMap` key, which is sound and idiomatic Rust.

## ADR-005: Strict Non-Finite Float Rejection in JSON Serialization
- **Context**: Python `json.dumps` emits non-standard `NaN`/`Infinity`, whereas `serde_json` silently coerces non-finite `f64` to JSON `null`, losing the distinction between `None` and `NaN`.
- **Decision**: `Quantity::to_json` explicitly validates `f64::is_finite()` on `value` and `uncertainty`, returning `Err(QuantulumError::NonFiniteFloat)` for non-finite values. `Quantity` does not expose a raw `serde::Serialize` impl that could bypass this check.
- **Trade-offs**: Callers with `NaN`/`Infinity` must handle `Err` rather than receiving non-standard JSON or silent `null`.

## ADR-006: Licensing-Safe Embedded Data & `en_US` Pluralization
- **Context**: Upstream `wiki.json` (CC BY-SA 4.0) and `usage.json` (mixed/LLM provenance) cannot be bundled in an MIT crate. Upstream also relies on `inflect` (MIT) for pluralizing unit surfaces.
- **Decision**: Embed only MIT-verified `units.json`, `entities.json`, `en_US_units.json`, `en_US_entities.json`, and `en_US_plurals.json` (130 non-`+s` plural overrides), with a clean-room English pluralizer fallback for custom units.
- **Trade-offs**: Custom unit surfaces not in `en_US_plurals.json` use clean-room English rules rather than full `inflect` parity.

## ADR-007: Unicode Code-Point Spans (`char` Offsets)
- **Context**: Upstream `Quantity.span` uses Python `str` code-point indices, while Rust `&str` uses UTF-8 byte offsets.
- **Decision**: All public `Quantity.span` values use half-open Unicode code-point (`char`) offsets. `span.rs` provides checked conversions (`byte_span_to_char_span`, `char_span_to_byte_span`). Stage 2 will add an O(n) `OffsetMap` per `parse()` call to avoid O(k * n) repeated scans.
- **Trade-offs**: Requires explicit byte-to-char mapping during parsing, but guarantees 100% span compatibility with Python `quantulum3`.

## ADR-008: External Registry Resource Limits & Cycle Detection (`RegistryLimits`)
- **Context**: Malformed or adversarial custom JSON registries could contain cyclic dimension references (`A -> B -> A`), deeply nested chains, or oversized definitions.
- **Decision**: Enforce iterative 3-color DFS cycle detection and depth limits on all dimension graphs (after verifying upstream `units.json`/`entities.json` have zero raw self-references), and enforce `RegistryLimits` on custom JSON layers while keeping trusted embedded data unaffected.
- **Trade-offs**: Custom registries with >10 MiB JSON or >50,000 units require overriding `RegistryLimits` via `RegistryBuilder::with_limits`.

## ADR-009: Rational Arithmetic (`ExactOrFloat`) in Spellout Extraction
- **Context**: IEEE 754 `f64` addition (`2.0 + 0.05`) followed by scaling (`* 1_000_000.0`) produces `2049999.9999999998`, whereas Python's `fractions.Fraction("0.05")` produces `2050000.0`.
- **Decision**: Use checked `i128` rational arithmetic (`ExactOrFloat`) during spellout accumulation, falling back to `f64` on `i128` overflow.
- **Trade-offs**: Matches Python `0.11.0` exact decimal-scale outputs without adding a `num-rational` dependency.

## ADR-010: Linear-Time `regex` Crate for Numeric Extraction
- **Context**: Upstream uses lookarounds (`(?<![a-zA-Z0-9+.-])`) and `re.VERBOSE` in Python's backtracking `re` engine.
- **Decision**: Add `regex = "1"` (`MIT OR Apache-2.0`, MSRV `1.65.0`) and replace lookarounds with explicit char-boundary checks in Rust.
- **Trade-offs**: Guarantees O(n) linear-time matching *per regex search* without catastrophic backtracking, though repeated searches, large inputs, and allocations still require bounded loops and explicit resource limits.

## ADR-011: Two-Stage Longest-Match `UnitScanner` (Replacing `units_regex`)
- **Context**: Upstream `units_regex` builds a monolithic backtracking regex with 4 optional `(operator, unit)` groups over ~1,000+ keys from unsorted Python `set`s (`GH #212`, `Audit-03`).
- **Decision**: Precompute deterministically sorted `(Reverse(char_len), key)` lookup tables in `UnitScanner::from_registry` and greedily scan up to `MAX_COMPOUND_UNITS = 4` `(operator, unit + exponent)` pairs with checkpointed `(?!\w)` boundary rollback.
- **Trade-offs**: Eliminates `PYTHONHASHSEED` nondeterminism and catastrophic backtracking without adding extra regex/trie dependencies, while preserving exact `surfaces -> symbols -> surfaces_lower -> symbols_lower` precedence.

## ADR-012: Dimensional Combination & `Disambiguator` Boundary
- **Context**: Upstream `get_unit_from_dimensions` does not combine repeated base units (e.g. `9.8 m/s/s` -> `"metre per second per second"`), and `disambiguate_unit` mixes extraction with contextual classification.
- **Decision**: `reconcile_unit_from_dimensions` combines repeated bases with checked `i64` arithmetic and cancels zero-power dimensions while preserving `original_dimensions`. `extract_measurements` preserves all `unit_candidates` and `entity_candidates` behind a `Disambiguator` trait boundary for Stage 5.
- **Trade-offs**: Clean separation between deterministic extraction and future contextual disambiguation.

## ADR-013: External `CommonWords` Loader & `MAX_UNIT_POWER = 12`
- **Context**: Upstream's `build_quantity` prunes multi-unit combinations matching `common-words.txt` (`google-10000-english`). Also, compound unit powers must be bounded to prevent `i64` overflow when combining up to 4 units.
- **Decision**: Provide `CommonWords::from_txt` / `CommonWords::from_words` as an optional external loader rather than embedding `common-words.txt` in the crate; bound per-unit exponents at `MAX_UNIT_POWER = 12` (`4 * 12 = 48`, well within `i64`).
- **Trade-offs**: Default `parse_candidates(..., None)` does not prune arbitrary English words formed by concatenating multiple unit symbols unless callers supply a `CommonWords` list, while `"in"`, `"my"`, `"time"`, `"1990s"`, `"1am"`, `"($99.99)"`, ordinals, and codes work out of the box.

## ADR-014: Licensing-Safe `HeuristicDisambiguator` & `DocumentTokens` Windowing
- **Context**: Upstream `no_classifier.py` loads `wiki.json` (CC BY-SA 4.0) and `usage.json` at runtime, and naive per-quantity document scanning is quadratic O(k * n).
- **Decision**: Keep `wiki.json` and `usage.json` out of the crate. Implement `HeuristicDisambiguator` with an independently authored domain-cue + metadata lexical scorer and optional `ContextDataset` external loader (`ContextDatasetLimits`), using single-pass `DocumentTokens` (`±48`-token window via binary search) only when disambiguation is needed.
- **Trade-offs**: Default heuristic behavior differs from upstream `no_classifier.py` (which lacks `wiki.json` licensing clearance in an MIT crate), while achieving deterministic, O(n + k log n) thread-safe resolution and preserving alphabetical tie-breaking.

## ADR-015: Overflow-Safe `midpoint_and_halfwidth`
- **Context**: `(lo + hi) / 2.0` overflows to `f64::INFINITY` for finite ranges near `f64::MAX` (e.g. `1e308 to 1.5e308`).
- **Decision**: Compute `(mid, half)` via `lo + (hi - lo) / 2.0` when `hi - lo` is finite, and `(lo / 2.0 + hi / 2.0, hi / 2.0 - lo / 2.0)` otherwise.
- **Trade-offs**: Exact finite midpoint and half-width across the full `f64` range.

## ADR-016: Clean-Room English Spoken Expansion (`src/speak.rs`) & `inline_parse*`
- **Context**: Upstream uses Python `inflect` and `num2words` for `Quantity.to_spoken()`, `Unit.to_spoken()`, and `inline_parse*`.
- **Decision**: Implement a self-contained pure-Rust English spoken formatter (`number_to_words_en`, `USD`/`EUR`/`GBP` currency formatting, `1e36` `{:g}` fallback, and `pluralize_en_us` reuse) and `OffsetMap`-safe `inline_parse*` helpers without adding external dependencies.
- **Trade-offs**: Covers `en_US` cardinals, decimals, negatives, and major currencies with zero new dependencies; non-English locales remain future work.

## ADR-015: Stage 6.1 Post-Processing & Derived-Entity Hardening
- **Context**: Independent evaluation on `eval_corpus.json` and upstream `0.11.0` verification uncovered three confirmed correctness gaps: (A1) `"450 km/h at..."` absorbing `"at"` (`ampere-turn`), (A2) `"5 pm in Chennai"` leaking `"5 pm"` (`picometre`) after `"in"` pruning, and (A3) `Wh`/`MWh`/`watt hours` resolving to entity `"unknown"`.
- **Decision**:
  1. Prune trailing lowercase `" at"` (`ampere-turn`) in `postprocess.rs` Rule 6 only when `dims.len() > 1` and not followed by punctuation/EOF (preserving `"5 at."` and `"5 At"`).
  2. Re-check the `am`/`pm` time-expression filter after Rule 9 re-reconciliation.
  3. Expand one-step derived entity dimensions (`power * time -> (energy * time^-1) * time -> energy`) in `get_entity_candidates_from_dimensions`.
- **Trade-offs**: Zero new dependencies and zero blanket unit blacklists; `"17.0 A at startup."` still parses `"17.0 A at"` as `"per ampere-turn"` because `"A"` is matched as `"per"` (`dims.len() == 1`).

## ADR-016: Stage 7 Trie Scanner, Bounded Post-Processing & Correctness Closure
- **Context**: Profiling revealed $O(N^2)$ tail lowercasing and linear ~10,000-key scanning in `unit_scanner.rs`, full-document `BETWEEN_TAIL_RE` scanning + double `OffsetMap::identity` allocations in `postprocess.rs`, and `chars().count()` restarts in `numbers.rs`, alongside correctness gaps on `17.0 A at startup.`, `12.5 F` vs `350 F`, `($42.5M)`, `11 pm local time`, and `x86_64`.
- **Decision**:
  1. Replace linear key scan in `UnitScanner` with a sorted-child lowercase-char Trie (`O(L_match)` zero-alloc) and lowercase-only `" a "` division operator matching.
  2. Use `CharIndex` (zero-alloc on ASCII) + `160`-char bounded `BETWEEN_TAIL_RE` lookback, move Rule 5 (`($...)`) after Rule 9 entity reconciliation, and update `TIME_NUM_RE` to `^(?:\d|1[0-2])(\.\d\d)?$`.
  3. Add `'_'` to `is_disallowed_prefix_char` in `numbers.rs` and incremental `(prev_b, prev_c)` char counting in `extract_spellout_values`.
  4. Expand MIT-safe domain cues (`capacitance`, `temperature`, electrical entities) in `HeuristicDisambiguator`.
- **Trade-offs**: Zero `unsafe` code, zero new runtime dependencies, `21.6x` speedup on `31 KB` documents, and MSRV `1.85.0` preserved.

## ADR-017: Stage 8 Isolated Neural Disambiguation Crate (`crates/quantulum-potion`) & Parser Parity Closure
- **Context**: Stage 8 adds optional `PotionBackend` ONNX + HuggingFace tokenizer disambiguation while preserving core `quantulum-rs` MSRV `1.85.0`, zero ML dependencies in the default crate, and zero bundled `model.onnx` weights. Six remaining `quantities.json` parser gaps also required targeted fixes.
- **Decision**:
  1. Place `PotionDisambiguator` in an isolated crate [`crates/quantulum-potion`](crates/quantulum-potion/Cargo.toml) (`#![forbid(unsafe_code)]`, Edition `2024`, MSRV `1.85.0` verified) using `ort 2.0.0-rc.10` (`load-dynamic`) and `tokenizers 0.21.4` (`default-features = false, features = ["fancy-regex"]`) so core `quantulum-rs` retains 5 direct dependencies and zero native/ML linkage.
  2. Enforce explicit local directory loading (`from_dir`), bounded artifact sizes, schema/finite-logit validation, Unicode char-to-byte span alignment for `tokenizers` offsets, and configurable `FallbackPolicy` (`Heuristic` | `FirstCandidate`).
  3. Close 6/10 `quantities.json` parser gaps (`six weeks'`, `four times per week`, `8x2^10 bits`, `10 000 dollars`, `a ⅓ cup`, `three million, two hundred & forty`) at their responsible pipeline layers.
- **Trade-offs**: Runtime ONNX inference requires a user-supplied `onnxruntime` dynamic library (`ORT_DYLIB_PATH`) and local `potion` directory, keeping core builds 100% offline and lightweight.

## ADR-018: Stage 9 Isolated Python Bindings (`python/`) & Deferred Python Neural Distribution
- **Context**: Stage 9 exposes `quantulum_rs` to Python (`>=3.10`, `abi3-py310`) via PyO3 and Maturin while keeping core `quantulum-rs` free of Python/ONNX dependencies and avoiding fragile ONNX Runtime bundling in the default wheel.
- **Decision**:
  1. Place Python bindings in an isolated `python/` crate (`pyo3 0.30.1`, `abi3-py310`, `#![forbid(unsafe_code)]`) exposing frozen `Dimension`/`Entity`/`Unit`/`Quantity` (`Quantity` intentionally unhashable due to `f64`), `QuantulumParser`, `parse`, `parse_many`, `inline_parse*`, and `quantulum_rs.parser` compatibility namespace.
  2. Release the GIL via `py.detach(...)` during all parsing calls, validate/copy batch inputs before detaching (`MAX_BATCH_TEXTS = 1_000_000`), and preserve isolated parser instances without mutable globals.
  3. Defer Python distribution of `quantulum-potion` to a separate future optional package rather than bundling ONNX Runtime or model weights in the default `1.09 MiB` `quantulum-rs` wheel.
- **Trade-offs**: Default Python wheel is lightweight, `100%` self-contained, and zero-`unsafe`; neural disambiguation remains available in Rust via `crates/quantulum-potion`.

## ADR-019: Stage 11 Range Magnitude Propagation, Parenthesized Denominators, Repeated-Unit Ranges & Context Filtering
- **Context**: The Stage 10 upstream issue audit confirmed four parser bugs affecting both `quantulum3 0.11.0` and `quantulum-rs`: GH #8 (`1 to 2 million dollars`), GH #6 (`0.25 W/(m*k)`), GH #126 (`2in-100in` / `2 in - 100 in`), and GH #135 (`Once upon a time`).
- **Decision**:
  1. Propagate RHS scale multipliers (`extract_trailing_scale_word` / magnitude suffixes) to unscaled non-negative LHS endpoints (`!has_explicit_scale_or_exp`) in both `numbers.rs` and `postprocess.rs`, and avoid consuming range hyphens as negative signs on `prefix_num` (`1–2 billion`).
  2. Support single-level bounded parenthesized denominators `/(...)` in `unit_scanner.rs` (`scan_parenthesized_denom`) with clean rollback on empty, unmatched, or nested parentheses.
  3. Extract post-unit `-<digits>` RHS candidates in `measurement.rs` and preserve `" in"` before range separators in `postprocess.rs` so repeated-unit ranges reconcile without altering incompatible-unit pairs.
  4. Suppress `"a time"` (`count`) only when preceded by `"upon"` (`Once upon a time`), preserving `"one time"` and frequency expressions.
- **Trade-offs**: Zero new dependencies, zero `unsafe` code, and MSRV `1.85.0` preserved.

## ADR-020: Stage 12 / 12.1 Opt-In Granular Source Metadata (`AnnotatedQuantity`, `SourceMetadata`, GH #231)
- **Context**: Upstream GH #231 requested access to the raw unit string and separate numeric/unit spans (`"2 M/L"` -> `"M/L"` instead of only `"metre per litre"`). Adding any field (even `pub(crate)`) to `Quantity` breaks downstream struct-literal construction, and unconditionally allocating metadata strings/vectors in ordinary `parse()` adds ~7–11% latency overhead on multi-quantity documents.
- **Decision**:
  1. Preserve `Quantity` unchanged with its original 6 `pub` fields (`value`, `unit`, `surface`, `span`, `uncertainty`, `lang`), `PartialEq`, `to_json`, and `from_json`. Introduce [`AnnotatedQuantity`](src/quantity.rs) (`quantity: Quantity`, `source_metadata: SourceMetadata`) returned by single-pass opt-in APIs `parse_with_metadata` and `QuantulumParser::{parse_with_metadata, parse_many_with_metadata}` (and mirrored in Python via `parse_with_metadata` / `parse_many_with_metadata`).
  2. Parameterize `extract_measurements_with_scanner_and_metadata(..., collect_metadata: bool)` and `parse_candidates_with_options(..., collect_metadata: bool)` so ordinary `parse` / `parse_many` perform zero metadata string or `Vec` allocations.
  3. Avoid duplicating strings/vectors for single contiguous fragments: `SourceMetadata::{numeric_spans, numeric_surfaces, unit_spans, raw_units}` remain empty unless fragments are non-contiguous or repeated (e.g. `"between 1 and 2 million dollars"`, `"2in-100in"`, `"$5/kg"`), with `numeric_components()` / `unit_components()` providing uniform access.
  4. Keep `Quantity::to_json` upstream-compatible by default and provide `AnnotatedQuantity::{to_json, from_json}` (accepting both extended and legacy JSON payloads).
- **Trade-offs**: Zero breaking changes to `Quantity` (`size_of::<Quantity>() == 360` bytes) and zero metadata allocation overhead on ordinary `parse` / `parse_many`.

## ADR-021: Stage 13 Opt-In Strict Compound Delimiters (`GH #175`)
- **Context**: Upstream GH #175 requested an option to disable combining units without an explicit operator (`1 PayPal`, `1 pplga`, `a gin`). Disabling implicit adjacency globally would break `10km`, `100kWh`, `20°C`, or `20 Wh/m²` in default `0.11.0`-compatible parsing.
- **Decision**:
  1. Add `strict_compound_delimiters: bool` (default `false`) to `QuantulumParser` / `QuantulumParserBuilder` and Python `QuantulumParser`, threaded as a `bool` to `UnitScanner::scan_after_number_with_options`.
  2. Keep `idx == 0` adjacency between number and first atomic unit enabled (`10km`, `100kWh`, `20°C`), while gating `idx > 0` implicit concatenation (`""` operator) on `!strict_compound_delimiters && mul_op.is_none()`. Explicit operators (`*`, `/`, `·`, `per`, whitespace, parenthesized denominators) remain enabled in both modes.
- **Trade-offs**: Zero extra allocations, zero new dependencies, and zero regression on default `parse()` / `parse_many()`.

## ADR-022: Stage 14 Configurable Unit Preferences (`UnitPreferences`, GH #151)
- **Context**: Upstream GH #151 requested user-configurable ordered preferences for ambiguous unit symbols (`24"`, `12.5 F`, `5 m`) as low-key disambiguation guidance.
- **Decision**:
  1. Introduce `UnitPreferences` and `UnitPreferenceLimits` (`max_entries=4096`, `max_units_per_entry=64`, `max_name_bytes=256`) supporting both surface-scoped (`prefer_for_surface`) and global (`prefer_units`) ordered lists with first-seen deduplication and typed error validation (`UnknownPreferredUnit`, `InvalidUnitPreference`, `ResourceLimitExceeded`).
  2. Validate preferences against the active `Registry` in `QuantulumParserBuilder::build()`.
  3. Apply preferences in `HeuristicDisambiguator::choose_unit_windowed` strictly as tie-breaking/fallback guidance after `(rel, count, lex)` and before alphabetical fallback, preserving `Disambiguator` trait compatibility and never overriding confident custom or `PotionDisambiguator` neural predictions.
- **Trade-offs**: Zero overhead on default parsing (`preferences: None`), no global mutable state, and MSRV `1.85.0` preserved. Adding `UnknownPreferredUnit` and `InvalidUnitPreference` to `QuantulumError` without `#[non_exhaustive]` preserves compatibility for existing matches on `0.1.0` variants, while downstream exhaustive matches must handle the two new variants.

## ADR-023: Stage 18 Informal Text & False-Positive Hardening (`GH #135` / `PR #271`)
- **Context**: Stage 17.2 reaudit identified 5 reproducible informal-text false-positive gaps in `v0.2.0`: uppercase/dotted clock times (`10 AM`, `6 p.m.`, `11 A.M.`), 2-digit decades (`In the 60s`), idiomatic `"a time"` outside `"upon a time"` (`There was a time...`), standalone lowercase `"at"` in prose (`nine at halftime`), and dotted uppercase initialisms (`21 U.S.C.`).
- **Decision**: Implement bounded contextual guards in `src/postprocess.rs` (`is_clock_time_expression`, `is_two_digit_decade`, `is_dotted_initialism`, generalized `is_trailing_at`, and `lower_surf == "a time"` on sole `count` candidate) without blacklisting valid unit symbols or modifying `UnitScanner` / `Registry`.
- **Trade-offs**: Preserves `"150 am"` / scientific `"5 am"` (`attometre`), `"6 p."` (`penny`), `"60s"` / `"the 60s interval"` (`second`), `"3 counts"`/`"one time"`, `"5 at"` / electrical `"5 at coil winding"` (`ampere-turn`), and `"21 U"` (`atomic mass unit`), with zero new dependencies and zero MSRV/API impact.

## ADR-024: Stage 19 Registry-Driven ISO Currency Code Prefix Recognition (`GH #168` subset)
- **Context**: Upstream GH #168 requested preceding unit parsing (`"on day 5"`, `"USD 100"`). General unit-before-number parsing causes high false-positive rates on ordinal/prose references, whereas registered ISO currency codes (`USD 100`, `EUR 50.25`, `INR 5,000`) are unambiguous currency prefixes.
- **Decision**:
  1. Index `Unit::currency_code` entries (`entity == "currency"`) directly inside `UnitScanner::from_registry` (preferring units whose `symbols` explicitly contain the code, e.g., `"united states dollar"` over `"dollar"` for `"USD"`), requiring zero public API changes to `UnitRegistry`.
  2. Extend `UnitScanner::match_prefix` with an O(1) horizontal-whitespace fast-path (`b' '` / `b'\t'` / non-ASCII `>= 0x80` before `num_start_b`) and exact-case `HashMap` lookup with `(!is_word_char)` left boundary, plus `is_currency_prefix_for_next_number` to prevent a prior prefixed quantity from absorbing the next quantity's ISO currency prefix (`"USD 100 EUR 50"`).
- **Trade-offs**: Zero allocations on noncurrency inputs, preserves `USD100` identifier safety and `usd 100` lowercase safety, and supports custom `currency_code` definitions without hardcoded currency tables.

## ADR-025: Stage 20 Bounded Grouped & Nested Compound Unit Parsing (`GH #6`)
- **Context**: Stage 11 (`B2`) handled only single-level parenthesized denominators (`/(m*k)`), leaving nested groups (`5 kg/(m*(s^2))`), division inside groups (`5 kg/(m/s)`), parenthesized numerators (`10 (N*m)/s`), and group exponents (`10 (m/s)^2`) unsupported.
- **Decision**:
  1. Replace `scan_parenthesized_denom` with a bounded recursive-descent group parser (`scan_grouped_expr`, `parse_group_term`, `parse_group_exponent`) triggered only when `'('` appears at `idx == 0` or after an operator, preserving the zero-overhead fast path for ordinary non-grouped units.
  2. Enforce `MAX_GROUP_DEPTH = 4` (exported), `MAX_COMPOUND_UNITS = 4` total atomic factors across nested groups, `MAX_UNIT_POWER = 12` with `checked_neg`/`checked_mul`, operator consistency within/across groups, and `last_valid` rollback when a trailing non-unit word starts with a unit prefix (e.g., `"10 (m/s)^2 and 5 kg"`).
  3. Update `unit_expr_start_byte` in `src/measurement.rs` so `unit_span` and `raw_unit` include the opening `'('` of grouped numerators.
- **Trade-offs**: Handles arbitrary nesting up to depth 4 and up to 4 atomic factors without unbounded recursion or general-purpose math parsing; fractional (`^0.5`) and chained (`^2^3`) group exponents remain intentionally rejected.

## ADR-026: Stage 21 Registry Prefix Macros (`GH #184`) and Significant Digits (`GH #56`)
- **Context**: Upstream GH #184 requested `"all_SI"` / `"all_binary"` shorthands in unit `"prefixes"` arrays, and GH #56 requested tracking decimal significant figures without altering `Quantity`'s `f64` data model.
- **Decision**:
  1. Split `SI_PREFIXES` (20 SI prefixes) and `BINARY_PREFIXES` (8 IEC prefixes) alongside `METRIC_PREFIXES` in `src/registry.rs`, and expand `"all_SI"` / `"all_binary"` in `RegistryBuilder::build()` via `expand_unit_prefixes` with deterministic first-seen deduplication, a pre-expansion DoS cap, and post-expansion enforcement of `RegistryLimits::max_prefixes_per_unit` and `max_units`.
  2. Add `SourceMetadata::significant_digits(&self) -> Option<usize>` in `src/quantity.rs` (and expose `significant_digits()` on Python `SourceMetadata` and `Quantity`), parsing strictly from contiguous `numeric_surface` rather than `f64` and returning `None` when precision is ambiguous or non-decimal.
- **Trade-offs**: Zero runtime parsing overhead for ordinary `parse()` calls, preserves embedded `units.json` coverage and `Quantity` equality/serialization, and avoids arbitrary-precision decimal dependencies.

## ADR-027: Stage 25.1 Core Parser Correctness (`DEF-01`–`DEF-07`)
- **Context**: Stage 24/24.1 identified seven reproducible core parser defects (`DEF-01`–`DEF-07`): unanchored ordinal filtering (`GH #264`), capital-`E` scientific notation rejected as codes (`GH #263`), range magnitude `'k'` skipped before symbolic units (`GH #283`), spellout `"a"` consuming `'A'` in `"1.2×10⁻³ A"`, sentence-final `'.'` retained from `"C."` (`centavo`) when disambiguated to `degree Celsius`/`coulomb`, hyphenated prose (`"year-round"`) absorbed as unit tokens, and accounting-parenthesized negative currency (`"(£18.5K) to £410K"`) merged as a range.
- **Decision**: Fix each defect at its responsible architectural layer without registry hacks:
  1. `is_english_ordinal_surface` (`src/postprocess.rs`) checks exact English ordinal rules (`11..=13 -> th`, `1 -> st`, `2 -> nd`, `3 -> rd`, `0|4..=9 -> th`) on pure-ASCII digit+suffix surfaces.
  2. `is_alphanumeric_code` (`src/postprocess.rs`) exempts `SCI_CAP_E_RE` (`1E3`, `2.5E-4`, `-1E3`), while Rule 10 rejects dimensionless scientific tokens immediately followed by ASCII alphanumeric/`_` (`1E3X`).
  3. Rule 2 (`src/postprocess.rs`) disables the `symbolic` unit suppression when `surf0 == "k"` and `unit_span.0 == numeric_span.1` (`2-3k m`), preserving `"300 K"` and `"2-3 K"`.
  4. `extract_spellout_values` (`src/numbers.rs`) guards `prefix_num` against `^ | × | · | / | ⁻ | ⁺` (keeping `is_disallowed_prefix_char` unchanged for `NUM_RANGE_REGEX` so `"5 m^2"` still extracts `2`).
  5. `QuantulumParser::parse_internal` (`src/parser.rs`) trims trailing `'.'` across `surface`, `span`, and `SourceMetadata` when the chosen `Unit` has no `.`-ending symbol or surface, supported by `currency` (`centavo`, `peso`, `coin`) and `temperature` (`ambient`, `heated`, `cooled`, `heating`, `cooling`) cues in `src/disambiguate.rs`.
  6. `is_valid_unit_end` (`src/unit_scanner.rs`) rejects unit tokens followed by `'-'` + `char::is_alphabetic` (`year-round`), preserving `"2in-100in"` and registered hyphenated units (`"ampere-turn"`).
  7. `is_ranged` (`src/postprocess.rs`) skips merging when `q1` is accounting-parenthesized negative currency (`q1.surface.starts_with("(-")` or `q1.surface.ends_with(')') && q1.value < 0.0`).
- **Trade-offs**: Zero new dependencies, zero `unsafe`, preserved `"5 m^2"`, `"300 K"`, `"2in-100in"`, `"ampere-turn"`, and `centavo` recognition.

## ADR-028: Stage 25.2 Registry Completeness & Standards (`CAP-02`, `CAP-03`)
- **Context**: Stage 24/24.1 identified missing `"hectare"` surfaces, `GH #183` prefixed unit surfaces (`"15 Mlitre/day"`), the 2022 CGPM SI prefixes (`R`, `Q`, `r`, `q`), IEC `Ri`/`Qi` binary prefixes, and 14 missing active ISO 4217 currencies (`SEK`..`VND`).
- **Decision**:
  1. Index `{prefix}{surface}` and `{prefix}{plural}` (single-word surfaces only) into `UnitRegistry.symbols` (exact-case) via `MergedUnit.extra_symbols` without mutating `Unit.symbols` or `symbols_lower_map`, and have `UnitScanner::from_registry` populate its trie from `symbols.keys()` as well as `symbols_lower.keys()`.
  2. Exclude exact-case ISO `currency_code` symbols from `symbols_lower_map` so `"100 try"` / `"100 sar"` never match `TRY`/`SAR` via case-insensitive fallback, while `"100 TRY"` and `"TRY 100"` match via `symbols` and `prefix_symbols`.
  3. Expand `SI_PREFIXES` (`20 -> 24`), `BINARY_PREFIXES` (`8 -> 10`), `METRIC_PREFIXES` (`28 -> 34`), add `"hectare"` surface, set `"prefixes": ["all_SI"]` on `litre` (preserving explicit prefix lists on `metre`/`watt`), and add the 14 active ISO 4217 currencies to `src/data/units.json`.
- **Trade-offs**: Default registry grows from `398` to `433` units (`+35`); `Unit.symbols` remains 100% backwards-compatible; zero new dependencies or network calls.

## ADR-029: Stage 25.3 Comprehensive ISO 4217 & Manual Prefixed-Unit Aliases
- **Context**: Stage 25.2 left 126 active ISO 4217 currencies uncovered and omitted `{prefix_sym}{surface}` aliases on manually defined prefixed units (e.g. `kilojoule`, `megabyte`, `kilogram`) whose multi-dimensional or historical definitions do not use `"prefixes"`.
- **Decision**:
  1. Embed all `155` active circulating national/regional ISO 4217 currencies from SIX Group `list-one.xml` (`2026-09-17`), excluding `23` non-circulating List One codes (`4` precious metals, `2` sentinel codes, `7` bond/accounting units, `10` funds), using `[code]` as exact-case symbol and excluding `currency_code` from `symbols_lower_map`.
  2. Run a post-merge pass in `UnitRegistry::from_layers` (`src/registry.rs`) that checks manually defined prefixed units (`extra_symbols.is_empty()`) against `METRIC_PREFIXES` and `merged.get(base_name)` with matching `entity`, indexing `{prefix_sym}{surface}` and `{prefix_sym}{plural}` (single-word surfaces) into `symbols_map`.
- **Trade-offs**: Default registry expands from `433` to `559` units (`612` derived keys); zero new runtime dependencies, zero network calls, zero `Unit.symbols` breakage, and exact-case protection against English prose false positives.

## ADR-030: Stage 26.1 Opt-In Compound Measurement Aggregation (`GH #134`, `PR #280`)
- **Context**: Users need compound height (`6ft2in`, `6'2"`, `5 feet 8 inches`), duration (`1 hour 30 minutes`, `2 hours 15 minutes 30 seconds`), calendar (`4 years and 6 months`), and mass (`2 kg 500 g`, `5 lb 4 oz`) aggregation without altering default `0.11.0`-compatible separate-quantity extraction or conflating calendar months/years with fixed seconds.
- **Decision**:
  1. Add opt-in `aggregate_compounds: bool` (default `false`) on `QuantulumParserBuilder` / `QuantulumParser` and Python `QuantulumParser`.
  2. Define an explicit, auditable conversion table in `src/convert.rs` with 4 separated families (`Length`, `Duration`, `Calendar`, `Mass`) sourced from BIPM SI and the 1959 International Yard and Pound Agreement; never infer conversion factors from `Dimension` alone.
  3. Require strictly descending scale (`factor1 > factor2`), bounded component count (`MAX_AGGREGATE_COMPONENTS = 4`), non-negative/certain/finite components, and safe delimiters (`""`, whitespace, `"and"`, `", and"`), preserving component `SourceMetadata` spans and disambiguating prime pairs (`'` + `"`) as `Length` (`foot` + `inch`) over `Duration`.
- **Trade-offs**: Zero overhead and zero behavior change when `aggregate_compounds = false`; extensible `convert.rs` foundation for Stage 27.2 unit conversion.

## ADR-031: Stage 26.2 Opt-In Structured Extraction (`GH #207`, `GH #205`, `GH #158`)
- **Context**: Interleaved equivalent-unit ranges (`"30 °F (−1.1 °C) to 40 °F (4.4 °C)"`), vague lexical expressions (`"a couple hundred years ago"`, `"hundreds of kilometres"`), and multi-axis geometric dimensions (`"16 × 18 inches"`, `"10 × 20 × 30 cm"`) cannot be forced into single midpoint-plus-uncertainty `Quantity` values without corrupting `0.11.0` compatibility or fabricating numeric bounds.
- **Decision**:
  1. Keep `parse()`, `parse_many()`, `Quantity`, and legacy JSON completely unchanged (`parse()` returns the exact same `Quantity` sequence).
  2. Expose additive opt-in `parse_structured(text)` / `QuantulumParser::parse_structured(text)` returning `StructuredExtraction { quantities, equivalent_ranges, vague_quantities, geometric_dimensions }` in both Rust (`src/structured.rs`) and Python.
  3. Validate `EquivalentRange` endpoints via `are_approximately_equivalent` (including affine `convert_temperature` in `src/convert.rs`) so unrelated parenthesized numbers are rejected; represent `VagueQuantity` with `VaguePrecision::{Approximate, Indeterminate}` and `bounds: None` rather than inventing arbitrary intervals; and bound `GeometricDimension` to `MAX_GEOMETRIC_AXES = 4` length axes while rejecting scientific notation (`"1.2 × 10^3 m"`), compound products (`"10 N*m"`), and non-length multiplications (`"5 kg × 2"`).
- **Trade-offs**: Zero runtime overhead on `parse()` / `parse_with_metadata()`, full backward compatibility, and clean separation between intervals, approximate/indeterminate expressions, and geometric axes.

## ADR-032: Stage 26.3 Opt-In Bare Units, Preceding Units & Counted Entities (`GH #226`, `GH #168`, `GH #25`)
- **Context**: Extracting units without numbers (`"measured in kilograms"`), temporal unit-first indices (`"on day 5"`), and counted nouns (`"50 cars"`, `"200 people"`) by default would introduce severe prose false positives, conflate temporal labels with elapsed durations, or pollute the physical unit `Registry`.
- **Decision**:
  1. Reuse `StructuredExtraction` (`parse_structured()`) with three additive fields (`bare_units`, `preceding_units`, `counted_entities`) in Rust and Python, leaving `parse()`, `parse_many()`, `Quantity`, and `Registry` untouched.
  2. Restrict `BareUnit` extraction to explicit measurement `"in <unit>"` contexts and parenthesized explicit compound expressions (`"intake (g/day)"`), reusing `UnitScanner` + `reconcile_unit_from_dimensions` + `Disambiguator`, rejecting single-ASCII-letter ambiguous symbols and spans overlapping `quantities`.
  3. Restrict `PrecedingUnit` extraction to bounded integer temporal-index labels (`second`..`century`) tagged with `PrecedingUnitKind::TemporalIndex` (rejecting `"chapter 5"`, `"room 12"`, `"version 2"`, serial suffixes, and calendar dates).
  4. Extract `CountedEntity` conservatively from non-overlapping `dimensionless` quantities followed by lowercase countable plural/irregular/curated-singular words not registered as units in the active `Registry` and not in a verb/stopword exclusion list.
- **Trade-offs**: Zero overhead on `parse()`, deterministic behavior, zero external NLP dependencies, and explicit documented scope boundaries (`#226`, `#168`, `#25` classified as partially resolved).

## ADR-033: Stage 26.4 Exact Bounded Rational Dimensional Algebra (`GH #6`)
- **Context**: Supporting fractional unit exponents (`5 m^0.5`, `10 m^(1/2)`, `10 (m/s)^(1/2)`, `2 (m^2)^(1/2)`) with exact cancellation (`m^(1/2) * m^(1/2) = m`) and hash/equality equivalence (`m^(2/4) == m^(1/2)`) cannot rely on floating-point `f64` exponents without precision drift and broken `Eq`/`Hash` keys.
- **Decision**:
  1. Introduce `RationalPower` (`num: i64`, `den: u32 >= 1`, GCD-reduced, canonical zero `0/1`, `MAX_EXPONENT_DENOM = 10_000`, `MAX_EXPONENT_NUM = 120_000`) in `src/dimension.rs` with zero new dependencies, `i128` intermediate checked arithmetic, `PartialEq<i64>`, and `From<i64>`.
  2. Serialize integer powers as JSON integers (`"power": 2`) and fractional powers as canonical `"num/den"` strings (`"power": "1/2"`), preserving existing integer registries and custom registries while supporting rational dimensions.
  3. Reject malformed fractional/parenthesized exponent syntax (`^(1/0)`, `^(0/0)`, `^(1/-2)`, `^0.1234567890123`, `^((1/2))`, `^(1/2)^2`, `^0.`, `^.5`, unclosed `^(`) in `UnitScanner` (`Err(())`) so base units are not partially consumed into misleading valid units.
- **Trade-offs**: Changing `Dimension.power` from `i64` to `RationalPower` breaks Rust struct-literal construction (`Dimension { base, power: 2, surface }`) and direct `i64` binding, documented with migration via `Dimension::new` / `RationalPower::from` / `as_i64()`, while preserving `PartialEq<i64>`, `Dimension::new`, Python `int` parity, and integer JSON compatibility.

## ADR-034: Stage 27.1 Feature-Gated Python `PotionBackend` & Packaging Isolation
- **Context**: Python users need access to the existing Rust `PotionDisambiguator` (`crates/quantulum-potion`), but default `quantulum-rs` Python wheels must stay lightweight, dependency-free at runtime, and usable without ONNX Runtime, and `pip` optional extras cannot toggle Cargo features in an already-compiled wheel.
- **Decision**:
  1. Gate `quantulum-potion` behind Cargo feature `potion = ["dep:quantulum-potion"]` (`default = []`) in `python/Cargo.toml` so default wheels (`1.26 MiB`) ship zero ML/ONNX dependencies and neural-enabled wheels (`2.03 MiB`) are built explicitly with `--features potion` while preserving `abi3-py310` and keeping root `Cargo.lock` untouched.
  2. Always export `POTION_AVAILABLE`, `is_potion_available()`, `PotionBackend`, and `QuantulumParser(..., potion_backend=None)` so Python imports never fail without ONNX Runtime; default wheels raise an explicit `RuntimeError` when `PotionBackend(...)` is called.
  3. Add `PotionDisambiguator::from_paths`, `init_ort_from_path`, and `std::panic::catch_unwind` around `ort` environment/session initialization in `crates/quantulum-potion/src/lib.rs` so incompatible ONNX Runtime DLLs (e.g. `1.17.1`) surface as `RuntimeError` rather than `PanicException`.
- **Trade-offs**: Two wheel build variants (`default` vs `--features potion`) are needed rather than a pure-Python `pip` extra, because Rust `ort` + `tokenizers` linkage happens at wheel compile time; neural training/dataset preparation remains out of scope for this stage.


## ADR-035: Native Registry-Aware Unit Conversion Engine (Stage 27.2)

- **Decision**: Extend `src/convert.rs` with a pure-Rust, registry-aware `UnitConverter`, `ConversionError`, and top-level/parser conversion APIs (`convert_value`, `convert_temperature_difference`, `can_convert`, `convert_quantity`, plus Python `Quantity.convert_to`, `QuantulumParser.*`, and module functions), unifying Stage 26.1 aggregation (`unit_family_factor`) and Stage 26.2 equivalent-unit range checking (`convert_temperature`, `are_approximately_equivalent`) around a single authoritative factor table.
- **Rationale**:
  - Avoids any runtime dependency on `pint` or external Python libraries, keeping core MSRV `1.85.0` and zero new runtime dependencies.
  - Uses explicit `SemanticBase` signatures (`Length`, `Mass`, `Duration`, `Calendar`, `Current`, `Information`, `Angle`) rather than raw `Entity` names so that `Calendar` (`month`/`year`) is never silently converted to fixed `Duration` (`second`), `Angle` (`radian`/`degree angle`) is kept distinct from `Dimensionless`, `Information` (`bit`/`byte`) is kept distinct from `Dimensionless`, and ambiguous/region-dependent/logarithmic/exchange-rate-dependent units (`currency`, `decibel`, `gallon`, `ton`, `steradian`) are explicitly rejected with typed `ConversionError`s.
  - Supports affine temperatures (`K`, `°C`, `°F`, `°R`) with below-absolute-zero validation, separate `convert_temperature_difference` delta scaling, and `AffineInCompound` rejection.
  - Supports SI (`24`) and IEC (`10`) prefixes, custom derived units via `Unit.dimensions` (bounded by `MAX_CONVERSION_DEPTH = 4` with cycle detection), and custom-unit entity verification (`IncompatibleCustomUnit`).
- **Trade-offs**: Covers `289 / 559` registered units in the default `en_US` registry (`270` excluded for currency/FX, logarithmic scales, or region/context ambiguity); ad-hoc compound string conversions (`convert_value(72.0, "kilometre/hour", "metre/second")`) construct a `UnitScanner` on demand unless pre-resolved `Unit`s (`convert_quantity` / `convert_unit_value`) are passed.


## ADR-036: Distance-Weighted Local Disambiguation, Opt-In Diagnostics & Bounded Noun Phrases (Stage 27.3)

- **Decision**:
  1. Add 3-tier token-distance weighting (`DocumentTokens::window_words_with_distances`: immediate `<= 3` tokens `+4.0`/`+2.5`, local `4..=8` tokens `+2.5`/`+1.5`, far `9..=48` tokens `+1.0`/`+0.75`) in `src/disambiguate.rs` and restore ambiguous single-unit candidates in `src/postprocess.rs` after trailing preposition pruning (`"22 F in the filter"`).
  2. Add opt-in `parse_with_diagnostics` returning `(Vec<Quantity>, Vec<DisambiguationDiagnostic>)` (`DisambiguationCandidateScore` with `relative_score` explicitly documented as non-probabilistic, `used_fallback`, `evidence_tokens`, and `backend` `"heuristic"`/`"potion"`/`"custom"`), preserving `Quantity` fields and zero-allocation ordinary `parse()`.
  3. Extend `src/structured.rs` for parenthesized measurement-heading bare units (`"Temperature (°C)"`, `"Mass (kg)"`, `"Units: kg/m^3"`, `GH #226`) and 1–2 modifier counted noun phrases (`"50 electric cars"`, `"12 large books"`, `"3 desktop computers"`, `GH #25`), rejecting adverbs (`-ly`), verbs, and registered units.
  4. Schedule optional neural training/dataset ingestion tooling (`GH #116` / `Stage 27.1`) for a dedicated future stage (`Stage 28`) with clean-room dataset licensing (`MIT`/`CC0` or user-supplied data), `tokenizers` + ONNX export, and validation harness.
- **Rationale**: Fixes conflicting-context disambiguation (`"350 F, near the 10 F capacitor"`), candidate loss after preposition pruning (`"22 F in the filter"`), and multi-word counted noun phrases without introducing mandatory NLP dependencies, unbounded caches, or breaking `Quantity` serialization.


## ADR-037: Extensible LanguagePack & LocaleFormat Architecture (Stage 28.1)

- **Decision**: Introduce `src/lang.rs` with `LanguagePack` (`Arc`-shared, `LazyLock` singleton `EN_US_LANGUAGE_PACK`), `LocaleFormat` (`DecimalSeparator`, `GroupingSeparator`, strict validation & `normalize_locale_numbers`), `InflectionMode` (`English`, `Identity`, `Custom`), `supported_languages() -> &["en_US"]`, and `validate_language_id`, while keeping physical units, `RationalPower` dimensions, and `UnitConverter` in the shared language-independent registry.
- **Rationale**:
  - Prepares the codebase for Spanish (`GH #156`, Stage 28.2) and Russian (`GH #94`, Stage 28.3) without duplicating conversion tables, scattering `if lang == ...` branches, or applying `pluralize_en_us` to non-English registries.
  - Preserves `en_US` zero-overhead fast path (`self.locale == LocaleFormat::en_us()` skips `normalize_locale_numbers`), never silently falls back to English for unsupported languages, and rejects attaching the English-only `PotionDisambiguator` to non-`en_US` parsers.
  - Full Russian lexical rules, morphological inflection, and neural training remain scheduled for Stages 28.3+ ([MULTILINGUAL_IMPLEMENTATION_SPEC.md](MULTILINGUAL_IMPLEMENTATION_SPEC.md)).

## ADR-038: Production Spanish (`es_ES`) Support via Shared Physical Registry (Stage 28.2)

- **Decision**: Implement `es_ES` (`GH #156`) by layering `src/data/es_ES_units.json` + Spanish SI-prefix surface propagation + `pluralize_es_es()` over the shared language-independent `units.json`/`entities.json` registry, and dispatching `LanguagePack::es_es()`, Spanish spellout/long-scale (`billón = 10^12`), `"por"` compound delimiter, Spanish range/aggregation/stopword rules, `domain_cues_for_entity_es`, and Spanish structured anchors without duplicating `UnitConverter` or building a separate Spanish parser.
- **Rationale**:
  - Preserves canonical unit names and `UnitConverter` compatibility across `en_US` and `es_ES` with zero duplicate conversion tables.
  - Prevents Spanish function words (`y`, `la`, `el`, `en`, `de`, `es`, `un`, `por`) from being absorbed as unit symbols (`year`, `lambert`, `electronvolt`) and maps `SourceMetadata` spans back through `LocaleFormat::es_es()` `OffsetMap` normalization so all spans remain exact Unicode scalar indices into the original input.
  - Keeps `PotionDisambiguator` gated to `"en_US"` and leaves `en_US` hot paths untouched.


## ADR-039: Production Russian (`ru_RU`) Support via Explicit Inflection Tables & Script Separation (Stage 28.3)

- **Decision**: Implement `ru_RU` (`GH #94`) by layering `src/data/ru_RU_units.json` (`83` units with explicit nominative/genitive/paucal/plural/prepositional forms) + Russian SI-prefix word/Cyrillic symbol propagation over the shared `units.json`/`entities.json` registry, and wiring `LanguagePack::ru_ru()`, `LocaleFormat::ru_ru()`, `InflectionMode::Russian`, Russian spelled-out/fraction/range/compound/structured support, and `domain_cues_for_entity_ru` without duplicating `UnitConverter` or transliterating Cyrillic/Latin lookalikes.
- **Rationale**:
  - Russian paucal/plural/case morphology (`1 метр`, `2 метра`, `5 метров`, `11 метров`, `21 метр`) cannot be modeled by English `-s` suffixing; explicit surface tables plus prefix propagation keep the registry deterministic and auditable.
  - Separating Cyrillic (`м`, `с`, `В`, `А`, `К`) from Latin (`m`, `c`, `B`, `A`, `K`) by exact codepoint and blocking lowercase Russian prepositions/lookalikes (`в`, `а`, `к`, `н`, `ф`, `и`, `на`, `за`, `от`, `до`) prevents prose false positives while preserving uppercase symbols (`220 В`, `5 А`).
  - `PotionDisambiguator` remains gated to `"en_US"`, and comprehensive Russian POS/NER remains out of scope.

## ADR-040: Isolated Offline ONNX Neural Training Toolchain (Stage 28.4)

- **Decision**: Implement neural classifier training, dataset validation, deterministic splitting, ONNX export, bundle contract validation, and evaluation as an isolated optional Python package in `tools/training/` (`quantulum-training` / `quantulum-train` CLI) rather than inside `quantulum-rs` or the default `quantulum_rs` wheel.
- **Rationale**:
  - Preserves `quantulum-rs`'s 5 direct runtime dependencies, MSRV `1.85.0`, `#![forbid(unsafe_code)]`, and lightweight default Python wheels without PyTorch, ONNX, or ONNX Runtime bloat.
  - Matches `crates/quantulum-potion/src/lib.rs`'s exact `ids`/`flags`/`rel`/`case` -> `logits` contract (opset-17 ONNX, `MAX_REL=48`, `MAX_SPAN=16`, `MAX_CHARS=1500`) without automatic network downloads, building an offline `WordLevel` `tokenizer.json` deterministically when `--tokenizer` is not supplied.
  - Keeps `PotionDisambiguator` and training validation gated to `en_US`, while enforcing provenance, license, duplicate, conflict, and cross-split leakage checks at dataset ingestion time.

## ADR-041: Semantic Reconciliation & Clause-Boundary Hardening (Stage 29.1)

- **Decision**: Separate physical dimensional equality from semantic unit/entity identity (`reconcile_unit_from_dimensions` skips STP-referenced `"standard ..."` volumetric flow units unless explicitly written, and `get_entity_candidates_from_dimensions` keeps generic `energy^1 * mass^-1` as `"unknown"` unless radiation context is present); guard `resolve_unit_spec` against custom canonical dimension overrides; add clause-boundary attenuation in `DocumentTokens::window_words_with_distances`; and permit 1-char bare symbols strictly inside validated measurement headings (`extract_bare_units_for_lang`).
- **Rationale**: Prevents silent semantic drift (`L/min` -> `standard litre per minute`, `J/g` -> `radiation absorbed dose`) and custom-registry factor leakage without inventing unverified physical entities or breaking `parse()` backward compatibility.
