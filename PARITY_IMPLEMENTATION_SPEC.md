# PARITY_IMPLEMENTATION_SPEC.md — Stage 24.1 Defect Specifications & Complete Roadmap

- **Baseline**: `quantulum-rs` `v0.3.0` (`899d045`)
- **Comparison Targets**:
  - **Target A**: Pinned upstream `quantulum3` `0.11.0` (`b43222f`)
  - **Target B**: Post-`0.11.0` upstream fixes & merged PRs (`#263`, `#264`, `#273`–`#287`)
  - **Target C**: Additional capabilities requested in upstream issues & modern standards (`SI`/`IEC`, `ISO 4217`, `pint`, multilingual)

---

## 1. Concrete Regression Specifications for Confirmed Defects (Stage 25.1 Scope — IMPLEMENTED)

### DEF-01: Unanchored Ordinal Filter (`GH #264`, Target B)
- **Original Input**: `"The wrestler is 11st 6lb"`, `"baby weighed 4.1st"`, `"10st"`
- **Actual (`0.11.0` & `quantulum-rs 0.3.0`)**: `"11st"` -> `[]`, `"4.1st"` -> `[]`, `"10st"` -> `10.0 stere`, `"The wrestler is 11st 6lb"` -> `[(6.0, 'pound-mass', '6lb', (21, 24))]` (`11st` dropped).
- **Justified Expected Behavior**:
  - Genuine English ordinals (`"1st"`, `"2nd"`, `"3rd"`, `"4th"`, `"11th"`, `"21st"`, `"1st place"`, `"102nd"`) MUST be suppressed (`[]`).
  - Invalid ordinal suffixes or number+unit surfaces (`"11st"`, `"4.1st"`, `"10st"`, `"The wrestler is 11st 6lb"`) MUST NOT be dropped by unanchored `"1st"`/`"2nd"`/`"3rd"` substring matching (`"11st"` -> `11.0 stere`, `"4.1st"` -> `4.1 stere`, `"11st 6lb"` -> `11.0 stere` + `6.0 pound-mass` with spans `(16, 20)` and `(21, 24)`).
- **Positive / Negative / Boundary Cases**: `"1st"` -> `[]`, `"21st"` -> `[]`, `"11th"` -> `[]` (ordinal, not `11 tonne hour`), `"4.1st"` -> `4.1 stere`, `"11st"` -> `11.0 stere`, `"x86_64"` -> `[]`.
- **Acceptance**: Rust `parse` / `parse_with_metadata` and Python `quantulum_rs.parse` pass all cases with exact Unicode spans.

### DEF-02: Capital-`E` Scientific Notation Discarded as Code (`GH #263`, Target B)
- **Original Input**: `"1E3 m"`, `"1E3"`
- **Actual (`0.11.0` & `quantulum-rs 0.3.0`)**: `[]` (discarded by code/identifier filter).
- **Justified Expected Behavior**: `"1E3 m"` -> `[(1000.0, 'metre', '1E3 m', (0, 5))]`; `"1E3"` -> `[(1000.0, 'dimensionless', '1E3', (0, 3))]`; `"2.5E-4 kg"` -> `[(0.00025, 'kilogram', '2.5E-4 kg', (0, 9))]`.
- **Negative / Boundary Cases**: Alphanumeric codes such as `"42A12"`, `"A1E3"`, `"E3"`, `"1E3X"` MUST remain suppressed (`[]`).

### DEF-03: Range Magnitude Suffix Before Unit Symbol (`GH #283`, Target B)
- **Original Input**: `"2-3k m"`
- **Actual (`0.11.0` & `quantulum-rs 0.3.0`)**: `[(2.5, ±0.5, 'kelvin metre', '2-3k m', (0, 6))]` (`k` scanned as `kelvin` instead of `10^3` multiplier).
- **Justified Expected Behavior**: `[(2500.0, ±500.0, 'metre', '2-3k m', (0, 6))]`.
- **Negative / Boundary Cases**: `"300 K"` -> `300.0 kelvin`, `"2-3 K"` -> `2.5 ± 0.5 kelvin` (uppercase `K` with space is kelvin), `"2-3k"` -> `2500.0 ± 500.0 dimensionless`.

### DEF-04: Multiplication-Exponent Dropping Following Unit (`1.2×10⁻³ A`, Stage 24 Holdout)
- **Original Input**: `"1.2×10⁻³ A"` / `"Graphene ribbon 50 µm wide carried 1.2×10⁻³ A at ΔT = 2.5 K."`
- **Actual (`quantulum-rs 0.3.0`)**: `[(0.0012, 'dimensionless', '1.2×10⁻³', (0, 8))]` (`"A"` dropped).
- **Justified Expected Behavior**: `[(0.0012, 'ampere', '1.2×10⁻³ A', (0, 10))]`, and full sentence preserves `50 µm`, `0.0012 A` (`(35, 45)`), `2.5 K` (`(54, 59)`).
- **Negative / Boundary Cases**: `"1.2×10⁻³ at"` (prose `"at"`) does not attach `ampere-turn`; `"5.5×10⁻³ N/mm²"` remains `0.0055 newton per square millimetre`.

### DEF-05: Trailing Sentence Period Absorbed by `"C."` `centavo` Symbol (Stage 24 Holdout)
- **Original Input**: `"Ambient laboratory temperature was 23 C."`, `"Electric charge on the sphere measured 6.4 C."`
- **Actual (`quantulum-rs 0.3.0`)**: `surface = "23 C."` / `"6.4 C."` (consumes trailing `.` because `units.json` defines `"C."` for `centavo`).
- **Justified Expected Behavior**:
  - Retain valid `centavo` recognition when currency context or explicit `"C."` mid-sentence/currency usage is present (e.g. `"The price is 50 C. plus tax"` or `"23 C$"`).
  - When `"C."` sits at sentence end (`.`, followed by EOF or whitespace + capital/sentence boundary) and disambiguation selects `degree Celsius` or `coulomb` (whose symbol is `"C"`, NOT `"C."`), trim the sentence-final period so `surface` is `"23 C"` (`(35, 39)`) / `"6.4 C"` (`(39, 44)`).
- **Non-Goal**: Do not strip `"C."` globally from `units.json` or rename canonical units (`milliampere-hour`).

### DEF-06: Hyphenated Compound-Word Bleed (`"14 to 18 °C year-round"`, Stage 24 Holdout)
- **Original Input**: `"Storage vault maintains 14 to 18 °C year-round."`
- **Actual (`quantulum-rs 0.3.0`)**: `[(16.0, ±2.0, 'degree Celsius year', '14 to 18 °C year', (24, 40))]`.
- **Justified Expected Behavior**: `[(16.0, ±2.0, 'degree Celsius', '14 to 18 °C', (24, 35))]` — unit tokens immediately followed by `'-'` + ASCII letter (`year-round`, `inch-long`, `foot-wide`) are hyphenated modifiers and MUST NOT be absorbed as trailing unit factors.
- **Negative / Boundary Cases**: `"2in-100in"` (followed by `-` + digit), `"5 m-2"` (negative exponent), and `"10 m-kg"`? (`"year-round"` is followed by `-[a-zA-Z]`, not a unit range `-<digit>`).

### DEF-07: Accounting Range Merging Across `"to"` (`"fell by (£18.5K) to £410K"`, Stage 24 Holdout)
- **Original Input**: `"Deferred tax liability fell by (£18.5K) to £410K."`
- **Actual (`quantulum-rs 0.3.0`)**: `[(195750.0, ±214250.0, 'pound sterling', '(£18.5K) to £410K', (31, 48))]`.
- **Justified Expected Behavior**: Do not merge an accounting-parenthesized negative quantity `(£18.5K)` (`-18500`) with a positive target `(£410K)` across `"to"` when the LHS is parenthesized accounting notation; extract 2 separate quantities `-18500.0 pound sterling` (`(31, 39)`) and `410000.0 pound sterling` (`(43, 48)`).
- **Positive Range Preserved**: `"$100 to $200"`, `"1 to 2 million dollars"`, `"-8 to -2 °C"` remain single reconciled ranges.

---

## 2. Complete Traceable Roadmap (All Unresolved & Excluded Capabilities)

| ID | Capability / Issue | Target | Dependencies | Proposed Architecture | Compatibility / Licensing Risk | Acceptance Criteria | Stage |
| :--- | :--- | :---: | :--- | :--- | :--- | :--- | :---: |
| **CAP-01** | Numeric & scanner defects (`#264`, `#263`, `#283`, `1.2×10⁻³ A`, `"C."`, `year-round`, accounting `to`) | B | None (pure Rust core) | Targeted fixes in `numbers.rs`, `unit_scanner.rs`, `postprocess.rs` | Low; preserve `eval_corpus` & `expanded_eval` 100% | All 7 DEF-01..07 specs pass in Rust & Python | **Stage 25.1** |
| **CAP-02** | Prefixed unit surfaces (`#183` `"15 Mlitre/day"`) | A/B | `UnitRegistry`, `UnitScanner` | Case-sensitive `{prefix}{surface}` & `{prefix}{plural}` indexed in `UnitRegistry.symbols` (`extra_symbols`) for both prefix-macro and manually prefixed units (`kjoule`, `Mbyte`, `Mlitre`) | Low; exact-case `symbols` prevents lowercase English word collisions | `"15 Mlitre/day"`, `"5 kjoule"`, `"64 Mbyte"` pass in Rust & Python | **IMPLEMENTED (Stages 25.2–25.3)** |
| **CAP-03** | Registry completeness (`hectare`, `2022 CGPM R/Q/r/q`, extended `ISO 4217`) | C | `RegistryBuilder`, `units.json` | Added `hectare` surface, 24 SI + 10 IEC prefixes (`Q`/`R`/`r`/`q`, `Ri`/`Qi`), and all 155 active ISO 4217 currencies (`list-one.xml`, `2026-09-17`) | Low; exact-case `currency_code` excluded from `symbols_lower` | `"12.5 hectares"`, `"5 Rlitre"`, all 155 ISO codes pass in Rust & Python | **IMPLEMENTED (Stages 25.2–25.3)** |
| **CAP-04** | Compound height/time & cross-unit aggregation (`#134`, `#280`: `"6ft2in"`, `"6'2\""`, `"1 hour 30 minutes"`, `"4 years and 6 months"`) | B/C | `postprocess.rs`, `convert.rs` | Opt-in `aggregate_compounds=true` with exact `src/convert.rs` tables (`Length`, `Duration`, `Calendar`, `Mass`), `MAX_AGGREGATE_COMPONENTS = 4`, descending scale, compact `6ft2in`/`6'2"` splitting | Low; disabled by default so `0.11.0` extraction is 100% preserved | `"6ft2in"` -> `6.1667 foot`, `"6'2\""` -> `6.1667 foot`, `"1 hour 30 minutes"` -> `1.5 hour`, `"4 years and 6 months"` -> `4.5 year`, `"2 kg 500 g"` -> `2.5 kg` | **IMPLEMENTED (Stage 26.1)** |
| **CAP-05** | Interleaved equivalent-unit ranges (`#207`: `"30 °F (-1.1 °C) to 40 °F (4.4 °C)"`) & geometric dimensions (`#158`: `"16 x 18 inch"`) | C | `structured.rs`, `convert.rs`, `parser.rs` | Opt-in `parse_structured()` returning `EquivalentRange`, `VagueQuantity` (`#205`), and `GeometricDimension` (`MAX_GEOMETRIC_AXES = 4`) | Zero impact on `parse()`; affine temperature & generous rounding tolerance | `"16 × 18 inches"`, `"16 by 18 inches"`, `"30 °F (−1.1 °C) to 40 °F (4.4 °C)"` pass in Rust & Python | **IMPLEMENTED (Stage 26.2)** |
| **CAP-06** | Bare units (`#226`), preceding temporal units (`#168`), counted nouns (`#25`), vague ranges (`#205`), fractional unit/group exponents (`#6` `^0.5`, `^(1/2)`) | C | `dimension.rs`, `unit_scanner.rs`, `structured.rs` | `RationalPower` dimensional algebra + fractional/grouped exponent parsing (`#6` complete) and opt-in `parse_structured()` for `#226` (incl. heading/table parens & `Units:` labels), `#168`, `#25` (incl. 1–2 modifier noun phrases), `#205` (general NER remains deferred) | Zero overhead on integer `parse()`; `#6` resolved, `#226`/`#168`/`#25` partially resolved | `"5 m^0.5"`, `"10 (m/s)^(1/2)"`, `"Temperature (°C)"`, `"Units: kg/m^3"`, `"on day 5"`, `"50 electric cars"` pass in Rust & Python | **IMPLEMENTED (`#6` Stage 26.4; `#226`/`#168`/`#25` enhanced Stage 27.3)** |
| **CAP-07** | Python `Potion` bindings & trainable classifier (`#116` vs `PotionDisambiguator`) | A/C | `crates/quantulum-potion`, `python/`, `tools/training/` | Feature-gated Python `PotionBackend` (`--features potion`) + `QuantulumParser(potion_backend=...)` reusing `quantulum-potion`; isolated `tools/training/` (`quantulum-training`) for schema validation, deterministic splits, CPU PyTorch + opset-17 ONNX export, bundle validation, and evaluation ([TRAINING.md](TRAINING.md)) | Asset provenance (`MIT` code vs `CC BY-SA` training prose); Cargo feature gating; zero default wheel/core bloat | Python `PotionBackend` inference passes on ORT `1.22.0` & `1.32.0`; `tools/training/` smoke suite (`6/6`) + live `PotionBackend` loading pass | **IMPLEMENTED (Inference Stage 27.1; Training Tooling Stage 28.4)** |
| **CAP-08** | Native registry-aware unit conversion APIs (`#133`, `#3`) | C | `src/convert.rs`, `src/parser.rs`, `python/` | Pure-Rust `UnitConverter`, `ConversionError`, `convert_value`, `convert_temperature_difference`, `can_convert`, `convert_quantity` + Python `Quantity.convert_to` & module helpers (`289 / 559` default units, SI/IEC prefixes, compounds, `RationalPower`, affine temperatures) | Zero core dependencies (no `pint` runtime dep); excludes currencies, `decibel`, `gallon`, `ton`, `steradian`, `Calendar <-> Duration` | `convert_value(72.0, "kilometre/hour", "metre/second") == 20.0`, `q.convert_to("degree fahrenheit")` | **IMPLEMENTED (Stage 27.2)** |
| **CAP-09** | Multilingual architecture (`#156` Spanish, `#94` Russian) | C | `src/lang.rs`, `src/registry.rs`, `src/parser.rs`, `python/` | `LanguagePack` + `LocaleFormat` + `InflectionMode::{Spanish, Russian}` + `es_ES_units.json` + `ru_RU_units.json` + `supported_languages() == ["en_US", "es_ES", "ru_RU"]` + `Potion` `en_US` gate ([MULTILINGUAL_IMPLEMENTATION_SPEC.md](MULTILINGUAL_IMPLEMENTATION_SPEC.md)) | Zero overhead on `en_US` fast path; no silent English fallback; English pluralization gated to `en_US` | `es_ES` (`81/81` dev, `F1=1.0000` eval) and `ru_RU` (`82/82` dev, `F1=1.0000`, `70/70` unit eval) pass | **IMPLEMENTED (`en_US`, `es_ES`, `ru_RU`, Stages 28.1–28.3)** |
| **CAP-10** | Excluded issues extension architectures (`#127`, `#35`, `#7`, `#4`) | A/C | `UnitScanner` / separate date crate | `#127`/`#35` already solved via `strict_compound_delimiters=True`; `#7` (`W/m*k`) stays `wontfix` per PEMDAS; `#4` (dates) out of scope (dedicated date parser) | Preserves `0.11.0` default behavior | Documented in `COMPATIBILITY.md` | **Complete / Excluded** |
| **CAP-11** | Stage 29.1 Release Correctness Hardening (`CD-01`..`CD-07`) | A/B/C | `measurement.rs`, `disambiguate.rs`, `convert.rs`, `postprocess.rs`, `structured.rs`, `ru_RU_units.json` | Excluded STP `"standard ..."` units from dimension-only lookup, uncontextualized `J/g` from `radiation absorbed dose`, custom canonical `dimensions` override bypass, `"100 try"`, clause-crossing cues, heading 1-char symbols, and missing Russian `-ах`/`-ях` plurals | Zero new dependencies; preserves `0.11.0` canonical names and frozen corpora | `tests/stage29_1_correctness_tests.rs` (`7/7`), Rust & Python suites pass | **IMPLEMENTED (Stage 29.1)** |
| **CAP-12** | Stage 29.2 Independent Accuracy & Upstream Parity Evaluation | A/B/C | `tools/eval/release_eval.py`, `tests/fixtures/release_eval/` | Restored `quantulum3==0.11.0` differential env, evaluated all `9` existing corpora + `300`-case fresh frozen release corpus, verified bitwise-reproducible training & controlled Potion override | Evaluation-only; no production changes; `CD-12`–`CD-15` triaged in `RELEASE_VALIDATION.md` | `27/27` Python `pytest`, `6/6` training `pytest`, `4/4` `quantulum-potion`, [RELEASE_EVALUATION.md](RELEASE_EVALUATION.md) | **COMPLETE (Stage 29.2)** |
