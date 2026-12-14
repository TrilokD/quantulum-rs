# RELEASE_VALIDATION_V0.3.0.md — Stage 22 Release Validation Report

## 1. Executive Summary & Release Readiness Verdict

**Verdict: `CONDITIONAL PASS`**

The `quantulum-rs` `v0.3.0` release candidate at commit `3b931d6a50e9e5e332e2b7c95f141ad236e016cb` (covering Stages 18–21: informal-text & false-positive hardening, registry-driven ISO currency code prefixes, bounded nested/grouped compound units `GH #6`, `"all_SI"`/`"all_binary"` prefix macros `GH #184`, and `SourceMetadata::significant_digits()` `GH #56`) passes all local Windows and WSL2 Linux build, test (`113` integration tests + `1` doctest = `114` core tests, `4/4` neural tests on ORT `1.22.0`, `13/13` Python tests), fuzzing (`12` targets × `100,000` = `1,200,000` runs, `0` crashes/timeouts), coverage (`92.65%` lines, `94.75%` functions, `91.27%` regions), security/licensing (`cargo audit`, `cargo deny check`, `twine check --strict`), and matched A/B benchmark checks against `v0.2.0` (`a4d0348`) and `quantulum3 0.11.0`.

**Conditions required before tagging/publishing `v0.3.0`:**
1. **Commit synchronized `0.3.0` release preparation**: Stage 23 synchronized `Cargo.toml`, `crates/quantulum-potion/Cargo.toml`, `python/Cargo.toml`, `python/pyproject.toml`, and their `Cargo.lock` files to `0.3.0`, finalized `CHANGELOG.md`, and updated release documentation.
2. **macOS & ORT `1.32.0` CI verification**: macOS (`macos-15`, `macos-15-intel`) cannot be executed locally, and only ORT `1.22.0` (`C:\Users\Trilok\AppData\Local\Temp\ort-1.22.0`) was cached locally (ORT `1.32.0` was not present locally); both must be verified via GitHub Actions CI.
3. **Crates.io publication order**: `quantulum-rs` `0.3.0` must be published to crates.io before `quantulum-potion` `0.3.0` via `.github/workflows/release.yml`.

---

## 2. Source Commit & Environment Details

- **Release Candidate Commit**: `3b931d6a50e9e5e332e2b7c95f141ad236e016cb` (`feat: add registry prefix macros and significant-digit metadata`)
- **Published Baseline**: `v0.2.0` (`a4d0348`)
- **Upstream Reference**: `nielstron/quantulum3` `0.11.0`, commit `b43222fe450512346d443696a4dcdfec7817c292`
- **Local Environments**:
  - **Windows**: Windows 11, Rust `stable` (`x86_64-pc-windows-msvc`) & MSRV `1.85.0`; Python `3.10.0` (`pytest 8.3.5`) & `3.13.14` (`pytest 9.2.0`); `maturin` & `twine`; ORT `1.22.0` DLL with external `quantulum3-potion-0.11.0` assets.
  - **Linux (WSL2)**: `FedoraLinux-42` (`cargo test --locked`, `cargo +nightly fuzz` with libFuzzer + ASan).
  - **macOS**: Deferred to GitHub Actions CI (`ci.yml`, `python.yml`, `release.yml`).

---

## 3. Complete Build & Test Matrix

| Component & Platform | Command / Environment | Result | Notes |
| :--- | :--- | :--- | :--- |
| Core (`quantulum-rs`, Windows) | `cargo +stable fmt --all -- --check` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable check --locked --all-targets` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable clippy --locked --all-targets -- -D warnings` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable doc --locked --no-deps` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +stable test --locked` | **PASS** | `113` integration tests + `1` doctest (`114` total) |
| Core (`quantulum-rs`, Windows) | `cargo +stable test --locked --release` | **PASS** | `113` integration tests + `1` doctest (`114` total) |
| Core (`quantulum-rs`, Windows) | `cargo +stable build --locked --release` | **PASS** | Exit 0 |
| Core (`quantulum-rs`, Windows) | `cargo +1.85.0 check --locked --all-targets` & `cargo +1.85.0 test --locked` | **PASS** | `113` integration tests + `1` doctest (`114` total) |
| Core (`quantulum-rs`, WSL2 Linux) | `cargo test --locked` | **PASS** | `113` integration tests + `1` doctest (`114` total) |
| Neural (`quantulum-potion`, Windows) | `fmt --check`, `clippy -D warnings`, `+1.85.0 check --locked` | **PASS** | Exit 0 |
| Neural (`quantulum-potion`, Windows) | Live inference on ORT `1.22.0` (`quantulum3-potion-0.11.0`) | **PASS** | `4/4` tests passing (ORT `1.32.0` not cached locally) |
| Neural (`quantulum-potion`, WSL2 Linux) | `cargo test --locked` | **PASS** | `4/4` (live inference skipped without `QUANTULUM_POTION_MODEL_DIR`) |
| Python (`quantulum-rs-py`, Windows) | `fmt --check`, `clippy -D warnings`, `+1.85.0 check --locked` | **PASS** | Exit 0 |
| Python (`quantulum-rs-py`, Windows) | `maturin build --release --locked` & `maturin sdist` + `twine check --strict` | **PASS** | `quantulum_rs-0.2.0-cp310-abi3-win_amd64.whl` & `.tar.gz` |
| Python Wheel (`3.10.0`, clean venv) | `pytest 8.3.5` | **PASS** | `12 passed, 1 skipped` (`quantulum3` absent) |
| Python Wheel (`3.13.14`, clean venv) | `pytest 9.2.0` | **PASS** | `12 passed, 1 skipped` (`quantulum3` absent) |
| Python Wheel (`3.13.14`, `quantulum3-venv`) | `pytest 9.2.0` with `quantulum3==0.11.0` | **PASS** | **`13/13` passed** (including differential test) |

---

## 4. Compatibility & Accuracy (`v0.3.0` RC vs `v0.2.0` vs `quantulum3 0.11.0`)

Measured via `scripts/eval_compare.py` against `3b931d6` (RC), `a4d0348` (`v0.2.0`), and `quantulum3 0.11.0`:

| Corpus | Cases / Exp | Backend | TP / FP / FN | Precision | Recall | F1 | Unit Acc | Entity Acc | Exact Span |
| :--- | :---: | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `eval_corpus.json` | `11` / `23` | **Rust RC (`3b931d6`)** | `23 / 0 / 0` | `1.0000` | `1.0000` | `1.0000` | `22/23` (`0.9565`) | `22/23` (`0.9565`) | `23/23` (`1.0000`) |
| `eval_corpus.json` | `11` / `23` | Rust `v0.2.0` (`a4d0348`) | `23 / 0 / 0` | `1.0000` | `1.0000` | `1.0000` | `22/23` (`0.9565`) | `22/23` (`0.9565`) | `23/23` (`1.0000`) |
| `eval_corpus.json` | `11` / `23` | Py `0.11.0` Heur | `22 / 2 / 1` | `0.9167` | `0.9565` | `0.9362` | `21/22` (`0.9545`) | `21/22` (`0.9545`) | `22/22` (`1.0000`) |
| `expanded_eval_corpus.json` | `390` / `500` | **Rust RC (`3b931d6`)** | `500 / 0 / 0` | `1.0000` | `1.0000` | `1.0000` | `500/500` (`1.0000`) | `495/500` (`0.9900`) | `500/500` (`1.0000`) |
| `expanded_eval_corpus.json` | `390` / `500` | Rust `v0.2.0` (`a4d0348`) | `500 / 0 / 0` | `1.0000` | `1.0000` | `1.0000` | `500/500` (`1.0000`) | `495/500` (`0.9900`) | `500/500` (`1.0000`) |
| `expanded_eval_corpus.json` | `390` / `500` | Py `0.11.0` Heur | `468 / 42 / 32` | `0.9176` | `0.9360` | `0.9267` | `452/468` (`0.9658`) | `425/468` (`0.9081`) | `468/468` (`1.0000`) |
| `holdout_eval_corpus.json` | `78` / `102` | **Rust RC (`3b931d6`)** | `99 / 3 / 3` | `0.9706` | `0.9706` | `0.9706` | `96/99` (`0.9697`) | `98/99` (`0.9899`) | `99/99` (`1.0000`) |
| `holdout_eval_corpus.json` | `78` / `102` | Rust `v0.2.0` (`a4d0348`) | `99 / 3 / 3` | `0.9706` | `0.9706` | `0.9706` | `96/99` (`0.9697`) | `98/99` (`0.9899`) | `99/99` (`1.0000`) |
| `holdout_eval_corpus.json` | `78` / `102` | Py `0.11.0` Heur | `88 / 14 / 14` | `0.8627` | `0.8627` | `0.8627` | `82/88` (`0.9318`) | `81/88` (`0.9205`) | `88/88` (`1.0000`) |
| `final_holdout_corpus.json` | `35` / `47` | **Rust RC (`3b931d6`)** | `40 / 6 / 7` | **`0.8696`** | `0.8511` | **`0.8602`** | `39/40` (`0.9750`) | `40/40` (`1.0000`) | `40/40` (`1.0000`) |
| `final_holdout_corpus.json` | `35` / `47` | Rust `v0.2.0` (`a4d0348`) | `40 / 7 / 7` | `0.8511` | `0.8511` | `0.8511` | `39/40` (`0.9750`) | `40/40` (`1.0000`) | `40/40` (`1.0000`) |
| `final_holdout_corpus.json` | `35` / `47` | Py `0.11.0` Heur | `37 / 12 / 10` | `0.7551` | `0.7872` | `0.7708` | `32/37` (`0.8649`) | `33/37` (`0.8919`) | `37/37` (`1.0000`) |

---

## 5. API Compatibility Audit (`v0.2.0` `a4d0348` -> `3b931d6`)

*(Limitation: `cargo-semver-checks` is not installed locally; a manual `git diff a4d0348..3b931d6` audit was performed across all public Rust and Python modules.)*
- **Non-breaking additive Rust API changes**:
  - `src/lib.rs`: added re-exports `SI_PREFIXES`, `BINARY_PREFIXES`, and `MAX_GROUP_DEPTH`.
  - `src/quantity.rs`: added `SourceMetadata::significant_digits(&self) -> Option<usize>`.
  - `src/error.rs`, `Quantity`, `Unit`, `Entity`, `AnnotatedQuantity`, `QuantulumParser`, `QuantulumParserBuilder`, `Disambiguator`, and JSON serialization formats are **100% unchanged** from `v0.2.0`.
- **Non-breaking additive Python API changes**:
  - `python/src/lib.rs` & `python/python/quantulum_rs/__init__.pyi`: added `significant_digits(self) -> Optional[int]` on `SourceMetadata` and `Quantity`.
- **Intentional behavioral changes**: Stages 18–21 informal-text filtering (`AM`/`PM`, decades, `"a time"`, `"at"`, `"21 U.S.C."`), ISO currency prefix recognition (`USD 100`), nested/grouped compound units (`5 kg/(m*(s^2))`), and `"all_SI"`/`"all_binary"` registry macros.

---

## 6. Reliability: Fuzzing, Coverage & Mutation Summary

- **WSL2 Fuzzing (`12` targets × `100,000` executions = `1,200,000` runs; `0` crashes, `0` timeouts, `0` artifacts)**:
  - `fuzz_common_words` (`1s`, `100,000 exec/s`, `cov: 310`), `fuzz_context_dataset` (`0s`, `cov: 1171`), `fuzz_dimensions` (`5s`, `20,000 exec/s`, `cov: 880`), `fuzz_inline_parse` (`50s`, `2,000 exec/s`, `cov: 10463`), `fuzz_normalize` (`2s`, `50,000 exec/s`, `cov: 280`), `fuzz_numbers` (`46s`, `2,173 exec/s`, `cov: 6612`), `fuzz_offset_map_compose` (`2s`, `50,000 exec/s`, `cov: 447`), `fuzz_quantity_deser` (`1s`, `100,000 exec/s`, `cov: 1048`), `fuzz_spoken` (`2s`, `50,000 exec/s`, `cov: 769`), `fuzz_unit_scanner` (`3s`, `33,333 exec/s`, `cov: 3579`), `fuzz_registry_loading` (`91s`, `1,098 exec/s`, `cov: 3265`), `fuzz_parse` (`551s`, `181 exec/s`, `cov: 11556`).
- **Coverage (`cargo +stable llvm-cov --locked --summary-only`)**:
  - **Regions**: **`91.27%`** (`4,974 / 5,450`, `476` missed)
  - **Functions**: **`94.75%`** (`433 / 457`, `24` missed)
  - **Lines**: **`92.65%`** (`4,877 / 5,264`, `387` missed)
- **Targeted Mutation Testing (Stages 20–21)**:
  - Stage 20 (`src/unit_scanner.rs` grouped parser, `75` mutants): `67` caught, `4` unviable, `2` infinite-loop timeouts (`568:17`, `607:24`), `2` equivalent missed (`563:54`, `844:16`).
  - Stage 21 (`src/registry.rs` `expand_unit_prefixes` & `src/quantity.rs` `significant_digits` helpers, `81` mutants): `77` caught (`100%` of `expand_unit_prefixes`), `4` missed (`3` equivalent: `146:11`, `198:28`, `272:34`; `1` fullwidth `'９'/'０'` quotient: `115:63`).

---

## 7. Security, Licensing & Packaging Readiness

- **Core (`Cargo.lock`, `50` crates)**: `cargo audit` -> `0` vulnerabilities; `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok`. `#![forbid(unsafe_code)]` enforced.
- **Neural (`crates/quantulum-potion/Cargo.lock`, `108` crates)**: `cargo audit --ignore RUSTSEC-2024-0436` -> `0` vulnerabilities (`RUSTSEC-2024-0436` `paste` transitive from `ort-sys` preserved); `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok`. `#![forbid(unsafe_code)]` enforced.
- **Python (`python/Cargo.lock`, `34` crates)**: `cargo audit` -> `0` vulnerabilities; `cargo deny check` -> `advisories ok, bans ok, licenses ok, sources ok`. `#![forbid(unsafe_code)]` enforced.
- **Packaging**: `Cargo.toml`, `crates/quantulum-potion/Cargo.toml`, `python/Cargo.toml`, and `python/pyproject.toml` are synchronized at `0.3.0` (with internal `quantulum-rs = "0.3.0"` constraints and regenerated lockfiles). `.github/workflows/release.yml` enforces version consistency, core-before-neural publication, Trusted Publishing, and 5-target Python wheels + sdist.

---

## 8. Matched Performance Summary (`a4d0348` vs `3b931d6` & `quantulum3 0.11.0`)

Matched A/B Criterion benchmarks (`--warm-up-time 1 --measurement-time 2`) confirm **no ordinary-path regression exceeding 3%** (`01_default_registry_init`: `261.67 µs` -> `261.59 µs`, `-0.03%`; `03_parser_construction`: `441.46 µs` -> `450.33 µs`, `+2.01%`; `04_simple_unambiguous`: `3.7840 µs` -> `3.8283 µs`, `+1.17%`; `06_compound_units`: `24.075 µs` -> `23.961 µs`, `-0.47%`; `09_long_document_4_5kb`: `741.23 µs` -> `736.36 µs`, `-0.66%`; `batch_parse/100_texts`: `1.6112 ms` -> `1.6356 ms`, `+1.51%`). Against Python `quantulum3 0.11.0`, `scripts/benchmark_compare.py` measures **`3.41x` to `181.89x`** speedups (`04_simple_unambiguous`: `104.47x`; `09_long_document_4_5kb`: `50.32x`; `13_spoken_expansion`: `181.89x`). See [BENCHMARKS.md](BENCHMARKS.md) for full confidence intervals and anomaly resolution.
