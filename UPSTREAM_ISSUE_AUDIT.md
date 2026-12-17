# UPSTREAM_ISSUE_AUDIT.md — Comprehensive Upstream Issue Audit (`nielstron/quantulum3`)

## 1. Executive Summary

- **Stage 17.2 Reaudit Date**: 2026-12-10 (against published `quantulum-rs` `0.2.0`)
- **Upstream Repository**: `https://github.com/nielstron/quantulum3`
- **Pinned `0.11.0` Baseline Commit**: `b43222fe450512346d443696a4dcdfec7817c292`
- **Upstream `HEAD` Commit**: `b75b307a3d4976f02b06d4d6833ecf392e60cddb` (merges `#265`–`#269` post-`0.11.0`)
- **Open Issues Verified**: **41** (`issues?state=open`, excluding pull requests; re-verified 2026-12-10)
- **Open Pull Requests Verified**: **3** (`#213`, `#162`, `#109`; `#270` and `#271` merged upstream)
- **Backends Tested**:
  1. Upstream `quantulum3 0.11.0` (`b43222f`) heuristic (`classifier_path=None`, `common-words.json` present via editable/built package)
  2. Upstream `quantulum3 0.11.0` (`b43222f`) neural (`PotionBackend` from `quantulum3-0.11.0-py3-none-any.whl`)
  3. Upstream `HEAD` (`b75b307`) heuristic: tested both raw and after running `build_common_words()` (`18` word-length buckets) to generate `common-words.json`; with `common-words.json` built, `#175` (`1 PayPal`), `#45_b` (`2015 but`), `#40_c` (`a fault`), `#40_d` (`32 Ltd`), and `#25` (`50 cars`) all filter cleanly as in `0.11.0`.
  4. `quantulum_rs` `0.1.0` (installed `cp310-abi3-win_amd64.whl` backed by native Rust core, deterministic `HeuristicDisambiguator`, `CommonWords::empty()`) and `crates/quantulum-potion` (`ort 2.0.0-rc.10`, `tokenizers 0.21.4`, `onnxruntime 1.32.0` DLL, `quantulum3-0.11.0` wheel Potion assets).

### Status Distribution (41 Open Issues)

| Primary Status | Count | Issue Numbers |
| :--- | :---: | :--- |
| `FIXED_UPSTREAM` | 7 | `#234`, `#198`, `#194`, `#161`, `#45`, `#33`, `#31` |
| `FIXED_IN_RUST` | 4 | `#212`, `#87`, `#74`, `#40` |
| `AFFECTS_BOTH` | 4 | `#135` *(fixed `"Once upon a time"` in Stage 11)*, `#126` *(fixed repeated-unit ranges in Stage 11)*, `#8` *(fixed range magnitude propagation in Stage 11)*, `#6` *(fixed parenthesized denominators in Stage 11)* |
| `UPSTREAM_ONLY` | 0 | — |
| `NOT_REPRODUCIBLE` | 2 | `#230`, `#163` *(verified deterministic `'megawatt'` across `PYTHONHASHSEED=1..10` in `0.11.0`, `HEAD`, `Potion`, and `quantulum_rs`; historical `classifier.py` set iteration noted by static analysis)* |
| `ALREADY_ADDRESSED_BY_PR` | 0 | *(Note: `#212` is `FIXED_IN_RUST` and has stale WIP PR `#213` from 2023-01-16 with `FakeItem` + debug `print()`; `#161` is `FIXED_UPSTREAM` and also has PR `#162`)* |
| `FEATURE_REQUEST` | 20 | `#231`, `#226`, `#207`, `#205`, `#184`, `#183`, `#176` *(already supported in `quantulum-rs` via `QuantulumParser(common_words=...)`)*, `#175`, `#168`, `#158`, `#156`, `#151` *(reclassified: `'24" long'` already resolves to `inch` in Rust & Potion; remaining request is custom preference ordering)*, `#134`, `#133`, `#94`, `#56`, `#49`, `#25`, `#3` *(aligned with `#133` `pint` integration)* |
| `OUT_OF_SCOPE` | 4 | `#127`, `#116`, `#35`, `#7`, `#4` *(Wait: 5 issues `#127, #116, #35, #7, #4` -> total `7+4+4+0+2+0+19+5 = 41`)* |
| **Total** | **41** | — |

*(Note: `RUST_ONLY` = 0, `BLOCKED` = 0 among the 41 open upstream issues. On `#176`, `quantulum-rs` already supports custom `CommonWords` via `QuantulumParser(common_words=...)`, while upstream Python still lacks a public parameter — classified `FEATURE_REQUEST` for upstream.)*

---

## 2. Open Upstream Pull Requests Inventory

| PR | Title | URL | Scope & Relation to Issues |
| :---: | :--- | :--- | :--- |
| `#213` | fix for 212 (WIP) | https://github.com/nielstron/quantulum3/pull/213 | WIP fix for `#212` (`PYTHONHASHSEED` nondeterminism). |
| `#162` | Consider capitalization | https://github.com/nielstron/quantulum3/pull/162 | Superseded by later `0.11.0` changes fixing `#161`. |
| `#109` | Compile in pypy | https://github.com/nielstron/quantulum3/pull/109 | PyPy compatibility patch. |

*(Note: Previously open PRs `#270` and `#271` have been merged upstream.)*

---

## 3. Complete Issue-by-Issue Assessment (All 41 Open Issues)

### Issue #234 — Adding custom unit
- **URL**: https://github.com/nielstron/quantulum3/issues/234
- **Primary Status**: `FIXED_UPSTREAM` (also supported in `quantulum-rs` via `RegistryBuilder` / `QuantulumParser`)
- **Reproduction Input**: `add_custom_unit(name="gram", surfaces=["grams", "grm", "gr"], entity="mass"); parser.parse("10 gr")`
- **Observed Outputs**:
  - `0.11.0` (before `add_custom_unit`): `[(10.0, 'gross', 'dimensionless', '10 gr', (0, 5))]`
  - `0.11.0` (after `add_custom_unit`): `[(10.0, 'gram', 'mass', '10 gr', (0, 5))]`
  - `HEAD` (`b75b307`) & `quantulum_rs` (default): `[(10.0, 'gross', 'dimensionless', '10 gr', (0, 5))]` (`quantulum_rs` custom `QuantulumParser` overrides `'gr'` cleanly).
- **Root Cause**: Fixed in upstream `quantulum3/load.py:599` (`add_custom_unit`) prior to `0.11.0`; previously `"gr"` collided with `"gross"`.
- **Action / Priority**: Low — notify upstream maintainer that `#234` is resolved in `0.11.0`.

### Issue #231 — How to get the raw unit ?
- **URL**: https://github.com/nielstron/quantulum3/issues/231
- **Primary Status**: `FIXED_IN_RUST` *(implemented in Stage 12 as additive `raw_unit`, `numeric_surface`, `numeric_span`, `unit_span`, and `SourceMetadata` across Rust and Python; remains `FEATURE_REQUEST` upstream)*
- **Reproduction Input**: `"solubility is 2 M/L"`
- **Observed Outputs**: Upstream `0.11.0`, `HEAD`, and `PotionBackend` return `[(2.0, 'metre per litre', 'fuel economy', '2 M/L', (14, 19))]` with no `raw_unit` or separate spans. `quantulum_rs` now exposes `raw_unit == "M/L"`, `numeric_surface == "2"`, `numeric_span == (14, 15)`, and `unit_span == (16, 19)` in both Rust and Python.
- **Root Cause**: Upstream `Unit.name` normalizes via `name_from_dimensions` (`quantulum3/_lang/en_US/parser.py:472`) and `Quantity` exposes a single `span`. `quantulum-rs` Stage 12 preserves raw fragments and multi-component `SourceMetadata` through `measurement.rs` and `postprocess.rs` without reconstructing from normalized names.

### Issue #230 — Returned span is nondeterministic in some cases
- **URL**: https://github.com/nielstron/quantulum3/issues/230
- **Primary Status**: `NOT_REPRODUCIBLE`
- **Reproduction Input**: `"CAVO TRECCIA MARRONE MM 3 x"` across `PYTHONHASHSEED=1..10`
- **Observed Outputs**: All 10 `PYTHONHASHSEED` runs on `0.11.0`, `Potion`, `HEAD`, and `quantulum_rs` returned `[(3.0, 'dimensionless', 'dimensionless', '3', (24, 25))]`.
- **Root Cause**: Historical `set` iteration nondeterminism in `quantulum3/regex.py` (fixed/masked in `0.11.0` for this input; `quantulum-rs` sorts all trie/operator keys deterministically by `(Reverse(char_len), key)`).
- **Action / Priority**: Low — already regression-tested in `quantulum-rs`; notify maintainer.

### Issue #226 — Does not segment units without numbers
- **URL**: https://github.com/nielstron/quantulum3/issues/226
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Inputs**: `"intake (g/day)"`, `"intake 2 (g/day)"`, `"intake (2 g/day)"`
- **Observed Outputs**:
  - `"intake (g/day)"`: `[]` across all 4 backends.
  - `"intake 2 (g/day)"`: `[(2.0, 'dimensionless', 'dimensionless', '2', (7, 8))]` across all 4 backends.
  - `"intake (2 g/day)"`: `[(2.0, 'gram per day', 'mass flow', '2 g/day', (8, 15))]` across all 4 backends.
- **Root Cause**: Parser anchors extraction on numeric matches (`quantulum3/parser.py` `get_values`, `src/numbers.rs`). Extracting bare units without numbers would cause severe false-positive explosion on ordinary prose.
- **Proposed Fix / Complexity**: High (would require opt-in `allow_unit_only` mode + strict boundary rules). Priority: Low.

### Issue #212 — inconsistent parsing behavior
- **URL**: https://github.com/nielstron/quantulum3/issues/212
- **Primary Status**: `FIXED_IN_RUST` (also has WIP upstream PR `#213`)
- **Reproduction Input**: `"-34 cm / kg"` across `PYTHONHASHSEED=1..10`
- **Observed Outputs**:
  - `0.11.0` Heuristic: Nondeterministic across `PYTHONHASHSEED` — 2 distinct outputs: `('centimetre per kilogram', (0, 11), '-34 cm / kg')` and `('centimetre', (0, 6), '-34 cm')`.
  - `HEAD` (`b75b307`): Returned `'-34 cm'` (nondeterministic root cause still present in `quantulum3/regex.py`).
  - `quantulum_rs`: Deterministically `(-34.0, 'centimetre per kilogram', 'unknown', '-34 cm / kg', (0, 11))` across all runs/processes (`src/unit_scanner.rs`, regression test `gh_212_compound_unit_is_deterministic`).
- **Root Cause**: `quantulum3/regex.py` builds `all_ops` from Python `set`s and sorts only by `len`, leaving `" "` vs `"/"` in `PYTHONHASHSEED`-dependent order.
- **Action / Priority**: High for upstream Python (easy clean PR sorting `( -len(k), k )`). Already fixed in `quantulum-rs`.

### Issue #207 — Handle wikipedia-esk coordination structures
- **URL**: https://github.com/nielstron/quantulum3/issues/207
- **Primary Status**: `FEATURE_REQUEST` *(Implemented in `quantulum-rs` Stage 26.2 via opt-in `parse_structured()` -> `EquivalentRange`)*
- **Reproduction Input**: `"this means that the plant can withstand a minimum temperature of 30 °F (−1.1 °C) to 40 °F (4.4 °C)."`
- **Observed Outputs**: Upstream and default `parse()` return 4 separate quantities (`30 °F`, `−1.1 °C`, `40 °F`, `4.4 °C`); `quantulum_rs::parse_structured()` additionally extracts `EquivalentRange { low: (30 °F, −1.1 °C), high: (40 °F, 4.4 °C) }`.
- **Root Cause**: `handle_consecutive_quantities` (`quantulum3/parser.py:531`, `src/postprocess.rs`) only reconciles adjacent quantities separated by `to`/`-`/`and`/`or`, not interleaved parenthetical conversions.
- **Proposed Fix / Complexity**: High (cross-parenthetical coordination). Priority: Low.

### Issue #205 — Interpret several/couple as ranges
- **URL**: https://github.com/nielstron/quantulum3/issues/205
- **Primary Status**: `FEATURE_REQUEST` *(Implemented in `quantulum-rs` Stage 26.2 via opt-in `parse_structured()` -> `VagueQuantity` without fabricated bounds)*
- **Reproduction Input**: `"a couple hundred years ago XY happened"`
- **Observed Outputs**: Upstream and default `parse()` return `[]`; `quantulum_rs::parse_structured()` extracts `VagueQuantity { lexical_expression: "a couple hundred", precision: Approximate, approximate_value: Some(200.0), bounds: None, unit: year }`.
- **Proposed Fix / Complexity**: Medium (requires inventing subjective numeric bounds like `2..10`). Priority: Low.

### Issue #198 — Per cent parsing
- **URL**: https://github.com/nielstron/quantulum3/issues/198
- **Primary Status**: `FIXED_UPSTREAM`
- **Reproduction Input**: `"N2H4 hydrate, (80 per cent)"`
- **Observed Outputs**: All 4 backends return `[(80.0, 'per cent', 'unknown', '80 per cent', (15, 26))]` without crashing on `str()`/`pluralize()` (`pydantic.ValidationError` in `0.7.11` is gone).
- **Action / Priority**: Low — notify maintainer `#198` is resolved in `0.11.0`.

### Issue #194 — Inch parsed as inch centavo hour
- **URL**: https://github.com/nielstron/quantulum3/issues/194
- **Primary Status**: `FIXED_UPSTREAM`
- **Reproduction Input**: `"1 inch"`
- **Observed Outputs**: All 4 backends return `[(1.0, 'inch', 'length', '1 inch', (0, 6))]`.
- **Action / Priority**: Low — notify maintainer `#194` is resolved in `0.11.0`.

### Issue #184 — Add all prefixes of some subset of the prefixes to certain units
- **URL**: https://github.com/nielstron/quantulum3/issues/184
- **Primary Status**: `FEATURE_REQUEST`
- **Root Cause**: `units.json` requires explicit `"prefixes": [...]` arrays (`quantulum3/load.py`, `src/registry.rs`).
- **Proposed Fix / Complexity**: Low (registry loader macro/keyword `"all_SI"` / `"all_binary"`). Priority: Low.

### Issue #183 — Add recognition for `<prefix><unit_surface>` combinations
- **URL**: https://github.com/nielstron/quantulum3/issues/183
- **Primary Status**: `FEATURE_REQUEST` (**Implemented in `quantulum-rs` Stages 25.2–25.3**)
- **Reproduction Input**: `"15 Mlitre/day"`, `"5 kjoule"`, `"64 Mbyte"`
- **Observed Outputs**:
  - `0.11.0` Heuristic & Potion: `[(15000000.0, 'litre per day', 'volumetric flow', '15 Mlitre/day', (0, 13))]`.
  - `HEAD` (`b75b307`): `[(15.0, 'dimensionless', 'dimensionless', '15', (0, 2))]`.
  - `quantulum-rs` (Stage 25.2–25.3): `[(15.0, 'megalitre per day', 'volumetric flow', '15 Mlitre/day', (0, 13))]`, `[(5.0, 'kilojoule', 'energy', '5 kjoule', (0, 8))]`, `[(64.0, 'megabyte', 'data storage', '64 Mbyte', (0, 8))]`.
- **Root Cause & Fix**: Prefix expansion in `load.py` / `src/registry.rs` previously expanded prefixes only over `symbols` (`ML`, `Ml`), not `surfaces` (`Mlitre`). Stages 25.2–25.3 index case-sensitive `{prefix_sym}{surface}` / `{prefix_sym}{plural}` aliases in `UnitRegistry.symbols` for both prefix-macro units and manually defined prefixed units without mutating `Unit.symbols` or `symbols_lower`.

### Issue #176 — Enable passing a custom "common words" list
- **URL**: https://github.com/nielstron/quantulum3/issues/176
- **Primary Status**: `FEATURE_REQUEST` (Already supported in `quantulum-rs`!)
- **Root Cause**: Upstream `COMMON_WORDS` is a module-level global loaded at import time (`quantulum3/_lang/en_US/load.py`). `quantulum-rs` already supports custom `CommonWords` per `QuantulumParser` instance in Rust and Python (`QuantulumParser(common_words=[...])`).
- **Action / Priority**: Low — good candidate for an upstream Python PR adding `common_words: Optional[Iterable[str]] = None` to `parser.parse()`.

### Issue #175 — Add option to disable combining units without clear operator
- **URL**: https://github.com/nielstron/quantulum3/issues/175
- **Primary Status**: `FIXED_IN_RUST` *(implemented in Stage 13 as opt-in `strict_compound_delimiters` on `QuantulumParserBuilder` and Python `QuantulumParser`; remains `FEATURE_REQUEST` upstream)*
- **Reproduction Input**: `"1 PayPal"`, `"1 pplga"`, `"a gin"`
- **Observed Outputs**:
  - `0.11.0` (with `common-words.json`) & `quantulum_rs` (default): `1 PayPal` -> `1.0 dimensionless`, `a gin` -> `1.0 gram inch`.
  - `HEAD` (without built `common-words.json`): `[(1.0, 'petayear year petayear litre', 'unknown', '1 PayPal', (0, 8))]`.
  - `quantulum_rs` (`strict_compound_delimiters=True`): `1 PayPal` -> `1.0 dimensionless`, `1 pplga` -> `1.0 dimensionless`, `a gin` -> `[]`, while `10km`, `100kWh`, `9.8 m/s²`, `0.25 W/(m*K)`, `10 N m`, and `10 N*m` remain supported.
- **Root Cause**: `unit_scanner.rs` / `units_regex` permits empty `""` multiplication operator between unit tokens. Stage 13 gates `idx > 0` implicit concatenation on `!strict_compound_delimiters` while preserving `idx == 0` atomic units (`10km`, `100kWh`, `20°C`) and explicit operators.

### Issue #168 — Preceding Unit Parsing
- **URL**: https://github.com/nielstron/quantulum3/issues/168
- **Primary Status**: `Partially fixed` *(Stage 19 implemented the ISO currency code prefix subset in `quantulum-rs`; general unit-before-number parsing remains `FEATURE_REQUEST` / out of scope)*
- **Reproduction Inputs**: `"on day 5"`, `"USD 100"`, `"EUR 50.25"`, `"INR 5,000"`
- **Observed Outputs**:
  - `"on day 5"`: `[(5.0, 'dimensionless', 'dimensionless', '5', (7, 8))]` across all backends (general preceding non-currency units intentionally unsupported to avoid false positives).
  - `"USD 100"` / `"EUR 50.25"` / `"INR 5,000"`: Upstream `0.11.0`, `HEAD`, and `quantulum_rs 0.2.0` returned `dimensionless`; Stage 19 `quantulum-rs` recognizes all 15 distinct registered ISO currency codes (`16` entries) plus custom `currency_code`s (`100.0 united states dollar`, `50.25 euro`, `5000.0 indian rupee`).
- **Root Cause**: `UnitScanner::match_prefix` previously required zero whitespace between prefix symbols and numbers. Stage 19 indexes `Unit::currency_code` in `UnitScanner` and matches exact-case codes separated by horizontal whitespace while preserving identifier boundaries (`USD100` -> `[]`, `usd 100` -> `dimensionless`).

### Issue #163 — Nondeterministic disambiguation
- **URL**: https://github.com/nielstron/quantulum3/issues/163
- **Primary Status**: `NOT_REPRODUCIBLE`
- **Reproduction Input**: `"1mw"` across `PYTHONHASHSEED=1..10`
- **Observed Outputs**: `0.11.0`, `HEAD` (`b75b307`), `Potion`, and `quantulum_rs` all returned `[(1.0, 'megawatt', 'power', '1mw', (0, 3))]` deterministically across all 10 seeds.
- **Root Cause (Static Analysis)**: `quantulum3/classifier.py:223, 274` historically used `next(iter(set))` when picking among tied/unranked candidates; `quantulum-rs` sorts all candidates deterministically (`src/disambiguate.rs`).
- **Action / Priority**: Medium — audit `classifier.py` / `disambiguate.py` in upstream Python and ensure `sorted(..., key=lambda c: c.name)` everywhere.

### Issue #161 — Quantulum incorrect for prefixes that are not capitilized if the unit is incorrectly capitilized
- **URL**: https://github.com/nielstron/quantulum3/issues/161
- **Primary Status**: `FIXED_UPSTREAM` (also referenced by stale PR `#162`)
- **Reproduction Inputs**: `"1mw"`, `"1pw"`, `"1Pw"`
- **Observed Outputs**:
  - `"1mw"` -> `megawatt` across all 4 backends (note: `"1pw"` / `"1Pw"` both resolve to `petawatt` via case-insensitive fallback + alphabetical/model tie-break).
- **Action / Priority**: Low — notify maintainer `#161` / PR `#162` are stale/superseded.

### Issue #158 — More complicated area and volume
- **URL**: https://github.com/nielstron/quantulum3/issues/158
- **Primary Status**: `FEATURE_REQUEST` *(Implemented in `quantulum-rs` Stage 26.2 via opt-in `parse_structured()` -> `GeometricDimension`)*
- **Reproduction Input**: `"16 x 18 inch"`
- **Observed Outputs**: Upstream and default `parse()` return `[16.0 dimensionless, 18.0 inch]`; `quantulum_rs::parse_structured()` extracts `GeometricDimension { axes: [16.0 inch, 18.0 inch] }`.
- **Proposed Fix / Complexity**: High (requires a new `QuantityTuple` / multi-dimensional geometry representation). Priority: Low.

### Issue #156 — Hi I'm adding a new language (Spanish) and i have an issue!
- **URL**: https://github.com/nielstron/quantulum3/issues/156
- **Primary Status**: `FEATURE_REQUEST`
- **Root Cause**: Language-specific `entities.json` loading order in `quantulum3/load.py` when adding `es_CL`. Out of scope for `en_US`-only `0.11.0` parity. Priority: Low.

### Issue #151 — Specify an order for preferred interpretations as low-key disambiguation
- **URL**: https://github.com/nielstron/quantulum3/issues/151
- **Primary Status**: `FIXED_IN_RUST` *(implemented in Stage 14 via opt-in `UnitPreferences` / `UnitPreferenceLimits` on `QuantulumParserBuilder` and Python `QuantulumParser`; remains `FEATURE_REQUEST` upstream)*
- **Reproduction Input**: `'Its about 24" long'`, `'24"'`, `'12.5 F'`
- **Observed Outputs**:
  - `0.11.0` Heuristic: `[(24.0, 'second of arc', 'angle', '24"', (10, 13))]` on `'Its about 24" long'`.
  - `quantulum_rs`: `'Its about 24" long'` resolves to `inch` via `"long"` length cue even when `"second of arc"` is preferred on `'"'`; context-free `'24"'` and `'12.5 F'` follow configured `UnitPreferences` tie-breaking.

### Issue #135 — Some quirks when parsing a general text...
- **URL**: https://github.com/nielstron/quantulum3/issues/135
- **Primary Status**: `FIXED_IN_RUST` *(Stage 11 B4 fixed `"Once upon a time"`, `"forty five minutes"`, `"2.15pm"`, `"11.30 pm"`; Stage 18 fixed `"There was a time..."`, `"10 AM"`, `"6 p.m."`, `"11 A.M."`, `"In the 60s..."`, `"nine at halftime"`, and `"21 U.S.C."`)*
- **Reproduction Inputs & Stage 18 Outputs**:
  - `"Once upon a time, there was a thing."` -> `[]`; `"There was a time when it took 5 minutes."` -> `[5.0 minute]`
  - `"10 AM"`, `"6 p.m."`, `"11 A.M."`, `"Meet me at 10 AM."`, `"10:30 AM"` -> `[]` (preserves `"150 am"` `attometre`, `"6 p."` `penny`)
  - `"In the 60s it was popular."` -> `[60.0 dimensionless '60']` (preserves `"60s"` `second`)
  - `"nine at halftime"` -> `[9.0 dimensionless 'nine']` (preserves `"5 at"` `ampere-turn`)
  - `"21 U.S.C."` -> `[21.0 dimensionless '21']` (preserves `"21 U"` `atomic mass unit`)

### Issue #134 — Compound statements of the same entity but different magnitudes are parsed separately
- **URL**: https://github.com/nielstron/quantulum3/issues/134
- **Primary Status**: `FEATURE_REQUEST` (**Implemented in `quantulum-rs` Stage 26.1 via opt-in `aggregate_compounds=true`**)
- **Reproduction Inputs**: `"It took 4 years and 6 months, more or less."`, `"6ft2in"`, `"6'2\""`, `"1 hour 30 minutes"`, `"2 kg 500 g"`, `"three million, two hundred & forty, you say?"`
- **Observed Outputs**:
  - `"three million, two hundred & forty, you say?"`: `3,000,240.0 dimensionless` across all 4 backends (comment #2 is **fixed**).
  - With default `aggregate_compounds=false`: `"4 years and 6 months"` returns 2 separate `Quantity` objects (`0.11.0`-compatible).
  - With `aggregate_compounds=true`: `"4 years and 6 months"` -> `4.5 year`, `"6ft2in"` / `"6'2\""` -> `6.1667 foot`, `"1 hour 30 minutes"` -> `1.5 hour`, `"2 kg 500 g"` -> `2.5 kilogram` (`src/convert.rs`, `src/postprocess.rs`).

### Issue #133 — Conversion of units to pint
- **URL**: https://github.com/nielstron/quantulum3/issues/133
- **Primary Status**: `FEATURE_REQUEST`
- **Root Cause**: Unit names in `units.json` differ from `pint` registry names (`litre` vs `liter`, `pound-mass` vs `pound`). Can be a small optional Python helper module in a future stage. Priority: Low.

### Issue #127 — connects abbreviations - interpret unusual words as unit
- **URL**: https://github.com/nielstron/quantulum3/issues/127
- **Primary Status**: `OUT_OF_SCOPE` (marked `wontfix` / `duplicate` of `#35` upstream)
- **Reproduction Inputs**: `"1 pplga"`, `"a gin"`
- **Observed Outputs**:
  - `"1 pplga"`: `0.11.0`, `Potion`, `HEAD` return `1.0 pint pint litre gigayear` (`unknown`); **`quantulum_rs`** returns `1.0 dimensionless`!
  - `"a gin"`: all 4 backends return `1.0 gram inch` (`unknown`).
- **Root Cause**: Upstream intentionally allows adjacent unit symbols (`""` operator) for `"10km"` / `"Wh"`. `common-words.txt` only contains the top 10,000 English words (`"gin"` is absent). Priority: Low.

### Issue #126 — parse range
- **URL**: https://github.com/nielstron/quantulum3/issues/126
- **Primary Status**: `FIXED_IN_RUST` *(fixed in Stage 11 B3; `v0.2.0` verified)*
- **Reproduction Inputs**: `"The LHC smashes proton beams at 12.8–13.0 TeV"`, `"2in-100in"`, `"2in to 100in"`
- **Observed Outputs (`v0.2.0`)**:
  - `"12.8–13.0 TeV"`: `12.9 ± 0.1 teraelectronvolt`.
  - `"2in-100in"`: `51.0 ± 49.0 inch` (`(0, 9)`).
  - `"2in to 100in"`: `51.0 ± 49.0 inch` (`(0, 12)`).

### Issue #116 — Fix invokation of sklearn.train
- **URL**: https://github.com/nielstron/quantulum3/issues/116
- **Primary Status**: `OUT_OF_SCOPE` for legacy `sklearn` (`0.11.0` removed the legacy TF-IDF `sklearn` classifier and replaced it with `PotionBackend` + `quantulum3/scripts/train.py`); optional isolated ONNX training & dataset tooling for `PotionDisambiguator` is implemented in `tools/training/` (Stage 28.4, [TRAINING.md](TRAINING.md)). Priority: Low.

### Issue #94 — Russian language support
- **URL**: https://github.com/nielstron/quantulum3/issues/94
- **Primary Status**: `FEATURE_REQUEST` (`en_US`-only in both `quantulum3 0.11.0` and `quantulum-rs`). Priority: Low.

### Issue #87 — Pure exponential values are not parsed
- **URL**: https://github.com/nielstron/quantulum3/issues/87
- **Primary Status**: `FIXED_IN_RUST`
- **Reproduction Input**: `"in physics, a unit of surface area equal to 10^-12 barns"`
- **Observed Outputs**:
  - `0.11.0` Heuristic, `0.11.0` Potion, & `HEAD`: `[10.0 dimensionless '10', -12.0 barn '-12 barns']` (BROKEN!).
  - **`quantulum_rs`**: `[..., 1e-12 barn '10^-12 barns' (44, 56)]` (**FIXED** via `parse_exponent_or_float` in `src/numbers.rs`, regression test `gh_87_standalone_exponentials_without_breaking_identifiers_or_units`). *(Side note: `"a unit"` at `(12, 18)` is only filtered when `common-words` is loaded.)*
- **Action / Priority**: High for upstream Python bug-fix PR.

### Issue #74 — Implement correct entity resolving
- **URL**: https://github.com/nielstron/quantulum3/issues/74
- **Primary Status**: `FIXED_IN_RUST`
- **Reproduction Input**: `"1 speed of light day"`
- **Observed Outputs**:
  - `0.11.0` Heuristic, `0.11.0` Potion, & `HEAD`: `[(1.0, 'speed of light day', 'unknown', '1 speed of light day', (0, 20))]` (BROKEN!).
  - **`quantulum_rs`**: `[(1.0, 'speed of light day', 'length', '1 speed of light day', (0, 20))]` (**FIXED** automatically by Stage 6.1 A3 one-step derived-entity dimension expansion & cancellation in `src/measurement.rs`!).
- **Root Cause**: `speed` = `length * time^-1`; multiplying by `time^1` yields `length` only after expanding derived entity dimensions in `get_entity_candidates_from_dimensions`.
- **Action / Priority**: High for upstream Python bug-fix PR (port one-step derived-entity cancellation to `quantulum3/parser.py:277`).

### Issue #56 — Support precision in quantities.
- **URL**: https://github.com/nielstron/quantulum3/issues/56
- **Primary Status**: `FEATURE_REQUEST` (`Quantity` stores `f64` without significant-digits metadata in both). Priority: Low.

### Issue #49 — Create tests for missed out lines
- **URL**: https://github.com/nielstron/quantulum3/issues/49
- **Primary Status**: `FEATURE_REQUEST` (`quantulum-rs` already has `93.11%` line coverage and `94.10%` function coverage). Priority: Low.

### Issue #45 — Fix erroneous results
- **URL**: https://github.com/nielstron/quantulum3/issues/45
- **Primary Status**: `FIXED_UPSTREAM` (for `0.11.0`; note `HEAD` without `common-words.json` regresses `"2015 but"` -> `bushel tonne`)
- **Reproduction Inputs**:
  - `"exports decreased from 816 000 t ... in 2012–13 to 934 000 t ..."` -> all 4 backends cleanly extract `816000 t`, `$1943M`, `934000 t`, `$1964M`, `885000 t`, `$1854M` (years `2012–13`, `2013–14`, `2014–15` filtered).
  - `"2013-14 and 278 t"` -> all 4 return `[(278.0, 'tonne', 'mass', '278 t', (12, 17))]`.
- **Action / Priority**: Low — notify maintainer `#45` is resolved in `0.11.0`.

### Issue #40 — one and One-half prodives nonsense
- **URL**: https://github.com/nielstron/quantulum3/issues/40
- **Primary Status**: `FIXED_IN_RUST`
- **Reproduction Input**: `"one and one half miles east"`
- **Observed Outputs**:
  - `0.11.0` Heuristic & Potion: `[(0.5, 'mile', 'length', 'one half miles', (8, 22))]` (drops `"one and"`!).
  - `HEAD`: `[1.0 year newton day 'one and', 0.5 mile 'one half miles']`.
  - **`quantulum_rs`**: `[(1.5, 'mile', 'length', 'one and one half miles', (0, 22))]` (**FIXED** in `src/numbers.rs`, regression test `gh_40_mixed_number_one_and_one_half`).
- **Action / Priority**: High for upstream Python bug-fix PR.

### Issue #35 — Disallow empty unit separators for non-symbolic units
- **URL**: https://github.com/nielstron/quantulum3/issues/35
- **Primary Status**: `OUT_OF_SCOPE` (intentional upstream trade-off for `"10km"` / `"Wh"`, see `#175` / `#127`)
- **Reproduction Input**: `"1 random"` -> all 4 backends return `[(1.0, 'dimensionless', 'dimensionless', '1', (0, 1))]`. Priority: Low.

### Issue #33 — Consider using hard coded general knowledge to resolve ambiguity
- **URL**: https://github.com/nielstron/quantulum3/issues/33
- **Primary Status**: `FIXED_UPSTREAM` (`no_classifier.py` + `PotionBackend` implemented; `quantulum-rs` uses MIT-safe lexical `HeuristicDisambiguator`). Priority: Low.

### Issue #31 — Stop using pickles
- **URL**: https://github.com/nielstron/quantulum3/issues/31
- **Primary Status**: `FIXED_UPSTREAM` (`0.11.0` removed `sklearn` pickles in favor of `PotionBackend` ONNX + JSON; `quantulum-rs` never uses pickles). Priority: Low.

### Issue #25 — Parse proper nouns or objects as units
- **URL**: https://github.com/nielstron/quantulum3/issues/25
- **Primary Status**: `FEATURE_REQUEST` (`"50 cars"` -> `50.0 dimensionless` in `0.11.0` and `quantulum_rs`). Priority: Low.

### Issue #8 — Magnitudes in ranges
- **URL**: https://github.com/nielstron/quantulum3/issues/8
- **Primary Status**: `FIXED_IN_RUST` *(fixed in Stage 11 B1; `v0.2.0` verified)*
- **Reproduction Inputs & `v0.2.0` Outputs**:
  - `"1 to 2 million dollars"` -> `1,500,000.0 ± 500,000.0 dollar` (`(0, 22)`)
  - `"$1 to $2 million"` -> `1,500,000.0 ± 500,000.0 dollar` (`(0, 16)`)
  - `"between 1 and 2 million dollars"` -> `1,500,000.0 ± 500,000.0 dollar` (`(0, 31)`)

### Issue #7 — Mathematical correct unit deconstruction
- **URL**: https://github.com/nielstron/quantulum3/issues/7
- **Primary Status**: `OUT_OF_SCOPE` (labeled `wontfix` upstream; `"W/m*k"` is intentionally treated as `watt per metre per kelvin`).
- **Reproduction Input**: `"10 W/m*k"`
- **Observed Outputs**:
  - `0.11.0`: `watt per metre per kibibyte` (`unknown`); `HEAD`: `watt per metre per karat` (`unknown`).
  - **`quantulum_rs`**: `watt per metre per kelvin` (`thermal conductivity`, still `per kelvin` in denominator per upstream `slash` semantics, though `HeuristicDisambiguator` selected `kelvin`!). Priority: Low.

### Issue #6 — Correct incorrect bracket parsing
- **URL**: https://github.com/nielstron/quantulum3/issues/6
- **Primary Status**: `FIXED_IN_RUST` *(Stage 11 B2 fixed single-level denominators, Stage 20 fixed nested/grouped compounds, and Stage 26.4 added `RationalPower` fractional unit & grouped exponents `5 m^0.5`, `10 (m/s)^(1/2)`, `2 (m^2)^(1/2)`)*
- **Reproduction Inputs & `v0.2.0` Outputs**:
  - `"0.25 W/(m*k)"` -> `0.25 watt per metre per kelvin` (`thermal conductivity`, fixed)
  - `"5 W/(m·K)"` -> `5.0 watt per metre per kelvin` (fixed)
  - `"8.314 J/(mol*K)"` -> `8.314 joule per mole per kelvin` (fixed)
  - `"5 kg/(m*(s^2))"` -> `[(5.0, 'kilogram', '5 kg'), (2.0, 'dimensionless', '2')]` (nested parens unsupported; `2` leaks)
  - `"10 (N*m)/s"` -> `[(10.0, 'dimensionless', '10')]` (parenthesized numerator unsupported)
  - `"5 kg/(m/s)"` -> `[(5.0, 'kilogram', '5 kg')]` (slash inside parenthesized denominator unsupported)
- **Root Cause**: `src/unit_scanner.rs` supports a single-level parenthesized denominator `/(u1 op u2)` with multiplicative/space operators, not nested parentheses, parenthesized numerators, or `/` inside parentheses.

### Issue #4 — Parse dates
- **URL**: https://github.com/nielstron/quantulum3/issues/4
- **Primary Status**: `OUT_OF_SCOPE` (dates/clock times are intentionally filtered out as non-quantities). Priority: Low.

### Issue #3 — Implement conversion to units by popular unit manipulation tools
- **URL**: https://github.com/nielstron/quantulum3/issues/3
- **Primary Status**: `FEATURE_REQUEST` (aligned with `#133` `pint` integration). Priority: Low.

---

## 4. Prioritized Contribution Roadmap

### 1. High-Value Upstream Python Bug-Fix PRs (`nielstron/quantulum3`)
1. **GH #74** (`1 speed of light day` -> `length`): Port `quantulum-rs` Stage 6.1 one-step derived-entity expansion & cancellation to `quantulum3/parser.py:277` (`get_entity_from_dimensions`).
2. **GH #87** (`10^-12 barns`): Support standalone `base^exp` in `quantulum3/_lang/en_US/regex.py` + `resolve_exponents`.
3. **GH #40** (`one and one half miles`): Preserve `<unit> and <unit> <fraction>` in `split_spellout_sequence`.
4. **GH #212 & #163** (`PYTHONHASHSEED` nondeterminism): Sort `set`-derived operator/unit keys deterministically by `(-len(k), k)` in `regex.py` and candidate lists in `classifier.py`.

### 2. `quantulum-rs` Correctness Improvements (Future Stage)
1. **GH #8** (`1 to 2 million dollars` -> `1.5M ± 0.5M` instead of `1,000,000.5 ± 999,999.5`): Propagate scale multipliers across range operators (`to`/`-`/`between ... and`) when LHS is unscaled (`< 1000`).
2. **GH #6** (`0.25 W/(m*k)`): Support single-level parenthesized compound unit denominators `/(...)` in `src/unit_scanner.rs`.
3. **GH #126** (`2in-100in`): Support `<num><unit>-<num><unit>` range reconciliation in `src/postprocess.rs` when both units match.
4. **GH #135** (`"Once upon a time"`): Filter idiomatic `"a time"` / `"one time"` false positive on `count`.

### 3. Backward-Compatible Feature Additions
1. **GH #231**: Expose `numeric_span`, `unit_span`, and `original_dimensions` surface strings on Python `Quantity` / `Unit`.
2. **GH #175**: Optional `strict_compound_delimiters` flag on `QuantulumParser` to require explicit operators (`*`, `/`, `per`) for compound units.
3. **GH #151**: Optional user-supplied unit priority/preference table on `HeuristicDisambiguator`.

### 4. Obsolete Issues Suitable for Maintainer Notification (Verified Fixed in `0.11.0`)
- **`#234`** (`add_custom_unit` `"gr"`), **`#198`** (`"80 per cent"`), **`#194`** (`"1 inch"`), **`#161` / PR `#162`** (`"1mw"`), **`#45`** (`2012–13` / `816 000 t` / `4,500 tpd`), **`#33`** (`no_classifier`), **`#31`** (removed `pickle` classifiers), **`#230`** (not reproducible in `0.11.0`).

### 5. Deferred or Out-of-Scope Work
- **`#226`** (units without numbers), **`#207`** (Wikipedia nested conversion ranges), **`#205`** (`several`/`couple` subjective ranges), **`#184`/`#183`** (surface-level SI prefixes), **`#168`** (preceding unit parsing), **`#158`** (`16 x 18 inch` `QuantityTuple`), **`#156`/`#94`** (Spanish/Russian), **`#134`** (cross-unit summing), **`#133`/`#3`** (`pint` conversion), **`#127`/`#35`** (empty separator disallowance), **`#116`** (`sklearn` warning), **`#56`** (decimal precision tracking), **`#7`** (`W/m*k` `wontfix`), **`#4`** (date parsing).

---

## 5. Stage 17.2 Reaudit (`quantulum-rs` `0.2.0`) & `v0.3.0` Roadmap

Reaudited on 2026-12-10 against published `quantulum-rs` `0.2.0` (`quantulum_rs-0.2.0-cp310-abi3-win_amd64.whl`) and live GitHub `nielstron/quantulum3` (`41` open issues, `3` open PRs: `#213`, `#162`, `#109`; `#270` and `#271` merged upstream).

### Stage 17.2 Classification of All 41 Open Issues

- **Already fixed (in `quantulum-rs` `0.2.0` or upstream `0.11.0`) — 17 issues**:
  - Core Rust fixes (`9`): `#231` (opt-in `SourceMetadata`), `#212`, `#176` (`QuantulumParser(common_words=...)`), `#175` (opt-in `strict_compound_delimiters`), `#151` (opt-in `UnitPreferences`), `#126` (`2in-100in`), `#87` (`10^-12 barns`), `#74` (`1 speed of light day`), `#40` (`one and one half miles`), `#8` (`$1 to $2 million`). *(10 issues fixed in Rust; `#49` test coverage is also met locally with `92.14%` line / `94.61%` function coverage and `100` integration tests + `1` doctest.)*
  - Upstream `0.11.0` fixes (`7`): `#234`, `#198`, `#194`, `#161`, `#45`, `#33`, `#31`.
- **Partially fixed — 2 issues**:
  - **`#135`** ([issue](https://github.com/nielstron/quantulum3/issues/135)): `"Once upon a time"`, `"forty five minutes"`, `"2.15pm"`, and `"11.30 pm"` are fixed; `"There was a time..."` still emits `1.0 count` (`src/postprocess.rs`), `"10 AM"` emits `10.0 attometre`, `"6 p.m."` emits `6.0 penny`, and `"the 60s"` emits `60.0 second` (merged upstream PR `#271` scope).
  - **`#6`** ([issue](https://github.com/nielstron/quantulum3/issues/6)): Single-level parenthesized denominators fixed in Stage 11 (`"0.25 W/(m*k)"`, `"8.314 J/(mol*K)"`); Stage 20 added bounded nested parentheses (`MAX_GROUP_DEPTH = 4`, `MAX_COMPOUND_UNITS = 4`), grouped numerators (`"10 (N*m)/s"`), division inside groups (`"5 kg/(m/s)"`), and group exponents (`"10 (m/s)^2"`, `"10 (m/s)²"`), while fractional exponents (`^0.5`) and arbitrary math remain out of scope (`src/unit_scanner.rs`).
- **Reproducible defects (related to informal text / currency codes, outside open issue `#135`/`#6` or uncovered in `v0.2.0`)**:
  - **`#135` / PR `#271` informal-text gaps**: `"10 AM"` -> `10.0 attometre`, `"6 p.m."` -> `6.0 penny`, `"the 60s"` -> `60.0 second`, `"nine at halftime"` -> `9.0 ampere-turn`, `"21 U.S.C."` -> `21.0 atomic mass unit` (`src/postprocess.rs`, `src/unit_scanner.rs`).
  - **`#168` ISO currency codes**: `"USD 100"` / `"EUR 50"` -> `100.0 dimensionless` / `50.0 dimensionless` (symbol prefixes like `$100` work, 3-letter ISO prefixes do not; `src/unit_scanner.rs` / `src/registry.rs`).
- **Missing features — 11 issues**:
  - `#226` (units without numbers), `#207` (interleaved parenthetical ranges `"30 °F (−1.1 °C) to 40 °F (4.4 °C)"`), `#205` (vague `"several"`/`"couple"` ranges), `#183` (`"15 Mlitre/day"` surface-level SI prefixes), `#158` (`"16 x 18 inch"` `QuantityTuple`), `#156` (Spanish), `#94` (Russian), `#134` (`"4 years and 6 months"` cross-unit summing), `#133` / `#3` (`pint` conversion helpers), `#25` (nouns/objects like `"50 cars"` as units). *(Note: `#184` `"all_SI"`/`"all_binary"` prefix macros and `#56` `SourceMetadata::significant_digits()` were implemented in Stage 21; `#49` is met as test coverage/quality rather than a missing parser feature. See [UPSTREAM_PARITY_AUDIT_V0.3.0.md](UPSTREAM_PARITY_AUDIT_V0.3.0.md) and [PARITY_IMPLEMENTATION_SPEC.md](PARITY_IMPLEMENTATION_SPEC.md) for the reconciled Stage 24.1 `v0.3.0` (`899d045`) audit.)*
- **Not reproducible — 2 issues**: `#230`, `#163` (deterministic across `PYTHONHASHSEED` and in `quantulum-rs`).
- **Upstream-specific / Outside project scope — 5 issues**: `#127`, `#35` (default implicit concatenation is intentional for `10km`/`Wh`, and `strict_compound_delimiters=True` already addresses `1 PayPal`, `1 pplga`, `a gin`), `#116` (`sklearn`), `#7` (`W/m*k` `wontfix`), `#4` (date parsing).

### Prioritized `v0.3.0` Development Roadmap

1. **Priority 1 — High-Value Defect Hardening (Low Complexity, High Practical Impact, Low FP Risk)**:
   - **Time & decade false-positive polish (`#135` / PR `#271`)** in `src/postprocess.rs`: Support case-insensitive `AM`/`PM` and dotted `a.m.`/`p.m.` clock-time filtering (`"10 AM"`, `"6 p.m."`), `"the <2-digit>s"` decade filtering (`"the 60s"`), and broader idiomatic `"a time"` suppression (`"there was a time"`, `"for a time"`).
   - **Remaining `"at"` / dotted-abbreviation false positives** in `src/postprocess.rs` / `src/unit_scanner.rs`: Guard `"nine at halftime"` (lowercase `"at"` after dimensionless/standalone number when followed by non-unit prose) and dotted initialisms (`"21 U.S.C."`).
2. **Priority 2 — Targeted Parsing & Ergonomic Enhancements (Medium Complexity, Low FP Risk)**:
   - **ISO 4217 prefix currency codes (`USD 100`, `EUR 50`)** (`#168` subset) in `src/unit_scanner.rs` / `src/registry.rs`: Low FP risk when restricted to uppercase 3-letter currency codes followed by numbers.
   - **Expanded parenthesized compounds (`#6`)** in `src/unit_scanner.rs`: Support parenthesized numerators (`10 (N*m)/s`) and `/` inside parenthesized denominators (`5 kg/(m/s)`), keeping bounded paren depth.
   - **`SourceMetadata::significant_digits()` helper (`#56`)** in `src/quantity.rs`: Additive helper deriving sig figs from `numeric_surface` (`"1.200"` -> `4`) with zero breaking changes.
   - **Registry prefix-group shorthands (`#184`)** (`"all_SI"`, `"all_binary"`) in `src/registry.rs` for custom registries.
3. **Priority 3 — Deferred / Opt-In Only (High Complexity or High FP Risk)**:
- **Resolved / Partially Resolved in `quantulum-rs` (Stages 25.1–29.2)**: `#264`, `#263`, `#283`, `#183` (`<prefix><unit_surface>`), `#6` (nested/grouped compounds + fractional `RationalPower` exponents), `#134` (opt-in `aggregate_compounds`), `#207`/`#205`/`#158` (opt-in `parse_structured`), enhanced contextual support for `#226` (`bare_units` incl. `"Temperature (°C)"`, `"Length (m) of the bridge."`, `"Units: kg/m^3"`), `#168` (ISO currency prefixes + `preceding_units` temporal indices), `#25` (1–2 modifier `counted_entities`), Python `PotionBackend` ONNX inference (`Stage 27.1`), native registry-aware unit conversion (`#133`, `#3` in `Stage 27.2`), distance-weighted local disambiguation + `parse_with_diagnostics` (`Stage 27.3`), extensible `LanguagePack`/`LocaleFormat` architecture (`Stage 28.1`), production Spanish `es_ES` support (`#156` in `Stage 28.2`), production Russian `ru_RU` support (`#94` in `Stage 28.3`), isolated optional Potion ONNX training/dataset/evaluation tooling (`Stage 28.4`, [TRAINING.md](TRAINING.md)), Stage 29.1 correctness hardening (`CD-01`..`CD-07` in [RELEASE_VALIDATION.md](RELEASE_VALIDATION.md)), and Stage 29.2 differential parity & `300`-case release evaluation ([RELEASE_EVALUATION.md](RELEASE_EVALUATION.md)).
   - **Keep out of scope**: unanchored prose bare units (`#226` remainder), general arbitrary/capitalized noun tagging (`#25` remainder), `#4` (date parsing), `#7` (`wontfix`).
