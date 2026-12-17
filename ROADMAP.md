# ROADMAP.md — Staged Implementation Plan & Go/No-Go Recommendation

## Final Recommendation: **CONDITIONAL GO**

Proceeding with `quantulum-rs` is **technically feasible and strategically clear** (no existing Rust port, `quantulum-rs` / `quantulum_rs` available on crates.io and PyPI, pure-Rust core is straightforward). However, it is a **CONDITIONAL GO** due to **one licensing blocker** and **one regex/ReDoS architectural constraint**:

1. **Licensing Condition**: Upstream's heuristic disambiguator (`no_classifier.py`) loads `wiki.json` (CC BY-SA 4.0 Wikipedia prose) at runtime. `quantulum-rs` **must not** embed `wiki.json` or `model.onnx` in the MIT-licensed core crate. Instead, use a clean-room / derived word-association table for the default heuristic, and load `model.onnx` (or external `usage.json`/`wiki.json`) only from user-configured paths.
2. **Regex Architecture Condition**: Do **not** naively translate `units_regex` into a single `fancy-regex` pattern (risk of regex size/backtrack limits). Use the two-stage `regex` + `aho-corasick` / longest-match scanner described in [ARCHITECTURE.md](ARCHITECTURE.md).

---

## Staged Implementation Roadmap

### Stage 1: Native Rust Foundations (`quantulum-rs` v0.1.0, Edition 2024, MSRV 1.85.0)
- Initialize single modular native Rust crate (`quantulum-rs`, lib `quantulum_rs`) with `#![forbid(unsafe_code)]`.
- Implement `Entity`, `Unit`, `Dimension`, `Quantity`, JSON serialization (`serde` / `serde_json`), and Unicode code-point span utilities.
- Implement immutable, `Send + Sync` `Registry` / `RegistryBuilder` with `en_US` composition, SI/IEC prefix expansion, exact & case-insensitive symbol/surface lookup, currency prefix indexing, dimension indexing, and malformed-input validation.
- Embed MIT-cleared `units.json`, `entities.json`, `_lang/en_US/units.json`, `_lang/en_US/entities.json` with documented provenance and checksums (excluding `wiki.json`, `usage.json`, `common-words.*`, `model.onnx`).
- **Acceptance Criteria**: Compiles on stable and Rust `1.85.0`; `fmt`, `clippy -D warnings`, `doc`, and differential fixture tests against Python `quantulum3 0.11.0` pass.

### Stage 2: Normalization, Numeric & Spellout Parsing *(Complete)*
- Implemented `Registry::shared_en_us()` (`LazyLock<Arc<Registry>>`), iterative 3-color DFS dimension cycle detection, and `RegistryLimits` for external custom layers.
- Implemented `clean_text`, O(n) `OffsetMap`, `extract_spellout_values` (with `ExactOrFloat` rational accumulation), `substitute_values`, and `extract_numeric_candidates`.
- Fixed and added regression tests for `Audit-01`, `Audit-02`, `GH #87`, and `GH #40`.
- **Verification**: 100% pass rate on `numeric_baseline.json` (6 `clean_text`, 45 `spellout`, 22/23 `numeric` + `2^4` documented `GH #87` fix) and reliability/MSRV `1.85.0` checks.

### Stage 3: Measurement Extraction, Dimensions & Post-Processing *(Stage 3A: Unit Scanner & Dimensions Complete)*
- Implemented deterministic two-stage `UnitScanner` with `(Reverse(len), key)` ordering (`GH #212`, `Audit-03`), compound operator consistency, `MAX_UNIT_POWER` bounds, `reconcile_unit_from_dimensions`, `get_entity_candidates_from_dimensions`, `extract_measurements`, and `Disambiguator` trait boundary.
### Stage 4: Measurement Post-Processing & Range Reconciliation *(Complete)*
- Implemented `postprocess_measurements` (`"absolute "`, `k/M/B/T` suffixes, `1990s` decade, `am`/`pm` time filter, `($99.99)` accounting currency, `"in"`/`"my"`/`"time"`/optional `CommonWords` pruning, quote artifacts, ordinals/codes), `reconcile_consecutive_quantities` (`"between ... and ..."`, `"X to Y"`, `"and/or/but"` coordination), and `parse_candidates` pipeline.
- **Verification**: 33/33 `postprocess_baseline.json` cases + `test_parse_ranges.py` + defect/reliability/MSRV `1.85.0` checks pass.

### Stage 5: Contextual Disambiguation & End-to-End Native Parser *(Complete)*
- Implemented `HeuristicDisambiguator`, `DocumentTokens` (`±48`-token window), `ContextDataset` (`ContextDatasetLimits`), `QuantulumParser`, `QuantulumParserBuilder`, `parse()`, `midpoint_and_halfwidth` overflow protection, and `CommonWordsLimits`.
- **Verification**: 5/5 unambiguous end-to-end cases match `0.11.0`; semantic, external `ContextDataset`, zero-score fallback, concurrency, 1,000-quantity stress, and cross-process determinism tests pass on stable and MSRV `1.85.0`.

### Stage 6: Comprehensive Compatibility, Spoken Output & Inline Parsing *(Complete)*
- Completed full upstream test/fixture inventory (66 Python test methods, 135 JSON fixture entries), implemented `src/speak.rs` (`to_spoken`, `number_to_words_en`) and `inline_parse*` APIs, evaluated frozen 10-domain `eval_corpus.json` (`F1 = 0.9362`), and published [COMPATIBILITY_REPORT.md](COMPATIBILITY_REPORT.md).

### Stage 7: Correctness Closure, Performance Engineering, Fuzzing & Security *(Complete)*
- Closed Stage 6.1 A1 (`"17.0 A at startup."`), A2 (`"Capacitor rated at 12.5 F."`), `($42.5M)`, `11 pm local time`, and `x86_64`; froze final unseen holdout corpus ([COMPATIBILITY_REPORT.md](COMPATIBILITY_REPORT.md)).
- Eliminated $O(N^2)$ bottlenecks via Trie `UnitScanner`, `CharIndex` ASCII fast path, bounded `BETWEEN_TAIL_RE` lookback, and incremental spellout cursor ([BENCHMARKS.md](BENCHMARKS.md)).
- Completed `cargo-audit`, `cargo-deny`, `cargo-llvm-cov` (`93.11%` lines, `94.10%` functions), `1,518,358` cumulative WSL2 `cargo-fuzz` executions (`0` crashes/timeouts), and full `cargo-mutants` coverage across all 7 priority modules (`1,186` unique mutants, `75.30%` viable mutation score) ([SECURITY.md](SECURITY.md)).

### Stage 8: Optional `potion` ONNX Backend, Remaining Mutation Closure & PyO3 Bindings *(Next)*

### Stage 4: Optional `potion` ONNX Backend (`quantulum-potion`)
- Implement `PotionDisambiguator` behind `potion` feature flag (`ort` + `tokenizers`), loading `model.onnx`, `tokenizer.json`, `labels.json`, `config.json` from a local directory.
- **Acceptance Criteria**: Differential test against Python `PotionBackend` using the `0.11.0` wheel's `model.onnx` produces identical `choose()` outputs on `quantities.ambiguity.json` and `disambiguation_challenge.json`.

### Stage 5–10 Status Summary
- **Stages 1–9**: Complete (`quantulum-rs` core, `crates/quantulum-potion` ONNX backend, `python/` PyO3 `abi3-py310` bindings, fuzzing, mutation testing, and benchmarks).
- **Stage 10–24.1 (Audit, CI/CD, `v0.2.0` & `v0.3.0` Releases, and Stage 24/24.1 Parity Audit)**: `v0.3.0` (`899d045`) is synchronized and validated; Stage 24/24.1 reconciled all `41` open upstream issues + `4` closed issues (`#264`, `#263`, `#241`, `#239`) in [UPSTREAM_PARITY_AUDIT_V0.3.0.md](UPSTREAM_PARITY_AUDIT_V0.3.0.md) and defined the `Stage 25.1`–`Stage 30` implementation specifications in [PARITY_IMPLEMENTATION_SPEC.md](PARITY_IMPLEMENTATION_SPEC.md).
- **Stage 25.1 (Core Parser Correctness — Complete)**: Implemented `DEF-01` (`GH #264`), `DEF-02` (`GH #263`), `DEF-03` (`GH #283`), `DEF-04` (`1.2×10⁻³ A`), `DEF-05` (`23 C.`), `DEF-06` (`year-round`), and `DEF-07` (`(£18.5K) to £410K`) with `120` integration tests + `1` doctest, `14` Python tests, `4` live Potion tests, `400,000` WSL2 fuzz executions (`0` crashes/timeouts), and `117` targeted diff mutants.
- **Stage 25.2 (Registry Completeness & Standards — Complete)**: Added `"hectare"` surface, `GH #183` case-sensitive prefixed unit surfaces (`"15 Mlitre/day"`), 24 SI + 10 IEC prefixes (`R`/`Q`/`r`/`q`, `Ri`/`Qi`), and 14 active ISO 4217 currencies (`SEK`..`VND`), verified with `125` integration tests + `1` doctest, `15` Python tests, `200,000` scoped WSL2 fuzz executions (`0` crashes/timeouts), and `6` targeted diff mutants (`4` caught, `2` unviable).
- **Stage 25.3 (Registry Completeness Follow-up — Complete)**: Expanded ISO 4217 active circulating currency coverage from `29` to all `155` active codes (`list-one.xml`, `2026-09-17`), extended `GH #183` prefixed-unit surface aliases to manually defined prefixed units (`kjoule`, `Mbyte`, `kgram`, `kpascal`), and verified `final_holdout_corpus.json` at `F1=1.0000` (`47/47`), `129` integration tests + `1` doctest, and `16` Python tests.
- **Stage 26.1 (Compound Measurement Aggregation — Complete)**: Implemented opt-in `aggregate_compounds` (`GH #134`, `PR #280`) across `Length`, `Duration`, `Calendar`, and `Mass` via exact conversion tables (`src/convert.rs`), compact `6ft2in`/`6'2"` splitting, and component `SourceMetadata` preservation in Rust and Python (`132` integration tests + `1` doctest, `17` Python tests).
- **Stage 26.2 (Advanced Ranges & Geometric Dimensions — Complete)**: Implemented opt-in `parse_structured` (`GH #207` `EquivalentRange`, `GH #205` `VagueQuantity`, `GH #158` `GeometricDimension` with `MAX_GEOMETRIC_AXES = 4`) and affine temperature equivalence (`src/convert.rs`) in Rust and Python while preserving `parse()` backward compatibility (`140` integration tests + `1` doctest, `18` Python tests).
- **Stage 26.3 (Bare Units, Preceding Units & Counted Entities — Complete)**: Extended opt-in `parse_structured` with `BareUnit` (`GH #226` partial: measurement `"in <unit>"` and `"(g/day)"`), `PrecedingUnit` (`GH #168` partial: `TemporalIndex` labels like `"on day 5"`, `"week 3"`), and `CountedEntity` (`GH #25` partial: conservative lowercase countable nouns like `"50 cars"`, `"200 people"` with custom registry precedence) in Rust and Python (`144` integration tests + `1` doctest, `19` Python tests; deferred full-scale fuzzing noted for Stage 29 release validation).
- **Stage 26.4 (Fractional Unit Exponents & Rational Dimensional Algebra — Complete)**: Implemented bounded `RationalPower` (`src/dimension.rs`, `MAX_EXPONENT_DENOM = 10_000`, `MAX_EXPONENT_NUM = 120_000`), decimal & parenthesized fractional unit/group exponents (`5 m^0.5`, `10 m^(1/2)`, `3 m^(-1/2)`, `10 (m/s)^(1/2)`, `2 (m^2)^(1/2)`), exact cancellation (`m^(1/2)*m^(1/2) -> metre`, `m^(1/2)/m^(1/2) -> dimensionless`), malformed fractional rejection (`m^(1/0)`), and Python `Dimension.to_fraction()` / `numerator` / `denominator` (`149` integration tests + `1` doctest, `20` Python tests).
- **Stage 27.1 (Optional Python Neural Disambiguation — Complete)**: Exposed feature-gated `PotionBackend` (`--features potion` in `python/Cargo.toml`), `POTION_AVAILABLE`, `is_potion_available()`, and `QuantulumParser(..., potion_backend=...)` reusing `crates/quantulum-potion` without bundling weights or ONNX Runtime in the default wheel (`1,323,530` B default vs `2,133,563` B neural wheel), verified live on ONNX Runtime `1.22.0` & `1.32.0` (`21/21` Python tests); training tooling remains outstanding.
- **Stage 27.2 (Native Registry-Aware Unit Conversion — Complete)**: Extended `src/convert.rs` with `UnitConverter`, `ConversionError`, `convert_value`, `convert_temperature_difference`, `can_convert`, and `convert_quantity` across Rust (`quantulum_rs`), `QuantulumParser`, and Python (`Quantity.convert_to`, `QuantulumParser.*`, module functions), unifying Stage 26.1/26.2 conversion factors (`289 / 559` convertible default units, SI `24` + IEC `10` prefixes, compound/derived/`RationalPower` units, affine temperatures, and typed rejections for currency/logarithmic/ambiguous/calendar-duration conversions).
- **Stage 27.3 (Advanced Contextual Disambiguation — Complete)**: Added 3-tier distance-weighted local context scoring (`src/disambiguate.rs`), candidate restoration after trailing preposition pruning (`src/postprocess.rs`), opt-in `parse_with_diagnostics` across Rust and Python, measurement-heading bare units (`GH #226`), and 1–2 modifier counted noun phrases (`GH #25`); evaluated Heuristic (`92.16%` unit / `94.12%` entity) vs. Potion (`90.20%` / `92.16%`) vs. Upstream `0.11.0` (`67.00%` / `68.00%`) on a new `105`-case contextual corpus (`Stage 28` scheduled for optional neural training/dataset tooling).
- **Stage 28.1 (Extensible Multilingual Parsing Architecture — Complete)**: Added `src/lang.rs` (`LanguagePack`, `LocaleFormat`, `InflectionMode`, `supported_languages()`, `validate_language_id()`), Python `supported_languages()` and `QuantulumParser(..., decimal_separator=..., grouping_separator=...)`, `en_US`-only gating for `pluralize_en_us` and `PotionDisambiguator`, and [MULTILINGUAL_IMPLEMENTATION_SPEC.md](MULTILINGUAL_IMPLEMENTATION_SPEC.md) defining Stage 28.2 (`es_ES`, `GH #156`) and Stage 28.3 (`ru_RU`, `GH #94`) requirements.
- **Stage 28.2 (Production Spanish Language Support — Complete, `GH #156`)**: Enabled `"es_ES"` (`supported_languages() == ["en_US", "es_ES"]`) with `src/data/es_ES_units.json`, `pluralize_es_es()`, `LanguagePack::es_es()`, Spanish numeric/spellout/long-scale/fraction/range/uncertainty/compound/aggregation/disambiguation/structured support, and Python `lang="es_ES"` dispatch; verified on `81`-case dev corpus (`81/81`) and `80`-case frozen eval corpus (`F1=1.0000`, `unit_acc=63/64`, `span_acc=64/64`), `cargo +stable test --locked`, `cargo +1.85.0 test --locked`, `25/25` Python tests (default & `potion`), and `20,000` WSL2 fuzz runs (`0` crashes/timeouts). Russian (`GH #94`) remains scheduled for Stage 28.3.

---

## Unresolved Questions & Technical Blockers

1. **Heuristic Disambiguator Parity vs. Licensing**: Without `wiki.json` (CC BY-SA 4.0) and `usage.json` (mixed/LLM provenance), a clean-room heuristic table will differ on some ambiguous cases in `quantities.ambiguity.json` compared to Python `backend=None`. Decision needed: ship a clean-room statistical table by default and allow optional external loading of upstream JSONs for exact `0.11.0` parity?
2. **`inflect` Pluralization Exactness**: Python's `inflect` library has ~3,000 lines of English pluralization rules. Should `quantulum-core` embed a pre-generated `en_US` plural lookup table derived from `units.json` + `common-words.txt` (100% exact for all built-in units, fast, zero runtime complexity) plus a lightweight rule fallback for custom units?
3. **Upstream Bugs (`plus or minus` and `resolve_exponents` superscripts)**: Should `quantulum-rs` replicate upstream's exact buggy behavior on `"5 plus or minus 0.5 kg"` by default, or fix it behind a strict-compat flag?
4. **Inaccessible / Unverified**: `scripts/pretrain_potion.py` and `web2-wide.pt` were not executed/downloaded (requires CUDA + HuggingFace parquet downloads), and `test_wikipedia_pages` was deselected (requires live network).
