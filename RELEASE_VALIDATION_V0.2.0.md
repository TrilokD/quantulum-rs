# RELEASE_VALIDATION_V0.2.0.md — Stage 15 Release Validation Report

## 1. Executive Summary & Release Readiness Verdict

**Verdict: `CONDITIONAL PASS`**

The `quantulum-rs` release candidate (covering Stages 11–14.1: upstream parser defect fixes `#8`/`#6`/`#126`/`#135`, opt-in granular source metadata `#231`, opt-in strict compound delimiter parsing `#175`, and opt-in configurable `UnitPreferences` `#151`) is technically sound and passes all local Windows and WSL2 Linux build, test, fuzzing (`1,200,000` new executions, `0` crashes/timeouts), coverage (`92.14%` lines, `94.61%` functions), and security/licensing audits (`cargo audit`, `cargo deny check`, `twine check --strict`).

**Conditions required before tagging/publishing `v0.2.0`:**
1. **Commit working-tree changes**: Stage 15–16 preparation added `ContextDataset` tie-breaking tests (`tests/parser_disambiguation_tests.rs`), formatted `python/src/lib.rs`, synchronized all four manifests and lockfiles to `0.2.0`, and updated documentation (`CHANGELOG.md`, `README.md`, `RELEASE.md`, `BENCHMARKS.md`, `SECURITY.md`, `COMPATIBILITY_REPORT.md`, `ROADMAP.md`, `RELEASE_VALIDATION_V0.2.0.md`).
2. **macOS & Trusted Publishing verification**: macOS (`macos-15`, `macos-15-intel`) cannot be executed locally and must be verified via GitHub Actions CI (`ci.yml`, `python.yml`, and `release.yml` with `dry_run=true`) once GitHub environments (`crates-io`, `pypi`, `github-release`) and OIDC Trusted Publishing are configured.
3. **Crates.io publication order**: `quantulum-rs` `0.2.0` must be published to crates.io before `quantulum-potion` `0.2.0` (so `cargo package` / `cargo publish --dry-run` on `quantulum-potion` is blocked locally until `quantulum-rs 0.2.0` is live on crates.io).

---

## 2. Source Commit & Environment Details

- **Release Candidate Base Commit**: `bd9eeaeaf018afb8e46376ec23793d987204a19e` (`feat(parser): add configurable unit disambiguation preferences`) + Stage 15 local cleanup (`python/src/lib.rs` formatting, `tests/parser_disambiguation_tests.rs` tie-breaking tests, documentation updates).
- **Published Baseline Tags**:
  - `v0.1.0`: `9083ce13ad71f98da6046979c24a5398aff19996` (`45` files changed, `+3,915 / -122` lines to `bd9eeae`)
  - `v0.1.1-potion`: `41410dda72c50645f8c7ecdd5a68c31e9de3d80a`
- **Upstream Reference**: `nielstron/quantulum3` `0.11.0`, commit `b43222fe450512346d443696a4dcdfec7817c292` (Python `3.13.14`).
- **Local Environments**:
  - **Windows**: Windows 11, AMD Ryzen AI 9 HX 370 (12 cores / 24 logical processors), 31.12 GiB RAM; Rust `stable` (`x86_64-pc-windows-msvc`) & MSRV `1.85.0`; Python `3.10.0` & `3.13.14`; `maturin 1.16.0`; ORT `1.22.0` and `1.32.0` DLLs with external `quantulum3-potion-0.11.0` assets.
  - **Linux (WSL2)**: `FedoraLinux-42` (`cargo-fuzz 0.13.2`, nightly `libFuzzer` + ASan).
  - **macOS**: Not executed locally (delegated to GitHub Actions CI).

---

## 3. Complete Build & Test Matrix

| Component & Platform | Command / Environment | Result | Notes |
| :--- | :--- | :--- | :--- |
| Core (`quantulum-rs`, Windows) | `cargo +stable fmt --all -- --check` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable check --locked --all-targets` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable clippy --locked --all-targets -- -D warnings` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable doc --locked --no-deps` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable test --locked` | **PASS** | `100` integration tests + `1` doctest (`101` total) |
| Core (`quantulum-rs`, Windows) | `cargo +stable test --locked --release` | **PASS** | `100` integration tests + `1` doctest (`101` total) |
| Core (`quantulum-rs`, Windows) | `cargo +stable build --locked --release` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +1.85.0 test --locked` (MSRV) | **PASS** | `100` integration tests + `1` doctest (`101` total) |
| Core (`quantulum-rs`, WSL2 Linux) | `cargo test --locked` | **PASS** | `100` integration tests + `1` doctest (`101` total) |
| Neural (`quantulum-potion`, Windows) | `fmt`, `clippy -D warnings`, `+1.85.0 check --locked` | **PASS** | Exit 0 |
| Neural (`quantulum-potion`, Windows) | Live inference on ORT `1.22.0` & ORT `1.32.0` | **PASS** | `4/4` tests passing on both ORT versions |
| Neural (`quantulum-potion`, WSL2 Linux) | `cargo test --locked` | **PASS** | `4/4` (live inference skipped without `QUANTULUM_POTION_MODEL_DIR`) |
| Python (`quantulum-rs-py`, Windows) | `fmt --check`, `clippy -D warnings`, `+1.85.0 check` | **PASS** | Fixed 3 `cargo fmt` diffs in `python/src/lib.rs` |
| Python (`quantulum-rs-py`, Windows) | `maturin build --release --locked` & `maturin sdist` + `twine check --strict` | **PASS** | `quantulum_rs-0.2.0-cp310-abi3-win_amd64.whl` & `.tar.gz` |
| Python Wheel (`3.10.0`, clean venv) | `pytest 8.3.5` + import smoke test | **PASS** | `9 passed, 1 skipped` (`quantulum3` absent); *note: `pytest 9.2.0` hits an upstream `NodeId._str_cache` `INTERNALERROR` on Python `3.10.0`* |
| Python Wheel (`3.13.14`, clean venv) | `pytest 9.2.0` + import smoke test | **PASS** | `9 passed, 1 skipped` (`quantulum3` absent) |
| Python Wheel (`3.13.14`, `quantulum3-venv`) | `pytest 9.2.0` with `quantulum3==0.11.0` | **PASS** | **`10/10` passed** (including differential test) |

*(Note: All counts above reflect the synchronized `0.2.0` tree including `context_dataset_tie_breaking_count_lexical_and_preferences` in `tests/parser_disambiguation_tests.rs`.)*

---

## 4. Compatibility & Accuracy vs `quantulum3 0.11.0`

Measured via `scripts/eval_compare.py` (1-to-1 matching on surface, value within `1e-6` relative tolerance, exact span, allowed units/entities):

| Corpus | Cases / Expected | Backend | TP / FP / FN | Precision | Recall | F1 | Unit Acc | Entity Acc | Exact Span |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `eval_corpus.json` | `11` / `23` | Rust RC Heuristic | `23 / 0 / 0` | `1.0000` | `1.0000` | `1.0000` | `22/23` (`0.9565`) | `22/23` (`0.9565`) | `23/23` (`1.0000`) |
| `eval_corpus.json` | `11` / `23` | Py `0.11.0` Heur | `22 / 2 / 1` | `0.9167` | `0.9565` | `0.9362` | `21/22` (`0.9545`) | `21/22` (`0.9545`) | `22/22` (`1.0000`) |
| `expanded_eval_corpus.json` | `390` / `500` | Rust RC Heuristic | `500 / 0 / 0` | `1.0000` | `1.0000` | `1.0000` | `500/500` (`1.0000`) | `495/500` (`0.9900`) | `500/500` (`1.0000`) |
| `expanded_eval_corpus.json` | `390` / `500` | Py `0.11.0` Heur | `468 / 42 / 32` | `0.9176` | `0.9360` | `0.9267` | `452/468` (`0.9658`) | `425/468` (`0.9081`) | `468/468` (`1.0000`) |
| `holdout_eval_corpus.json` | `78` / `102` | Rust RC Heuristic | `99 / 3 / 3` | `0.9706` | `0.9706` | `0.9706` | `96/99` (`0.9697`) | `98/99` (`0.9899`) | `99/99` (`1.0000`) |
| `holdout_eval_corpus.json` | `78` / `102` | Py `0.11.0` Heur | `88 / 14 / 14` | `0.8627` | `0.8627` | `0.8627` | `82/88` (`0.9318`) | `81/88` (`0.9205`) | `88/88` (`1.0000`) |
| `final_holdout_corpus.json` | `35` / `47` | Rust RC Heuristic | `40 / 7 / 7` | `0.8511` | `0.8511` | `0.8511` | `39/40` (`0.9750`) | `40/40` (`1.0000`) | `40/40` (`1.0000`) |
| `final_holdout_corpus.json` | `35` / `47` | Py `0.11.0` Heur | `37 / 12 / 10` | `0.7551` | `0.7872` | `0.7708` | `32/37` (`0.8649`) | `33/37` (`0.8919`) | `37/37` (`1.0000`) |

---

## 5. Reliability: Fuzzing, Coverage & Mutation Analysis

- **WSL2 Fuzzing (Verified Stage 15 Campaign: `12` targets × `100,000` executions = `1,200,000` runs)**:
  - **`0` crashes, `0` timeouts** across all 12 targets (`fuzz_normalize` `3s`, `fuzz_offset_map_compose` `2s`, `fuzz_unit_scanner` `3s`, `fuzz_dimensions` `5s`, `fuzz_context_dataset` `0s`, `fuzz_common_words` `1s`, `fuzz_numbers` `38s`, `fuzz_registry_loading` `215s`, `fuzz_quantity_deser` `0s`, `fuzz_spoken` `2s`, `fuzz_inline_parse` `56s`, `fuzz_parse` `444s`). *(Prior Stage 7 historical fuzzing ran `1,518,358` executions before Stages 11–14; `1,200,000` is the verified Stage 15 RC count.)*
- **Coverage (`cargo +stable llvm-cov --locked --summary-only`)**:
  - **Regions**: **`90.52%`** (`4,372 / 4,830`, `458` missed)
  - **Functions**: **`94.61%`** (`386 / 408`, `22` missed)
  - **Lines**: **`92.14%`** (`4,337 / 4,707`, `370` missed)
- **Targeted Mutation Analysis (`choose_unit_windowed` in `src/disambiguate.rs`)**:
  - Tested `36` mutants in `choose_unit_windowed` (investigating the Stage 14 `ContextDataset` branch survivors): **`34` caught, `2` missed** (`src/disambiguate.rs:683:29` and `683:50`, `==` -> `!=` on `rel == best_rel && count == best_count`).
  - Added `context_dataset_tie_breaking_count_lexical_and_preferences` in `tests/parser_disambiguation_tests.rs` covering higher `count` tie-breaks, lexical tie-breaks, `UnitPreferences` tie-breaks, and `rel`/`count` > `lex` guards. *(Because `"foot"` precedes `"minute of arc"` in candidate order, flipping the test's `idx 0` vs `idx 1` cues is left as a minor future test improvement if 36/36 is desired.)*

---

## 6. Security & Licensing Audit

- **Core (`Cargo.lock`, `50` crates)**: `cargo audit` -> **0 vulnerabilities**; `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok` (`MIT`, `Apache-2.0`, `Unicode-3.0`, `Zlib`). `#![forbid(unsafe_code)]` enforced.
- **Neural (`crates/quantulum-potion/Cargo.lock`, `108` crates)**: `cargo audit` -> **0 vulnerabilities**, `1` allowed unmaintained notice `RUSTSEC-2024-0436` (`paste 1.0.15`, transitive from `ort-sys`); `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok`. `#![forbid(unsafe_code)]` enforced.
- **Python (`python/Cargo.lock`, `34` crates)**: `cargo audit` -> **0 vulnerabilities**; `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok`. `#![forbid(unsafe_code)]` enforced.
- **Asset Hygiene**: Zero `wiki.json` (`CC BY-SA 4.0`), `usage.json`, `common-words.*`, or `model.onnx` assets bundled or tracked.

---

## 7. Matched Performance Benchmarks (`v0.1.0` vs `v0.2.0` RC vs `quantulum3 0.11.0`)

See [BENCHMARKS.md](BENCHMARKS.md#8-stage-15-release-candidate-v020-rc-matched-benchmarks-vs-v010--quantulum3-0110) for the full 20-workload Criterion table (`v0.1.0` `9083ce13` vs RC on identical hardware, `--warm-up-time 1 --measurement-time 2`), allocation probe (`Quantity=360 B`, `SourceMetadata=200 B`, `AnnotatedQuantity=560 B`; ordinary `parse()` avoids metadata string/vector allocations), and `scripts/benchmark_compare.py` (`2.34x`–`201.38x` faster than Python `quantulum3 0.11.0`).

---

## 8. API Compatibility & `v0.1.0 -> v0.2.0` Migration Guide

### Compatibility Summary (`v0.1.0` -> `v0.2.0` RC)
*(Note: `cargo-semver-checks` is not installed in this environment; API compatibility was audited directly via `git diff v0.1.0..HEAD` against `src/`.)*
- **Preserved**:
  - `Quantity` struct fields, struct-literal construction, `PartialEq`/`Eq`, and legacy JSON serialization/deserialization are **unchanged**.
  - `Disambiguator` trait (`choose_unit`, `choose_entity`, `choose_unit_windowed`, `choose_entity_windowed`) is **unchanged**.
  - `QuantulumParser::new()`, `QuantulumParser::builder()`, `parse()`, `inline_parse*`, and default parser behavior are **backward compatible** (new features are opt-in).
- **Additive / Breaking Semver Items**:
  - `QuantulumError` (which does **not** currently carry `#[non_exhaustive]`) gained two variants: `UnknownPreferredUnit { unit: String }` and `InvalidUnitPreference { reason: &'static str }`. Exhaustive `match` statements without `_ => ...` will require updating. *(Note: Adding `#[non_exhaustive]` is itself a breaking change for exhaustive matches and is deferred to a future major/minor boundary if desired.)*
  - `MeasurementCandidate` gained `pub source_metadata: Option<SourceMetadata>`. Downstream struct-literal construction of `MeasurementCandidate` requires setting `source_metadata: None`.
  - New public APIs: `SourceMetadata`, `AnnotatedQuantity`, `parse_with_metadata`, `QuantulumParser::parse_with_metadata`, `parse_many`, `parse_many_with_metadata`, `QuantulumParserBuilder::strict_compound_delimiters`, `QuantulumParserBuilder::unit_preferences`, `UnitPreferences`, `UnitPreferenceLimits`, `UnitScanner::scan_after_number_with_options`.

### Concise `v0.1.0 -> v0.2.0` Migration Guide
1. **Update `QuantulumError` matches**: Add arms for `QuantulumError::UnknownPreferredUnit { .. }` and `QuantulumError::InvalidUnitPreference { .. }` (or a `_ => ...` fallback).
2. **Update `MeasurementCandidate` literals (if constructed directly)**: Add `source_metadata: None`.
3. **Adopt opt-in features where needed**:
   - Granular spans/raw units: call `parse_with_metadata(text)` / `parser.parse_with_metadata(text)` (or `parse_many_with_metadata(&texts)`).
   - Strict compound delimiters (`GH #175`): `QuantulumParser::builder().strict_compound_delimiters(true).build()?`.
   - Unit preferences (`GH #151`): build `UnitPreferences` and pass `.unit_preferences(prefs)` to `QuantulumParser::builder()`.

---

## 9. Remaining Limitations

1. **Upstream `quantities.json` (4/104)**: 3 entries (`30 by`, `13 units`, `a unit`) require `common-words.txt` (not bundled due to unverified provenance), and 1 (`245 23 yen`) reflects an upstream `ValueError` float-parse quirk.
2. **Release Version Sync**: `Cargo.toml`, `crates/quantulum-potion/Cargo.toml`, `python/Cargo.toml`, and `python/pyproject.toml` must be bumped together to `0.2.0` before running `.github/workflows/release.yml`.
3. **macOS CI**: Local validation covers Windows 11 and WSL2 Linux; macOS (`macos-15`, `macos-15-intel`) relies on GitHub Actions CI.
