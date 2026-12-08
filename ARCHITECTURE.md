# ARCHITECTURE.md — Proposed Modular Rust Architecture

## 1. Crate Layout & Feature Strategy

Initial architecture is a **single modular native Rust library crate** (`quantulum-rs`, library name `quantulum_rs`, version `0.1.0`, Rust Edition `2024`, MSRV `1.85.0`, `#![forbid(unsafe_code)]`), keeping the deterministic core 100% pure Rust with no Python runtime or ML inference dependencies. Separate Python (`quantulum_rs` PyO3) and neural inference (`potion` ONNX) crates may be introduced in later stages.

```text
quantulum-rs/
  Cargo.toml              # package = "quantulum-rs", lib name = "quantulum_rs", edition = "2024", rust-version = "1.85.0"
  src/
    lib.rs                # Public API re-exports & crate-level #![forbid(unsafe_code)]
    quantity.rs           # Quantity struct & methods
    unit.rs               # Unit struct & equality/hash semantics
    entity.rs             # Entity struct & equality/hash semantics
    dimension.rs          # Dimension struct & canonical key helpers
    registry.rs           # Immutable, Send+Sync Unit/Entity registries, shared LazyLock, cycle & limit checks
    normalize.rs          # clean_text normalization & O(n) OffsetMap (orig <-> norm <-> UTF-8 byte spans)
    numbers.rs            # Deterministic spellout, exponent, fraction, range & uncertainty extraction (with _ lookbehind)
    unit_scanner.rs       # Deterministic Trie-based longest-match unit & compound operator scanner
    measurement.rs        # Dimensional reconciliation, MeasurementCandidate & Disambiguator boundary trait
    postprocess.rs        # en_US build_quantity filters (Rule 5 post-Rule-9, 10..12h time), CharIndex & bounded range reconciliation
    disambiguate.rs       # HeuristicDisambiguator, DocumentTokens (±48-token window) & ContextDataset loader
    parser.rs             # End-to-end QuantulumParser, QuantulumParserBuilder & inline_parse* APIs
    speak.rs              # Clean-room English number_to_words_en, Unit::to_spoken & Quantity::to_spoken
    serialization.rs      # serde JSON serialization (simplified & nested) + non-finite float handling
    span.rs               # UTF-8 byte <-> Unicode scalar (char) half-open span conversions
    error.rs              # Typed error enum (thiserror)
    data/                 # Verified MIT-licensed upstream JSON datasets & notices
  benches/                # Criterion 0.7.0 microbenchmarks (parser_bench.rs)
  examples/               # Release evaluation & scaling harnesses (batch_eval, bench_scale)
  fuzz/                   # Isolated cargo-fuzz workspace (12 libFuzzer targets + preserved corpus)
  tests/                  # Integration, parity, concurrency, evaluation, coverage, and malformed-input tests
  scripts/                # Reproducible Python 0.11.0 fixture & benchmark comparison scripts
```

## 2. Core Modules (`quantulum-core`)

### 2.1 Data Model (`model.rs`)
- `Entity { name: String, dimensions: Vec<Dimension>, uri: Option<String> }`
- `Unit { name: String, entity: Entity, surfaces: Vec<String>, uri: Option<String>, symbols: Vec<String>, dimensions: Vec<Dimension>, currency_code: Option<String>, original_dimensions: Option<Vec<Dimension>>, lang: String }`
- `Dimension { base: String, power: i32, surface: Option<String> }`
- `Quantity { value: f64, unit: Unit, surface: String, span: (usize, usize), uncertainty: Option<f64>, lang: String }`
- `span` is **always Unicode scalar (char) offsets** `[start, end)` into the original input `&str` to match Python `str` slicing.

### 2.2 Unit & Entity Registry (`registry.rs`)
- Thread-safe (`Send + Sync`), immutable once built (`Arc<Registry>`).
- Loads embedded `units.json`, `entities.json`, `_lang/en_US/units.json`, `common-words.txt` (with precomputed or build-script-generated pluralized surfaces and `common-words` length buckets).
- Expands SI/IEC `METRIC_PREFIXES` (`Y`..`Yi`, 28 prefixes).
- Computes `derived_units` and `derived_entities` (with dimension permutations) at build time.
- **Custom Units & Entities**: `RegistryBuilder` (replaces upstream's global `USE_GENERAL_UNITS`, `ADDITIONAL_UNITS`, `CustomQuantities` context manager). Building a custom `QuantulumParser` creates a new `Arc<Registry>` with zero global-state mutation or cache-invalidation races.

### 2.3 Normalization & Offset Mapping (`normalize.rs`)
- `OffsetMap`: tracks `byte_idx <-> char_idx` and `clean_text <-> orig_text` shifts (replacing Python's `shifts: defaultdict(int)`).
- Unicode normalization: `× -> x`, `– -> -`, `− -> -`, and English genitive blanking (`'s` / `s'` -> `"  "`).

### 2.4 Numeric & Spellout Parsing (`numbers.rs`)
- **Spelled-out numbers**: Port `text_pattern_reg`, `split_spellout_sequence`, `clean_surface`, and the `curr`/`result` accumulator (supporting `point <digits>`, fractions, and negative words).
- **Digit numbers, ranges, uncertainties, exponents, fractions**:
  - Strip grouping operators, normalize `*10^` / `e` exponents, resolve `base^exp` & Unicode superscripts (fixing or matching upstream's behavior via compatibility flag if needed), expand Unicode fractions (`¼`..`⅞`), split ranges (`-`, `to`) and uncertainties (`+/-`, `±`).
  - Guard against `NaN`/`Inf` and division by zero (`1/0` -> `Err` caught per match).

### 2.5 Measurement Extraction (`extract.rs`)
- **ReDoS-safe two-stage scanner** replacing the monolithic `units_regex`:
  1. Match `prefix? + value` (with boundary checks equivalent to `(?<!\w)` and `(?<![a-zA-Z0-9+.-])`).
  2. Greedily scan up to 4 `(operator, unit + exponent)` pairs using an `AhoCorasick` / longest-match trie over `surfaces` + `symbols`, enforcing operator consistency and `(?!\w)` end boundary.
- Eliminates backtracking explosion while preserving exact match precedence (longest key first).

### 2.6 Dimensional Analysis (`dimensions.rs`)
- `get_unit_from_dimensions` and `get_entity_from_dimensions`:
  - Canonicalizes dimension keys, looks up `derived_units` / `derived_entities`, handles declared vs. expanded entity precedence (e.g., `area` vs. `fuel consumption`), and falls back to `build_unit_name` (`"square ..."`, `"cubic ..."`, `"per ..."`).

### 2.7 Post-Processing & Consecutive Merging (`postprocess.rs`)
- Port all `en_US` heuristics in `build_quantity`: `"absolute "` -> kelvin, `k/M/B/T` suffixes, `[1-2]\d\d0s` decade filter, `am`/`pm` time filter, `($99.99)` accounting currency, `"in"` / `"my"` / `"time"` pruning, `COMMON_WORDS` multi-unit pruning, quote artifact trimming, and meaningless quantity filtering.
- Port `handle_consecutive_quantities`: `"between ... and ..."`, `"X to Y"` range merging, and `"and/or/but"` unit propagation.

### 2.8 Disambiguation Trait (`disambiguate.rs`)
```rust
pub trait Disambiguator: Send + Sync {
    fn choose_unit(&self, surface: &str, text: &str, candidates: &[&Unit], span: Option<(usize, usize)>) -> usize;
    fn choose_entity(&self, text: &str, candidates: &[&Entity], span: Option<(usize, usize)>) -> usize;
}
```
- **`HeuristicDisambiguator`**: Deterministic word-overlap scorer (default; zero ML deps).
- **`PotionDisambiguator`** (`quantulum-potion`): Implements `Disambiguator` using `tokenizers::Tokenizer` + `ort::Session` (`model.onnx`, `labels.json`, `config.json`) loaded from a user-supplied directory.

### 2.9 Serialization & Spoken Output (`serde.rs`, `speak.rs`)
- `Quantity::to_json()` / `from_json()` matching upstream schema (`include_unit_dict`, `include_entity_dict` options).
- `to_spoken()` via `num2words` or built-in English rules.

### 2.10 Python Bindings (`python/`, `quantulum-rs-py`)
- Isolated PyO3 (`0.30.1`, `abi3-py310`, `#![forbid(unsafe_code)]`) + Maturin extension crate under `python/`, building `quantulum_rs._native` and exposing `Dimension`, `Entity`, `Unit`, `Quantity`, `QuantulumParser`, `RegistryLimits`, `CommonWordsLimits`, `ContextDatasetLimits`, `parse`, `parse_many`, and `inline_parse*`.
- Releases the Python GIL via `py.detach(...)` during Rust parsing and enforces bounded batching (`MAX_BATCH_TEXTS = 1_000_000`) and strict immutable parser isolation.

## 3. Stage 1 Architectural Review Findings (Action Items for Stage 2+)

1. **Cyclic Dimension Validation (`registry.rs`)**: `EntityRegistry` and `UnitRegistry` currently validate that dimension `base` names exist, but do not yet reject cyclic dimension graphs (e.g., `A -> B -> A`). Add cycle detection in `RegistryBuilder::build()` before implementing transitive dimensional resolution in Stage 2/3.
2. **Default Cached Registry (`registry.rs`)**: `Registry::default_en_us()` currently parses embedded JSONs on each call. Provide a `LazyLock<Arc<Registry>>` shared default instance in Stage 2 so `parse()` avoids repeated JSON parsing while keeping `RegistryBuilder` isolated.
3. **O(n) Document `OffsetMap` (`span.rs` / `normalize.rs`)**: `byte_span_to_char_span` is O(n) per call. For multi-quantity document parsing in Stage 2, build a single-pass `OffsetMap` per `parse()` call to avoid O(k * n) repeated scans.
4. **Custom Registry Resource Bounds**: Document/enforce optional `RegistryLimits` (max entries / max prefixes) if untrusted external JSONs are supported in public APIs.
