# COMPATIBILITY.md — Upstream Compatibility Baseline

## 1. Python Reference Environment

- **Python**: `3.13.14` (isolated venv in `%TEMP%\quantulum3-venv`, outside repository)
- **Upstream Source**: `quantulum3` `0.11.0` at commit `b43222fe450512346d443696a4dcdfec7817c292`
- **Wheel Inspected**: `quantulum3-0.11.0-py3-none-any.whl` (for `potion/model.onnx` baseline)

## 2. Upstream Test Suite Execution

Command run after `scripts/build.py` (which built `common-words.json` and skipped `potion` training since `torch` was not installed):

```powershell
pytest quantulum3/tests/test_setup.py quantulum3/tests/test_hypothesis.py `
  quantulum3/tests/test_no_classifier.py quantulum3/tests/test_parse_ranges.py `
  quantulum3/_lang/en_US/tests/extract_spellout_values.py quantulum3/tests/test_classes.py `
  quantulum3/tests/test_scripts.py quantulum3/tests/test_load.py `
  quantulum3/tests/test_model_disambiguation.py quantulum3/tests/test_classifier.py `
  -k "not test_wikipedia_pages"
```

**Observed Result**:
- **55 passed**
- **8 skipped** (`test_model_disambiguation.py::PotionTest::test_disambiguates` + 7 tests in `test_classifier.py`, all skipped because `potion/model.onnx` is not in the git checkout)
- **1 deselected** (`test_wikipedia_pages`, requires live network Wikipedia access)
- **2 xfailed** (`test_setup.py::SetupTest::test_quantity_comparison_fail_unit` and `test_quantity_comparison_fail_value`, marked `@unittest.expectedFailure` by upstream to test assertion helpers)
- Duration: `4.81s`

## 3. Recorded Behavioral Baseline (Heuristic vs. Potion)

Measured directly against `quantulum3` `0.11.0` in the isolated environment:

| Case | Input | Heuristic (`backend=None`) | Potion (`model.onnx` from wheel) | Notes |
| :--- | :--- | :--- | :--- | :--- |
| `range_hyphen` | `"1-2 kg"` | `1.5 ± 0.5 kilogram`, span `[0, 6]` | Same | Mean + half-width uncertainty |
| `range_neg` | `"-1 - 2 °C"` | `0.5 ± 1.5 degree Celsius`, span `[0, 9]` | Same | Negative lower bound |
| `range_neg_second` | `"1 - -2 °C"` | `1.5 ± 0.5 degree Celsius`, span `[0, 9]` | Same | Negative upper bound |
| `range_between` | `"Between 5 and 6 kilograms"` | `5.5 ± 0.5 kilogram`, span `[0, 25]` | Same | Preserves full span |
| `range_to` | `"5 to 6 kg"` | `5.5 ± 0.5 kilogram`, span `[0, 9]` | Same | Consecutive merge |
| `uncert_pm` | `"5 +/- 0.5 kg"` | `5.0 ± 0.5 kilogram`, span `[0, 12]` | Same | Explicit uncertainty |
| `uncert_sym` | `"5 ± 0.5 kg"` | `5.0 ± 0.5 kilogram`, span `[0, 10]` | Same | Unicode `±` |
| `uncert_words` | `"5 plus or minus 0.5 kg"` | `[5.0 dimensionless [0,1], 0.5 kilogram [16,22]]` | Same | **Upstream bug**: unescaped spaces in `re.VERBOSE` |
| `unicode_accent` | `"café costs €5.50"` | `5.5 euro`, span `[11, 16]`, `"€5.50"` | Same | Char offset (é = 1 char, 2 UTF-8 bytes) |
| `unicode_emoji` | `"🚀 traveled 10 km"` | `10.0 kilometre`, span `[11, 16]`, `"10 km"` | Same | Char offset (🚀 = 1 char, 4 UTF-8 bytes) |
| `unicode_super` | `"5.5 kg/cm³"` | `5.5 kilogram per cubic centimetre`, entity `concentration`, span `[0, 10]` | entity `density` | Entity disambiguation differs |
| `unicode_frac` | `"2½'"` | `2.5 minute` (`time`), span `[0, 3]` | `2.5 foot` (`length`) | `'` is ambiguous |
| `ambig_min_time` | `"Boil the eggs for 7 minutes."` | `7.0 minute` (`time`), span `[18, 27]` | Same | |
| `ambig_min_arc` | `"The Moon is 31 minutes across."` | `31.0 minute` (`time`), span `[12, 22]` | `31.0 minute of arc` (`angle`) | Heuristic misses context |
| `ambig_kt` | `"The ship cruised at 20 kt across the bay."` | `20.0 knot` (`speed`), span `[20, 25]` | Same | |
| `ambig_pound` | `"I spent 20 million pounds on this!"` | `20000000.0 pound-mass` (`mass`), span `[8, 25]` | `20000000.0 pound sterling` (`currency`) | |
| `malformed_empty` | `""` | `[]` | Same | |
| `malformed_area51` | `"Area51"` | `[]` | Same | Lookbehind blocks `"51"` |
| `malformed_decade` | `"1990s"` | `1990.0 dimensionless`, surface `"1990"`, span `[0, 4]` | Same | Strips `"s"` |
| `malformed_time` | `"1am and 5.12 pm"` | `[]` | Same | Discards `am`/`pm` length match |
| `malformed_div0` | `"1/0 kg"` | `[]` | Same | `ValueError` caught in `parse()` |
| `malformed_rev_range` | `"5-2 kg"` | `[]` | Same | `ValueError` caught in `parse()` |
| `compound_whm2` | `"20 Wh/m²"` | `20.0 watt hour per square metre`, entity `unknown` | Same | 3-unit compound |
| `compound_ms2` | `"9.8 m/s²"` | `9.8 metre per square second`, entity `acceleration` | Same | Known derived entity |
| `spellout` | `"twenty-one thousand five hundred and three meters"` | `21503.0 metre`, span `[0, 49]` | Same | |
| `currency_paren` | `"($99.99)"` | `-99.99 dollar`, span `[0, 8]` | Same | Accounting negative |
| `suffix_k` | `"5k miles"` | `5000.0 mile`, span `[0, 8]` | Same | Colloquial `k` suffix |
| `in_prep` | `"5 in"` | `5.0 inch`, span `[0, 4]` | Same | End of string keeps `in` |
| `in_prep_text` | `"5 in the box"` | `5.0 dimensionless`, span `[0, 1]` | Same | Prunes `"in"` preposition |
| `custom_unit` | `"The bridge is 364.4 smoots long."` | `364.4 smoot`, `"364.4 smoots"` | Same | With `add_custom_unit("smoot", ...)` |

## 4. Reproducible Differential Testing Strategy

1. Use `quantulum3` `0.11.0` in an isolated Python venv as the **oracle** (`md.set_backend(None)` for deterministic heuristic mode, and `md.set_backend("potion")` with the wheel's `model.onnx` for neural mode).
2. Feed identical UTF-8 test corpora (`quantities.json`, `quantities.ambiguity.json`, `natural_sentences.json`, `disambiguation_challenge.json`, plus Unicode/malformed edge cases) to both Python and `quantulum-rs`.
3. Compare serialized JSON (`value`, `unit.name`, `unit.entity.name`, `surface`, `span`, `uncertainty`, `unit.dimensions`).
4. Note: Exact 100% parity with `no_classifier.py` requires the same training-set word-overlap table; clean-room heuristic parity vs. exact `0.11.0` table parity must be tracked explicitly.

## 5. Verified Upstream Defects & Intentional Deviations

- **GH #212 (`PYTHONHASHSEED` Nondeterminism)**: Verified on `0.11.0`: `parser.parse("-34 cm / kg")` returns `'-34 cm / kg'` under `PYTHONHASHSEED=1,4,5` and `'-34 cm'` under `PYTHONHASHSEED=2,3`. `quantulum-rs` intentionally eliminates this via deterministic sorting (`ADR-003`).
- **GH #87 (`"10^6"`)**: Verified on `0.11.0`: returns `[(10.0, ...), (6.0, ...)]`. Targeted for fix in Stage 2.
- **GH #40 (`"one and one-half meters"`)**: Verified on `0.11.0`: returns `[(0.5, 'metre', 'one-half meters', (8, 23))]`. Targeted for fix in Stage 2.
- **`UNCERTAINTIES` `re.VERBOSE` bug**: Verified on `0.11.0`: `"5 plus or minus 0.5 kg"` splits into two quantities. Targeted for fix in Stage 2.
- **Stage 1 Intentional Deviations**:
  - `Unit::eq` checks `dimensions.len()` equality for `PartialEq` transitivity (`ADR-004`).
  - `Quantity::to_json` rejects `NaN`/`±Infinity` with `QuantulumError::NonFiniteFloat` (`ADR-005`).
- **Stage 2 Differential Results & Intentional Deviations**:
  - Verified against [numeric_baseline.json](tests/fixtures/numeric_baseline.json) (`quantulum3 0.11.0`, Python `3.13.14`): **6/6** `clean_text` cases, **45/45** `extract_spellout_values` cases, and **22/23** `numeric_cases` match identically.
  - The 1 intentional deviation in `numeric_cases` is `"2^4"`, where upstream `0.11.0` returns `[2.0, 4.0]` (`GH #87`) and `quantulum-rs` returns `[16.0]`.
  - Fixed `Audit-01` (`"5 plus or minus 0.5 kg"` -> `5.0 ± 0.5`), `Audit-02` (`"2⁴"` -> `16.0`, `"5.5x10⁻³"` -> `0.0055`), `GH #87` (`"10^6"` -> `1e6`), and `GH #40` (`"one and one-half meters"` -> `1.5`).
- **Stage 3 Differential Results & Intentional Deviations**:
  - Verified against [unit_baseline.json](tests/fixtures/unit_baseline.json) (`quantulum3 0.11.0`, Python `3.13.14`): **40/42** baseline cases + **1/1** custom unit (`smoot`/`smt`) match identically (with `ambiguous` cases preserving all upstream candidate units/entities).
  - The 2 intentional deviations in `unit_baseline.json` are:
    1. `"-34 cm / kg"`: `GH #212` nondeterminism fix (Rust deterministically returns `centimetre per kilogram` / `"-34 cm / kg"`, whereas Python `0.11.0` varies with `PYTHONHASHSEED`).
    2. `"9.8 m/s/s"`: Dimensional combination improvement (`second^-1 * second^-1 -> second^-2`, reconciling to `metre per square second` / `acceleration` vs. upstream `metre per second per second` / `unknown`).
  - `GH #230` (`"CAVO TRECCIA MARRONE MM 3 x"`) was tested across `PYTHONHASHSEED=1..15` on `0.11.0` and returned `((24, 25), '3', 'dimensionless')` in all 15 runs (not reproducible).
- **Stage 4 Differential Results & Intentional Deviations**:
  - Verified against [postprocess_baseline.json](tests/fixtures/postprocess_baseline.json) (`quantulum3 0.11.0`, Python `3.13.14`): **33/33** baseline cases + **4/4** `test_parse_ranges.py` multi-range/punctuation cases match identically.
  - Intentional improvements over `0.11.0`: `"-5 to -2 °C"` (`-3.5 ± 1.5 degree Celsius` vs. upstream `[]`), `"5 plus or minus 0.5 kg"` (`5.0 ± 0.5 kilogram`, `Audit-01`), `"5.5 × 10⁻³ kg/cm³"` (`0.0055 kg/cm³`, `Audit-02`), and `"Between one and one-half and two metres"` (`1.75 ± 0.25 metre`, `GH #40`).
  - **Licensing limitation**: `common-words.txt` is not embedded by default; multi-unit common-word pruning requires supplying `CommonWords` explicitly.
- **Stage 5 Differential Results & Disambiguation Categories**:
  - Verified against [disambiguation_baseline.json](tests/fixtures/disambiguation_baseline.json) (`quantulum3 0.11.0` `backend=None`, Python `3.13.14`):
    - **Unambiguous end-to-end `parse()` cases**: **5 / 5** match upstream `0.11.0` identically (`$5M`, `5 m`, `30 seconds`, `20 Ah`, `120 km/h` + `9.81 m/s²`).
    - **Default Rust heuristic**: Resolves `"The ticket costs 20 pounds."` -> `pound sterling` (upstream `no_classifier.py` returns `pound-mass`), `"The temperature increased by 25 C."` -> `degree Celsius`, `"The battery electric charge is 25 C."` -> `coulomb`, and rock `density` vs brine `concentration` on `5.5 kg/cm³`.
    - **External `ContextDataset` & fallback**: Verified synthetic `ContextDataset` disambiguation, zero-score alphabetical tie-breaking, and `ContextDatasetLimits` validation.
    - **Deferred**: `potion` ONNX neural disambiguation (`model.onnx`), `to_spoken()`, and PyO3 bindings.
- **Stage 6.1 Intentional Defect Corrections** (all confirmed in pinned `quantulum3 0.11.0`):
  - **A1**: Trailing lowercase `" at"` (`ampere-turn`) is pruned from multi-dimension compounds when not followed by punctuation/EOF (`"450 km/h at altitude..."` -> `"450 km/h"`), while `"The coil has 5 at."` and `"5 At magnetomotive force"` remain `ampere-turn`.
  - **A2**: `am`/`pm` time-expression filtering is re-checked after Rule 9 re-reconciliation (`"5 pm in Chennai"` -> `[]`, matching `"5 pm"`).
  - **A3**: One-step derived-entity expansion (`power * time -> energy`) resolves `"65 Wh"`, `"20 MWh"`, and `"100 watt hours"` to entity `"energy"` while keeping `"5 Wh/m²"` distinct from `"energy"` and `"irradiance"`.
- **Stage 7 / 7.2 Intentional Defect Corrections**:
  - **A1 Generalized (`" a "` operator)**: Division operator `" a "` is matched lowercase-only in `unit_scanner.rs` so uppercase `" A "` (`ampere`) in `"Motor draws 17.0 A at startup."` is not misparsed as `"per ampere-turn"`.
  - **A2 Farad vs. Fahrenheit**: Expanded MIT-safe domain cues in `HeuristicDisambiguator` (`capacitance`, `temperature`, electrical entities) so `"Capacitor rated at 12.5 F."` resolves to `"farad"` while `"The oven operates at 350 F."` resolves to `"degree fahrenheit"`.
  - **Accounting Currency & 12h Time & Identifier Prefix**: Rule 5 (`($42.5M)`) runs after Rule 9 entity reconciliation; `TIME_NUM_RE` filters `10..12 am/pm` (while preserving `>12 pm` as `picometre`); `is_disallowed_prefix_char` includes `'_'` so `x86_64` does not extract `64`.
- **Stage 8 Parser Parity Closure & Optional Neural Disambiguation**:
  - **Closed 6/10 remaining `quantities.json` parser gaps**:
    1. `"six weeks'"` (`src/measurement.rs`): Extends trailing normalized spaces before mapping back to original spans and trimming `' '`/`'-'`, preserving trailing genitive spans `(0, 10)`.
    2. `"four times per week"` (`src/unit_scanner.rs`): Restricts `idx == 0` leading operators to division operators (`per`, `a`, `/`) or pure whitespace so `"times"` is parsed as unit `count` -> `count per week`.
    3. `"8x2^10 bits"` (`src/numbers.rs`): Supports arbitrary integer bases with `^` / superscript exponents in `DIGIT_NUM_CORE` and `parse_exponent_or_float`.
    4. `"10 000 dollars"` (`src/numbers.rs`): Supports space-separated thousands `\d{1,3}(?: \d{3})+\b` in `DIGIT_NUM_CORE` and `strip_space_thousands`.
    5. `"a ⅓ cup"` (`src/numbers.rs`): Extends the trailing number guard in `extract_spellout_values` to check Unicode vulgar fractions so `"a"` is not substituted as `"1"`.
    6. `"three million, two hundred & forty"` (`src/numbers.rs`): Looks up `stripped_num` (stripping `,`, ` `, trailing `-`) in `lookup_numberword_exact` and flushes `curr` on `"&"` alongside `"and"`.
  - **Classified 4/10 remaining `quantities.json` items**:
    - `"30 by"`, `"13 units"`, `"a unit"`: Depend on external `common-words.txt` (MIT-attributed external dictionary not embedded in default `quantulum-rs` core; handled when loaded via `CommonWords`).
    - `"245 23 yen"`: Upstream `0.11.0` regex matches `'245 23'` and then drops the entire candidate on `ValueError: could not convert string to float: '245 23'`.
  - **Optional Neural Disambiguation (`crates/quantulum-potion`)**: Isolated `PotionDisambiguator` (`ort` + `tokenizers`) matches `PotionBackend` (`model.onnx`, `tokenizer.json`, `labels.json`, `config.json`) without adding ML dependencies to core `quantulum-rs`.
- **Stage 11 Upstream Audit Defect Corrections** (verified in `tests/defect_correction_tests.rs`):
  - **B1 (GH #8)**: Explicit trailing scale words (`thousand`, `million`, `billion`, `trillion`) and magnitude suffixes (`k`/`M`/`B`/`T`) on the RHS of a range propagate to unscaled non-negative LHS endpoints (`"1 to 2 million dollars"`, `"$1 to $2 million"`, `"between 1 and 2 million dollars"`, `"1–2 billion dollars"`), while leaving explicitly scaled LHS (`"500 thousand to 2 million dollars"`), negative ranges, and ordinary ranges untouched.
  - **B2 (GH #6)**: Single-level parenthesized compound denominators after division (`"0.25 W/(m*k)"`, `"10 W/(m K)"`, `"5 kg/(m*s^2)"`) are parsed and reconciled with negative powers, rolling back safely on malformed/unmatched/empty/nested parentheses.
  - **B3 (GH #126)**: Repeated-unit numeric ranges (`"2in-100in"`, `"2 in - 100 in"`, `"2 inches to 100 inches"`, `"10 kg–20 kg"`) reconcile when units match, preserving `" in"` before range separators and keeping incompatible units separate.
  - **B4 (GH #135)**: Context-sensitive suppression of idiomatic `"upon a time"` (`"Once upon a time, she arrived."` -> `[]`) while preserving legitimate frequency/count expressions (`"four times per week"`, `"She called 3 times."`, `"one time"`).
- **Stage 12 / 12.1 Raw Unit Extraction & Granular Source Spans (GH #231)**:
  - Restored `Quantity` to its exact original 6 public fields (`value`, `unit`, `surface`, `span`, `uncertainty`, `lang`) so downstream struct-literal construction and `Quantity::to_json` remain 100% backwards-compatible.
  - Added opt-in single-pass `parse_with_metadata` / `QuantulumParser::parse_with_metadata` / `parse_many_with_metadata` returning `AnnotatedQuantity` (`quantity` + `SourceMetadata` with `raw_unit`, `numeric_surface`, `numeric_span`, `unit_span`, multi-component `numeric_spans`/`unit_spans`, `unit_inherited`, `unit_synthetic`) in Rust, and `parse_with_metadata` / `parse_many_with_metadata` in Python (`raw_unit`, `numeric_surface`, `numeric_span`, `unit_span`, `source_metadata` on `Quantity`).
  - Ordinary `parse` and `parse_many` skip metadata string/vector allocations entirely; `AnnotatedQuantity::from_json` and Python `Quantity::from_json` accept both extended and legacy JSON payloads.
- **Stage 13 Optional Strict Compound Delimiters (GH #175)**:
  - Added opt-in `strict_compound_delimiters(bool)` on `QuantulumParserBuilder` (and `strict_compound_delimiters=False` on Python `QuantulumParser`), leaving default parser behavior 100% unchanged.
  - When enabled, compact registered atomic units (`10km`, `100kWh`, `20°C`) and explicit compound operators (`*`, `/`, `per`, `·`, `x`, whitespace, parenthesized denominators `0.25 W/(m*K)`) remain supported, while implicit concatenation between adjacent unit tokens (`1 PayPal`, `1 pplga`, `a gin`) is disallowed.
- **Stage 14 Configurable Disambiguation Preferences (GH #151)**:
  - Added opt-in `UnitPreferences` / `UnitPreferenceLimits` on `QuantulumParserBuilder` and `unit_preferences` / `unit_preference_limits` on Python `QuantulumParser`.
  - Precedence order in `HeuristicDisambiguator`: `ContextDataset` overlap (`rel`, `count`) -> lexical cues & exact surface/symbol match (`lex`) -> surface-scoped `UnitPreferences` (`tier 0`) -> global `UnitPreferences` (`tier 1`) -> alphabetical unit name fallback.
  - Added `"length"` domain cues (`length`, `long`, `wide`, `width`, `tall`, `height`, `distance`, `depth`) to `HeuristicDisambiguator` so `"It is 24\" long."` resolves to `"inch"` via context rather than alphabetical tie-breaking (verified zero regressions on all eval/holdout/disambiguation baselines vs `362fccb`).
  - All preferred unit names are validated against the active `Registry` at parser build time; custom `Disambiguator`s (including `PotionDisambiguator`) retain their own predictions without silent overrides.
  - **Error & Limitation Note**: `QuantulumError::{UnknownPreferredUnit, InvalidUnitPreference}` are additive enum variants (`QuantulumError` remains exhaustive in `0.2.0`). `UnitPreferences` governs unit disambiguation (`choose_unit_windowed`) and does not override entity-only disambiguation (`choose_entity_windowed`).
- **Stage 18 Informal Text & False-Positive Hardening (GH #135 / PR #271)**:
  - Clock-time filtering (`is_clock_time_expression`) now handles case-insensitive `AM`/`PM`, dotted `a.m.`/`p.m.`, and colon-prefixed `10:30 AM` (suppressing both hour and minute components) while preserving `"150 am"` / scientific `"The wavelength is 5 am."` (`attometre`) and `"6 p."` (`penny`).
  - Two-digit decades/ages preceded by apostrophes or context cues (`"In the 60s..."`) normalize to `dimensionless`, preserving standalone `"60s"` and duration phrases (`"the 60s interval"`, `"the 60s timeout"`) as `second`.
  - Idiomatic `"a time"` (`count`), prose `"at"` (`"nine at halftime"`, preserving electrical `"The coil has 5 at magnetomotive force."`), and dotted uppercase initialisms (`"21 U.S.C."`) are suppressed/pruned contextually while preserving `"one time"`, `"3 counts"`, `"5 at."`/`"5 at"`, and `"21 U"` (`atomic mass unit`).
- **Stage 19 ISO Currency Code Prefix Recognition (GH #168 currency-prefix subset)**:
  - Whitespace-separated, exact-case ISO currency codes registered via `Unit::currency_code` (`16` entries / `15` distinct codes in `units.json`, plus custom `RegistryBuilder` currencies) are recognized before numbers, decimals, signed values, scientific notation, spellouts, magnitude suffixes, ranges, uncertainties, and compound denominators (`USD 100`, `EUR 50.25`, `GBP -250`, `USD 100/kg`, `USD 100 ± 5`, `USD 100 EUR 50`).
  - Compact forms without whitespace (`USD100`) and lowercase codes (`usd 100`) are intentionally not matched to avoid identifier false positives; general unit-before-number parsing (`"on day 5"`) remains out of scope.
- **Stage 20 Advanced Compound Unit Parsing (GH #6 grouped & nested compound expressions)**:
  - Bounded recursive-descent parsing supports nested parentheses (up to `MAX_GROUP_DEPTH = 4`), parenthesized numerators (`10 (N*m)/s`), parenthesized denominators (`5 kg/(m*(s^2))`, `5 kg/(m/s)`, `5 (kg*m)/(s^2)`), division/multiplication inside groups, and integer/superscript group exponents (`10 (m/s)^2`, `10 (m/s)²`) while preserving `9.8 m/s/s`, `strict_compound_delimiters`, `UnitPreferences`, ISO currency prefixes, and `SourceMetadata` (`unit_span` / `raw_unit` include leading `'('` for grouped numerators).
  - Enforces `MAX_GROUP_DEPTH = 4`, `MAX_COMPOUND_UNITS = 4` total atomic factors across nested groups, `MAX_UNIT_POWER = 12` with checked arithmetic, and safe rollback on unclosed, empty, fractional (`^0.5`), or chained (`^2^3`) group exponents.
- **Stage 21 Registry Prefix Macros & Significant Digits (GH #184 & GH #56)**:
  - **GH #184 (`all_SI` / `all_binary`)**: Custom registry `"prefixes"` arrays support `"all_SI"` (20 classical SI prefixes `Y`..`y`, excluding 2022 CGPM `R`/`Q`/`r`/`q` to match pinned `quantulum3 0.11.0` `METRIC_PREFIXES`) and `"all_binary"` (8 IEC prefixes `Ki`..`Yi`), expanded and deduplicated deterministically at registry build time with `RegistryLimits::max_prefixes_per_unit` and `max_units` enforced after expansion and zero runtime parsing overhead.
  - **GH #56 (`SourceMetadata::significant_digits()`)**: Opt-in helper in Rust (`SourceMetadata::significant_digits(&self) -> Option<usize>`) and Python (`SourceMetadata.significant_digits()`, `Quantity.significant_digits()`) derived strictly from contiguous `numeric_surface` (never `f64`). Preserves trailing decimal zeros (`1.200` -> `4`, `1200.0` -> `5`), ignores leading insignificant zeros (`0.00450` -> `3`), supports scientific notation (`1.20e3`, `1.20 × 10^3` -> `3`), valid thousands separators, and Unicode surfaces (`−1.200`, `１．２００`), defines explicit zero semantics (`0` -> `1`, `0.0` -> `1`, `0.00` -> `2`), and returns `None` for ambiguous integer trailing zeros (`1200`), fractions/mixed numbers (`1 1/2`), spellouts (`five`), unstripped scale words (`1.5 million`), bare powers of 10 (`10^-12`), and multi-component ranges/uncertainties.
- **Stage 25.1 Core Parser Correctness (`DEF-01`–`DEF-07`)**:
  - **DEF-01 (`GH #264`)**: `is_english_ordinal_surface` enforces exact English ordinal rules (`1st`/`2nd`/`3rd`/`4th`/`11th`/`21st` suppressed; `"11st"`, `"4.1st"`, `"10st"`, `"12nd"`, `"13rd"`, `"The wrestler is 11st 6lb"` preserved).
  - **DEF-02 (`GH #263`)**: Capital-`E` scientific notation (`"1E3 m"`, `"1E3"`, `"2.5E-4 kg"`, `"-1E3 m"`) is preserved while alphanumeric/malformed codes (`"42A12"`, `"A1E3"`, `"1E3X"`) remain rejected.
  - **DEF-03 (`GH #283`)**: Attached lowercase `'k'` range suffix propagates before symbolic units (`"2-3k m"` -> `2500 ± 500 metre`) while preserving `"300 K"` and `"2-3 K"`.
  - **DEF-04**: `"1.2×10⁻³ A"` preserves `"A"` (`0.0012 ampere`) without breaking `"5 m^2"`.
  - **DEF-05**: Sentence-final `'.'` after `"C."` is trimmed consistently across `surface`, `span`, and `SourceMetadata` when disambiguation selects a non-dot unit (`"23 C."` -> `"23 C"` `degree Celsius`), while preserving `centavo` in currency context.
  - **DEF-06**: Hyphenated prose modifiers (`"14 to 18 °C year-round"`) are not absorbed into unit expressions while preserving `"2in-100in"` and `"ampere-turn"`.
  - **DEF-07**: Accounting-parenthesized negative currency (`"(£18.5K) to £410K"`) is not merged across `"to"`.
- **Stage 25.2 Registry Completeness & Standards (`GH #183`, `CAP-02`, `CAP-03`)**:
  - **Area (`hectare`)**: Added `"hectare"` / `"hectares"` to `hectare.surfaces` in `src/data/units.json` (`12.5 hectares`, `12.5 ha`, `1 hectare`, `5 ha` -> `hectare`, `area`).
  - **Prefixed Unit Surfaces (`GH #183`)**: `Registry` indexes case-sensitive `{prefix}{surface}` and `{prefix}{plural}` for single-word base surfaces into `UnitRegistry.symbols` (leaving `Unit.symbols` untouched), and `litre` uses `["all_SI"]`, supporting `"15 Mlitre/day"`, `"15 Mliter/day"`, `"5 kilolitres"`, `"2 megawatts"`, and `"15 mlitre/day"` in both default and `strict_compound_delimiters` modes.
  - **2022 CGPM SI & IEC Prefixes**: `SI_PREFIXES` expanded from `20` to `24` (`Q`, `R`, ..., `r`, `q` per BIPM SI Brochure 9th ed., 2022 CGPM Res. 3), `BINARY_PREFIXES` expanded from `8` to `10` (`Ki`..`Yi`, `Ri`, `Qi` per IEC 80000-13:2025), `METRIC_PREFIXES` = `34`. Existing explicit prefix lists on built-in units (`metre`, `watt`, etc.) are preserved.
  - **ISO 4217 Currencies**: Expanded built-in `currency_code` coverage from `15` to `29` distinct active ISO 4217 codes (`SEK`, `NOK`, `DKK`, `SGD`, `HKD`, `PLN`, `TRY`, `AED`, `SAR`, `THB`, `IDR`, `MYR`, `PHP`, `VND` added), with exact-case `currency_code` symbols excluded from `symbols_lower` to prevent lowercase prose false positives (`"100 try"`, `"100 sar"`).
  - **Canonical Naming**: `milliampere-hour` (`mAh`) and its aliases are preserved without breaking canonical renames; default registry unit count increases from `398` to `433` (`derived`: `451` -> `486`, `entities`: `74` unchanged).
- **Stage 25.3 Registry Completeness Follow-up**:
  - **Comprehensive ISO 4217 Currency Coverage**: Expanded built-in `currency_code` coverage from `29` to all `155` active national and regional circulating currencies from SIX Group ISO 4217 Maintenance Agency `list-one.xml` (`Pblshd="2026-09-17"`, `178` total List One codes; excludes `4` precious metals, `2` testing/no-currency codes, `7` bond/supranational accounting units, and `10` funds). Exact-case `currency_code` symbols are excluded from `symbols_lower`, preserving prose rejection (`"100 all"`, `"100 try"`, `"100 mad"`, `"100 top"`, `"100 pen"`, `"100 cop"`, `"100 gel"`).
  - **Manual Prefixed-Unit Aliases (`GH #183`)**: Extended case-sensitive `{prefix_sym}{surface}` / `{prefix_sym}{plural}` indexing in `src/registry.rs` (`extra_symbols`) to all applicable manually defined prefixed units (`kjoule`, `mjoule`, `Mbyte`, `Kibyte`, `kgram`, `kpascal`, `msecond`, `knewton`, `kelectronvolt`) in both default and `strict_compound_delimiters` modes, bringing default registry counts to `559` units and `612` derived keys (`74` entities unchanged).
- **Stage 26.1 Opt-In Compound Measurement Aggregation (`GH #134`, `PR #280`)**:
  - Opt-in `aggregate_compounds(bool)` on `QuantulumParserBuilder` and Python `QuantulumParser` (default `false`, preserving default extraction behavior).
  - Aggregates up to `4` compatible, non-negative, certain, strictly descending-scale components across `""`, horizontal whitespace, `"and"`, or `", and"` into the leading unit (`6ft2in`, `6'2"` -> `6.1667 foot`, `3 m 25 cm` -> `3.25 metre`, `1 hour 30 minutes` -> `1.5 hour`, `4 years and 6 months` -> `4.5 year`, `2 kg 500 g` -> `2.5 kilogram`, `5 lb 4 oz` -> `5.25 pound-mass`) using exact tables in `src/convert.rs`.
  - Calendar `year`/`month` are kept strictly separate from fixed-second `Duration` (`1 year 30 minutes` does not merge); mismatched quotes (`'...'` vs `"..."`) are excluded from `quote_char_spans` in `src/postprocess.rs`.
- **Stage 26.2 Opt-In Structured Extraction (`GH #207`, `GH #205`, `GH #158`)**:
  - Opt-in `parse_structured(text)` / `QuantulumParser::parse_structured(text)` in Rust and Python (`parse()` and `Quantity` remain 100% unchanged).
  - **GH #207 (`EquivalentRange`)**: Pairs primary and parenthesized equivalent quantities across range connectors (`"30 °F (−1.1 °C) to 40 °F (4.4 °C)"`, `"10 miles (16.1 km) to 20 miles (32.2 km)"`, `"5 kg (11 lb) to 10 kg (22 lb)"`) using affine temperature conversion and rounding tolerance while rejecting unrelated parenthesized numbers.
  - **GH #205 (`VagueQuantity`)**: Classifies `"a couple hundred years ago"`, `"a couple of kilometres"`, `"a few dozen metres"` as `Approximate` and `"several hundred people"`, `"hundreds of kilometres"`, `"thousands of dollars"` as `Indeterminate` without fabricating `bounds` (`None`), rejecting ordinary prose (`"several people"`).
  - **GH #158 (`GeometricDimension`)**: Extracts up to `MAX_GEOMETRIC_AXES = 4` length axes across `×`, `x`, `*`, and space-delimited `by` (`"16 × 18 inches"`, `"16 by 18 inches"`, `"10 × 20 × 30 cm"`, `"2 m × 3 m"`), inheriting trailing length units and rejecting scientific/compound products (`"1.2 × 10^3 m"`, `"5 kg × 2"`, `"10 N*m"`, `"2^4"`).
- **Stage 26.3 Opt-In Bare Units, Preceding Units & Counted Entities (`GH #226`, `GH #168`, `GH #25`)**:
  - **GH #226 (`BareUnit`, partially resolved)**: `parse_structured().bare_units` recognizes measurement-context `"in <unit>"` expressions (`"measured in kilograms"`, `"expressed in metres per second"`, `"temperature in degrees Celsius"`, `"capacity in litres"`, `"distance in kilometres"`, `"pressure in pascals"`) and parenthesized compound units (`"intake (g/day)"`) without fabricating numeric values, while rejecting ordinary prose (`"in the car"`) and ambiguous single-letter symbols (`"measured in F"`, `"expressed in m"`). Unanchored bare unit words in general prose remain excluded.
  - **GH #168 (`PrecedingUnit`, partially resolved)**: `parse_structured().preceding_units` recognizes temporal index constructions (`"on day 5"`, `"day 12"`, `"week 3"`, `"month 6"`, `"year 2"`, `"hour 4"`) as `PrecedingUnitKind::TemporalIndex` (distinct from elapsed durations `"5 days"`), preserving ISO currency prefixes (`"USD 100"`) and rejecting `"chapter 5"`, `"room 12"`, `"version 2"`, serials (`"day 5A"`), and calendar dates (`"day 5/12/2024"`, `"month 6, 2024"`).
  - **GH #25 (`CountedEntity`, partially resolved)**: `parse_structured().counted_entities` conservatively extracts lowercase plural/irregular/curated-singular counted nouns (`"50 cars"`, `"12 books"`, `"3 computers"`, `"200 people"`, `"5 apples"`, `"10 machines"`) without modifying `Registry`, fabricating physical dimensions, or overriding custom registered units (`"5 widgets"`). General arbitrary/capitalized noun phrase tagging requires external NLP POS/NER infrastructure and remains outside core scope.
- **Stage 26.4 Fractional Unit Exponents & Rational Dimensional Algebra (`GH #6`)**:
  - `Dimension.power` is now `RationalPower` (`i64` numerator, nonzero `u32` denominator <= `MAX_EXPONENT_DENOM = 10_000`, `|num| <= MAX_EXPONENT_NUM = 120_000`) and `DimensionKey` is `Vec<(String, RationalPower)>`. **Breaking Rust struct-literal note**: `Dimension::new` / `with_surface`, `PartialEq<i64>`, and integer JSON serialization (`"power": 2`) are preserved, while struct-literal `Dimension { base, power: 2, surface }` and `let p: i64 = d.power;` require `RationalPower::from(...)` / `.as_i64()`. Fractional powers serialize deterministically as `"1/2"` (`"-1/2"`).
  - Supports decimal (`5 m^0.5`, `4 m^-0.5`, `20 m/s^0.5`, `5 kg m^0.5/s^2`) and parenthesized rational (`10 m^(1/2)`, `3 m^(-1/2)`, `10 (m/s)^(1/2)`, `2 (m^2)^(1/2)`) unit exponents with exact rational cancellation (`m^(1/2)*m^(1/2) -> metre`, `m^(1/2)/m^(1/2) -> dimensionless`, `(m^2)^(1/2) -> metre`, `m^(2/4) == m^(1/2)`), while rejecting malformed fractional syntax (`m^(1/0)`, `m^(0/0)`, `m^(1/-2)`, `m^0.1234567890123`, `m^((1/2))`, `m^(1/2)^2`, `m^0.`, `m^.5`) without partially consuming the base unit.
  - Python `Dimension.power` returns `int` for integer powers and `float` for fractional powers, plus `numerator`, `denominator`, `is_integer`, and `to_fraction()`.
- **Stage 27.1 Optional Python Neural Disambiguation (`PotionBackend`)**:
  - Exposed behind optional Rust feature `potion` in `python/Cargo.toml` (`default = []`), reusing `crates/quantulum-potion` (`ort =2.0.0-rc.10` with `load-dynamic`, `tokenizers =0.21.4`) without bundling model weights, tokenizer assets, or ONNX Runtime in the wheel.
  - Importing `quantulum_rs` never loads ONNX Runtime; `POTION_AVAILABLE` / `is_potion_available()` report build-time availability. Default wheels raise `RuntimeError` if `PotionBackend(...)` is instantiated while preserving heuristic parsing.
  - Neural-enabled wheels accept `model_dir` or explicit `(model_path, tokenizer_path, labels_path, config_path)`, plus `ort_dylib_path`, `intra_threads`, and `fallback_policy` (`"heuristic"` | `"first_candidate"`), releasing the Python GIL during loading and inference and supporting `parse`, `parse_many`, `parse_structured`, `aggregate_compounds`, `strict_compound_delimiters`, and fractional dimensions.
  - **Training Tooling**: See Stage 28.4 below for optional isolated ONNX training (`tools/training/`, [TRAINING.md](TRAINING.md)); legacy `sklearn` classifier training (`GH #116`) was removed upstream in `0.11.0`.

- **Stage 27.2 — Native Registry-Aware Unit Conversion (`GH #133`, `GH #3`)**:
  - Implemented `UnitConverter`, `ConversionError`, `convert_value`, `convert_temperature_difference`, `can_convert`, and `convert_quantity` in Rust (`src/convert.rs`, `src/parser.rs`) and Python (`python/src/lib.rs`, `Quantity.convert_to`).
  - Covers `289 / 559` units in the default `en_US` registry (BIPM SI, IEC 80000-13, 1959 Yard & Pound, NIST SP 811, CODATA) plus compound expressions and `RationalPower` fractional exponents, without Pint (`pint` was not installed in the offline environment; factors verified against BIPM/NIST/IEC standards). Explicitly excludes `270` units (`161+` currencies, `decibel`, `gallon`, `ton`, `steradian`, culinary volumes, etc.) with typed `ConversionError`s.

- **Stage 27.3 — Advanced Contextual Disambiguation (`GH #226`, `GH #168`, `GH #25`, `GH #116`)**:
  - Added 3-tier distance-weighted local context scoring (`DocumentTokens::window_words_with_distances`), trailing preposition candidate restoration (`src/postprocess.rs`), and opt-in `parse_with_diagnostics` across Rust and Python (`Quantity` unchanged).
  - Extended `parse_structured` with measurement-heading bare units (`"Temperature (°C)"`, `"Units: kg/m^3"`) and bounded 1–2 modifier counted noun phrases (`"50 electric cars"`, `"3 desktop computers"`).
  - **Residual Discrepancies Classified**: Across existing evaluation corpora, `"250 ml"` -> `"cubic centimetre"`, `"4.184 J/g"` -> `"radiation absorbed dose"` (`specific energy` absent from `entities.json`), `"mmHg"` -> `"millimeter of mercury"`, `"tons"` -> `"short ton"`, `"mAh"` -> `"milliampere-hour"`, and `"17.0 A"` -> `"current"` are upstream registry naming/definition characteristics rather than parser defects; `"20 kt"` without context is genuinely ambiguous (`kiloton` vs `kilotonne` vs `knot`).
  - **Neural vs Heuristic Evaluation (`contextual_disambiguation_corpus.json`, `105` cases / `102` parse items)**: Rust Heuristic `TP=102/102`, `unit=94/102 (92.16%)`, `entity=96/102 (94.12%)`, fallback `2/31 (6.45%, 0 wrong)`; Rust Potion (`ORT 1.22.0`) `TP=102/102`, `unit=92/102 (90.20%)`, `entity=94/102 (92.16%)`; Upstream `0.11.0` Heuristic `TP=100/102 FP=5 FN=2`, `unit=67/100 (67.00%)`, `entity=68/100 (68.00%)`.
  - **Neural Training Gap (`GH #116`)**: Resolved in Stage 28.4 via optional isolated `tools/training/` ([TRAINING.md](TRAINING.md)).

- **Stage 28.1 — Extensible Multilingual Parsing Architecture (`GH #156`, `GH #94`)**:
  - Added `src/lang.rs` (`LanguagePack`, `LanguagePackBuilder`, `LocaleFormat`, `DecimalSeparator`, `GroupingSeparator`, `InflectionMode`, `supported_languages()`, `validate_language_id()`) and Python `supported_languages()`, `QuantulumParser(..., decimal_separator=..., grouping_separator=...)`, `.language`, `.decimal_separator`, `.grouping_separator`.
  - Only `"en_US"` is advertised as production-supported (`supported_languages() == ["en_US"]`); unsupported languages (`"es_ES"`, `"ru_RU"`, etc.) fail explicitly with `UnsupportedLanguage` / `ValueError` without falling back to English, and `PotionDisambiguator` is gated to `"en_US"`.
  - Gated `pluralize_en_us` in `src/registry.rs` to `en_US` registries only, and demonstrated extensibility with a synthetic `"xx_TEST"` `LanguagePack` + `LocaleFormat::es_es()` (`"1.234,56 kilovara"` -> `1234.56`, exact Unicode spans). Full Spanish (`Stage 28.2`) and Russian (`Stage 28.3`) support remain scheduled per [MULTILINGUAL_IMPLEMENTATION_SPEC.md](MULTILINGUAL_IMPLEMENTATION_SPEC.md).


- **Stage 28.2 — Production Spanish Language Support (`es_ES`, `GH #156`)**:
  - `supported_languages()` now returns `["en_US", "es_ES"]`; `"es_ES"`, `"es-ES"`, and `"es"` canonicalize to `"es_ES"`, while unsupported languages (`"ru_RU"`, `"fr_FR"`, etc.) continue to fail explicitly without falling back to English.
  - Added `src/data/es_ES_units.json`, `pluralize_es_es()`, `LanguagePack::es_es()`, Spanish numeric/spellout/long-scale (`millón` = 10^6, `millardo` = 10^9, `billón` = 10^12), range/uncertainty/compound/aggregation/disambiguation/structured extraction, and `SourceMetadata` `OffsetMap` back-mapping for locale-normalized numbers.
  - Frozen `es_eval_corpus.json` (`80` unseen items, SHA-256 `43FBCA73E97F4125C6B64E05ED42047A251AE0AF13B03E7A34D475C9FA1BAEEE`): `P=1.0000`, `R=1.0000`, `F1=1.0000`, `unit_acc=63/64` (`"20 litros/minuto"` -> `"standard litre per minute"` via shared dimensional reconciliation), `entity_acc=6/6`, `span_acc=64/64`, `structured=9/10` (`"Longitud (m) del puente."` intentionally rejects ambiguous 1-char bare ASCII symbol `"m"`). Russian (`GH #94`) remains scheduled for Stage 28.3.

- **Stage 28.3 — Production Russian Language Support (`ru_RU`, `GH #94`)**:
  - `supported_languages()` now returns `["en_US", "es_ES", "ru_RU"]`; `"ru_RU"`, `"ru-RU"`, and `"ru"` canonicalize to `"ru_RU"`, while unsupported languages (`"fr_FR"`, `"de_DE"`, etc.) continue to fail explicitly without falling back to English.
  - Added `src/data/ru_RU_units.json` (`83` clean-room localized entries over `units.json` / `entities.json` using GOST 8.417-2002 / BIPM metrology terminology), Russian SI-prefix word & Cyrillic symbol propagation, `LanguagePack::ru_ru()`, `LocaleFormat::ru_ru()`, `InflectionMode::Russian`, Russian spelled-out/fraction/range/compound/aggregation/disambiguation/structured support, and Cyrillic/Latin script separation (no unrestricted transliteration; lowercase prepositions/lookalikes `в`, `а`, `к`, `н`, `ф`, `и`, `на`, `за`, `от`, `до` suppressed).
  - Frozen `ru_eval_corpus.json` (`80` unseen items, SHA-256 `E53D6B993B9A69C9503947B98AEAB628FF5A35573F318FDC4692FDE8598A8FF1`): `P=1.0000`, `R=1.0000`, `F1=1.0000`, `value_acc=70/70`, `unit_acc=70/70`, `entity_acc=5/5`, `span_acc=70/70`, `structured=7/8` (`"Давление измеряется в паскалях."` missed because the prepositional plural `"паскалях"` was not listed in `ru_RU_units.json`). Remaining mutation debt in `extract_spellout_values_ru`, `split_spellout_sequence_ru`, and `expand_russian_ot_do_ranges` is deferred to Stage 29.

- **Stage 28.4 — Optional Neural Classifier Training Tooling (`GH #116`)**:
  - Audited pinned `Quantulum3 v0.11.0`: `quantulum3/classifier.py` removed the legacy TF-IDF `sklearn` classifier and retains only `ambiguous_units()` and Wikipedia helpers; `quantulum3/scripts/train.py` + `model_disambiguation.py::train_potion` implement ONNX Potion training.
  - Added isolated `tools/training/` (`quantulum-training`, `quantulum-train` CLI) with zero new Rust core dependencies, zero default wheel dependencies, zero automatic downloads, strict schema/license/leakage validation, deterministic seeded splits, CPU PyTorch + opset-17 ONNX export (`ids`, `flags`, `rel`, `case` -> `logits`) matching `crates/quantulum-potion/src/lib.rs`, bundle contract validation, and heuristic-vs-Potion evaluation ([TRAINING.md](TRAINING.md)). Neural disambiguation and training remain `en_US`-only.

- **Stage 29.1 — Comprehensive Correctness Audit and Defect Resolution**:
  - Resolved `CD-01` (`20 litres/minute` / `20 litros/minuto` / `20 литров/мин` -> `"litre per minute"` instead of `"standard litre per minute"` or `"litre per minute of arc"`), `CD-02` (`4.184 J/g` -> `"unknown"` entity without radiation context), `CD-03` (custom canonical unit dimension overrides in `src/convert.rs`), `CD-04` (`"100 try"` -> `100.0 dimensionless`), `CD-05` (`"Board width is 18\" at compass bearing 15\" north."` -> `inch`, `second of arc`), `CD-06` (`"Length (m) of the bridge."` / `"Longitud (m) del puente."` / `"Длина (м) моста."`), and `CD-07` (Russian prepositional plurals such as `"паскалях"`). See [RELEASE_VALIDATION.md](RELEASE_VALIDATION.md).
- **Stage 29.2–29.3 — Evaluation, Mutation Hardening & `CD-12` Resolution**:
  - Restored isolated `Quantulum3 v0.11.0` differential environment (`27/27` Python `pytest` passing, `0` skipped), evaluated all `9` existing corpora plus the `300`-case release corpus (`tests/fixtures/release_eval/`), resolved `CD-12` (`"a unit"`/`"13 units"` no longer decompose into `u` + `nit`), verified direct Rust `quantulum-potion` controlled override & featurization parity (`5/5`), ran `3` bounded mutation batches (`83` mutants), and measured `cargo-llvm-cov` (`88.44%` lines, `89.08%` functions, `87.23%` regions). See [RELEASE_EVALUATION.md](RELEASE_EVALUATION.md) and [RELEASE_VALIDATION.md](RELEASE_VALIDATION.md).

- **Stage 29.6 — `v0.3.0` -> `v0.4.0` Public API Compatibility & Migration**:
  - **Breaking Rust API Changes**:
    1. `Dimension::power` changed from `i64` to `RationalPower` (`src/dimension.rs`), and `DimensionKey` changed from `Vec<(String, i64)>` to `Vec<(String, RationalPower)>`. `Dimension::new`, `Dimension::with_surface`, `From<i64>`, and `PartialEq<i64>` keep integer literals source-compatible (`Dimension::new("metre", 2)` and `dim.power == 2`), while code reading `dim.power` as `i64` directly must migrate:
       ```rust
       // Before (v0.3.0):
       let p: i64 = dim.power;
       // After (v0.4.0):
       let p: Option<i64> = dim.power.as_i64();
       let (num, den) = (dim.power.numerator(), dim.power.denominator());
       ```
    2. `QuantulumError` (`src/error.rs`, exhaustive enum) added `InvalidLocaleFormat { reason: &'static str }` and `InvalidLanguageConfig { reason: &'static str }`; downstream exhaustive `match` expressions must handle both variants.
  - **Python API Notes**: `Dimension.power` returns `int` for integer powers and `float` for fractional powers (`to_fraction() -> Fraction`, `numerator`, `denominator`, `is_integer`), and `Dimension.__init__` accepts `int | float | str | Fraction`.
  - **Additive APIs**: `UnitConverter` / `ConversionError` / `convert_*`, `LanguagePack` / `LocaleFormat` / `supported_languages`, `StructuredExtraction` / `parse_structured*`, `parse_with_diagnostics*`, `PotionBackend` / `POTION_AVAILABLE` / `is_potion_available`, `PotionDisambiguator::from_paths`, and `init_ort_from_path`.
