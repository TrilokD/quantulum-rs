# SECURITY.md — Security, Licensing, Fuzzing & Reliability Audit

## 1. Crate Safety & Dependency Audit

- **Memory Safety**: `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`). Zero `unsafe` blocks in `quantulum-rs`.
- **Direct Dependencies (5)**: `indexmap 2`, `regex 1` (linear-time DFA, no backtracking), `serde 1`, `serde_json 1`, `thiserror 2`.
- **Vulnerability Scan (`cargo audit`)**: Scanned `Cargo.lock` (**50** crate dependencies) against **1,627** RustSec security advisories -> **0 vulnerabilities found** (`AUDIT_EXIT=0`).
- **License & Policy Audit (`cargo deny check` via `deny.toml`)**: `advisories ok, bans ok, licenses ok, sources ok` (`DENY_EXIT=0`). All dependencies use permissive licenses (`MIT`, `Apache-2.0`, `Unicode-3.0`, `Zlib`). No `CC BY-SA` (`wiki.json`), unverified (`usage.json`), or ONNX (`model.onnx`) assets are bundled.
- **MSRV**: Rust `1.85.0` verified with `--locked`.

---

## 2. Resource Limits & Input Hardening

- **External JSON & Dictionary Bounds**:
  - `RegistryLimits`: `max_json_bytes` (`10 MiB`), `max_entities` (`10,000`), `max_units` (`50,000` including prefix-expanded units), `max_dimensions_per_item` (`32`), `max_prefixes_per_unit` (`64`), `max_graph_depth` (`64`).
  - `ContextDatasetLimits`: `max_json_bytes` (`10 MiB`), `max_entries` (`50,000`), `max_tokens_per_entry` (`2,048`).
  - `CommonWordsLimits`: `max_bytes` (`10 MiB`), `max_words` (`500,000`).
- **Duplicate JSON Key Rejection**: `parse_json_object_no_dups` rejects duplicate keys in custom entity/unit JSON objects.
- **Graph Cycle Detection**: Iterative 3-color DFS detects cyclic entity/unit dimension graphs (`QuantulumError::CyclicDimension`, `DimensionDepthExceeded`) without unbounded recursion.
- **Arithmetic & Float Safety**: `ExactOrFloat` checked `i128` arithmetic with finite `f64` fallback; `midpoint_and_halfwidth` prevents `f64` overflow on extreme ranges; `Quantity::to_json` rejects `NaN`/`±Infinity` with `QuantulumError::NonFiniteFloat`; compound unit powers bounded to `MAX_UNIT_POWER = 12` and `MAX_COMPOUND_UNITS = 4`.
- **ReDoS Resistance**: Uses Rust `regex` DFA engine + Trie-based `UnitScanner` with bounded `160`-char `BETWEEN_TAIL_RE` lookback.

---

## 3. Fuzz Testing (`fuzz/`, WSL2 `FedoraLinux-42`, `nightly`, `cargo-fuzz 0.13.2`)

Executed across all 12 isolated targets on WSL2 (`FedoraLinux-42`, `nightly`, `cargo-fuzz 0.13.2`, AddressSanitizer + libFuzzer, `-timeout=2`). Combined across the initial `10s`/target campaign (`1,104,245` runs) and the post-Stage-7.2 `5s`/target verification (`414,113` runs): **`1,518,358` cumulative fuzz executions**, **`0` crashes**, **`0` timeouts** (with regression corpus inputs preserved in `fuzz/corpus/`):

| Target | Executions | Crashes | Timeouts | Key Invariants Verified |
| :--- | :--- | :--- | :--- | :--- |
| `fuzz_parse` | `15,132` + `2,094` (`17,226`) | `0` | `0` | Finite values/uncertainties, valid UTF-8 half-open spans, non-overlapping spans, determinism |
| `fuzz_numbers` | `24,967` + `3,895` (`28,862`) | `0` | `0` | Finite numeric candidates, exact `slice_char_span == surface`, determinism |
| `fuzz_normalize` | `150,277` + `62,487` (`212,764`) | `0` | `0` | `OffsetMap` char lengths, valid UTF-8 span mapping, determinism |
| `fuzz_offset_map_compose` | `163,095` + `62,942` (`226,037`) | `0` | `0` | Multi-stage `OffsetMapBuilder::compose` span roundtrips |
| `fuzz_unit_scanner` | `172,597` + `80,075` (`252,672`) | `0` | `0` | Valid UTF-8 `byte_span`s, `parts.len() <= 4`, `\|power\| <= 12`, determinism |
| `fuzz_dimensions` | `78,751` + `19,270` (`98,021`) | `0` | `0` | Safe dimension canonicalization & entity lookup, determinism |
| `fuzz_registry_loading` | `23,634` + `8,447` (`32,081`) | `0` | `0` | `RegistryLimits` enforcement, malformed JSON & cycle rejection without panics |
| `fuzz_context_dataset` | `94,122` + `40,142` (`134,264`) | `0` | `0` | `ContextDatasetLimits` enforcement on arbitrary inputs |
| `fuzz_common_words` | `143,273` + `52,291` (`195,564`) | `0` | `0` | `CommonWordsLimits` enforcement & deterministic lookup |
| `fuzz_quantity_deser` | `84,778` + `27,151` (`111,929`) | `0` | `0` | `Quantity::from_json` safety & `NonFiniteFloat` rejection on `to_json` |
| `fuzz_inline_parse` | `10,394` + `2,415` (`12,809`) | `0` | `0` | `inline_parse*` valid UTF-8 output & determinism |
| `fuzz_spoken` | `143,225` + `52,904` (`196,129`) | `0` | `0` | Bounded string length, determinism on arbitrary `f64`/dimensions |
| **Total** | **`1,518,358`** | **`0`** | **`0`** | — |

> **Scope Note**: A crash-free bounded fuzz run (`~10s` per target) increases confidence against panics, UTF-8 slicing bugs, and arithmetic overflows, but does not by itself constitute a formal proof of comprehensive security.

---

## 4. Coverage & Bounded Mutation Testing

- **Coverage (`cargo +stable llvm-cov --locked --summary-only`)**:
  - **Before Stage 7 tests**: Regions `86.79%` (`3,390/3,906`), Functions `89.13%` (`287/322`), Lines `87.09%` (`3,273/3,758`).
  - **After Stage 7.2 final tests (`tests/stage7_coverage_tests.rs`, `tests/defect_correction_tests.rs`)**: Regions **`91.42%`** (`3,571/3,906`), Functions **`94.10%`** (`303/322`), Lines **`93.11%`** (`3,489/3,747`).
  - *(Note: Branch coverage is reported as `0/0` on stable Rust because LLVM branch instrumentation requires nightly flags.)*
- **Mutation Testing (`cargo-mutants 27.1.0`, `--timeout 25`, all 7 priority modules)**:
  - **Complete Unique Totals across all 7 priority modules (`1,186` unique mutants; `1,358` total executions including `172` post-fix targeted reruns)**:
    - **`src/normalize.rs`**: `114` total -> `99` caught, `7` missed, `6` unviable, `2` timeouts (**`91.7%`** viable score)
    - **`src/unit_scanner.rs`**: `141` total -> `121` caught, `15` missed, `5` unviable, `0` timeouts (**`89.0%`** viable score)
    - **`src/measurement.rs`**: `45` total -> `33` caught, `7` missed, `5` unviable, `0` timeouts (**`82.5%`** viable score)
    - **`src/numbers.rs`**: `397` total -> `309` caught, `73` missed, `10` unviable, `5` timeouts (**`79.8%`** viable score)
    - **`src/postprocess.rs`**: `247` total -> `180` caught, `58` missed, `5` unviable, `4` timeouts (**`74.4%`** viable score)
    - **`src/parser.rs`**: `67` total -> `41` caught, `21` missed, `5` unviable, `0` timeouts (**`66.1%`** viable score)
    - **`src/disambiguate.rs`**: `175` total -> `83` caught, `92` missed, `0` unviable, `0` timeouts (**`47.4%`** viable score)
    - **Combined Unique Totals**: **`1,186` unique** -> **`866` caught**, **`273` missed**, **`36` unviable**, **`11` timeouts** (**`75.30%`** viable mutation score, **`73.02%`** all-mutant score).
  - **Excluded in Stage 7 bounded pass**: `dimension.rs`, `entity.rs`, `error.rs`, `quantity.rs`, `registry.rs`, `serialization.rs`, `span.rs`, `speak.rs`, `unit.rs`, `lib.rs`.
  - **Remaining Survivors**: Primarily `disambiguate.rs` heuristic domain-cue match arms and tie-break weight constants, `numbers.rs` unused `.0` `f64` fields in `unicode_fraction_value`, and `parser.rs` defensive span invariants.
  - **Stage 8 Targeted Mutation Check (`strip_space_thousands|parse_exponent_or_float`)**: `23` mutants tested -> `13` caught, `6` missed (defensive pre-validated regex boundary checks), `4` unviable.

---

## 5. Stage 8 Optional Neural Crate (`crates/quantulum-potion`) Security & Audit

- **Isolation**: `crates/quantulum-potion` is an isolated crate with `#![forbid(unsafe_code)]`, Edition `2024`, MSRV `1.85.0` verified (`cargo +1.85.0 check --tests`). Core `quantulum-rs` retains 5 direct runtime dependencies (`50` locked) with zero ML/ONNX dependencies.
- **Bounded Artifact Loading**: Enforces `64 KiB` (`config.json`), `10 MiB` (`labels.json`), `64 MiB` (`tokenizer.json`), and `256 MiB` (`model.onnx`) size limits, rejects `text_mode != "raw"`, duplicate/empty labels, invalid ONNX input/output schemas, and non-finite `logits`.
- **Vulnerability & License Audit (`crates/quantulum-potion`)**: `cargo audit` (`108` locked dependencies -> `0` vulnerabilities, `1` allowed unmaintained notice `RUSTSEC-2024-0436` for transitive `paste` in `ort-sys`); `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok`.

---

## 6. Stage 9 Python Bindings (`python/`, `quantulum-rs-py`) Security & Distribution Audit

- **Isolation & Safety**: `python/src/lib.rs` enforces `#![forbid(unsafe_code)]`, Edition `2024`, MSRV `1.85.0`, `abi3-py310`, and bounded batching (`MAX_BATCH_TEXTS = 1_000_000`). GIL is released via `py.detach(...)` only after all Python-to-Rust string extractions complete.
- **Vulnerability & License Audit (`python/`)**: Upgraded `pyo3` `0.28.3 -> 0.30.1` after `cargo audit` flagged `RUSTSEC-2026-0176` & `RUSTSEC-2026-0177` (patched in `>=0.29.0`). Final `cargo audit` (`33` locked dependencies) -> **`0` vulnerabilities**; `cargo deny check` -> **`advisories ok, bans ok, licenses ok, sources ok`**.
- **Distribution Hygiene**: `twine check --strict` passed on both `quantulum_rs-0.1.0-cp310-abi3-win_amd64.whl` (~1.09 MiB) and `quantulum_rs-0.1.0.tar.gz` (~352 KiB); zero ONNX weights, `wiki.json`, `usage.json`, `common-words.*`, or `target/` artifacts included.

---

## 7. Stage 15 Release Validation Audit (`v0.2.0` RC)

- **Core, Neural & Python Audits**: `cargo audit` & `cargo deny check` passed across root (`50` locked crates, `0` vulnerabilities), `crates/quantulum-potion` (`108` locked crates, `0` vulnerabilities, `RUSTSEC-2024-0436` documented), and `python/` (`34` locked crates, `0` vulnerabilities).
- **Stage 15 WSL2 Fuzzing (`12` targets × `100,000` runs each = `1,200,000` new runs; `2,718,358` cumulative)**: `0` crashes and `0` timeouts across `fuzz_normalize` (`3s`), `fuzz_offset_map_compose` (`2s`), `fuzz_unit_scanner` (`3s`), `fuzz_dimensions` (`5s`), `fuzz_context_dataset` (`0s`), `fuzz_common_words` (`1s`), `fuzz_numbers` (`38s`), `fuzz_registry_loading` (`215s`), `fuzz_quantity_deser` (`0s`), `fuzz_spoken` (`2s`), `fuzz_inline_parse` (`56s`), and `fuzz_parse` (`444s`).
- **Stage 15 Coverage (`cargo +stable llvm-cov --locked --summary-only`)**: Regions **`90.52%`** (`4,372/4,830`), Functions **`94.61%`** (`386/408`), Lines **`92.14%`** (`4,337/4,707`).
- **Stage 15 Targeted Mutation Verification (`choose_unit_windowed` in `src/disambiguate.rs`)**: `36` mutants tested -> **`34` caught, `2` missed** (pre-fix; `2` additional guard assertions added in `tests/parser_disambiguation_tests.rs`, though `foot` ordering at `idx 0` kept those 2 `==` -> `!=` checks on line 683 unexercised).

### Stage 22 (`v0.3.0` RC `3b931d6`) Verification
- **Core, Neural & Python Audits**: `cargo audit` & `cargo deny check` passed across root (`50` locked crates, `0` vulnerabilities), `crates/quantulum-potion` (`108` locked crates, `0` vulnerabilities, `RUSTSEC-2024-0436` documented), and `python/` (`34` locked crates, `0` vulnerabilities).
- **Stage 22 WSL2 Fuzzing (`12` targets × `100,000` runs each = `1,200,000` runs)**: `0` crashes, `0` timeouts, `0` artifacts (`fuzz_common_words` `1s`, `fuzz_context_dataset` `0s`, `fuzz_dimensions` `5s`, `fuzz_inline_parse` `50s`, `fuzz_normalize` `2s`, `fuzz_numbers` `46s`, `fuzz_offset_map_compose` `2s`, `fuzz_quantity_deser` `1s`, `fuzz_spoken` `2s`, `fuzz_unit_scanner` `3s`, `fuzz_registry_loading` `91s`, `fuzz_parse` `551s`).
- **Stage 22 Coverage (`cargo +stable llvm-cov --locked --summary-only`)**: Regions **`91.27%`** (`4,974/5,450`), Functions **`94.75%`** (`433/457`), Lines **`92.65%`** (`4,877/5,264`).
- **Stages 20–21 Targeted Mutation Summary**: Stage 20 grouped-compound parser (`75` mutants -> `67` caught, `4` unviable, `2` timeouts, `2` equivalent missed); Stage 21 prefix macros & `significant_digits()` (`81` mutants -> `77` caught, `4` missed: `3` equivalent + `1` fullwidth `'９'/'０'` quotient).

## Stage 29.4 Full-Scale Multilingual Fuzzing & Security Audit

- **Environment & Baseline (`cb77a43`)**:
  - Rust stable `1.100.0`, MSRV `1.85.0`, WSL2 Fedora Linux 42 nightly `1.102.0-nightly`, `cargo-fuzz 0.13.2` (AddressSanitizer enabled), `cargo-audit 0.23.0` (`RustSec/advisory-db`, `1,654` advisories), `cargo-deny 0.22.3`.
- **1,000,000-Execution Sequential Multilingual Fuzz Campaign (`-runs=100000 -timeout=10 -max_len=1024`, ASAN)**:
  - `fuzz_dimensions`: `100,000` runs in `17s` (`0` crashes/timeouts)
  - `fuzz_convert`: `100,000` runs in `23s` (`0` crashes/timeouts)
  - `fuzz_unit_scanner`: `100,000` runs in `15s` (`0` crashes/timeouts)
  - `fuzz_numbers`: `100,000` runs in `119s` (`0` crashes/timeouts)
  - `fuzz_numbers_es`: `100,000` runs in `196s` (`0` crashes/timeouts)
  - `fuzz_numbers_ru`: `100,000` runs in `172s` (`0` crashes/timeouts)
  - `fuzz_registry_loading`: `100,000` runs in `205s` (`0` crashes/timeouts)
  - `fuzz_parse`: `100,000` runs in `1,981s` (`0` crashes/timeouts)
  - `fuzz_parse_es`: `100,000` runs in `738s` (`0` crashes/timeouts)
  - `fuzz_parse_ru`: `100,000` runs in `517s` (`0` crashes/timeouts)
  - **Total**: **`1,000,000` new executions**, **`0` crashes, `0` panics, `0` ASAN violations, `0` timeouts**.
- **Dependency, License & Unsafe Audit**:
  - `cargo audit --no-yanked` (root `50` deps): `0` vulnerabilities, `0` warnings.
  - `cargo audit --file crates/quantulum-potion/Cargo.lock` (`108` deps) & `python/Cargo.lock` (`116` deps): `0` vulnerabilities, `1` unmaintained warning (`paste 1.0.15`, `RUSTSEC-2024-0436`, transitive via `ort`/`pyo3`, no fixed upgrade).
  - `cargo deny --locked check`: `advisories ok, bans ok, licenses ok, sources ok`.
  - `#![forbid(unsafe_code)]` enforced in `src/lib.rs`, `crates/quantulum-potion/src/lib.rs`, and `python/src/lib.rs`. External native boundaries (user-supplied `onnxruntime` C++ shared library and CPython C-API/PyO3 FFI) are outside Rust's `#![forbid(unsafe_code)]` guarantee; external ONNX models and runtime DLLs must come from trusted sources.
- **Conversion, RationalPower & Resource Safety**: Verified `MAX_CONVERSION_DEPTH` (`4` succeeds, `5` returns `UnsupportedUnit`), custom canonical overrides, `RationalPower` bounds (`120_000` / `10_000`) & malformed JSON rejection, and bounded execution on pathological stress inputs (`tests/stage29_4_security_tests.rs`).
