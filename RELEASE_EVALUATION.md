# RELEASE_EVALUATION.md — Stage 29.2 Accuracy & Upstream Parity Evaluation

- **Evaluated Commit**: `2a919eb` (`fix(core): resolve semantic reconciliation and multilingual correctness defects`)
- **Upstream Baseline**: `Quantulum3 v0.11.0` (`b43222fe450512346d443696a4dcdfec7817c292`, `backend=None` heuristic)
- **Environment**: Windows 11, Python `3.11.0`, `quantulum_rs 0.3.0` (`POTION_AVAILABLE = True`, ORT `1.22.0`), `quantulum3==0.11.0` (`inflect 7.6.0`, `num2words 0.5.14`, `jaraco-functools 4.6.0`, `pytest 9.2.0`), `torch 2.8.0+cpu`, `onnx 1.18.0`, `onnxruntime 1.20.1`, `tokenizers 0.21.4`.
- **Evaluation Harness**: [`tools/eval/release_eval.py`](tools/eval/release_eval.py)

## 1. Methodology & Metric Definitions

- **Extraction matching**: Predictions match expected quantities by `(surface == exp_surface and value_close)` or `(span_overlaps and value_close)` or `(value_close)` when surface/span are omitted, with `abs(pred - exp) <= 1e-6 * max(1.0, abs(exp))`. Unmatched predictions count as `FP`; missing expected items count as `FN`.
- **Raw vs. Semantic-Equivalence Accuracy**:
  - **Raw exact match**: `pred.unit.name in allowed_units` (`entity` checked identically).
  - **Semantic-equivalence match**: Allows only explicit documented pairs (`millilitre <-> cubic centimetre`, `millimetre of mercury <-> millimeter of mercury`, `milliampere-hour <-> milliampere hour`, `ton <-> short ton`, and `current <-> electric current`), never arbitrary dimensional equality (and Stage 29.3 removed `standard litre per minute <-> litre per minute` from semantic equivalence; the `11` `L/min` items in `expanded_eval_corpus.json` are tracked separately as corrected labels).
- **Span & Uncertainty**: Exact Unicode code-point half-open interval `(start, end)` and `1e-6` relative uncertainty tolerance.
- **Corpus Classification**: All 9 pre-existing corpora are classified as **regression / development datasets** (previously inspected during Stages 6–28). In `tests/fixtures/release_eval/`, `en_release_eval.json` is reclassified as **development-influenced** following the Stage 29.3 `CD-12` (`"a unit"`) fix, while `es_release_eval.json` and `ru_release_eval.json` remain clean frozen release corpora (all frozen labels untouched).

## 2. Existing Regression / Development Corpora

| Corpus | Lang | Backend | P | R | F1 | Unit Exact | Unit Semantic | Entity Exact | Structured |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `eval_corpus.json` | `en_US` | Heuristic | 1.0000 | 1.0000 | 1.0000 | 22/23 | 23/23 | 22/23 | — |
| `eval_corpus.json` | `en_US` | Potion | 1.0000 | 1.0000 | 1.0000 | 22/23 | 23/23 | 23/23 | — |
| `eval_corpus.json` | `en_US` | Upstream `0.11.0` | 0.9167 | 0.9565 | 0.9362 | 21/22 | 22/22 | 21/22 | — |
| `expanded_eval_corpus.json` | `en_US` | Heuristic | 1.0000 | 1.0000 | 1.0000 | 489/500 | 500/500 | 495/500 | — |
| `expanded_eval_corpus.json` | `en_US` | Potion | 1.0000 | 1.0000 | 1.0000 | 489/500 | 500/500 | 495/500 | — |
| `expanded_eval_corpus.json` | `en_US` | Upstream `0.11.0` | 0.9176 | 0.9360 | 0.9267 | 452/468 | 452/468 | 425/468 | — |
| `holdout_eval_corpus.json` | `en_US` | Heuristic | 1.0000 | 1.0000 | 1.0000 | 99/102 | 102/102 | 102/102 | — |
| `holdout_eval_corpus.json` | `en_US` | Potion | 1.0000 | 1.0000 | 1.0000 | 101/102 | 102/102 | 102/102 | — |
| `holdout_eval_corpus.json` | `en_US` | Upstream `0.11.0` | 0.9412 | 0.9412 | 0.9412 | 85/96 | 87/96 | 84/96 | — |
| `final_holdout_corpus.json` | `en_US` | Heuristic | 1.0000 | 1.0000 | 1.0000 | 46/47 | 47/47 | 47/47 | — |
| `final_holdout_corpus.json` | `en_US` | Potion | 1.0000 | 1.0000 | 1.0000 | 46/47 | 47/47 | 47/47 | — |
| `final_holdout_corpus.json` | `en_US` | Upstream `0.11.0` | 0.9184 | 0.9574 | 0.9375 | 33/45 | 34/45 | 35/45 | — |
| `contextual_disambiguation_corpus.json` | `en_US` | Heuristic | 1.0000 | 1.0000 | 1.0000 | 97/102 | 97/102 | 98/102 | 28/28 |
| `contextual_disambiguation_corpus.json` | `en_US` | Potion | 1.0000 | 1.0000 | 1.0000 | 94/102 | 94/102 | 95/102 | 28/28 |
| `contextual_disambiguation_corpus.json` | `en_US` | Upstream `0.11.0` | 0.8857 | 0.9118 | 0.8986 | 65/93 | 65/93 | 65/93 | — |
| `es_dev_corpus.json` | `es_ES` | Heuristic | 0.9412 | 0.9846 | 0.9624 | 64/64 | 64/64 | 6/6 | 9/9 |
| `es_eval_corpus.json` | `es_ES` | Heuristic | 0.9403 | 0.9844 | 0.9618 | 63/63 | 63/63 | 6/6 | 9/9 |
| `ru_dev_corpus.json` | `ru_RU` | Heuristic | 0.9733 | 1.0000 | 0.9865 | 73/73 | 73/73 | 5/5 | 8/8 |
| `ru_eval_corpus.json` | `ru_RU` | Heuristic | 0.9722 | 1.0000 | 0.9859 | 70/70 | 70/70 | 5/5 | 7/7 |

- **Stage 29.1 `CD-01` Audit (`expanded_eval_corpus.json`)**: Raw exact match is `489/500` because 11 items (`"Pump flow rate reached X L/min under Y bar."`) expect `"standard litre per minute"` from the pre-Stage-29.1 behavior; semantic/corrected accuracy is `500/500` (`litre per minute`). Frozen `es_eval_corpus.json` (`43FBCA73E97F4125C6B64E05ED42047A251AE0AF13B03E7A34D475C9FA1BAEEE`) and `ru_eval_corpus.json` (`E53D6B993B9A69C9503947B98AEAB628FF5A35573F318FDC4692FDE8598A8FF1`) hashes are unchanged.

## 3. Fresh Frozen Release Evaluation Corpus (`tests/fixtures/release_eval/`)

| File | Lang | Cases | SHA-256 | Backend | P | R | F1 | Value | Unit Exact | Unit Sem | Entity | Unc | Span | Structured |
| :--- | :--- | :---: | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `en_release_eval.json` | `en_US` | 150 | `80C5EBB5DF4BA1EC829FDFF15BF7A9462FF94B5C633A582D3B2EFEFCB985EB7A` | Heuristic | 0.9380 | 0.9758 | 0.9565 | 121/121 | 112/121 | 112/121 | 79/81 | 13/13 | 118/121 | 9/9 |
| `en_release_eval.json` | `en_US` | 150 | `80C5EBB5DF4BA1EC829FDFF15BF7A9462FF94B5C633A582D3B2EFEFCB985EB7A` | Potion | 0.9380 | 0.9758 | 0.9565 | 121/121 | 113/121 | 113/121 | 79/81 | 13/13 | 118/121 | 9/9 |
| `en_release_eval.json` | `en_US` | 150 | `80C5EBB5DF4BA1EC829FDFF15BF7A9462FF94B5C633A582D3B2EFEFCB985EB7A` | Upstream `0.11.0` | 0.8409 | 0.8952 | 0.8672 | 111/111 | 73/111 | 74/111 | 49/75 | 9/10 | 85/111 | — |
| `es_release_eval.json` | `es_ES` | 75 | `82B406910A19B6FA389B0A47158991887B7D0B3D6C54F0EB27132263094DF0D7` | Heuristic | 0.9787 | 0.9787 | 0.9787 | 46/46 | 46/46 | 46/46 | 29/29 | 2/2 | 44/46 | 6/7 |
| `ru_release_eval.json` | `ru_RU` | 75 | `E69CB8468879F33F9FE502747B5FE981DC7A847F85A02F3EB391952282B1F3F6` | Heuristic | 1.0000 | 1.0000 | 1.0000 | 47/47 | 46/47 | 46/47 | 45/45 | 2/2 | 47/47 | 7/7 |

### Key Failure & Triage Summary
- **Canonical naming vs. evaluation labels**: `"9.81 m/s²"` returns `"metre per square second"` (not `"metre per second squared"`) in both `en_US` and `ru_RU` (and upstream `0.11.0`).
- **Genuine newly discovered non-blocking limitations**:
  - `"100 try is not a unit."`: `"a unit"` is parsed as `1.0 atomic mass unit candela per square metre` (`u` + `nit`) (`CD-12`).
  - `"Sample size was 3.5k."`: `"3.5k"` parses as `3.5 kelvin` due to lowercase `k` symbol matching `kelvin` (`CD-13`).
  - `"Un día tranquilo en la ciudad."` (`es_ES`): indefinite `"Un día"` parses as `1.0 day` (`CD-14`).
  - `"50 coches eléctricos nuevos."` (`es_ES`): `counted_entities` captures `"coches eléctricos nuevos"` (`CD-15`).
  - `"En los años 60 era popular."` (`es_ES`): `is_es_decade` suppresses `"60"` completely (`[]`) vs English `"1990s"` (`1990.0 dimensionless`).

## 4. Neural Backend & Training Reproducibility

- **Diagnostics**: On `en_release_eval.json`, `Potion` handled all `24/24` ambiguous items with `0` fallbacks (`backend="potion"`, `used_fallback=False`), while `Heuristic` triggered fallback on `1/24` items.
- **Controlled override proof**: On `"Value: 20 F"`, `Heuristic` falls back to `degree fahrenheit` (`used_fallback=True`), whereas a controlled ONNX model trained via `quantulum-training` resolves `"Value: 20 F"` to `farad` (`backend="potion"`, `used_fallback=False`).
- **Training reproducibility**: Repeating `prepare_splits(..., seed=42)` and `train_and_export(..., seed=42)` on `tools/training/fixtures/smoke_units_en.json` produced **bitwise-identical** SHA-256 hashes across `model.onnx` (`74,447` B, `74a1c682...`), `tokenizer.json` (`2,626` B, `72cb9fea...`), `labels.json` (`69` B, `ff72396b...`), and `config.json` (`72` B, `59133b23...`), with `final_train_loss=0.001915`, `train_accuracy=1.0`, `val_accuracy=0.25` (smoke pipeline check only).

## 5. Reproduction Commands

```bash
# 1. Restored upstream 0.11.0 differential suite
pytest python/tests -v

# 2. Existing 9 corpora evaluation
python tools/eval/release_eval.py --corpora tests/fixtures/eval_corpus.json tests/fixtures/expanded_eval_corpus.json tests/fixtures/holdout_eval_corpus.json tests/fixtures/final_holdout_corpus.json tests/fixtures/contextual_disambiguation_corpus.json tests/fixtures/es_dev_corpus.json tests/fixtures/es_eval_corpus.json tests/fixtures/ru_dev_corpus.json tests/fixtures/ru_eval_corpus.json --backends heuristic potion upstream

# 3. Fresh 300-case frozen release evaluation
python tools/eval/release_eval.py --corpora tests/fixtures/release_eval/en_release_eval.json tests/fixtures/release_eval/es_release_eval.json tests/fixtures/release_eval/ru_release_eval.json --backends heuristic potion upstream

# 4. Training pipeline tests
pytest tools/training/tests/test_training_pipeline.py -v
```
