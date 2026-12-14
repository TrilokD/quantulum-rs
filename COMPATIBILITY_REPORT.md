# COMPATIBILITY_REPORT.md — Quantulum-rs v0.1.0 Compatibility Report

Reference baseline: `nielstron/quantulum3` `0.11.0`, commit `b43222fe450512346d443696a4dcdfec7817c292`, Python `3.13.14` (`inflect 7.6.0`).

> **Important**: Compatibility metrics are reported separately by category with exact denominators. No single combined compatibility percentage is claimed.

---

## 1. Upstream Test & Fixture Inventory (`quantulum3 0.11.0`)

- **Python test methods (`test_*`)**: **66** across 10 files (`test_classes.py`: 13, `test_classifier.py`: 8, `test_hypothesis.py`: 4, `test_load.py`: 10, `test_model_disambiguation.py`: 8, `test_no_classifier.py`: 3, `test_parse_ranges.py`: 5, `test_scripts.py`: 5, `test_setup.py`: 7, `extract_spellout_values.py`: 3).
- **Upstream JSON fixture entries**: `quantities.json` (**104**), `quantities.ambiguity.json` (**20**), `expand.json` (**7**), `errors.json` (**4**).
- **Classification**:
  - **Applicable & implemented**: Core data model/serialization (`test_classes.py`), registry loading/caching/custom (`test_load.py`, `test_setup.py`), range parsing (`test_parse_ranges.py`), spellout extraction (`extract_spellout_values.py`), `expand.json` (7/7), `errors.json` (4/4), and differential fixtures (`upstream_baseline.json`, `numeric_baseline.json`, `unit_baseline.json`, `postprocess_baseline.json`, `disambiguation_baseline.json`, `stage6_baseline.json`).
  - **Dataset-dependent**: `test_common_words` (requires `common-words.txt`), `no_classifier` Wikipedia word-overlap tests (require `wiki.json` CC BY-SA 4.0 + `usage.json`), `quantities.ambiguity.json` (20 entries).
  - **Neural-backend-dependent**: `test_classifier.py` (7/8 non-network), `test_model_disambiguation.py::PotionTest` (requires `potion/model.onnx`).
  - **Python-specific / Training-only**: `test_scripts.py` (5), `test_hypothesis.py` (4), `test_wikipedia_pages` (network).
  - **Upstream expected failures**: `test_quantity_comparison_fail_unit`, `test_quantity_comparison_fail_value` (2 `xfailed`).

---

## 2. Differential Test Statistics (with Exact Denominators)

| Category | Matched / Passed | Denominator | Notes / Reproduction |
| :--- | :--- | :--- | :--- |
| Registry counts & names (`upstream_baseline.json`) | **9 / 9** counts, **74 / 74** entities, **398 / 398** units | 9 / 74 / 398 | `cargo test --test parity_tests` |
| Serialization modes (`Entity`, `Unit`, `Quantity`) | **6 / 6** | 6 | `cargo test --test parity_tests` |
| `clean_text` normalization (`numeric_baseline.json`) | **6 / 6** | 6 | `cargo test --test numeric_parity_tests` |
| `extract_spellout_values` (`numeric_baseline.json`) | **45 / 45** | 45 | `cargo test --test numeric_parity_tests` |
| Numeric extraction (`numeric_baseline.json`) | **22 / 23** (+1 intentional `GH #87` `"2^4"`) | 23 | `cargo test --test numeric_parity_tests` |
| Unit & compound extraction (`unit_baseline.json`) | **40 / 42** (+2 intentional: `GH #212`, `"9.8 m/s/s"`) | 42 | `cargo test --test unit_parity_tests` |
| Custom unit extraction (`smoot` / `smt`) | **1 / 1** | 1 | `cargo test --test unit_parity_tests` |
| Post-processing & ranges (`postprocess_baseline.json`) | **33 / 33** + **4 / 4** `test_parse_ranges.py` | 33 + 4 | `cargo test --test postprocess_parity_tests` |
| Unambiguous end-to-end `parse()` (`disambiguation_baseline.json`) | **5 / 5** | 5 | `cargo test --test parser_disambiguation_tests` |
| Spoken & `inline_parse*` (`expand.json` + edge cases) | **7 / 7** `expand` + **5 / 5** spoken edges + **4 / 4** `errors.json` | 7 + 5 + 4 | `cargo test --test stage6_spoken_inline_tests` |

---

## 3. Intentional Compatibility Deviations

1. `Unit::eq` checks `dimensions.len()` (`ADR-004`).
2. `Quantity::to_json` rejects `NaN` / `±Infinity` with `QuantulumError::NonFiniteFloat` (`ADR-005`).
3. `Audit-01`: `"5 plus or minus 0.5 kg"` -> `5.0 ± 0.5 kilogram`.
4. `Audit-02`: `"2⁴"` -> `16.0`, `"5.5 × 10⁻³ kg/cm³"` -> `0.0055 kg/cm³`.
5. `GH #87`: `"10^6"` -> `1_000_000.0`, `"2^4"` -> `16.0`.
6. `GH #40`: `"one and one-half meters"` -> `1.5 metre`; `"Between one and one-half and two metres"` -> `1.75 ± 0.25 metre`.
7. `GH #212`: `"-34 cm / kg"` deterministically parses as `centimetre per kilogram`.
8. `"9.8 m/s/s"` combines repeated bases to `metre per square second` (`acceleration`).
9. `"-5 to -2 °C"` reconciles to `-3.5 ± 1.5 degree Celsius`.
10. `HeuristicDisambiguator` uses an independently authored lexical scorer by default rather than `wiki.json` (`ADR-014`).
11. **Stage 6.1 A1**: Trailing lowercase `" at"` (`ampere-turn`) after a multi-dimension unit when not followed by sentence punctuation/EOF is pruned (`"450 km/h at altitude..."` -> `"450 km/h"`), while preserving `"The coil has 5 at."` and `"5 At magnetomotive force"`.
12. **Stage 6.1 A2**: `am`/`pm` time-expression filtering is re-checked after Rule 9 re-reconciliation so `"5 pm in Chennai"` is filtered identically to `"5 pm"`.
13. **Stage 6.1 A3**: One-step derived-entity dimension expansion (`power * time -> (energy / time) * time -> energy`) resolves `Wh`, `kWh`, `MWh`, and `watt hours` to entity `"energy"` while keeping `Wh/m²` distinct from both `"energy"` and `"irradiance"`.

---

## 4. Independent Evaluation Corpus Results

### 4a. Frozen 10-Domain Corpus (`tests/fixtures/eval_corpus.json`)

Frozen 10-domain + ambiguous evaluation corpus (**11** texts, **23** expected quantities across scientific, engineering, product, financial, invoices, medical, transportation, cooking, everyday false positives, noisy OCR, and genuine ambiguity):
- **Stage 6.1**: `TP = 23`, `FP = 0`, `FN = 0`, **Precision** = `23/23` (**1.0000**), **Recall** = `23/23` (**1.0000**), **F1** = **1.0000**, **Unit Accuracy** = `22/23` (**0.9565**), **Entity Accuracy** = `22/23` (**0.9565**).
  - Remaining 2 taxonomy/disambiguation mismatches reflect upstream `quantulum3 0.11.0` behavior (`"250 ml"` -> `"cubic centimetre"`, `"20 kt"` -> `"kiloton"` / `"energy"` without ML classifier).
- *(Stage 6 pre-hardening baseline for reference: `TP = 22`, `FP = 2`, `FN = 1`, `P = 0.9167`, `R = 0.9565`, `F1 = 0.9362`, `Unit Acc = 0.9545`, `Entity Acc = 0.9091`.)*

### 4b. Expanded Synthetic Corpus (`tests/fixtures/expanded_eval_corpus.json` — Stage 6.1 Development/Regression Corpus)

Independently authored 390-text corpus (**390** texts, **500** expected quantities, **110** negative examples, **60** ambiguous measurements, SHA-256 `caf463adfe774c9320c27a5cb22e9fe4f49c094267e52661332c7e49da3e2fae`, run via `cargo test --test expanded_eval_tests`):
- **Rust Stage 7**: `TP = 500`, `FP = 0`, `FN = 0`, **Precision** = `1.0000`, **Recall** = `1.0000`, **F1** = `1.0000`, **Unit Accuracy** = `500/500` (**1.0000**), **Entity Accuracy** = `495/500` (**0.9900**, generator label `"electric current"` vs `entities.json` `"current"`).
- **Python `quantulum3 0.11.0` Heuristic**: `TP = 468`, `FP = 42`, `FN = 32`, **Precision** = `0.9176`, **Recall** = `0.9360`, **F1** = `0.9267`, **Unit Accuracy** = `452/468` (**0.9658**), **Entity Accuracy** = `425/468` (**0.9081**).
- **Rust/Python Agreement**: Extraction = `348/390` (`0.8923`), Full semantic = `316/390` (`0.8103`).

### 4c. Stage 7 Regression Corpus (`tests/fixtures/holdout_eval_corpus.json` — Reclassified from Holdout)

Originally frozen before Stage 7 (`78` non-templated texts, `102` expected quantities, `20` negative examples, `15` ambiguous examples, SHA-256 `a539cfdf...`); reclassified as a Stage 7 regression corpus after Stage 7.2 fixes were informed by its failures (`($42.5M)`, `11 pm local time`, `x86_64`):
- **Rust Heuristic (Stage 7.2)**: `TP = 99`, `FP = 3`, `FN = 3`, **Precision** = `0.9706`, **Recall** = `0.9706`, **F1** = `0.9706`, **Unit Accuracy** = `96/99` (**0.9697**), **Entity Accuracy** = `98/99` (**0.9899**), **Exact-Span Accuracy** = `99/99` (**1.0000**). *(Pre-Stage-7.2 baseline: `TP = 98, FP = 6, FN = 4, F1 = 0.9515`.)*
- **Python `quantulum3 0.11.0` Heuristic**: `TP = 88`, `FP = 14`, `FN = 14`, **Precision** = `0.8627`, **Recall** = `0.8627`, **F1** = `0.8627`, **Unit Accuracy** = `82/88` (**0.9318**), **Entity Accuracy** = `81/88` (**0.9205**), **Exact-Span Accuracy** = `88/88` (**1.0000**).
- **Python Neural (`potion`)**: Not locally available in pinned upstream checkout `b43222f` (`model.onnx` absent, offline mode).
- **Rust/Python Agreement**: Extraction = `65/78` (`0.8333`), Full semantic = `58/78` (`0.7436`).

### 4d. Final Untouched Holdout Corpus (`tests/fixtures/final_holdout_corpus.json`)

Frozen before evaluation and never tuned against (`35` non-templated texts, `47` expected quantities, `8` negative examples, `8` ambiguous examples, SHA-256 `39192e98c0588914b349820c82b348af05fe99638353c1345d28b6213ff144ae`):
- **Rust Heuristic**: `TP = 40`, `FP = 7`, `FN = 7`, **Precision** = `0.8511`, **Recall** = `0.8511`, **F1** = `0.8511`, **Unit Accuracy** = `39/40` (**0.9750**), **Entity Accuracy** = `40/40` (**1.0000**), **Exact-Span Accuracy** = `40/40` (**1.0000**).
- **Python `quantulum3 0.11.0` Heuristic**: `TP = 37`, `FP = 12`, `FN = 10`, **Precision** = `0.7551`, **Recall** = `0.7872`, **F1** = `0.7708`, **Unit Accuracy** = `32/37` (**0.8649**), **Entity Accuracy** = `33/37` (**0.8919**), **Exact-Span Accuracy** = `37/37` (**1.0000**).
- **Rust/Python Agreement**: Extraction = `27/35` (`0.7714`), Full semantic = `23/35` (`0.6571`).

### 4e. Upstream 135-Fixture Audit (`quantulum3 0.11.0`)

- **`quantities.json` (104)**: Python heuristic `96/104`; Rust Stage 7 was `85/104` exact + `7` stale-label parity + `2` Stage 6.1 A3 improvements + `10` parity gaps. In Stage 8, **6/10** parser gaps (`six weeks'`, `four times per week`, `8x2^10 bits`, `10 000 dollars`, `a ⅓ cup`, `three million, two hundred & forty`) are fixed and verified (`tests/defect_correction_tests.rs`), leaving only the `3` `common-words.txt`-dependent items (`30 by`, `13 units`, `a unit`) and the `1` upstream `ValueError` float-parse quirk (`245 23 yen`).
- **`quantities.ambiguity.json` (20)**: Python heuristic (`wiki.json`+`usage.json`) `12/20`; Rust default lexical heuristic `10/20`.
- **`expand.json` (7)**: `7/7` pass (`stage6_spoken_inline_tests.rs`).
- **`errors.json` (4)**: `4/4` non-panicking parity (`stage6_spoken_inline_tests.rs`).

### 4f. Stage 8 4-Backend Neural vs Heuristic Evaluation (`crates/quantulum-potion`, `quantulum3==0.11.0` wheel `potion` artifacts)

| Corpus | Backend | TP | FP | FN | Precision | Recall | F1 | Unit Acc | Entity Acc |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `eval_corpus.json` (23) | Rust Heuristic | 23 | 0 | 0 | 1.0000 | 1.0000 | 1.0000 | 95.65% (22/23) | 95.65% (22/23) |
| `eval_corpus.json` (23) | **Rust Neural (`PotionDisambiguator`)** | 23 | 0 | 0 | **1.0000** | **1.0000** | **1.0000** | 95.65% (22/23) | **100.00% (23/23)** |
| `eval_corpus.json` (23) | Python `0.11.0` Heuristic | 22 | 2 | 1 | 0.9167 | 0.9565 | 0.9362 | 95.45% (21/22) | 95.45% (21/22) |
| `eval_corpus.json` (23) | Python `0.11.0` Neural (`PotionBackend`) | 22 | 2 | 1 | 0.9167 | 0.9565 | 0.9362 | 95.45% (21/22) | 95.45% (21/22) |
| `expanded_eval_corpus.json` (500) | Rust Heuristic | 500 | 0 | 0 | 1.0000 | 1.0000 | 1.0000 | 100.00% (500/500) | 99.00% (495/500) |
| `expanded_eval_corpus.json` (500) | **Rust Neural (`PotionDisambiguator`)** | 500 | 0 | 0 | **1.0000** | **1.0000** | **1.0000** | **100.00% (500/500)** | **99.00% (495/500)** |
| `expanded_eval_corpus.json` (500) | Python `0.11.0` Heuristic | 468 | 42 | 32 | 0.9176 | 0.9360 | 0.9267 | 96.58% (452/468) | 90.81% (425/468) |
| `expanded_eval_corpus.json` (500) | Python `0.11.0` Neural (`PotionBackend`) | 468 | 42 | 32 | 0.9176 | 0.9360 | 0.9267 | 100.00% (468/468) | 94.23% (441/468) |
| `holdout_eval_corpus.json` (102) | Rust Heuristic | 99 | 3 | 3 | 0.9706 | 0.9706 | 0.9706 | 96.97% (96/99) | 98.99% (98/99) |
| `holdout_eval_corpus.json` (102) | **Rust Neural (`PotionDisambiguator`)** | 99 | 3 | 3 | **0.9706** | **0.9706** | **0.9706** | **98.99% (98/99)** | **98.99% (98/99)** |
| `holdout_eval_corpus.json` (102) | Python `0.11.0` Heuristic | 88 | 14 | 14 | 0.8627 | 0.8627 | 0.8627 | 93.18% (82/88) | 92.05% (81/88) |
| `holdout_eval_corpus.json` (102) | Python `0.11.0` Neural (`PotionBackend`) | 88 | 14 | 14 | 0.8627 | 0.8627 | 0.8627 | 98.86% (87/88) | 96.59% (85/88) |

---

## 5. Deferred & Unsupported APIs

- **Deferred to later stage**: Python distribution of `quantulum-potion` (ONNX neural disambiguation remains available in Rust via `crates/quantulum-potion`), cross-platform CI & PyPI/crates.io release automation (Stage 10).
- **Not implemented**: Non-`en_US` languages (upstream `0.11.0` also only ships `en_US`).
- **Stage 9–15 Python Bindings**: Verified via `pytest` (`10/10` passing against `quantulum_rs-0.1.0-cp310-abi3-win_amd64.whl` + `quantulum3==0.11.0`; `9/9` + `1 skipped` in clean Python `3.10.0` with `pytest 8.3.5` and Python `3.13.14` with `pytest 9.2.0`), `23/23` TP (`0` FP, `0` FN) on `eval_corpus.json`, and `eval_compare.py` across all 4 evaluation corpora (`final_holdout_corpus.json` Rust `F1 = 0.8511` vs Python `0.11.0` `F1 = 0.7708`). See [PYTHON_API.md](PYTHON_API.md) and [RELEASE_VALIDATION_V0.2.0.md](RELEASE_VALIDATION_V0.2.0.md).
- **Stage 22 (`v0.3.0` RC `3b931d6`) Validation**: `eval_compare.py` improves `final_holdout_corpus.json` to `TP=40 FP=6 FN=7 P=0.8696 R=0.8511 F1=0.8602` (`span=40/40`) while maintaining `eval_corpus.json` (`F1=1.0000`), `expanded_eval_corpus.json` (`F1=1.0000`), and `holdout_eval_corpus.json` (`F1=0.9706`). Python `pytest` passes `13/13` in `quantulum3-venv` and `12 passed, 1 skipped` in clean Python `3.10.0` and `3.13.14`. See [RELEASE_VALIDATION_V0.3.0.md](RELEASE_VALIDATION_V0.3.0.md).
