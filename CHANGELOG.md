# Changelog

All notable changes to `quantulum-rs` will be documented in this file.

## [Unreleased]

### Added / Changed (Stage 27.3 — Advanced Contextual Disambiguation)
- **Local Distance-Weighted Scoring & Preposition Candidate Restoration (`src/disambiguate.rs`, `src/postprocess.rs`, `src/parser.rs`)**: Added 3-tier token-distance weighting (`DocumentTokens::window_words_with_distances`: immediate `<= 3` tokens `+4.0`/`+2.5`, local `4..=8` tokens `+2.5`/`+1.5`, far `9..=48` tokens `+1.0`/`+0.75`), targeted domain cues (`temperature`, `capacitance`, `charge`, `speed`, `energy`, `mass`, `volume`, `data storage`, `sound level`, `length`, `time`), and restored ambiguous single-unit candidates after trailing preposition pruning (`"22 F in the filter"` -> `farad`, `"The oven operates at 350 F, near the 10 F capacitor."` -> `degree fahrenheit`, `farad`).
- **Opt-In Disambiguation Diagnostics (`parse_with_diagnostics`)**: Added `DisambiguationDiagnostic` and `DisambiguationCandidateScore` (`relative_score` non-probabilistic ranking score, `used_fallback`, `evidence_tokens`, `backend` `"heuristic"`/`"potion"`/`"custom"`) across Rust (`src/disambiguate.rs`, `src/parser.rs`, `src/lib.rs`) and Python (`python/src/lib.rs`, `python/python/quantulum_rs/__init__.py{,i}`) with zero overhead on ordinary `parse()`.
- **Contextual Structured Extraction Polish (`src/structured.rs`)**: Extended `parse_structured` with measurement-heading/table-label bare units (`"Temperature (°C)"`, `"Mass (kg)"`, `"Units: kg/m^3"`, `GH #226`) and 1–2 modifier counted noun phrases (`"50 electric cars"`, `"12 large books"`, `"3 desktop computers"`, `GH #25`), rejecting adverbs (`-ly`), verbs, and registered units.
- **105-Case Contextual Evaluation (`tests/fixtures/contextual_disambiguation_corpus.json`)**: Evaluated Rust Heuristic (`TP=102/102`, `unit=94/102 (92.16%)`, `entity=96/102 (94.12%)`, fallback `2/31 (6.45%)`), Rust Potion on ORT `1.22.0` (`TP=102/102`, `unit=92/102 (90.20%)`, `entity=94/102 (92.16%)`), and Upstream `0.11.0` Heuristic (`TP=100/102 FP=5 FN=2`, `unit=67/100 (67.00%)`, `entity=68/100 (68.00%)`); documented optional neural training/dataset architecture (`Stage 28`).

### Added / Changed (Stage 27.2 — Native Registry-Aware Unit Conversion Engine)
- **Registry-Aware Unit Conversion (`GH #133`, `GH #3`)**: Extended `src/convert.rs` with `UnitConverter`, `ConversionError`, `convert_value`, `convert_temperature_difference`, `can_convert`, and `convert_quantity` (exported from `quantulum_rs`, `QuantulumParser`, and Python `Quantity.convert_to`, `QuantulumParser.*`, and module functions), unifying Stage 26.1 (`unit_family_factor`) and Stage 26.2 (`convert_temperature` / `are_approximately_equivalent`) around a single authoritative factor table without Pint or new runtime dependencies.
- **Coverage & Safety**: Covers `289 / 559` registered units in the default `en_US` registry (Length, Area, Volume, Mass, Fixed Duration, Calendar, Speed, Acceleration, Force, Energy/Work, Power, Pressure, Frequency, Electrical, Digital Information, Plane Angles, and affine Temperature `K`/`°C`/`°F`/`°R` + delta scaling), SI (`24`) & IEC (`10`) prefixes, compound units, `RationalPower` fractional exponents, and custom derived units (`MAX_CONVERSION_DEPTH = 4`). Explicitly rejects `270` unsupported/ambiguous/dangerous units (`currency`, `decibel`, `gallon`, `ton`, `steradian`, `Calendar <-> Duration`, `NaN`/`Inf`, below-absolute-zero temperatures, affine temperatures inside compounds, and incompatible custom-unit overrides).
- **Verification**: `cargo +stable test --locked` (`tests/stage27_2_conversion_tests.rs` 6/6 + full suite), `cargo +1.85.0 test --locked`, Python default (`22/22`) and `--features potion` (`22/22` on ORT `1.22.0`) wheels, WSL2 fuzzing (`fuzz_convert`: 10,000 runs, `fuzz_parse`: 10,000 runs, 0 crashes/timeouts), and sampled `cargo mutants` on `src/convert.rs` (`44` caught, `1` missed, `1` unviable out of `46`).

### Added (Stage 27.1 — Optional Python Neural Disambiguation)
- **Feature-Gated Python `PotionBackend` (`python/Cargo.toml`, `python/src/lib.rs`, `crates/quantulum-potion/src/lib.rs`)**: Added optional Cargo feature `potion = ["dep:quantulum-potion"]` (`default = []`) keeping the default wheel lightweight (`1,323,530` bytes) with zero ONNX Runtime / `tokenizers` dependencies, while neural-enabled builds (`maturin build --release --locked --features potion`, `2,133,563` bytes) expose `PotionBackend`, `POTION_AVAILABLE`, `is_potion_available()`, and `QuantulumParser(..., potion_backend=...)` preserving `abi3-py310` and GIL release during model loading and inference.
- **Explicit Paths, Isolated Runtime & Panic Safety (`crates/quantulum-potion/src/lib.rs`)**: Added `PotionDisambiguator::from_paths(...)` and `init_ort_from_path(...)`, and wrapped `ort` initialization/session construction in `std::panic::catch_unwind` so incompatible ONNX Runtime binaries (e.g. `1.17.1`) return explicit `PotionError::Onnx` / Python `RuntimeError` instead of panicking. Verified live Python inference against external Potion assets on both ONNX Runtime `1.22.0` and `1.32.0`.

### Added / Changed (Stage 26.4 — Fractional Unit Exponents & Rational Dimensional Algebra)
- **Exact Bounded Rational Exponents (`RationalPower`, `GH #6`)**: Replaced integer-only `Dimension.power: i64` with normalized, bounded `RationalPower` (`src/dimension.rs`, exporting `RationalPower`, `MAX_EXPONENT_DENOM = 10_000`, `MAX_EXPONENT_NUM = 120_000`) with GCD reduction, canonical `0/1`, `Ord`, `Hash`, `PartialEq<i64>`, checked arithmetic, and `DimensionKey = Vec<(String, RationalPower)>`.
- **Breaking Rust API Note (`Dimension.power` & `DimensionKey`)**: `Dimension::new(base, power)` and `Dimension::with_surface(base, power, surface)` remain source-compatible via `impl Into<RationalPower>` and `PartialEq<i64>`, and integer JSON serializes identically as `i64` (`"power": 2`), while fractional powers serialize deterministically as `"1/2"` (`"-1/2"`). Downstream Rust code using struct-literal `Dimension { base, power: 2, surface }` or assigning `let p: i64 = d.power;` must migrate to `Dimension::new(...)` / `RationalPower::from(...)` / `d.power.as_i64()`.
- **Fractional & Grouped Exponent Parsing (`src/unit_scanner.rs`, `src/measurement.rs`)**: Supports decimal (`5 m^0.5`, `4 m^-0.5`, `20 m/s^0.5`, `5 kg m^0.5/s^2`) and parenthesized rational (`10 m^(1/2)`, `3 m^(-1/2)`, `10 (m/s)^(1/2)`, `2 (m^2)^(1/2)`) unit exponents, exact rational cancellation (`m^(1/2)*m^(1/2) -> metre`, `m^(1/2)/m^(1/2) -> dimensionless`, `(m^2)^(1/2) -> metre`, `m^(2/4) == m^(1/2)`), and rejects malformed fractional syntax (`m^(1/0)`, `m^(0/0)`, `m^(1/-2)`, `m^0.1234567890123`, `m^((1/2))`, `m^(1/2)^2`, `m^0.`, `m^.5`, `m^(1/2`) without partially consuming base units.
- **Python `Dimension` Rational Support**: Python `Dimension.power` returns `int` for integer powers and `float` for fractional powers, with `numerator`, `denominator`, `is_integer`, `to_fraction() -> fractions.Fraction`, and `from_dict` / `__init__` accepting `int`, `float`, `str` (`"1/2"`), or `fractions.Fraction`.

### Added (Stage 26.3 — Bare Units, Preceding Units & Counted Entities)
- **Opt-In Contextual Bare Units (`GH #226`)**: Extended `StructuredExtraction` with `bare_units: Vec<BareUnit>` in Rust and Python (`parse_structured()`), recognizing units without explicit numerical values in measurement contexts (`"measured in kilograms"`, `"expressed in metres per second"`, `"temperature in degrees Celsius"`, `"capacity in litres"`, `"distance in kilometres"`, `"pressure in pascals"`, `"intake (g/day)"`) without fabricating `0`/`1` values or modifying `parse()`, while rejecting ordinary prose (`"in the car"`, `"in May"`) and ambiguous single-letter symbols (`"measured in F"`, `"expressed in m"`).
- **Opt-In Preceding Temporal-Index Units (`GH #168`)**: Extended `StructuredExtraction` with `preceding_units: Vec<PrecedingUnit>` (`PrecedingUnitKind::TemporalIndex`), recognizing defensible temporal index labels (`"on day 5"`, `"day 12"`, `"week 3"`, `"month 6"`, `"year 2"`, `"hour 4"`) distinct from elapsed durations (`"5 days"`) while preserving ISO currency prefixes (`"USD 100"`) and rejecting non-temporal nouns, serials, and calendar dates (`"chapter 5"`, `"room 12"`, `"version 2"`, `"day 5A"`, `"day 5/12/2024"`, `"month 6, 2024"`).
- **Opt-In Conservative Counted Entities (`GH #25`)**: Extended `StructuredExtraction` with `counted_entities: Vec<CountedEntity>` (`"50 cars"`, `"12 books"`, `"3 computers"`, `"200 people"`, `"5 apples"`, `"10 machines"`), preserving numerical values and noun spans without inserting arbitrary nouns into `Registry`, fabricating physical dimensions, or overriding custom registry units (`"5 widgets"`), while keeping `parse()` dimensionless and rejecting prose verbs/stopwords (`"50 went home"`, `"12 are ready"`, `"200 of them"`).

### Added (Stage 26.2 — Advanced Ranges & Geometric Dimensions)
- **Opt-In Structured Extraction (`GH #207`, `GH #205`, `GH #158`)**: Added `parse_structured(text)` / `QuantulumParser::parse_structured(&self, text) -> Result<StructuredExtraction, QuantulumError>` in Rust (`src/structured.rs`, `src/parser.rs`) and `parse_structured(text)` / `QuantulumParser.parse_structured(text)` in Python (`python/src/lib.rs`, `python/python/quantulum_rs/__init__.py{,i}`), leaving `parse()`, `parse_many()`, `Quantity`, and legacy JSON 100% unchanged.
- **Interleaved Equivalent-Unit Ranges (`GH #207`)**: Added `EquivalentRange` / `RangeEndpoint` pairing primary and parenthesized equivalent quantities across range connectors (`"30 °F (−1.1 °C) to 40 °F (4.4 °C)"`, `"10 miles (16.1 km) to 20 miles (32.2 km)"`, `"5 kg (11 lb) to 10 kg (22 lb)"`) using affine temperature conversion (`convert_temperature` / `are_approximately_equivalent` in `src/convert.rs`) and rounding tolerance while rejecting unrelated parenthesized values (`"10 miles (5 kg) to 20 miles (10 kg)"`, `"30 °F (100 °C) to 40 °F (200 °C)"`).
- **Vague Numerical Expressions (`GH #205`)**: Added `VagueQuantity` and `VaguePrecision::{Approximate, Indeterminate}` (`"a couple hundred years ago"`, `"a couple of kilometres"`, `"a few dozen metres"`, `"several hundred people"`, `"hundreds of kilometres"`, `"thousands of dollars"`) without fabricating numeric bounds (`bounds: None`) and rejecting ordinary prose (`"a couple of things"`, `"several people"`).
- **Multi-Axis Geometric Dimensions (`GH #158`)**: Added `GeometricDimension` / `DimensionAxis` (`MAX_GEOMETRIC_AXES = 4`) supporting `×`, `x`, `*`, and space-delimited `by` (`"16 × 18 inches"`, `"16 x 18 inches"`, `"16 by 18 inches"`, `"10 × 20 × 30 cm"`, `"2 m × 3 m"`, `"6 ft by 4 ft"`), recovering `"16"` when `"16 by"` was scanned as `barn year`, inheriting trailing length units, and rejecting scientific/compound multiplications (`"1.2 × 10^3 m"`, `"5 kg × 2"`, `"10 N*m"`, `"2^4"`).

### Added (Stage 26.1 — Compound Measurement Aggregation)
- **Opt-In Compound Measurement Aggregation (`GH #134`, `PR #280`)**: Added `QuantulumParserBuilder::aggregate_compounds(bool)` / `QuantulumParser::aggregate_compounds(&self) -> bool` in Rust and `QuantulumParser(..., aggregate_compounds=False)` in Python (`default: false`, preserving existing extraction semantics).
- Added auditable exact conversion-factor tables in `src/convert.rs` (BIPM SI factors, 1959 International Yard and Pound Agreement `1 in = 0.0254 m` / `1 lb = 0.45359237 kg`, exact calendar `1 year = 12 months` separate from fixed-second durations).
- Supports bounded (`MAX_AGGREGATE_COMPONENTS = 4`), strictly descending-scale aggregation into the leading component's unit across `Length` (`6ft2in`, `6'2"`, `5 feet 8 inches`, `3 m 25 cm`), `Duration` (`1 hour 30 minutes`, `2 hours 15 minutes 30 seconds`, `90 minutes 15 seconds`), `Calendar` (`4 years and 6 months`), and `Mass` (`2 kg 500 g`, `5 lb 4 oz`), preserving granular component `SourceMetadata` spans and rejecting mismatched/non-descending/uncertain/negative/unrelated consecutive quantities (`5 kg and 10 metres`, `2 hours or 30 minutes`, `6 ft × 2 ft`, `1 year 30 minutes`, `100 USD and 50 EUR`, `20 °C and 5 °C`).
- Fixed mismatched quote-artifact pairing in `src/postprocess.rs` (`QUOTE_SPAN_RE` outer quote characters must match) so `6'2"` preserves both `'` and `"` when aggregation is enabled.

### Added / Fixed (Stage 25.3 — Registry Completeness Follow-up)
- **Comprehensive ISO 4217 Currency Coverage**: Expanded built-in active ISO 4217 currency coverage in `src/data/units.json` from `29` to all `155` active national and regional circulating currencies per SIX Group ISO 4217 Maintenance Agency `list-one.xml` (`Pblshd="2026-09-17"`, `178` total List One codes: `155` active circulating currencies included; `4` precious metals `XAG`/`XAU`/`XPD`/`XPT`, `2` testing/no-currency `XTS`/`XXX`, `7` bond/supranational accounting units `XBA`..`XBD`/`XDR`/`XSU`/`XUA`, and `10` `IsFund="true"` codes excluded). Preserved existing historical/sub-unit currencies, exact-case ISO codes, and lowercase prose rejection (`ALL`/`all`, `MAD`/`mad`, `TOP`/`top`, `TRY`/`try`, `PEN`/`pen`, `COP`/`cop`, `GEL`/`gel`, `BAM`/`bam`, `AMD`/`amd`).
- **Complete Prefixed-Unit Surface Aliases (`GH #183`)**: Extended case-sensitive `{prefix_sym}{surface}` / `{prefix_sym}{plural}` alias generation in `src/registry.rs` to manually defined prefixed units matching `METRIC_PREFIXES` (`kilojoule` -> `kjoule`, `millijoule` -> `mjoule`, `megabyte` -> `Mbyte`, `kibibyte` -> `Kibyte`, `kilogram` -> `kgram`, `kilopascal` -> `kpascal`, `millisecond` -> `msecond`, `kilonewton` -> `knewton`, `kiloelectronvolt` -> `kelectronvolt`, etc.) without mutating `Unit.symbols` or creating duplicate derived units.
- **Evaluation Reconciliation**: Rebuilt `target/release/examples/batch_eval.exe` and verified `final_holdout_corpus.json` reaches `F1=1.0000` (`47/47`, `entity=47/47`, `span=47/47`, `unit=46/47` with `milliampere-hour` preserved).

### Added / Fixed (Stage 25.2 — Registry Completeness and Standards)
- **Area Units**: Added `"hectare"` to `hectare.surfaces` in `src/data/units.json` (`12.5 hectares`, `12.5 ha`, `1 hectare`, `5 ha` -> `hectare`, entity `area`, `hectometre^2`).
- **Prefixed Unit Surfaces (`GH #183`)**: Indexed case-sensitive `{prefix}{surface}` and `{prefix}{plural}` for single-word base surfaces during `Registry` prefix expansion (`src/registry.rs`, `UnitScanner::from_registry` in `src/unit_scanner.rs`) without mutating `Unit.symbols` or `surfaces_lower`, and added `"prefixes": ["all_SI"]` to `litre` in `src/data/units.json` (supporting `15 Mlitre/day`, `15 Mliter/day`, `5 kilolitres`, `2 megawatts`, `15 mlitre/day` in both default and `strict_compound_delimiters` modes).
- **Modern SI & IEC Prefixes**: Updated `SI_PREFIXES` from `20` to `24` in `src/registry.rs` with the 2022 CGPM Resolution 3 BIPM prefixes (`ronna` `R` 10^27, `quetta` `Q` 10^30, `ronto` `r` 10^-27, `quecto` `q` 10^-30) and `BINARY_PREFIXES` from `8` to `10` (`robi` `Ri` 2^90, `quebi` `Qi` 2^100 per IEC 80000-13:2025; `METRIC_PREFIXES` = `34`), supporting `all_SI` and `all_binary` expansion while preserving explicit unit prefix lists.
- **ISO 4217 Currency Completeness**: Added 14 active ISO 4217 currencies (`SEK`, `NOK`, `DKK`, `SGD`, `HKD`, `PLN`, `TRY`, `AED`, `SAR`, `THB`, `IDR`, `MYR`, `PHP`, `VND`) to `src/data/units.json` (expanding active ISO 4217 coverage from 15 to 29 distinct codes / 30 entries) and excluded exact-case ISO `currency_code` symbols from `symbols_lower_map` so lowercase prose (`"100 try"`, `"100 sar"`) is not matched as currency.
- **Canonical Naming**: Preserved `milliampere-hour` (`mAh`) and its aliases without breaking canonical unit renames.

### Fixed (Stage 25.1 — Core Parser Correctness)
- **DEF-01 (`GH #264`)**: Replaced unanchored substring ordinal filtering in `src/postprocess.rs` (`is_english_ordinal_surface`) with exact English ordinal grammar validation (`1st`/`2nd`/`3rd`/`4th`/`11th`–`13th`/`21st` suppressed; `"11st"`, `"4.1st"`, `"10st"`, `"12nd"`, `"13rd"`, `"The wrestler is 11st 6lb"` preserved as `stere`/`pound-mass`).
- **DEF-02 (`GH #263`)**: Exempted valid capital-`E` scientific notation (`SCI_CAP_E_RE`) from alphanumeric-code rejection in `src/postprocess.rs` (`is_alphanumeric_code`) while rejecting embedded/malformed codes (`"42A12"`, `"A1E3"`, `"1E3X"`).
- **DEF-03 (`GH #283`)**: Propagated attached lowercase `'k'` magnitude suffixes in ranges even before symbolic compound units (`"2-3k m"` -> `2500 ± 500 metre`) in `src/postprocess.rs` while preserving Kelvin (`"300 K"`, `"2-3 K"`).
- **DEF-04**: Restricted `^`/`×`/`·`/`/`/`⁻`/`⁺` spellout-`"a"` prefix guard to `extract_spellout_values` in `src/numbers.rs` so `"1.2×10⁻³ A"` preserves `"A"` (`0.0012 ampere`) without breaking `"5 m^2"`.
- **DEF-05**: Added post-disambiguation sentence-final `'.'` trimming in `src/parser.rs` when the selected unit has no `.`-ending symbol/surface (`"23 C."`, `"6.4 C."` -> `"23 C"` / `"6.4 C"` `degree Celsius`), plus currency/temperature domain cues (`centavo`, `peso`, `coin`, `ambient`, `heated`, `cooled`) in `src/disambiguate.rs`.
- **DEF-06**: Added `is_valid_unit_end` in `src/unit_scanner.rs` rejecting unit tokens followed by `'-'` + alphabetic character so hyphenated prose (`"14 to 18 °C year-round"`) is not absorbed as a unit, while preserving `"2in-100in"` and `"ampere-turn"`.
- **DEF-07**: Prevented `is_ranged` in `src/postprocess.rs` from merging accounting-parenthesized negative currency expressions across `"to"` (`"(£18.5K) to £410K"` -> two separate quantities `-18500.0` and `410000.0`).

## [0.3.0] - 2026-12-14

All three distributions (`quantulum-rs` core, `quantulum-potion` neural backend, and `quantulum-rs` PyPI Python bindings) are synchronized at `0.3.0`. Public API additions in `0.3.0` (`SI_PREFIXES`, `BINARY_PREFIXES`, `MAX_GROUP_DEPTH`, `SourceMetadata::significant_digits()`, and Python `SourceMetadata.significant_digits()` / `Quantity.significant_digits()`) are non-breaking and additive relative to `0.2.0`.

### Added (Stage 21 — Registry Prefix Macros & Significant Digits)
- Added `"all_SI"` and `"all_binary"` prefix macro expansion in `src/registry.rs` (`SI_PREFIXES`, `BINARY_PREFIXES`, `expand_unit_prefixes`, addressing **GH #184**) with deterministic deduplication, unknown-prefix validation, pre-expansion DoS caps, and post-expansion `RegistryLimits::max_prefixes_per_unit` / `max_units` enforcement.
- Added opt-in `SourceMetadata::significant_digits(&self) -> Option<usize>` in `src/quantity.rs` and exposed `significant_digits()` on Python `SourceMetadata` and `Quantity` (addressing **GH #56**), deriving significant figures strictly from contiguous `numeric_surface` without `f64` precision loss or ordinary-path allocation overhead.

### Added (Stage 20 — Advanced Compound Unit Parsing)
- Extended `src/unit_scanner.rs` with bounded recursive-descent grouped compound unit parsing (`scan_grouped_expr`, `parse_group_term`, `parse_group_exponent`, exporting `MAX_GROUP_DEPTH = 4`) addressing remaining **GH #6** cases: supports nested parentheses (`5 kg/(m*(s^2))`), parenthesized numerators (`10 (N*m)/s`), division inside groups (`5 kg/(m/s)`), mixed grouped numerators/denominators (`5 (kg*m)/(s^2)`), and integer/superscript group exponents (`10 (m/s)^2`, `10 (m/s)²`), enforcing `MAX_GROUP_DEPTH = 4`, `MAX_COMPOUND_UNITS = 4`, and `MAX_UNIT_POWER = 12` with checked arithmetic and safe malformed-input rollback.
- Updated `src/measurement.rs` (`unit_expr_start_byte`) so `SourceMetadata.raw_unit` and `unit_span` include the opening `'('` of grouped numerators (e.g., `10 (N*m)/s` -> `raw_unit = "(N*m)/s"`, `unit_span = (3, 10)`).

### Added (Stage 19 — ISO Currency Code Recognition)
- Added registry-driven, case-sensitive ISO currency code prefix recognition in `src/unit_scanner.rs` (`UnitScanner::match_prefix`, partially addressing **GH #168**): recognizes all 15 distinct `currency_code` entries in `units.json` (`USD`, `EUR`, `GBP`, `CAD`, `AUD`, `NZD`, `JPY`, `CHF`, `ZAR`, `BRL`, `INR`, `MXN`, `RUB`, `CNY`, `KRW`) plus custom registered `currency_code`s when separated from a numeric/spellout quantity by horizontal ASCII or Unicode whitespace (`USD 100`, `EUR 50.25`, `INR 5,000`, `GBP -250`, `USD 1.5 million`, `USD one hundred`, `USD 100 to 200`, `USD 100 ± 5`, `USD 100/kg`, `USD\u{00A0}100`), while preventing adjacent-quantity prefix consumption (`USD 100 EUR 50`) and preserving identifier-boundary safety (`USD100`, `usd 100`, `MYUSD 100`).

### Fixed (Stage 18.1 — False-Negative & Span Hardening)
- Preserved scientific `am`/`pm` length units (`"The wavelength is 5 am."` -> `attometre`), electrical lowercase `" at"` (`"The coil has 5 at magnetomotive force."` -> `ampere-turn`), and duration-noun 2-digit seconds (`"the 60s interval"` -> `second`), while suppressing both hour and minute components of `"10:30 AM"`.

### Fixed (Stage 18 — Informal Text & False-Positive Hardening)
- Extended `is_clock_time_expression` in `src/postprocess.rs` to filter uppercase `AM`/`PM`, dotted `a.m.`/`p.m.`/`A.M.`/`P.M.`, and colon-prefixed `10:30 AM` clock-time expressions (`"10 AM"`, `"6 p.m."`, `"11 A.M."`, `"Meet me at 10 AM."`, `"10:30 AM"`) while preserving legitimate `"150 am"` (`attometre`) and `"6 p."` (`penny`).
- Extended decade filtering (`is_two_digit_decade`) in `src/postprocess.rs` for 2-digit decades/ages preceded by apostrophes or context cues (`"In the 60s it was popular."` -> `60.0 dimensionless`), while preserving standalone `"60s"` (`60.0 second`).
- Generalized `"a time"` (`count`) idiomatic suppression (`"There was a time when it took 5 minutes."` -> `5.0 minute`) while preserving `"3 counts"` and `"one time"`.
- Generalized trailing lowercase `" at"` (`ampere-turn`) prose pruning (`"nine at halftime"` -> `9.0 dimensionless`) while preserving `"5 at."`, `"5 at"` at EOF, and `"5 At magnetomotive force"`.
- Added dotted initialism pruning in `src/postprocess.rs` (`"21 U.S.C."`, `"500 B.C."`, `"1066 A.D."` -> `dimensionless`) while preserving `"21 U"` (`atomic mass unit`) and `"26 y.o."`.

## [0.2.0] - 2026-12-10

All three distributions (`quantulum-rs` core, `quantulum-potion` neural backend, and `quantulum-rs` PyPI Python bindings) are synchronized at `0.2.0`.

### Changed (Breaking / Semver)
- **`QuantulumError`**: Added two variants (`UnknownPreferredUnit { unit: String }` and `InvalidUnitPreference { reason: &'static str }`). Because `QuantulumError` does not carry `#[non_exhaustive]`, downstream exhaustive `match` statements without a wildcard `_ => ...` arm will require updating.
- **`MeasurementCandidate`**: Added `pub source_metadata: Option<SourceMetadata>`. Downstream code constructing `MeasurementCandidate` via struct literals must set `source_metadata: None`.
- *(Preserved)*: `Quantity` struct fields, struct-literal construction, `PartialEq`/`Eq`, legacy JSON serialization/deserialization, and the `Disambiguator` trait are unchanged from `0.1.0`.

### Added (Stage 14)
- Implemented **GH #151** via opt-in `UnitPreferences` and `UnitPreferenceLimits` on `QuantulumParserBuilder` / `HeuristicDisambiguator` (and `unit_preferences` / `unit_preference_limits` on Python `QuantulumParser`), validated against the active `Registry` (`UnknownPreferredUnit`, `InvalidUnitPreference`, `ResourceLimitExceeded`) and applied as tie-breaking/fallback guidance after contextual evidence (`tests/stage14_unit_preferences_tests.rs`, `python/tests/test_quantulum_rs.py`, `crates/quantulum-potion/tests/potion_tests.rs`).
- Added `"length"` domain cues (`length`, `long`, `wide`, `width`, `tall`, `height`, `distance`, `depth`) to `HeuristicDisambiguator`.

### Added (Stage 13)
- Implemented **GH #175** via opt-in `strict_compound_delimiters(bool)` on `QuantulumParserBuilder` (and `strict_compound_delimiters=False` on Python `QuantulumParser`), disabling implicit `""` unit concatenation (`1 PayPal`, `1 pplga`, `a gin`) while preserving compact atomic units (`10km`, `100kWh`, `20°C`), explicit compound operators (`*`, `/`, `per`, `·`, `x`, whitespace, parenthesized denominators), `SourceMetadata`, and unchanged default parsing behavior (`tests/stage13_strict_compound_tests.rs`, `python/tests/test_quantulum_rs.py`).

### Added (Stage 12 & 12.1)
- Implemented **GH #231** with zero breaking changes to `Quantity` (preserving its 6 public fields, struct-literal construction, `PartialEq`, and `to_json`/`from_json`): added opt-in single-pass `parse_with_metadata`, `QuantulumParser::{parse_many, parse_with_metadata, parse_many_with_metadata}`, `AnnotatedQuantity`, and `SourceMetadata` (`raw_unit`, `numeric_surface`, `numeric_span`, `unit_span`, non-contiguous component spans, `unit_inherited`, `unit_synthetic`) in Rust and Python (`parse_with_metadata`, `parse_many_with_metadata`, `SourceMetadata`, `include_source_metadata=True`).
- Made metadata collection strictly opt-in (`collect_metadata: bool`) with zero `Vec`/string duplication for single contiguous components, eliminating metadata allocation overhead from ordinary `parse` and `parse_many`.
- Fixed `unit_span` end tracking for parenthesized denominators (`0.25 W/(m*k)`), non-contiguous prefix+suffix currencies (`$5/kg`), magnitude suffix stripping (`$3T`, `5k miles`), coordinated unit inheritance (`10 and 20 kg`), synthetic `"absolute "` units, pruned trailing prepositions (`5 m in London`), and `BETWEEN_TAIL_RE` overlap with intervening quantities (`between a r 1 and 2 million dollars`), with regression, allocation, fuzz, and downstream compatibility suites in `tests/stage12_source_metadata_tests.rs`, `tests/stage12_allocation_probe.rs`, and `python/tests/test_quantulum_rs.py`.

### Fixed & Audited (Stage 11)
- Corrected Stage 10 audit classifications in `UPSTREAM_ISSUE_AUDIT.md` (`#151` -> `FEATURE_REQUEST`, `#163` -> `NOT_REPRODUCIBLE`, `#3` -> `FEATURE_REQUEST`), rebuilt upstream `HEAD` (`b75b307`) with `common-words.json`, documented `#183` (`82f16e9`) & PR `#213` findings, and verified `quantulum-potion` with live ONNX Runtime.
- Fixed **GH #8** (`1 to 2 million dollars`, `$1 to $2 million`, `between 1 and 2 million dollars`, `1–2 billion dollars` range magnitude propagation), **GH #6** (`0.25 W/(m*k)`, `10 W/(m K)`, `5 kg/(m*s^2)` bounded parenthesized denominators), **GH #126** (`2in-100in`, `2 in - 100 in`, `2 inches to 100 inches`, `10 kg–20 kg` repeated-unit ranges), and **GH #135** (`Once upon a time` context-sensitive suppression) with regression tests in `tests/defect_correction_tests.rs` and `python/tests/test_quantulum_rs.py`.
- Updated crate-level documentation in `src/lib.rs` to remove the obsolete Stage 1 introductory note.

### Fixed (Neural Crate `quantulum-potion`)
- Synchronized `quantulum-potion` to `0.2.0` (incorporating the `0.1.1` `ort = "=2.0.0-rc.10"` pin to prevent downstream Cargo resolution from selecting incompatible ONNX Runtime release candidates, `ORT_DYLIB_PATH` documentation for ONNX Runtime `1.22.x` / `1.32.x`, and fresh downstream dependency-resolution checks).

## [0.1.0] - 2026-12-09

### Audited & Hardened (Stage 10)
- Completed independent source, FFI, packaging, and benchmark audit across core `quantulum-rs`, `crates/quantulum-potion`, and `python/`.
- Optimized `parse_many` / `QuantulumParser.parse_many` in `python/src/lib.rs` with a contiguous `String` arena (`132.22 ms -> 74.31 ms` on `10,000` texts), and corrected `BENCHMARKS.md` warm `simple` Python speedup (`87.02x`).
- Added `.gitattributes`, `fuzz/corpus/` ignore rule + curated `fuzz/seeds/` (12 targets), `CONTRIBUTING.md`, `RELEASE.md`, GitHub issue/PR templates, `.github/dependabot.yml`, and SHA-pinned GitHub Actions workflows (`ci.yml`, `neural.yml`, `python.yml`, `security.yml`, `fuzz.yml`, `mutants.yml`, `coverage-bench.yml`, `release.yml`).

### Added & Verified (Stage 9)
- Added isolated PyO3 (`0.30.1`, `abi3-py310`, `#![forbid(unsafe_code)]`) + Maturin Python binding crate under `python/` (`quantulum-rs-py`, Python import `quantulum_rs`) exposing `parse`, `parse_many`, `inline_parse*`, `QuantulumParser`, `Dimension`, `Entity`, `Unit`, `Quantity`, `RegistryLimits`, `CommonWordsLimits`, `ContextDatasetLimits`, `quantulum_rs.parser`, PEP 484 stubs (`__init__.pyi`), and `py.typed`.
- Verified GIL-free parsing (`py.detach`), `ThreadPoolExecutor(8)` concurrency (`40,406 texts/s`), Python `3.10.0` & `3.13.14` wheel compatibility, `twine check --strict` on wheel + sdist, `7/7` pytest differential & regression tests, and `cargo audit` / `cargo deny check` (`0` vulnerabilities).

### Added & Fixed (Stage 8)
- Closed 6/10 remaining `quantities.json` parser gaps (`six weeks'` trailing genitive span in `src/measurement.rs`, `four times per week` leading operator restriction in `src/unit_scanner.rs`, `8x2^10 bits`, `10 000 dollars`, `a ⅓ cup`, and `three million, two hundred & forty` in `src/numbers.rs`), with regression tests in `tests/defect_correction_tests.rs`.
- Added isolated optional neural disambiguation crate `crates/quantulum-potion` (`PotionDisambiguator`, `ort 2.0.0-rc.10` `load-dynamic` + `tokenizers 0.21.4`) implementing `quantulum_rs::Disambiguator` with Unicode char-to-byte span alignment, bounded artifact loading, finite-logit validation, and configurable fallback policy (`10.02x` faster than Python `PotionBackend`, `100%` entity accuracy on `eval_corpus.json` and `98.99%` unit accuracy on `holdout_eval_corpus.json`).

### Added & Optimized (Stage 7)
- Closed Stage 6.1 A1 (`" a "` division operator kept lowercase-only in `src/unit_scanner.rs` so `"17.0 A at startup."` parses as `17.0 A`), A2 (`capacitance`/`temperature`/electrical domain cues in `src/disambiguate.rs`), `($42.5M)` post-Rule-9 accounting currency sign, `10..12 am/pm` time filter, and `'_'` identifier boundary (`x86_64`).
- Replaced linear unit-key scanning and tail lowercasing in `src/unit_scanner.rs` with a zero-allocation lowercase-char Trie (`21.6x` speedup on 31 KB documents), added `CharIndex` + `160`-char bounded `BETWEEN_TAIL_RE` lookback in `src/postprocess.rs`, and incremental char counting in `src/numbers.rs`.
- Added Criterion benchmark suite (`benches/parser_bench.rs`), release scaling/eval harnesses (`examples/bench_scale.rs`, `examples/batch_eval.rs`), Python comparison scripts (`scripts/bench_python.py`, `scripts/benchmark_compare.py`, `scripts/eval_compare.py`), Stage 7 regression & final unseen holdout corpora (`holdout_eval_corpus.json`, `final_holdout_corpus.json`), and Stage 7 coverage/mutation tests (`tests/stage7_coverage_tests.rs`).
- Added isolated `fuzz/` workspace with 12 `cargo-fuzz` targets (`1,518,358` cumulative runs, `0` crashes/timeouts), `deny.toml`, [BENCHMARKS.md](BENCHMARKS.md), and [SECURITY.md](SECURITY.md); completed `cargo-mutants` across all 7 priority modules (`1,186` unique mutants, `75.30%` viable caught) and `cargo-llvm-cov` (`93.11%` lines, `94.10%` functions).

### Fixed & Added (Stage 6.1)
- Fixed confirmed upstream `0.11.0` post-processing defect A1 (`"450 km/h at altitude..."` no longer absorbs `"at"` as `ampere-turn`, while preserving `"The coil has 5 at."` and `"5 At magnetomotive force"`).
- Fixed confirmed upstream `0.11.0` defect A2 (`"5 pm in Chennai"` is filtered as a time expression after `"in"` pruning, matching `"5 pm"`).
- Fixed confirmed upstream `0.11.0` limitation A3 (`Wh`, `MWh`, `watt hours` resolve to entity `"energy"` via one-step derived-entity dimension cancellation, while keeping `5 Wh/m²` distinct from `energy` and `irradiance`).
- Added Stage 6.1 regression tests in `tests/defect_correction_tests.rs`, updated `tests/eval_corpus_tests.rs` metrics on frozen `eval_corpus.json`, and added a 390-case / 500-quantity expanded evaluation suite (`tests/fixtures/expanded_eval_corpus.json`, `tests/expanded_eval_tests.rs`).

### Added (Stage 6)
- Added `src/speak.rs` (`number_to_words_en`, `Unit::to_spoken`, `Quantity::to_spoken`) with clean-room English numeric, currency, and derived-unit spoken expansion.
- Added `inline_parse`, `inline_parse_and_replace`, and `inline_parse_and_expand` on `QuantulumParser` and top-level `quantulum_rs`.
- Added [COMPATIBILITY_REPORT.md](COMPATIBILITY_REPORT.md), frozen 10-domain `eval_corpus.json`, `stage6_baseline.json`, and Stage 6 spoken/inline/eval/reliability test suites.

### Added (Stage 5)
- Hardened `midpoint_and_halfwidth` against `f64` overflow on extreme finite ranges (`1e308 to 1.5e308`) and added `CommonWordsLimits`.
- Added `src/disambiguate.rs` (`HeuristicDisambiguator`, `ContextDataset`, `ContextDatasetLimits`, `DocumentTokens` `±48`-token window) with deterministic alphabetical tie-breaking.
- Added `src/parser.rs` (`QuantulumParser`, `QuantulumParserBuilder`, `quantulum_rs::parse`) completing the end-to-end native Rust parsing pipeline.

### Added (Stage 4)
- Added `src/postprocess.rs` (`CommonWords`, `postprocess_measurements`, `reconcile_consecutive_quantities`, `parse_candidates`) implementing deterministic `en_US` `build_quantity` filters and `handle_consecutive_quantities` range/coordination reconciliation.
- Added Stage 4 differential fixtures (`tests/fixtures/postprocess_baseline.json`), `postprocess_parity_tests.rs`, and `stage4_reliability_tests.rs`.

### Added (Stage 3)
- Hardened Stage 2 `numbers.rs` regex loops (`captures_iter`), aggregate prefix-unit `RegistryLimits` checks, and multi-stage `OffsetMap::compose` tests.
- Added `src/unit_scanner.rs` (`UnitScanner`, `ScannedUnitExpr`, `ScannedUnitPart`) with deterministic `(Reverse(char_len), key)` ordering, checkpointed `(?!\w)` rollback, and compound operator consistency (fixing `GH #212` and `Audit-03`).
- Added `src/measurement.rs` (`MeasurementCandidate`, `Disambiguator` trait, `canonicalize_dimensions`, `reconcile_unit_from_dimensions`, `get_entity_candidates_from_dimensions`, `extract_measurements`).
- Added Stage 3 differential fixtures (`tests/fixtures/unit_baseline.json`) and reliability/cross-process determinism tests.

### Added (Stage 2)
- Added `Registry::shared_en_us()` (`LazyLock<Arc<Registry>>`), iterative dimension cycle detection (`QuantulumError::CyclicDimension`, `DimensionDepthExceeded`), and `RegistryLimits` for external layers.
- Added `src/normalize.rs` (`clean_text`, O(n) `OffsetMap`, `OffsetMapBuilder`) supporting 1-to-many, many-to-1, and deletion span mappings.
- Added `src/numbers.rs` (`extract_spellout_values`, `substitute_values`, `extract_numeric_candidates`) using `regex` (linear-time DFA) and `ExactOrFloat` rational spellout accumulation.
- Fixed confirmed upstream defects `Audit-01`, `Audit-02`, `GH #87`, and `GH #40` with regression tests.

### Added (Stage 1)
- Initialized `quantulum-rs` (`quantulum_rs`) crate on Rust Edition 2024 with MSRV `1.85.0` and `#![forbid(unsafe_code)]`.
- Implemented core data model: `Quantity`, `Unit`, `Entity`, `Dimension`.
- Implemented immutable, thread-safe `Registry` and `RegistryBuilder` for `en_US` with SI/IEC prefix expansion, exact/case-insensitive symbol and surface lookups, currency prefix indexing, dimension indexing, and malformed-definition validation.
- Implemented JSON serialization matching upstream simplified and nested formats, plus Unicode code-point <-> UTF-8 byte half-open span conversion utilities.
- Added reproducible Python `quantulum3 0.11.0` compatibility fixtures and verification tests.
