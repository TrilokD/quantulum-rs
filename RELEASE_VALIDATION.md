# RELEASE_VALIDATION.md — Correctness & Release Readiness Tracker (Stages 29.1–29.6)

Baseline commit at Stage 29.1 entry: `0a13abe` (`feat(training): add optional Potion classifier training and ONNX export tooling`, Stage 28.4).

Frozen evaluation corpus hashes (baseline):
- `tests/fixtures/es_eval_corpus.json`: `43FBCA73E97F4125C6B64E05ED42047A251AE0AF13B03E7A34D475C9FA1BAEEE`
- `tests/fixtures/ru_eval_corpus.json`: `E53D6B993B9A69C9503947B98AEAB628FF5A35573F318FDC4692FDE8598A8FF1`

## 1. Stage 29.1 Correctness Debt Inventory

| ID | Description | Classification | Severity | Components | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **CD-01** | `20 litres/minute` reconciles `"minute"` to `"minute of arc"` (`litre per minute of arc`, `unknown`) and `20 litros/minuto` / `20 литров/мин` reconcile `litre^1 * minute^-1` to `"standard litre per minute"` | Confirmed correctness defect | High | `src/measurement.rs`, `src/disambiguate.rs` | **Fixed (Stage 29.1)** |
| **CD-02** | `4.184 J/g` and `"Specific energy of 4.184 J/g"` resolve to entity `"radiation absorbed dose"` unconditionally because `entities.json` maps `energy^1 * mass^-1` solely to `radiation absorbed dose` | Confirmed correctness defect | High | `src/measurement.rs`, `src/disambiguate.rs` | **Fixed (Stage 29.1)** |
| **CD-03** | Custom units overriding canonical built-in unit names with custom `dimensions` (same `entity`) can inherit built-in `resolve_prefixed_builtin` / `unit_family_factor` factors | Confirmed correctness defect | High | `src/convert.rs` | **Fixed (Stage 29.1)** |
| **CD-04** | `"100 try"` parses as `100.0 ton of refrigeration year` (`energy`) under default non-strict compound scanning because `"try"` decomposes into `tr` + `y` | Confirmed correctness defect | High | `src/postprocess.rs` | **Fixed (Stage 29.1)** |
| **CD-05** | `"Board width is 18\" at compass bearing 15\" north."` resolves both `18"` and `15"` to `second of arc` (`angle`) instead of `18"` -> `inch` and `15"` -> `second of arc` | Confirmed correctness defect | Medium | `src/disambiguate.rs` | **Fixed (Stage 29.1)** |
| **CD-06** | Parenthesized short bare units in headings (`"Length (m) of the bridge."`, `"Longitud (m) del puente."`, Russian equivalents) are rejected by `extract_bare_units_for_lang` | Confirmed correctness defect | Medium | `src/structured.rs` | **Fixed (Stage 29.1)** |
| **CD-07** | Russian prepositional plural forms (e.g. `"паскалях"` in `"Давление измеряется в паскалях."`) missing from `src/data/ru_RU_units.json` | Confirmed correctness defect | Medium | `src/data/ru_RU_units.json` | **Fixed (Stage 29.1)** |
| **CD-08** | `250 ml` -> `"cubic centimetre"`, `mmHg` -> `"millimeter of mercury"`, `tons` -> `"short ton"`, `mAh` -> `"milliampere-hour"`, `17.0 A` -> `"current"` vs `"electric current"`, `"between X and Y"` span | Canonical representation difference | Low | `src/data/units.json`, `src/data/entities.json`, `src/postprocess.rs` | Documented (preserve compatibility) |
| **CD-09** | Unanchored prose bare units (`GH #226` remainder), general arbitrary/capitalized noun tagging (`GH #25` remainder), comprehensive Russian morphology, and non-English `Potion` neural models | Unsupported linguistic capability | Low | `src/structured.rs`, `crates/quantulum-potion`, `tools/training/` | Out of scope for v0.3.x |
| **CD-10** | `test_differential_against_quantulum3_0_11_0_and_defect_fixes` skipped in Python `pytest` when `quantulum3==0.11.0` is absent from the test environment | Evaluation limitation / Verification debt | Low | Python test environment | **Resolved (Stage 29.2)** (`quantulum3-diff-venv`: `27 passed, 0 skipped`) |
| **CD-11** | Full-scale fuzzing & mutation testing across Stage 26.3/28.2/28.3/29.1/29.3 changes | Verification debt | Medium | `fuzz/`, `cargo-mutants` | Bounded Stage 29.3 mutation (`83` mutants: `50` caught, `31` missed, `2` unviable) and Stage 29.4 full-scale WSL2 ASAN fuzzing (`1,000,000` runs across `10` targets, `0` crashes/timeouts) complete |
| **CD-12** | `"a unit"` in `"100 try is not a unit."` decomposes into `1.0 atomic mass unit candela per square metre` (`u` + `nit`) | Confirmed correctness defect | Low | `src/postprocess.rs` | **Fixed (Stage 29.3)** (`"unit"`/`"units"` added to built-in English multi-unit common-word pruning; `en_release_eval.json` reclassified as development-influenced) |
| **CD-13** | `"Sample size was 3.5k."` parses `"3.5k"` as `3.5 kelvin` due to lowercase `k` matching `kelvin` | Evaluation ambiguity / known limitation | Low | `src/unit_scanner.rs`, `src/disambiguate.rs` | Triaged (Stage 29.2); non-blocking |
| **CD-14** | Spanish indefinite `"Un día tranquilo en la ciudad."` parses `"Un día"` as `1.0 day` (`un` = `1`) | Non-blocking linguistic limitation | Low | `src/numbers.rs`, `src/postprocess.rs` | Triaged (Stage 29.2); non-blocking |
| **CD-15** | Spanish `"50 coches eléctricos nuevos."` captures trailing adjective in `counted_entities` (`"coches eléctricos nuevos"`) | Non-blocking linguistic limitation | Low | `src/structured.rs` | Triaged (Stage 29.2); non-blocking |

## 2. Stage 29.5 Performance, Memory & Allocation Summary

- **Rust vs `v0.3.0` (`899d045`)**: Registry init (`+52.06%`) and parser construction (`+102.06%`) reflect expanded ISO 4217 currencies (`29` -> `155`), `24` SI prefixes, `GH #183` prefixed surfaces, and multilingual/`UnitConverter` initialization; matched steady-state `batch_parse/100_texts` is `-1.09%` (`3.3082 ms` vs `3.2720 ms`) and `allocation_probe` confirms `Quantity = 360 B`, `SourceMetadata = 200 B`, `AnnotatedQuantity = 560 B`.
- **Python vs `Quantulum3 0.11.0`**: **`51.9x` to `389.4x`** faster across single-text/batch workloads (`16.895 ms` vs `2,344.084 ms` cold init, `138.7x`); cold Python subprocess peak working set `21.410 MiB` (`en_US`) vs `55.633 MiB` (`Quantulum3 0.11.0`).
- **Full Measurements**: Recorded in [BENCHMARKS.md](BENCHMARKS.md) Section 10 via `tools/bench/release_bench.py`.

## 3. Stage 29.6 Final Packaging, API Compatibility & Release Readiness

- **Stage 30.1 (`v0.4.0` Release Preparation — PASS)**: Synchronized `0.4.0` across `Cargo.toml`, `crates/quantulum-potion/Cargo.toml`, `python/Cargo.toml`, `python/pyproject.toml`, and all three `Cargo.lock` files (preserving `ort = "=2.0.0-rc.10"`, Edition `2024`, MSRV `1.85.0`, `abi3-py310`, and all third-party pins); finalized `CHANGELOG.md` (`[0.4.0] - 2026-12-21`), `README.md`, `python/README.md`, and `RELEASE_NOTES_V0.4.0.md`; verified `cargo package --locked --allow-dirty` (`153` files, `447.2 KiB` compressed), `maturin sdist` (`quantulum_rs-0.4.0.tar.gz`) + default/`--features potion` `0.4.0` wheels (`twine check --strict` PASSED), `188` core Rust tests (debug/release/MSRV `1.85.0`), `5` `quantulum-potion` live ORT `1.22.0` tests, and `26 passed, 1 skipped` on both `0.4.0` Python wheels. (`tools/training` `7/7` pytest verified in Stage 29.6; `pip-audit` not installed locally.)

## 4. Stage 30.6 Post-Release Verification & Closure (`v0.4.0`)

- **Published PyPI Multilingual Smoke Tests (`quantulum-rs==0.4.0`)**:
  - Installed `quantulum-rs==0.4.0` directly from public PyPI in an isolated temporary venv (`Requires-Dist: None`, `POTION_AVAILABLE == False`, `supported_languages() == ['en_US', 'es_ES', 'ru_RU']`).
  - Verified `en_US`, `es_ES`, and `ru_RU` extraction (`parse`, `parse_structured`, `convert_value`) including decimal separators, grouping separators, spelled-out numbers, compound units, ranges, Unicode scalar spans (`text[start:end] == surface`), bare units, geometric dimensions, and counted entities (`en_US OK`, `es_ES OK`, `ru_RU OK`).
- **Optional Training Dependency Security Audit (`pip-audit 2.10.1`)**:
  - Audited `tools/training[torch]` in an isolated temporary venv (`numpy==2.5.5`, `tokenizers==0.23.3`, `onnx==1.24.0`, `onnxruntime==1.32.0`, `torch==2.16.0+cpu`, plus transitives): **0 known vulnerabilities** in all PyPI-auditable training packages and transitives.
  - Skipped by `pip-audit` (not on PyPI): `quantulum-training==0.1.0` (local) and `torch==2.16.0+cpu` (PyTorch CPU index local tag).
  - Environment tool advisory: `pip==26.1.2` (venv installer, not a `quantulum-training` or `quantulum-rs` dependency) flagged `PYSEC-2026-3721` (fixed in `pip 26.2`).
  - Published `quantulum-rs==0.4.0` wheel ships **zero** Python runtime or ML/training dependencies (`Requires-Dist: None`).
- **Public API Audit vs `v0.3.0`**: Documented `Dimension::power` (`i64` -> `RationalPower`), `DimensionKey` (`Vec<(String, RationalPower)>`), and `QuantulumError` (`InvalidLocaleFormat`, `InvalidLanguageConfig`) breaking Rust changes and migration examples in [COMPATIBILITY.md](COMPATIBILITY.md).
- **Licensing, Provenance & Package Contents**:
  - `cargo deny --locked check`: `advisories ok, bans ok, licenses ok, sources ok` across core (`Cargo.toml`), `crates/quantulum-potion`, and `python/`.
  - `cargo audit`: `0` vulnerabilities across core (`50` deps) and `quantulum-potion` (`108` deps); `python/` (`116` deps) has only the allowed `RUSTSEC-2024-0436` (`paste` unmaintained via `ort-sys` when `potion` feature is in `Cargo.lock`).
  - `cargo package --locked --list`: zero restricted datasets (`wiki.json`, `usage.json`, `common-words.txt`, `*.onnx`); frozen corpus SHA-256 hashes verified intact (`es_eval_corpus.json`: `43FBCA73...`, `ru_eval_corpus.json`: `E53D6B99...`).
- **Packaging & Clean-Venv Verification**:
  - `maturin build --release --locked` (default wheel & `--features potion` wheel) and `maturin sdist` all passed `twine check --strict`.
  - `tools/training/pyproject.toml`: pinned `"tokenizers>=0.15,<1.0"` after clean-venv testing caught `tokenizers 1.0.0` ("not for release yet") breaking `BertPreTokenizer.pre_tokenize_str`.
- **Final Verification Suite Results**:
  - Core Rust (`cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps`): **PASS**.
  - Core Rust Tests (`cargo test --locked` debug, `cargo test --locked --release`, `cargo +1.85.0 test --locked` MSRV): **188 passed, 0 failed** (40 test suites including 1 doctest) on all three profiles/toolchains.
  - `crates/quantulum-potion` (`clippy` + `cargo test --locked` with live ORT `1.22.0`): **5 passed, 0 failed**.
  - Python `pytest` (clean default wheel venv): **26 passed, 1 skipped** (differential test skipped without `quantulum3`).
  - Python `pytest` (clean `--features potion` wheel venv with ORT `1.22.0`): **26 passed, 1 skipped**.
  - Python `pytest` (`quantulum3-diff-venv` with `quantulum3==0.11.0` + ORT `1.22.0`): **27 passed, 0 skipped**.
  - `tools/training` `pytest` (clean venv with CPU `torch` + `tokenizers<1.0`): **7 passed, 0 failed**.
