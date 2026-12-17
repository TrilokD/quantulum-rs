# UPSTREAM_ISSUES.md — Traceable Upstream Issue & PR Register

Baseline audited: `nielstron/quantulum3` `0.11.0`, commit `b43222fe450512346d443696a4dcdfec7817c292`.
Reviewed: 41 open issues, 2 open PRs (`#257`, `#213`), 25+ recent closed issues, and `git log` history.

## 1. Confirmed Defects & Security/Reliability Issues Affecting `0.11.0`

| ID | Classification | Affects `0.11.0` | Severity | Target Stage |
| :--- | :--- | :--- | :--- | :--- |
| [GH #212](https://github.com/nielstron/quantulum3/issues/212) | Confirmed upstream defect (nondeterminism) | **Yes** (verified) | **Critical** | **Fixed in Stage 3** (`unit_parity_tests`) |
| [GH #230](https://github.com/nielstron/quantulum3/issues/230) | Unverified / resolved upstream in `0.11.0` | **Not reproducible** (15/15 seeds return `(24, 25)`) | **Low** | **Retained as unverified** |
| Audit-01 (`UNCERTAINTIES` `re.VERBOSE`) | Confirmed upstream defect | **Yes** (verified) | **High** | **Fixed in Stage 2** (`defect_correction_tests`) |
| Audit-02 (`resolve_exponents` superscript) | Confirmed upstream defect | **Yes** (code inspection) | **Medium** | **Fixed in Stage 2** (`defect_correction_tests`) |
| [GH #87](https://github.com/nielstron/quantulum3/issues/87) | Confirmed upstream defect / limitation | **Yes** (verified) | **Medium** | **Fixed in Stage 2** (`defect_correction_tests`) |
| [GH #40](https://github.com/nielstron/quantulum3/issues/40) | Confirmed upstream defect | **Yes** (verified) | **Medium** | **Fixed in Stage 2** (`defect_correction_tests`) |
| Audit-03 (`units_regex` ReDoS / size) | Security / resource-exhaustion concern | **Yes** | **High** | **Fixed in Stage 3** (`stage3_reliability_tests`) |
| Stage 8-A (`245 23 yen` float parse quirk) | Upstream regex / `float('245 23')` drop | **Yes** (verified) | **Low** | **Classified (upstream quirk)** (`defect_correction_tests`) |
| [GH #8](https://github.com/nielstron/quantulum3/issues/8) (`1 to 2 million dollars`) | Confirmed upstream defect (unscaled LHS in range) | **Yes** (verified) | **High** | **Fixed in Stage 11** (`stage_11_b1`) |
| [GH #6](https://github.com/nielstron/quantulum3/issues/6) (`0.25 W/(m*k)`, `kg/(m*(s^2))`) | Confirmed upstream defect (parenthesized & nested compound units) | **Yes** (verified) | **Medium** | **Fixed in Stage 11 & Stage 20** (`stage_11_b2`, `stage20_grouped_compounds_tests`) |
| [GH #126](https://github.com/nielstron/quantulum3/issues/126) (`2in-100in`) | Confirmed upstream defect (repeated-unit hyphen range) | **Yes** (verified) | **Medium** | **Fixed in Stage 11** (`stage_11_b3`) |
| [GH #135](https://github.com/nielstron/quantulum3/issues/135) (`Once upon a time`) | Confirmed upstream defect (`"a time"` -> `1 count`) | **Yes** (verified) | **Low** | **Fixed in Stage 11** (`stage_11_b4`) |

### Detailed Records

#### GH #212 — Inconsistent parsing behavior (`-34 cm / kg`)
- **URL**: https://github.com/nielstron/quantulum3/issues/212 (open; related WIP [PR #213](https://github.com/nielstron/quantulum3/pull/213))
- **Description**: Parsing `"-34 cm / kg"` returns `"-34 cm"` on some runs and `"-34 cm / kg"` on others.
- **Verified Reproduction on `0.11.0`**:
  - `PYTHONHASHSEED=1` -> `'-34 cm / kg'`
  - `PYTHONHASHSEED=2` -> `'-34 cm'`
  - `PYTHONHASHSEED=3` -> `'-34 cm'`
  - `PYTHONHASHSEED=4` -> `'-34 cm / kg'`
- **Root Cause**: `quantulum3/regex.py:159-203, 333-338` builds `operators(lang)` and `unit_keys` from Python `set`s and sorts only by `len` (`reverse=True`). Equal-length keys (`" "` vs `"/"`) appear in random `PYTHONHASHSEED` order in `all_ops`.
- **Proposed Rust Solution**: Never iterate unsorted hash sets when building matchers. Sort deterministically by `(Reverse(len), key)`.
- **Compatibility Implication**: Eliminates upstream nondeterminism; matches `'-34 cm / kg'` deterministically.
- **Stage**: Stage 3.

#### GH #230 — Returned span is nondeterministic (`CAVO TRECCIA MARRONE MM 3 x`)
- **URL**: https://github.com/nielstron/quantulum3/issues/230 (open)
- **Description**: `parser.parse("CAVO TRECCIA MARRONE MM 3 x")` reportedly alternates between span `[24, 25]` and `[24, 27]` across invocations.
- **Verification on `0.11.0`**: Returned `(24, 25)` on `PYTHONHASHSEED=1..5`, though it shares the exact same `set` ordering root cause (`"x"` vs `" "` in `all_ops` / `all_units`).
- **Proposed Rust Solution**: Deterministic longest-first + lexicographic ordering in the two-stage unit scanner.
- **Stage**: Stage 3.

#### Audit-01 — `UNCERTAINTIES` unescaped spaces in `re.VERBOSE`
- **Source**: `quantulum3/_lang/en_US/regex.py:93`, `quantulum3/regex.py:282, 360`
- **Verified Reproduction on `0.11.0`**: `parser.parse("5 plus or minus 0.5 kg")` returns `[5.0 dimensionless [0,1], 0.5 kilogram [16,22]]` instead of `5.0 ± 0.5 kilogram`.
- **Root Cause**: `UNCERTAINTIES = {"plus minus", "plus or minus"}` is interpolated into `range_pattern` inside `units_regex` compiled with `re.VERBOSE`, which strips unescaped spaces (`plusorminus`).
- **Proposed Rust Solution**: Escape spaces (`\ `) or match multi-word uncertainty phrases explicitly in Stage 2/3, and document as an intentional bug fix over `0.11.0`.
- **Stage**: Stage 2.

#### Audit-02 — `resolve_exponents` discards superscript replacement
- **Source**: `quantulum3/parser.py:200-201`
- **Description**: `exp.replace(superscript, substitute)` discards its return value because Python `str` is immutable, causing `float(exp)` to fail on Unicode superscripts in `resolve_exponents`.
- **Proposed Rust Solution**: Properly fold/map superscripts to ASCII digits before `f64::from_str`.
- **Stage**: Stage 2.

#### GH #87 — Pure exponential values not parsed (`10^6`)
- **URL**: https://github.com/nielstron/quantulum3/issues/87 (open)
- **Verified Reproduction on `0.11.0`**: `parser.parse("10^6")` returns `[(10.0, 'dimensionless', '10', (0, 2)), (6.0, 'dimensionless', '6', (3, 4))]`.
- **Proposed Rust Solution**: Address in Stage 2 numeric/exponent parsing (with regression test); document any deviation from `0.11.0`.
- **Stage**: Stage 2.

#### GH #40 — `"one and one-half meters"` drops `"one and"`
- **URL**: https://github.com/nielstron/quantulum3/issues/40 (open)
- **Verified Reproduction on `0.11.0`**: `parser.parse("one and one-half meters")` returns `[(0.5, 'metre', 'one-half meters', (8, 23))]` instead of `1.5 metre`.
- **Root Cause**: `split_spellout_sequence` splits `unit -> unit` (`one` -> `one`) and `"one"` is later discarded by the meaningless-quantity filter (`_lang/en_US/parser.py:436`).
- **Proposed Rust Solution**: Handle `<integer> and <fraction>` spellout composition in Stage 2.
- **Stage**: Stage 2.

#### Audit-03 — `units_regex` ReDoS / backtracking risk
- **Source**: `quantulum3/regex.py:347-360`
- **Description**: 4 optional `(operator, unit)` groups over ~1,000+ unit keys with lookarounds.
- **Proposed Rust Solution**: Replace monolithic backtracking regex with two-stage `regex` + `aho-corasick` / deterministic scanner (see `DESIGN_DECISIONS.md`).
- **Stage**: Stage 3.

---

## 2. Already Resolved Upstream (Verified Fixed in `0.11.0`)

- **GH #194** (`"1 inch"` parsed as `inch centavo hour`): Verified `0.11.0` returns `[(1.0, 'inch', '1 inch', (0, 6))]`.
- **GH #189** (`"two and a half months"` -> `1.5`): Verified `0.11.0` returns `[(2.5, 'month', 'two and a half months', (0, 21))]`.
- **GH #198** (`"50 per cent"`): Verified `0.11.0` returns `[(50.0, 'per cent', '50 per cent', (0, 11))]`.
- **GH #161** (`"10 KM"` capitalized prefix): Verified `0.11.0` returns `[(10.0, 'kilometre', '10 KM', (0, 5))]`.
- **GH #234** (`add_custom_unit` with `"gr"`): Verified `0.11.0` returns `[(10.0, 'gram', '10 gr')]`.
- **GH #233, #236, #239, #241, #253, #254, #255**: Closed and merged prior to `0.11.0`.

---

## 3. Architectural Limitations & Feature Requests (Deferred / Out of Scope for Core)

- **GH #226** (`intake (g/day)`, `"measured in kilograms"` — units without numbers): **Partially resolved in `quantulum-rs` (Stage 26.3)** via opt-in `parse_structured().bare_units` for explicit measurement contexts and parenthesized compound units (`parse()` unchanged; unanchored bare unit words in general prose remain excluded).
- **GH #231** (`2 M/L` raw unit & separate value/unit spans): **Implemented in `quantulum-rs` (Stage 12 / 12.1)** via opt-in `AnnotatedQuantity` / `parse_with_metadata` (`raw_unit`, `numeric_surface`, `numeric_span`, `unit_span`, `SourceMetadata`) in Rust and Python (`0.11.0` still returns only `metre per litre` and a single `span`).
- **GH #175** (`1 PayPal` / `1 pplga` / `a gin` — disable combining units without explicit operator): **Implemented in `quantulum-rs` (Stage 13)** via opt-in `strict_compound_delimiters` on `QuantulumParserBuilder` and Python `QuantulumParser`, preserving default `0.11.0` behavior.
- **GH #151** (`24"` / `12.5 F` — user-configurable unit preference ordering): **Implemented in `quantulum-rs` (Stage 14)** via opt-in `UnitPreferences` / `UnitPreferenceLimits` on `QuantulumParserBuilder` and Python `QuantulumParser` as tie-breaking/fallback guidance after contextual evidence.
- **GH #168** (`"on day 5"` / `"USD 100"` — preceding unit parsing): **Partially resolved in `quantulum-rs` (Stages 19 & 26.3)** for registered, whitespace-separated, exact-case ISO currency codes (`USD 100`, `EUR 50.25`, `INR 5,000` in `parse()`) and temporal index constructions (`"on day 5"`, `"week 3"`, `"month 6"` via opt-in `parse_structured().preceding_units`); unrelated preceding nouns (`"chapter 5"`, `"room 12"`, `"version 2"`) remain excluded.
- **GH #25** (`"50 cars"`, `"200 people"` — counted nouns / objects): **Partially resolved in `quantulum-rs` (Stage 26.3)** via opt-in `parse_structured().counted_entities` (conservative lowercase plural/irregular/curated-singular extraction with custom registry precedence; general-purpose noun phrase tagging requires external NLP and remains out of core scope).
- **GH #184** (`"all_SI"` / `"all_binary"` prefix macros): **Implemented in `quantulum-rs` (Stage 21)** in `src/registry.rs` (`RegistryBuilder`) with deterministic deduplication and post-expansion `RegistryLimits` enforcement (`SI_PREFIXES`, `BINARY_PREFIXES`).
- **GH #56** (significant digits / decimal precision): **Implemented in `quantulum-rs` (Stage 21)** via opt-in `SourceMetadata::significant_digits()` in Rust and `SourceMetadata.significant_digits()` / `Quantity.significant_digits()` in Python.
- **Stage 24 / 24.1 Reaudit (`v0.3.0`, `899d045`) & Stage 25.1–26.4 Resolution**: Closed upstream issues **GH #264** (`"11st"`/`"4.1st"`), **GH #263** (`"1E3"`), **GH #283** (`"2-3k m"`), **GH #183** (`"15 Mlitre/day"`, `"5 kjoule"`, `"64 Mbyte"`, prefixed unit surfaces), and **GH #6** (including Stage 26.4 fractional unit/grouped exponents `5 m^0.5`, `10 (m/s)^(1/2)`, `2 (m^2)^(1/2)` via `RationalPower`) are resolved across Stages 25.1–26.4 alongside `DEF-04`..`DEF-07`, `"hectare"`, 24 SI + 10 IEC prefixes (`R`/`Q`/`r`/`q`, `Ri`/`Qi`), and all 155 active circulating ISO 4217 currencies (`list-one.xml`, `2026-09-17`). **GH #49** is classified as test coverage/engineering quality. See [UPSTREAM_PARITY_AUDIT_V0.3.0.md](UPSTREAM_PARITY_AUDIT_V0.3.0.md) and [PARITY_IMPLEMENTATION_SPEC.md](PARITY_IMPLEMENTATION_SPEC.md).
- **GH #207** (nested Wikipedia coordination ranges), **GH #205** (`several`/`couple` as vague expressions), **GH #158** (multi-axis geometric dimensions): **Implemented in `quantulum-rs` (Stage 26.2)** behind opt-in `parse_structured()` (`EquivalentRange`, `VagueQuantity`, `GeometricDimension`) in Rust and Python while keeping `parse()` `0.11.0`-compatible. **GH #133 / #3** (`pint` unit conversion): Feature requests; out of scope for `0.11.0` parity (Note: **GH #134** / **PR #280** compound height/duration/calendar/mass aggregation is implemented in `quantulum-rs` Stage 26.1 behind opt-in `aggregate_compounds=true`).
- **Python Neural Disambiguation & Training (`GH #116`)**: Python `PotionBackend` ONNX inference is implemented in Stage 27.1 behind Cargo feature `potion` (`maturin build --release --features potion`); optional isolated ONNX training, dataset validation, and evaluation tooling is implemented in `tools/training/` (Stage 28.4, [TRAINING.md](TRAINING.md)), while legacy `sklearn` training remains out of scope (removed upstream in `0.11.0`).
- **PR #257** (open PR for currency prefixes, scales, European formats): Post-`0.11.0` feature work; monitor but do not target in Stage 1–3 `0.11.0` baseline.

### Stage 6.1 Confirmed Upstream `0.11.0` Defects & Limitations

- **Audit-04 (Stage 6.1 A1 — Trailing `"at"` absorbed as `ampere-turn`)**:
  - **Affected**: `quantulum3 0.11.0` (verified with `md.set_backend(None)`).
  - **Reproduction**: `parser.parse("450 km/h at altitude 10 km for 2 hours.")` -> `[(450.0, 'kilometre per hour per ampere-turn', 'unknown', '450 km/h at', (0, 11))]`.
  - **Root cause**: Without `common-words.txt` / ML filtering, `"at"` is greedily reconciled into the compound unit before post-processing.
  - **Rust solution (Stage 6.1)**: Prune trailing lowercase `" at"` (`ampere-turn`) when `dims.len() > 1` and not followed by sentence punctuation/EOF, preserving `"The coil has 5 at."` and `"5 At magnetomotive force"`.
- **Audit-05 (Stage 6.1 A2 — `"5 pm in Chennai"` leaks `"5 pm"` as `picometre`)**:
  - **Affected**: `quantulum3 0.11.0`.
  - **Reproduction**: `parser.parse("5 pm in Chennai")` -> `[(5.0, 'picometre', 'length', '5 pm', (0, 4))]`, whereas `parser.parse("5 pm")` -> `[]`.
  - **Root cause**: Time-expression filtering (`am`/`pm`) runs before `"in"` common-word pruning and is not re-evaluated after re-reconciliation.
  - **Rust solution (Stage 6.1)**: Re-run the `am`/`pm` time-expression filter after Rule 9 re-reconciliation.
- **Audit-06 (Stage 6.1 A3 — `Wh` / `MWh` / `watt hours` resolve to `entity = "unknown"`)**:
  - **Affected**: `quantulum3 0.11.0`.
  - **Reproduction**: `parser.parse("65 Wh")` -> `('watt hour', 'unknown')`; `parser.parse("20 MWh")` -> `('megawatt hour', 'unknown')`; `parser.parse("100 watt hours")` -> `('watt hour', 'unknown')`, while `"500 kWh"` -> `('kilowatt hour', 'energy')`.
  - **Root cause**: `entities.json` defines `energy = force^1 * length^1` and `power = energy^1 * time^-1`, so `power^1 * time^1` is not matched without expanding derived entities.
  - **Rust solution (Stage 6.1)**: Perform one-step derived-entity dimension expansion and cancellation in `get_entity_candidates_from_dimensions`, resolving `Wh`/`MWh`/`watt hours` to `"energy"` while leaving `5 Wh/m²` distinct from both `"energy"` and `"irradiance"`.
- **Audit-07 (Stage 7.2 — `10..12 am/pm` time filter)**:
  - **Affected**: `quantulum3 0.11.0` (`TIME_NUM_RE` uses `^\d(\.\d\d)?$`, so `"11 pm"` -> `11.0 picometre`).
  - **Rust solution (Stage 7.2 & Stage 18)**: Updated `TIME_NUM_RE` to `^(?:\d|1[0-2])(\.\d\d)?$` and generalized `is_clock_time_expression` in `src/postprocess.rs` to handle uppercase `AM`/`PM`, dotted `a.m.`/`p.m.`, and colon-prefixed `10:30 AM` while preserving `>12 pm` (`25 pm`) and `"150 am"` (`attometre`).
- **Stage 18 Informal Text & False-Positive Hardening (GH #135 / PR #271)**:
  - Fixed `"In the 60s it was popular."` (`is_two_digit_decade` -> `60.0 dimensionless`, preserving `"60s"` -> `60.0 second`), `"There was a time when it took 5 minutes."` (suppressing idiomatic `"a time"` `count` while preserving `"one time"` / `"3 counts"`), `"nine at halftime"` (pruning lowercase `" at"` in prose while preserving `"5 at"` / `"5 at."`), and `"21 U.S.C."` (pruning dotted `[A-Z]` initialisms while preserving `"21 U"` `atomic mass unit`).

- **Stage 27.2 Native Registry-Aware Unit Conversion (`GH #133`, `GH #3`)**:
  - Added `UnitConverter`, `ConversionError`, `convert_value`, `convert_temperature_difference`, `can_convert`, and `convert_quantity` in `src/convert.rs`, `src/parser.rs`, and Python (`Quantity.convert_to`, `QuantulumParser.*`, and module functions) without Pint or new runtime dependencies.
  - Supports linear scale conversions (`289 / 559` default `en_US` registry units across Length, Area, Volume, Mass, Fixed Duration, Calendar, Speed, Acceleration, Force, Energy/Work, Power, Pressure, Frequency, Electrical, Digital Information, Plane Angles), affine temperatures (`K`/`°C`/`°F`/`°R`), temperature differences, SI (`24`) and IEC (`10`) prefixes, compound units, and `RationalPower` fractional exponents, while explicitly rejecting currencies, logarithmic scales (`decibel`), ambiguous units (`gallon`, `ton`), `Calendar <-> Duration` (`month -> second`), `NaN`/`Inf`, below-absolute-zero temperatures, and affine temperatures inside compounds.

- **Stage 27.3 Advanced Contextual Disambiguation (`GH #226`, `GH #25`, `parse_with_diagnostics`)**:
  - Added distance-weighted local context scoring (`src/disambiguate.rs`), candidate restoration after trailing preposition pruning (`src/postprocess.rs`), opt-in `parse_with_diagnostics` (`DisambiguationDiagnostic`, `DisambiguationCandidateScore`), and structured bare-unit headings / bounded noun-phrase counted entities (`src/structured.rs`).
  - Documented neural training architecture gap (`Stage 28`: optional dataset ingestion, ONNX export, reproducibility, and license hygiene) without claiming training parity.

- **Stage 28.1–28.4 Multilingual Architecture, Spanish, Russian & Optional Neural Training (`GH #156`, `GH #94`, `GH #116`)**:
  - Added `src/lang.rs` (`LanguagePack`, `LocaleFormat`, `InflectionMode`, `supported_languages() == ["en_US", "es_ES", "ru_RU"]`, `validate_language_id`), gated `pluralize_en_us` and `Potion` to `en_US`, enabled production `"es_ES"` Spanish support (`src/data/es_ES_units.json`, `pluralize_es_es`; note `"es_ES"` does not cover Chilean-specific `es_CL` regionalisms requested in `GH #156`), and enabled production `"ru_RU"` Russian support (`src/data/ru_RU_units.json` with explicit case/paucal/plural surface tables, Cyrillic SI symbols, `LocaleFormat::ru_ru()`, and Russian spelled-out/compound/structured support for `GH #94`).
  - Added optional isolated `tools/training/` (`quantulum-training`, [TRAINING.md](TRAINING.md)) for dataset validation, deterministic splitting, CPU PyTorch + opset-17 ONNX export, bundle contract validation, and heuristic-vs-Potion evaluation (`en_US`-only).
- **Stage 29.1–29.2 Release Correctness Hardening & Parity Evaluation (`CD-01`..`CD-15`)**:
  - Resolved `20 litres/minute` (`CD-01`), `4.184 J/g` (`CD-02`), custom canonical unit conversion overrides (`CD-03`), `"100 try"` (`CD-04`), clause-local disambiguation (`CD-05`), measurement-heading 1-char bare symbols (`CD-06`), and Russian prepositional plurals (`CD-07`) in [RELEASE_VALIDATION.md](RELEASE_VALIDATION.md), and restored `quantulum3==0.11.0` differential verification (`27/27` passing, `0` skipped) + `300`-case fresh release evaluation in [RELEASE_EVALUATION.md](RELEASE_EVALUATION.md).
