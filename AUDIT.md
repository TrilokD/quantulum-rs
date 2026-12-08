# AUDIT.md — Upstream Source, Competitor & Rust Feasibility Audit

## 1. Upstream Source Audit (`quantulum3` `0.11.0`, commit `b43222f`)

### 1.1 Parsing Pipeline & Call Graph

Entry point: `parser.parse(text, lang="en_US", verbose=False, classifier_path=None)` (`quantulum3/parser.py:576-649`).

1. **Text Cleaning**: `clean_text(text, lang)` (`parser.py:507-522`)
   - Replaces `×` -> `x`, `–` -> `-`, `−` -> `-` (`parser.py:513-515`).
   - Calls `_lang/en_US/parser.py:clean_text` (`_lang/en_US/parser.py:460-468`), which replaces English genitives `(?<=\w)(\'s\b|s\')(?!\w)` with two spaces `"  "` to preserve character offsets.
2. **Spelled-Out Number Extraction & Substitution**:
   - `extract_spellout_values(text, lang)` -> `_lang/en_US/parser.py:115-195`:
     - Matches `reg.text_pattern_reg(lang)` (`regex.py:288-294`, `_lang/en_US/regex.py:81-90`).
     - Splits adjacent independent numbers via `split_spellout_sequence` (`_lang/en_US/parser.py:62-111`) using word ranks (`units=1`, `tens=2`, `scales>=3`).
     - Filters out vague quantifiers (`{"several", "couple", "some"}` in 3 words before span, `_lang/en_US/parser.py:128-136`).
     - Cleans leading/trailing `"and"`, spaces, and `miscnum` via `clean_surface` (`_lang/en_US/parser.py:23-58`).
     - Accumulates numeric value using `curr` / `result` state machine and `Fraction` for `"point <digits>"` (`_lang/en_US/parser.py:142-183`).
   - `substitute_values(text, values)` (`parser.py:39-55`):
     - Replaces each spelled-out span with `str(float_value)` and builds `shifts: defaultdict(int)` mapping character indices in `final_text` back to `orig_text`.
3. **Regex Quantity Extraction**:
   - Iterates `reg.units_regex(lang).finditer(text)` (`parser.py:617`, `regex.py:299-362`).
   - `units_regex` captures `prefix`, `value` (via `range_pattern`), and up to 4 `(operatorN, unitN)` pairs.
4. **Value Parsing**: `get_values(item, lang)` (`parser.py:95-163`)
   - Strips grouping operators `(?<=\d)[, ](?=\d{3})`.
   - Normalizes multiplication-exponent notation `(?<=\d)(*| |·|x| times )(e|E|10)\^?` -> `e`.
   - Calls `resolve_exponents(value, lang)` (`parser.py:167-214`).
   - Substitutes Unicode fractions (`¼`..`⅞`) via `reg.unicode_fractions()`.
   - Handles:
     - **Ranges** (`range_separator`: `values[1] < values[0]` raises `ValueError`; returns `mean = sum/2`, `uncertainty = mean - min`).
     - **Uncertainties** (`uncer_separator`: `+/-`, `±`, etc.; returns `[val]`, `uncertainty = err * factor`).
     - **Fractions** (`\d+/\d+`: uses `fractions.Fraction`; `ZeroDivisionError` -> `ValueError`).
     - **Scalar** (`float(value) * factors[0]`).
5. **Unit & Dimensional Resolution**: `get_unit(...)` (`parser.py:343-432`)
   - No unit groups -> `dimensionless`, `unit_shortening = item.end() - item.end("value")`.
   - Loops over `["prefix", "unit1", "unit2", "unit3", "unit4"]`, enforcing operator consistency and tracking `slash` (negative powers after division operator `per`, `/`, ` a `).
   - Calls `_lang/en_US/parser.py:parse_unit` (`_lang/en_US/parser.py:199-225`) to strip `.` and extract numeric/superscript/written (`squared`, `cubed`) powers.
   - Disambiguates each unit surface via `disambiguate.disambiguate_unit(...)` (`disambiguate.py:38-60`).
   - Reconciles compound dimensions via `get_unit_from_dimensions` (`parser.py:230-255`) and `get_entity_from_dimensions` (`parser.py:277-312`).
6. **Surface & Span Mapping**: `get_surface(...)` (`parser.py:436-464`)
   - Applies `unit_shortening`, extends trailing spaces, maps back to `orig_text` via `shifts`, and trims leading/trailing `" "` and `"-"`.
7. **Post-Processing & Filtering**: `build_quantity(...)` (`_lang/en_US/parser.py:229-456`)
   - `"absolute "` prefix before dimensionless -> `kelvin`.
   - Suffixes `k/K/M/B/T` (e.g. `5k miles`, `$3T`) applied to values and removed from `original_dimensions`.
   - Decade filter (`[1-2]\d\d0s` -> strips `s`, becomes dimensionless).
   - Time filter (`1am`, `5.12 pm` -> discarded as `None`).
   - Accounting negative currency (`($99.99)` -> `-99.99`).
   - Common-word pruning (`" in"`, `" my"`, `" time"`, plus `COMMON_WORDS` multi-unit combination check using `common-words.json`).
   - Quote artifact trimming (`parser.is_quote_artifact`).
   - Meaningless quantity filter (`"a"`, `"an"`, `"one"`, ordinals `1st|2nd|3rd|[04-9]th`, alphanumeric codes `\d+[A-Z]+\d+`, `"a second"`).
8. **Consecutive Quantity Merging**: `handle_consecutive_quantities(quantities, orig_text)` (`parser.py:531-572`)
   - Merges `"between X and Y"` and `"X to Y"` into a single ranged `Quantity` with `uncertainty`.
   - Propagates unit in coordinated quantities (`"45 and 50 mg"` -> `"45 mg"` and `"50 mg"`).

### 1.2 Upstream Bugs & Quirks Observed

1. **`resolve_exponents` superscript bug** (`parser.py:200-201`): `exp.replace(superscript, substitute)` discards the return value because Python strings are immutable.
2. **`re.VERBOSE` whitespace in `UNCERTAINTIES`** (`_lang/en_US/regex.py:93`, `regex.py:282, 360`): `"plus or minus"` is unescaped inside `re.VERBOSE`, so spaces are stripped (`plusorminus`), causing `"5 plus or minus 0.5 kg"` to fail to parse as a single uncertainty.
3. **Mutable default arguments** (`classes.py:56, 118, 120, 121`): `dimensions=[]`, `surfaces=[]`, `symbols=[]`.
4. **Global mutable registry state** (`load.py:18, 171-217`, `model_disambiguation.py:38-40`): Not thread-safe without external locking.

### 1.3 Data Model & Serialization (`classes.py`)

- `Entity(name, dimensions, uri)` (`classes.py:48-105`)
- `Unit(name, entity, surfaces, uri, symbols, dimensions, currency_code, original_dimensions, lang)` (`classes.py:109-220`)
- `Quantity(value, unit, surface, span, uncertainty, lang)` (`classes.py:226-337`)
- `to_dict()` / `to_json()` / `from_dict()` / `from_json()` via `JSONMIxin` (`classes.py:14-44`). Note: `Quantity.to_dict()` defaults `include_unit_dict=False`, `include_entity_dict=False`, outputting unit/entity as strings unless flags are `True`.

### 1.4 Disambiguation Backends

1. **Heuristic (`no_classifier.py:11-36`)**:
   - Loads `training_set(lang)` (`usage.json` + `wiki.json`).
   - Scores each candidate by `count / total` where `count` is substring occurrences of training words (`word in text`) and `total` is sum of training text character lengths. Ties broken by `count`, then sorted candidate name (`disambiguate.py:24, 34`).
2. **Neural Potion+Attention (`model_disambiguation.py:180-284`)**:
   - Windowing: `window(text, span, max_chars=1500)`.
   - Tokenization: HuggingFace `tokenizers` (`minishlab/potion-base-8M` `tokenizer.json`, no padding/truncation).
   - Features: `ids`, `flags` (tokens overlapping `span`, capped at `MAX_SPAN=16`), `rel` (relative token offset clipped to `[-48, 48] + 48`), `case` (`0=lower/non-alpha, 1=Title, 2=UPPER, 3=mixed`).
   - Inference: `model.onnx` (int8 dynamic quantized 4-layer, 8-head, d=256 transformer over frozen int8-quantized Potion embeddings), output `logits` indexed by `labels.json`.

---

## 2. Competitor & Package-Name Research

### 2.1 Package-Name Availability (Verified via crates.io & PyPI APIs)

| Package Name | crates.io | PyPI | Notes |
| :--- | :--- | :--- | :--- |
| `quantulum-rs` | **Available (404)** | **Available (404)** | Recommended crate & distribution name |
| `quantulum_rs` | **Available (404)** | **Available (404)** | PEP 503 normalizes to `quantulum-rs`; recommended Python import name |
| `quantulumrs` | **Available (404)** | **Available (404)** | Also unencumbered |
| `quantulum` | Available (404) | **Taken (`0.1.16`)** | Original Python 2/3 package by Marco Lagi |
| `quantulum3` | Available (404) | **Taken (`0.11.0`)** | Upstream Python package |

*(Unrelated finance/quantum crates exist under `quantrs`, `RustQuant`, `QuantRS2`.)*

### 2.2 Ecosystem & Competitor Landscape

| Library | Language | Category | Gap vs. `quantulum-rs` |
| :--- | :--- | :--- | :--- |
| `duckling` (crate `0.4`) | Rust | Rule-based NLP parser (Facebook Duckling port) | Covers numerals, temperature, distance, volume, money, time — **lacks** `quantulum3`'s 400+ SI/imperial/domain units, compound dimensional reconciliation (`kg/cm³`), and `quantulum3` API/JSON compatibility. |
| `uom`, `dimensioned`, `quantities` | Rust | Compile-time / typed unit conversion | **Not competitors**: they do unit arithmetic/conversion on known values, not unstructured NLP extraction. |
| `text2num` | Rust | Spelled-out number parser (`no_std`) | Only parses number words; does not extract units, ranges, uncertainties, or compound dimensions. |
| `num2words` / `english-numbers` | Rust | Number-to-words formatting | Only handles inverse (`to_spoken`-style) formatting. |
| `langextract-rust` | Rust | LLM-backed structured extraction | Requires LLM inference; not deterministic, offline rule-based extraction. |

**Conclusion**: No Rust port of `quantulum` or `quantulum3` exists on crates.io, PyPI, or GitHub. `quantulum-rs` fills a clear gap.

---

## 3. Rust Feasibility Assessment

### 3.1 Technical Challenges & Mitigations

| Area | Upstream Behavior | Rust Challenge | Mitigation |
| :--- | :--- | :--- | :--- |
| **Regex lookarounds** | 8+ regexes use `(?=...)`, `(?!...)`, `(?<=...)`, `(?<!...)` | `regex` crate forbids lookarounds (linear-time DFA guarantee) | Use `fancy-regex` for patterns requiring lookarounds, OR rewrite boundary checks (`(?<!\w)` / `(?=\W)`) as Rust char-boundary checks + two-step `regex` matching where possible. |
| **ReDoS / Regex size** | `units_regex` has 4 optional `(op, unit)` groups × ~1,000+ unit keys | Large NFA/backtracking regexes can exceed `regex` size limits or backtrack slowly in `fancy-regex` | **Decompose `units_regex`**: match `prefix? + value` first with `regex`, then parse up to 4 `(operator, unit)` tokens greedily using an Aho-Corasick / trie / sorted-key scanner! Eliminates ReDoS and huge regex compilation. |
| **Unicode offsets** | `span` is Python `str` codepoint indices (`"🚀 10 km"` -> `(2, 7)`) | Rust `&str` indices are UTF-8 byte offsets (`(5, 10)`) | Convert byte offsets to Unicode scalar (`char`) indices via a precomputed `byte_to_char` mapping or single-pass offset tracker. |
| **Float & Fraction parsing** | `float()` + `fractions.Fraction` | `f64::from_str` accepts `"inf"`/`"nan"`, whereas `NUM_PATTERN` only matches digits | Parse `num/den` directly as `num as f64 / den as f64` (checking `den == 0.0` -> `Err`). |
| **English inflection (`inflect` / `num2words`)** | `inflect.plural()` for unit surfaces; `num2words` for `to_spoken()` | No exact 1:1 Rust `inflect` clone | Pre-generate pluralized unit surfaces from `units.json` or implement deterministic English pluralization rules + lookup table for irregulars; use `num2words` crate or custom English rules for `to_spoken()`. |
| **Runtime customization & caching** | Global mutable dicts + `clear_caches()` | Global mutability conflicts with Rust thread safety | Encapsulate registry & compiled matchers in `QuantulumParser` (`Send + Sync`); use `Arc` snapshots for custom unit/entity builders. |
| **ONNX + Tokenizer (`potion`)** | `onnxruntime` + `tokenizers` | C++ FFI / native shared libs (`ort`), large binary | Gate behind Cargo feature `potion` (`ort` + `tokenizers`). Keep core crate 100% pure Rust with zero ML dependencies. |

### 3.2 Candidate Rust Dependencies & MSRV Recommendation

| Crate | Purpose | License | Notes |
| :--- | :--- | :--- | :--- |
| `regex` | Fast DFA regexes | `MIT OR Apache-2.0` | Linear-time O(n), no ReDoS |
| `fancy-regex` | Lookaround regexes (if needed) | `MIT` | Pure Rust; use sparingly with bounded inputs |
| `aho-corasick` | Fast multi-pattern unit/surface matching | `MIT OR Apache-2.0` | Ideal for replacing `all_units` alternation |
| `serde`, `serde_json` | Dataset loading & `Quantity`/`Unit`/`Entity` JSON | `MIT OR Apache-2.0` | Standard Rust serialization |
| `thiserror` | Ergonomic error types | `MIT OR Apache-2.0` | Zero runtime overhead |
| `ort` *(optional, `potion`)* | ONNX Runtime inference | `MIT OR Apache-2.0` | MSRV 1.70+ (newer releases may require higher) |
| `tokenizers` *(optional, `potion`)* | HuggingFace `tokenizer.json` | `Apache-2.0` | Pure Rust core, MSRV ~1.82+ |
| `pyo3` *(optional, `python`)* | `quantulum_rs` Python extension | `MIT OR Apache-2.0` | Later stage |

**Recommended MSRV**: **Rust `1.80.0`** for the core crate (gives `std::sync::LazyLock` stabilized in 1.80, eliminating `once_cell`, while staying well below the current `rustc 1.100.0` toolchain and compatible with `regex`, `serde`, `aho-corasick`, `fancy-regex`). If the optional `potion` feature (`tokenizers`) requires a newer toolchain (e.g. `1.82+`), document that as a feature-specific MSRV.

---

## 4. Stage 10 Independent Audit & Benchmark Verification

- **Source & FFI Audit**: Audited `src/`, `crates/quantulum-potion/src/lib.rs`, and `python/src/lib.rs`. All three crates enforce `#![forbid(unsafe_code)]`, Edition `2024`, and MSRV `1.85.0`. Core `quantulum-rs` retains 5 direct runtime dependencies (`50` locked).
- **`parse_many` Batch Optimization**: Replaced per-item `String` heap allocations in `python/src/lib.rs` with a single contiguous `String` arena + `(start, end)` offset vector before `py.detach(...)`, improving `10,000`-text `parse_many` from `132.22 ms` to `74.31 ms` (**1.78x**) and `100,000`-text `parse_many` from `1,227.54 ms` to `789.70 ms` (**1.55x**).
- **Warm Benchmark Correction**: Corrected Stage 9's `568.47x` `simple` Python speedup (which had accidentally amortized `quantulum3`'s ~1.1 s cold initialization across the first 500 calls) to the verified warm steady-state **`87.02x`** (`4.72 µs` vs `410.97 µs`).
- **Package Name Availability**: Verified `quantulum-rs` and `quantulum-potion` remain unencumbered on `crates.io` (`cargo search` returned empty).
