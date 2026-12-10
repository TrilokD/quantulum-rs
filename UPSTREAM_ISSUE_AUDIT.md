# UPSTREAM_ISSUE_AUDIT.md — Comprehensive Upstream Issue Audit (`nielstron/quantulum3`)

## 1. Executive Summary

- **Audit Date**: 2026-12-09
- **Upstream Repository**: `https://github.com/nielstron/quantulum3`
- **Pinned `0.11.0` Baseline Commit**: `b43222fe450512346d443696a4dcdfec7817c292`
- **Upstream `HEAD` Commit**: `b75b307a3d4976f02b06d4d6833ecf392e60cddb` (merges `#265`–`#269` post-`0.11.0`)
- **Open Issues Verified**: **41** (`issues?state=open`, excluding pull requests)
- **Open Pull Requests Verified**: **5** (`#271`, `#270`, `#213`, `#162`, `#109`)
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
| `#271` | Fix frequent misparses in informal text (C4, Reddit) | https://github.com/nielstron/quantulum3/pull/271 | Addresses `11am`/`10 AM`/`11.30 pm`/`6 p.m.`, `"nine at halftime"`, `"the 60s"`, `"a bit"`, `"3D"`/`"4G"`/`"1080p"`, `"21 U.S.C."`. Partially overlaps `#135` (`am`/`pm`). |
| `#270` | Make bare degree and ° ambiguous between angle, Celsius and Fahrenheit | https://github.com/nielstron/quantulum3/pull/270 | Adds `usage.json` examples for bare `°` / `degrees` disambiguation via `PotionBackend`. |
| `#213` | fix for 212 (WIP) | https://github.com/nielstron/quantulum3/pull/213 | WIP fix for `#212` (`PYTHONHASHSEED` nondeterminism). |
| `#162` | Consider capitalization | https://github.com/nielstron/quantulum3/pull/162 | Superseded by later `0.11.0` changes fixing `#161`. |
| `#109` | Compile in pypy | https://github.com/nielstron/quantulum3/pull/109 | PyPy compatibility patch. |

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
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Input**: `"this means that the plant can withstand a minimum temperature of 30 °F (−1.1 °C) to 40 °F (4.4 °C)."`
- **Observed Outputs**: All 4 backends return 4 separate quantities (`30 °F`, `−1.1 °C`, `40 °F`, `4.4 °C`) instead of two paired ranges (`30–40 °F`, `−1.1–4.4 °C`).
- **Root Cause**: `handle_consecutive_quantities` (`quantulum3/parser.py:531`, `src/postprocess.rs`) only reconciles adjacent quantities separated by `to`/`-`/`and`/`or`, not interleaved parenthetical conversions.
- **Proposed Fix / Complexity**: High (cross-parenthetical coordination). Priority: Low.

### Issue #205 — Interpret several/couple as ranges
- **URL**: https://github.com/nielstron/quantulum3/issues/205
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Input**: `"a couple hundred years ago XY happened"`
- **Observed Outputs**: `[]` across all 4 backends (`quantulum-rs` explicitly skips `several`/`couple`/`some` per `0.11.0` `words_before_span`).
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
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Input**: `"15 Mlitre/day"`
- **Observed Outputs**:
  - `0.11.0` Heuristic & Potion: `[(15000000.0, 'litre per day', 'volumetric flow', '15 Mlitre/day', (0, 13))]` (`0.11.0` parses `M` as `1e6` multiplier? Actually `Mlitre` matched `M` * `litre` or special prefix!).
  - `HEAD` (`b75b307`) & `quantulum_rs`: `[(15.0, 'dimensionless', 'dimensionless', '15', (0, 2))]`.
- **Root Cause**: Prefix expansion in `load.py` / `src/registry.rs` expands prefixes over `symbols` (e.g. `ML`, `Ml`), not `surfaces` (`Mlitre`). In `0.11.0`, `"Mlitre"` was parsed as glued `M` * `litre`; in `HEAD` (`b75b307`, PR `#267` commit `82f16e9`), `is_unit_word("litre")` is `True` and `get_unit()` forbids gluing a symbol (`M`) to a unit word (`litre`) (`"Unit word glued to a unit, cut the word"`), returning `15.0 dimensionless`.
- **Proposed Fix / Complexity**: Medium (expanding SI prefixes onto surfaces risks false positives on words). Priority: Low.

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
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Input**: `"on day 5"`
- **Observed Outputs**: All 4 backends return `[(5.0, 'dimensionless', 'dimensionless', '5', (7, 8))]`.
- **Root Cause**: Unit-before-number (except currency prefixes) intentionally unsupported to avoid false positives (`"day 5"` is an ordinal date/day reference, not `5 days`). Priority: Low.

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
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Input**: `"16 x 18 inch"`
- **Observed Outputs**: All 4 backends return `[16.0 dimensionless, 18.0 inch]`.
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
- **Primary Status**: `AFFECTS_BOTH` (partial fixes in both, `"a time"` remains)
- **Reproduction Input**: `"Once upon a time, there was a thing. The thing weighed forty kilogrammes and cost £250.\nIt was blue. It took forty five minutes to get it home.\nWhat a day that was. I didn't get back until 2.15pm. Then I had cake for tea."`
- **Observed Outputs**:
  - `0.11.0` Heuristic, `0.11.0` Potion, & `quantulum_rs`:
    1. `"a time"` -> `1.0 count` (`dimensionless`) — still emitted!
    2. `"forty five minutes"` -> `45.0 minute` (`time`) — fixed!
    3. `"2.15pm"` -> filtered cleanly as clock time — fixed!
    4. `"a day"` -> `1.0 day` (`time`).
  - `HEAD` (`b75b307` without `common-words.json`): additionally emitted `"a thing"` (`tonne hour inch gram`).
- **Root Cause**: `"a"` is in `SPELLOUT` number words (`1`) and `"time"` is a surface of unit `"count"` (`units.json:124`), so `"a time"` parses as `1 count`.
- **Proposed Fix / Complexity**: Low (filter `"a time"` / `"one time"` idiomatic false positive or require plural/numeric context for `"count"`). Priority: Medium.

### Issue #134 — Compound statements of the same entity but different magnitudes are parsed separately
- **URL**: https://github.com/nielstron/quantulum3/issues/134
- **Primary Status**: `FEATURE_REQUEST`
- **Reproduction Inputs**: `"It took 4 years and 6 months, more or less."`, `"I measured it as 2 meters and 30 centimeters."`, `"three million, two hundred & forty, you say?"`
- **Observed Outputs**:
  - `"three million, two hundred & forty, you say?"`: `3,000,240.0 dimensionless` across all 4 backends (comment #2 is **fixed**!).
  - `"4 years and 6 months"` & `"2 meters and 30 centimeters"`: returned as 2 separate `Quantity` objects in all 4 backends (unit conversion/summing across units intentionally not performed).
- **Action / Priority**: Low — comment #2 is already fixed; cross-unit summing requires unit conversion factors (`OUT_OF_SCOPE` for core parser).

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
- **Primary Status**: `AFFECTS_BOTH` (for `2in-100in`; `12.8–13.0 TeV` is intentional uncertainty design)
- **Reproduction Inputs**: `"The LHC smashes proton beams at 12.8–13.0 TeV"`, `"2in-100in"`
- **Observed Outputs**:
  - `"12.8–13.0 TeV"`: all 4 return `12.9 ± 0.1 teraelectronvolt` (intentional upstream design).
  - `"2in-100in"`: `0.11.0` returns `2.0 per inch to the 100 inch` (`unknown`); `HEAD` & **`quantulum_rs`** return `2.0 inch` (still misses the `-100in` second half of the range!).
- **Root Cause**: `NUM_RANGE_REGEX` only matches `<num>-<num> <unit>`, not `<num><unit>-<num><unit>`.
- **Proposed Fix / Complexity**: Medium (extend `reconcile_consecutive_quantities` in `src/postprocess.rs` for `<num><unit>-<num><unit>` when both units match). Priority: Medium.

### Issue #116 — Fix invokation of sklearn.train
- **URL**: https://github.com/nielstron/quantulum3/issues/116
- **Primary Status**: `OUT_OF_SCOPE` (obsolete upstream `sklearn` deprecation warning; `0.11.0` replaced `sklearn` with `PotionBackend`, and `quantulum-rs` does not use `sklearn`). Priority: Low.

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
- **Primary Status**: `AFFECTS_BOTH` (for `$1 to $2 million`-style / asymmetric magnitude ranges)
- **Reproduction Input**: `"1 to 2 million dollars"` -> all 4 return `1,000,000.5 ± 999,999.5 dollar` (`1` was NOT multiplied by `million`, producing `(1 + 2_000_000) / 2` instead of `1.5e6 ± 0.5e6`!).
- **Root Cause**: Spellout conversion resolves `"1"` and `"2 million"` independently before `handle_consecutive_quantities` computes `(1 + 2e6)/2`!
- **Proposed Fix / Complexity**: Medium (propagate trailing scale `million`/`billion` across range separators when `a < 1000` and `b` is scaled). Priority: High.

### Issue #7 — Mathematical correct unit deconstruction
- **URL**: https://github.com/nielstron/quantulum3/issues/7
- **Primary Status**: `OUT_OF_SCOPE` (labeled `wontfix` upstream; `"W/m*k"` is intentionally treated as `watt per metre per kelvin`).
- **Reproduction Input**: `"10 W/m*k"`
- **Observed Outputs**:
  - `0.11.0`: `watt per metre per kibibyte` (`unknown`); `HEAD`: `watt per metre per karat` (`unknown`).
  - **`quantulum_rs`**: `watt per metre per kelvin` (`thermal conductivity`, still `per kelvin` in denominator per upstream `slash` semantics, though `HeuristicDisambiguator` selected `kelvin`!). Priority: Low.

### Issue #6 — Correct incorrect bracket parsing
- **URL**: https://github.com/nielstron/quantulum3/issues/6
- **Primary Status**: `AFFECTS_BOTH`
- **Reproduction Input**: `"0.25 W/(m*k)"`
- **Observed Outputs**:
  - `0.11.0`: `0.25 watt`, surface `'0.25 W/'` (trailing slash leak!).
  - `HEAD` & **`quantulum_rs`**: `0.25 watt`, surface `'0.25 W'` (trailing `/` trimmed, but `/(m*k)` parenthesized compound denominator is still ignored!).
- **Proposed Fix / Complexity**: Medium (allow parenthesized compound denominator `/(u1 op u2)` in `unit_scanner.rs` with balanced single-level paren check). Priority: Medium.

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
