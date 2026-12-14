# UPSTREAM_PARITY_AUDIT_V0.3.0.md — Stage 24 Comprehensive Upstream Functional Parity & Defect Audit

- **Audit Date**: 2026-12-14
- **Published `quantulum-rs` Baseline**: `v0.3.0`, commit `899d0457998de2006c11bfc6528ac877002301ac`
- **Pinned Upstream Target**: `nielstron/quantulum3` `0.11.0`, commit `b43222fe450512346d443696a4dcdfec7817c292`
- **Live Upstream GitHub State**: `master` HEAD `29d61e4d0ad7b1c2d8f8db7d9cc82660b8553d16` (`2024-06-25`), `41` open issues, `3` open PRs (`#213`, `#162`, `#109`), plus recent closed issues (`#264`, `#263`, `#241`, `#239`) and merged PRs (`#273`–`#287`).

---

## 1. Executive Summary

`quantulum-rs` `0.3.0` is **functionally stronger than pinned `quantulum3 0.11.0`** on core English (`en_US`) measurement extraction, deterministic disambiguation, range/uncertainty parsing, ISO currency code prefixes (`USD 100`), bounded nested/grouped compound units (`5 kg/(m*(s^2))`, `10 (N*m)/s`), `"all_SI"`/`"all_binary"` registry prefix macros, granular `SourceMetadata`, `significant_digits()`, and `strict_compound_delimiters`:
- On all four evaluation corpora (`eval_compare.py`), `quantulum-rs 0.3.0` outperforms `quantulum3 0.11.0` heuristic (`eval_corpus.json`: `F1=1.0000` vs `0.9362`; `expanded_eval_corpus.json`: `F1=1.0000` vs `0.9267`; `holdout_eval_corpus.json`: `F1=0.9706` vs `0.8627`; `final_holdout_corpus.json`: `F1=0.8602` vs `0.7708`).
- **Remaining gaps** fall into three separated targets (detailed in [PARITY_IMPLEMENTATION_SPEC.md](PARITY_IMPLEMENTATION_SPEC.md)):
  1. **Target A (Pinned `0.11.0` parity gaps)**: `#183` (`"15 Mlitre/day"` prefixed unit surface loss, `0.11.0` `15e6 L/day` vs Rust `15 dimensionless`), `Potion` Python accessibility & custom training (`#116` / `classifier.py` helpers), and `wiki.json` (`CC BY-SA 4.0`) contextual overlap.
  2. **Target B (Post-`0.11.0` upstream fixes & Stage 24 holdout defects — Stage 25.1)**: unanchored ordinal filtering (`#264`: `"11st"` / `"4.1st"` dropped while genuine `"1st"`/`"21st"` must stay suppressed), capital-`E` scientific notation dropped as code (`#263`: `"1E3 m"` -> `[]`), `"2-3k m"` parsed as `kelvin metre` (`#283`), `"1.2×10⁻³ A"` dropping `"A"`, `"C."` (`centavo`) absorbing sentence-final periods (`"23 C."`), `"year-round"` hyphenated unit bleed (`"14 to 18 °C year"`), and accounting range merge across `"to"` (`"fell by (£18.5K) to £410K"`).
  3. **Target C (Upstream feature requests & modern standards)**: `hectare` in `units.json`, 2022 CGPM SI prefixes (`R`, `Q`, `r`, `q` — distinct from `#184` macro support), compound height/time (`6ft2in`, `6'2"`, `1 hour 30 minutes` from `#134`/`#280`), non-currency preceding units (`#168`), geometric `QuantityTuple` (`#158`), bare units (`#226`), vague ranges (`#205`), interleaved ranges (`#207`), `pint` conversion (`#133`/`#3`), proper-noun disambiguation (`#25`), fractional group exponents (`#6` `^0.5`), and non-`en_US` locales (`#156`/`#94`).

---

## 2. Complete Functional Parity Matrix

| Capability | Upstream (`0.11.0`) | Rust Core (`0.3.0`) | Python Bindings (`0.3.0`) | Neural (`quantulum-potion`) | Test Coverage | Reproduction Evidence | Parity Status | Severity | Complexity | Proposed Resolution |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Basic numeric & spellout extraction | `numbers.py` / `regex.py` | `numbers.rs` | `parse`, `parse_many` | N/A (parser layer) | `numeric_parity_tests`, `defect_correction_tests` | `22/23` + intentional `#87` `"2^4"` | **Exceeds upstream** | Low | Low | Maintain; fix `#263` (`1E3`) & `#264` (`11st`) |
| Capital-`E` sci notation (`1E3`) | Dropped (`[]`) | Dropped (`[]`) | Dropped (`[]`) | N/A | None | `"1E3 m"` -> `[]` (both) | **Confirmed defect** | High | Low | Anchor code-filter regex / preserve `[0-9]E[+-]?[0-9]` (`#263`) |
| Unanchored ordinals (`11st`, `4.1st`) | Dropped (`[]`) | Dropped (`[]`) | Dropped (`[]`) | N/A | None | `"11st"` -> `[]`, `"4.1st"` -> `[]` (both) | **Confirmed defect** | Medium | Low | Anchor ordinal suffix check to word boundary (`#264`) |
| Unicode normalization & char spans | `clean_text` (`O(n^2)` spans) | `OffsetMap` (`O(n)` scalar spans) | Python `str` slice parity | UTF-8/char windowing | `reliability_tests`, `unit_tests`, `fuzz_normalize` | `100%` span match across all corpora | **Exceeds upstream** | Low | — | Complete |
| Compound & nested units (`#6`, `#212`) | Flat greedy; fails `kg/(m*(s^2))` | Bounded recursive descent (`MAX_GROUP_DEPTH=4`) | Full `Unit.dimensions` | Preserves scanner candidates | `stage20_grouped_compounds_tests` | `"5 kg/(m*(s^2))"` -> `kg m^-1 s^-2` (Py fails) | **Exceeds upstream** | Low | — | Complete (frac exp `^0.5` out of scope) |
| Strict compound delimiters (`#175`) | Not supported | `strict_compound_delimiters(bool)` | `QuantulumParser(strict_compound_delimiters=...)` | Compatible | `stage13_strict_compound_tests` | `"1 PayPal"` -> `dimensionless` | **Exceeds upstream** | Low | — | Complete |
| ISO currency code prefixes (`#168`) | Not supported (`100 dimensionless`) | `UnitScanner::match_prefix` (`15` ISO codes + custom) | Full parity | Compatible | `stage19_currency_prefix_tests` | `"USD 100"` -> `100 USD` (Py: `dimensionless`) | **Exceeds upstream** | Low | — | Complete for ISO codes |
| Non-currency preceding units (`#168`) | Not supported | Not supported | Not supported | N/A | Probed (`"on day 5"` -> `5 dimensionless`) | `"on day 5"` -> `5 dimensionless` (both) | **Missing functionality** | Low | High | Opt-in / domain-restricted pattern only |
| Registry prefix macros (`#184`) | Explicit list only | `"all_SI"` (20) & `"all_binary"` (8) | `QuantulumParser(units_json=...)` | Compatible | `stage21_registry_macros_and_sigfigs_tests` | `"12 µwdg"` / `"5 Kiblb"` | **Exceeds upstream** | Low | — | Consider opt-in 2022 CGPM `R`/`Q`/`r`/`q` |
| `<prefix><unit_surface>` (`#183`) | `0.11.0`: `15e6 L/day`; `HEAD`: `15 dimensionless` | `15 dimensionless` | `15 dimensionless` | N/A | Probed (`"15 Mlitre/day"`) | `0.11.0` `15e6 L/day` vs Rust `15 dimensionless` | **Missing functionality** | Medium | Medium | `CAP-02`: boundary-safe SI-prefix + full-surface matching (`Stage 26`) |
| Range magnitude propagation (`#8`, `#283`) | `1 to 2 million` -> `1,000,000.5` | `1.5M ± 0.5M` | `1.5M ± 0.5M` | N/A | `defect_correction_tests` | `"2-3k m"` still `2.5 kelvin metre` (both) | **Partial parity** | Medium | Low | Extend `k/M/B/T` range propagation before unit scan (`#283`) |
| Compound height/time (`#134`, `#280`) | `0.11.0`: split/misparsed; `PR #280`: merged | Split (`1 hour`, `30 min`) or misparsed (`6ft2in`) | Same | N/A | Probed (`"6ft2in"`, `"1 hour 30 minutes"`) | `"6ft2in"` -> `6 sq ft in` | **Missing functionality** | Medium | Medium | Opt-in multi-unit height/time merger |
| Significant digits (`#56`) | Not supported | `SourceMetadata::significant_digits()` | `Quantity.significant_digits()` | N/A | `stage21_registry_macros_and_sigfigs_tests` | `"1.200 m"` -> `4`, `"1200 m"` -> `None` | **Exceeds upstream** | Low | — | Complete |
| Heuristic disambiguation | `no_classifier` (`wiki.json` + `usage.json`) | `HeuristicDisambiguator` + `UnitPreferences` (`#151`) | Full parity | N/A | `parser_disambiguation_tests`, `stage14_unit_preferences_tests` | `24" long` -> `inch` (Py: `second of arc`) | **Partial parity** | Medium | Medium | Clean-room lexical cues; `wiki.json` excluded (CC BY-SA) |
| Neural disambiguation (`Potion`) | `PotionBackend` (`onnxruntime` + `tokenizers`) | `crates/quantulum-potion` (`PotionDisambiguator`) | Rust-side only (not in PyPI wheel) | `4/4` parity tests on ORT `1.22.0` | `potion_tests.rs` | `100%` entity acc on `eval_corpus` | **Partial parity** | Low | Medium | Optional Python wheel extra if requested |
| Legacy classifier & training (`#116`) | `0.11.0` removed `sklearn` for `Potion` + `classifier.py` Wiki training | `crates/quantulum-potion` (inference only) | `Potion` not exposed in Python bindings | `4/4` inference on ORT `1.22.0` | `potion_tests.rs` | `classifier.py` has no `sklearn`; Rust lacks Python `Potion` & training | **Partial parity** | Low | Medium | `CAP-07`: optional `quantulum-rs[potion]` Python extra + training docs (`Stage 29`) |
| Spoken expansion & `inline_parse*` | `speak.py`, `inline_parse*` | `speak.rs`, `inline_parse*` | Full parity | N/A | `stage6_spoken_inline_tests` (`7/7` `expand.json`) | Exact parity | **Full parity** | Low | — | Complete |
| `Quantity`/`Unit`/`Entity` JSON | `to_json` / `from_json` (allows `NaN`) | Rejects non-finite (`NonFiniteFloat`) | `to_dict`/`from_dict`/`to_json`/`from_json` | N/A | `parity_tests`, `unit_tests` | RFC 8259 safe | **Intentional behavioural deviation** | Low | — | Documented (`ADR-005`) |
| Multi-language (`#156`, `#94`) | `en_US` only | `en_US` only (`UnsupportedLanguage`) | `en_US` only | `en_US` only | `unit_tests`, `stage6_spoken_inline_tests` | Identical (`en_US` only) | **Full parity** | Low | High | Future locale registries |
| Unit conversion (`#133`, `#3`) | Not in `0.11.0` | Not in core | Not in bindings | N/A | — | Upstream feature request | **Missing functionality** | Low | Medium | Optional Python `pint` adapter |
| Geometric `QuantityTuple` (`#158`), bare units (`#226`), vague (`#205`), interleaved (`#207`), proper nouns (`#25`) | Not supported | Not supported | Not supported | N/A | Probed | Identical output to `0.11.0` | **Missing functionality** | Low–Med | High | Out of `0.11.0` parity; `#207`/`#158` candidates for opt-in stage |

---

## 3. Audit Evidence & Verification Boundaries

- **Upstream Python `0.11.0` Test Suite (`pytest`)**: `63` collected (`52 passed, 8 skipped, 2 xfailed, 1 failed` + `219` subtests passed). Skipped/excluded tests: `test_wikipedia_pages` (`1 failed`, live network), `ClassifierTest` (`6 skipped`) & `TrainingTest` (`1 skipped`, legacy `USE_CLF`/`sklearn`/training helpers), `PotionTest::test_disambiguates` (`1 skipped` in source checkout without `model.onnx`; verified in `crates/quantulum-potion`: `4/4`). *Passing upstream Python tests does not imply Rust parity.*
- **Upstream Fixtures Exercised Against Rust**: `135` JSON fixture entries (`quantities.json` `104`, `quantities.ambiguity.json` `20`, `expand.json` `7`, `errors.json` `4`) + `tests/fixtures/*_baseline.json`.
- **Evaluation Corpora vs New Stage 24 Probes**: `eval_corpus.json` (`11` texts), `expanded_eval_corpus.json` (`390` texts), and `holdout_eval_corpus.json` (`78` texts) are previously inspected development/regression corpora; `final_holdout_corpus.json` (`35` texts, `F1=0.8602`) remains unmodified; `34` differential probes + `9` `#264` ordinal probes were newly executed in Stage 24/24.1.
- **Exact Span Accuracy vs Complete Extraction Accuracy**: `100%` exact-span accuracy (`99/99` on `holdout_eval_corpus`, `40/40` on `final_holdout_corpus`) is measured **among matched true-positive quantities**, whereas complete extraction accuracy (`F1 = 0.8602` on `final_holdout_corpus`) accounts for all `6` false positives and `7` false negatives.

---

## 4. Reconciled Upstream Issue Inventory (41 Open Issues + 4 Recent Closed Issues)

Every one of the `41` open upstream issues is assigned **one primary non-overlapping status** (`41` total):

| Primary Status | Count | Issue Numbers |
| :--- | :---: | :--- |
| **Fixed in Rust (`0.3.0`)** | **13** | `#231`, `#212`, `#184` *(macros done; 2022 CGPM `R/Q/r/q` tracked in `CAP-03`)*, `#176`, `#175`, `#151`, `#135` *(informal-text fixes done; context punctuation/hyphenation in `DEF-05`/`06`)*, `#126`, `#87`, `#74`, `#56`, `#40`, `#8` |
| **Partially Fixed in Rust (`0.3.0`)** | **2** | `#168` (ISO currency prefixes fixed; `"on day 5"` missing), `#6` (nested/grouped integer/superscript fixed; fractional `^0.5` out of scope) |
| **Fixed in Upstream `0.11.0` (and Rust)** | **7** | `#234`, `#198`, `#194`, `#161`, `#45`, `#33`, `#31` |
| **Unverified Upstream / Deterministic in Rust** | **2** | `#230`, `#163` *(historical upstream `PYTHONHASHSEED` nondeterminism unverified on all `0.11.0` inputs; `quantulum-rs` is deterministic by construction)* |
| **Test Coverage & Quality (`#49`)** | **1** | `#49` *(met in `quantulum-rs` with `92.65%` line / `94.75%` function coverage and `113+1` core tests; engineering quality, not missing parser feature)* |
| **Missing Feature** | **11** | `#226`, `#207`, `#205`, `#183` *(`"15 Mlitre/day"` prefixed surface gap)*, `#158`, `#156`, `#134`, `#133`, `#94`, `#25`, `#3` |
| **Upstream-Specific / Excluded** | **5** | `#127`, `#35` *(opt-in `strict_compound_delimiters`)*, `#116` *(legacy `classifier.py` replaced by `Potion`; Python `Potion`/training in `CAP-07`)*, `#7` (`wontfix`), `#4` (dates) |
| **Total Open Issues** | **41** | **41 / 41 reconciled (no double-counting)** |

**Recent Closed Upstream Issues (`4` audited)**:
- `#264` (`11st` / `4.1st` dropped by unanchored ordinal filter): **Confirmed defect affecting `quantulum-rs 0.3.0`**.
- `#263` (`1E3` capital-`E` scientific notation discarded as code): **Confirmed defect affecting `quantulum-rs 0.3.0`**.
- `#241` (`pkg_resources` removal): **Upstream-only (Python packaging)**.
- `#239` (elaborating quantities with symbols): **Covered via `to_spoken` / `inline_parse`**.

---

## 5. Evaluation Accuracy & Holdout Error Root-Cause Analysis

On `final_holdout_corpus.json` (`35` texts, `47` expected quantities; `TP=40, FP=6, FN=7, F1=0.8602`), every remaining error has an exact root cause:
1. **`"12.5 hectares"` -> `12.5 dimensionless` (`1 FP, 1 FN`)**: `hectare` is absent from upstream `units.json` and `en_US_units.json` (confirmed in both `0.11.0` and `quantulum-rs 0.3.0`).
2. **`"1.2×10⁻³ A at ΔT = 2.5 K"` -> `0.0012 dimensionless` (`1 FP, 1 FN`)**: Even `"1.2×10⁻³ A"` alone drops `"A"` due to `numbers.rs` multiplication-exponent replacement interacting with `UnitScanner` / `" a "` operator handling.
3. **`"23 C."` & `"6.4 C."` -> `'23 C.'` / `'6.4 C.'` (`2 FP, 2 FN`)**: `units.json` defines `"C."` as a symbol on `centavo`, causing `UnitScanner` to include the sentence-ending period in the surface span (`"23 C."` instead of `"23 C"`).
4. **`"14 to 18 °C year-round"` -> `'14 to 18 °C year'` (`1 FP, 1 FN`)**: `year` before `-round` passes `(?!\w)` because `'-'` is non-word, so `UnitScanner` absorbs `"year"` into `degree Celsius year`.
5. **`"fell by (£18.5K) to £410K"` -> `(£18.5K) to £410K` (`1 FP, 2 FN`)**: `handle_consecutive_quantities` reconciles an accounting-parenthesized negative value `(-18500)` with `410000` across `"to"` into midpoint `195750`.
6. **`"4,500 mAh"` -> `'milliampere-hour'` (`0 FP/FN, 1 unit label diff`)**: Hyphenated registry name `'milliampere-hour'` vs `'milliampere hour'`.

On `holdout_eval_corpus.json` (`78` texts, `102` expected; `TP=99, FP=3, FN=3, F1=0.9706`):
- `2` FP/FN pairs are `"between ... and ..."` surface-span expectations omitting `"between "` (upstream & Rust both include `"between "`), and `1` is `'3.2 C.'` (same `"C."` `centavo` symbol issue).

---

## 6. Registry & Numerical Standards Audit

- **SI / IEC Prefixes**: Classical 20 SI prefixes (`Y`..`y`) and 8 IEC prefixes (`Ki`..`Yi`) match `0.11.0`. Missing 2022 27th CGPM prefixes (`ronna` `R`, `quetta` `Q`, `ronto` `r`, `quecto` `q`). Missing `hectare` (`ha`) in `units.json`.
- **Scientific Notation & Grouping**: `1.20e3` and `1.20 × 10^3` work, but capital-`E` (`1E3`) fails (`#263`), and `1.2×10⁻³ A` fails to attach `"A"`.
- **Currency Codes**: `15` distinct ISO 4217 codes in `units.json` work as whitespace-separated prefixes; additional ISO 4217 codes (e.g. `SEK`, `NOK`, `SGD`, `HKD`, `PLN`, `TRY`, `AED`, `SAR`) are absent from `units.json`.

---

## 7. Prioritized Implementation Roadmap & Acceptance Criteria

See [PARITY_IMPLEMENTATION_SPEC.md](PARITY_IMPLEMENTATION_SPEC.md) for the complete `CAP-01`–`CAP-10` specification and `DEF-01`–`DEF-07` regression matrices:
1. **Stage 25.1 — Core Correctness Hardening (`DEF-01`–`DEF-07`)**: Fix `#264` (unanchored ordinals dropping `"11st"`/`"4.1st"` while keeping `"1st"`/`"21st"` suppressed), `#263` (`"1E3 m"`), `#283` (`"2-3k m"`), `"1.2×10⁻³ A"`, `"23 C."` sentence-final period handling, `"year-round"` hyphenated bleed, and `"(£18.5K) to £410K"` accounting range merge.
2. **Stage 26 — Registry Completeness & Prefixed Surfaces (`CAP-02`, `CAP-03`)**: `#183` (`"15 Mlitre/day"`), `hectare`, opt-in 2022 CGPM prefixes (`R`, `Q`, `r`, `q`), and extended ISO 4217 currency codes.
3. **Stage 27 — Compound Height/Time & Interleaved/Geometric Ranges (`CAP-04`, `CAP-05`)**: `#134`/`#280` (`6ft2in`, `6'2"`, `1 hour 30 minutes`, `4 years and 6 months`), `#207`, and `#158`.
4. **Stage 28 — Opt-In Extraction Extensions (`CAP-06`)**: `#226` (bare units), `#205` (vague ranges), `#168` (non-currency preceding units), `#25` (proper nouns), and `#6` fractional exponents (`^0.5`).
5. **Stage 29 — Python `Potion` & Unit Conversion (`CAP-07`, `CAP-08`)**: Optional `quantulum-rs[potion]` extra + training workflow documentation (`#116`) and optional `pint` / Rust conversion APIs (`#133`, `#3`).
6. **Stage 30 — Multilingual Architecture (`CAP-09`)**: Spanish (`#156`) and Russian (`#94`) locale registries.
