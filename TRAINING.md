# Optional Neural Disambiguator Training (`tools/training/`)

`quantulum-rs` ships an optional, isolated offline training, validation, and evaluation toolchain in [`tools/training/`](tools/training/) (`quantulum-training`) for producing ONNX disambiguation bundles compatible with [`crates/quantulum-potion`](crates/quantulum-potion/src/lib.rs) and Python `quantulum_rs.PotionBackend`.

## 1. Design Principles & Isolation

- **Zero core runtime impact**: Core `quantulum-rs` retains 5 direct runtime dependencies, MSRV `1.85.0`, and zero ML/Python dependencies.
- **Zero default wheel bloat**: Default `quantulum_rs` Python wheels include neither training dependencies nor ONNX Runtime.
- **Zero automatic downloads**: `quantulum-training` never downloads datasets, model weights, or HuggingFace tokenizers automatically. An offline `WordLevel` tokenizer can be built deterministically from the training corpus, or a local `tokenizer.json` can be supplied via `--tokenizer`.
- **English-only neural scope**: Consistent with `quantulum-potion`, neural disambiguation and training validation currently target `en_US` only. Spanish (`es_ES`) and Russian (`ru_RU`) neural disambiguation remain future capabilities.

## 2. Upstream Quantulum3 `v0.11.0` Audit Summary

Inspection of pinned upstream `Quantulum3 v0.11.0` (`b43222fe450512346d443696a4dcdfec7817c292`) confirms:

- **Legacy `sklearn` classifier removed**: `quantulum3/classifier.py` no longer contains the legacy TF-IDF / `scikit-learn` classifier; it retains only `ambiguous_units()`, Wikipedia download helpers, and page-cleaning utilities.
- **Current Potion training**: `quantulum3/scripts/train.py` and `quantulum3/model_disambiguation.py::train_potion` train a PyTorch attention encoder (`PAT`) over `minishlab/potion-base-8M` embeddings, export opset-17 ONNX (`ids`, `flags`, `rel`, `case` -> `logits`), optionally apply `quantize_dynamic(QuantType.QInt8)`, and write `model.onnx`, `tokenizer.json`, `labels.json`, and `config.json`.
- **Inference contract**: `crates/quantulum-potion/src/lib.rs` implements the exact `PotionBackend` featurization (`MAX_REL = 48`, `MAX_SPAN = 16`, `MAX_CHARS = 1500`) and validates `config.json`, `labels.json`, `tokenizer.json`, and `model.onnx`.

## 3. Dataset Schema & Validation

Datasets are `.json` arrays (or `{"examples": [...]}`) or `.jsonl` files where each record has:

| Field | Type | Required | Description |
|---|---|---|---|
| `text` | `string` | Yes | Non-empty context string |
| `label` | `string` | Yes | Canonical unit or entity name (e.g. `"degree fahrenheit"`, `"farad"`) |
| `surface` | `string \| null` | No | Ambiguous unit surface (e.g. `"F"`, `"A"`), or `null` for entity disambiguation |
| `span` | `[int, int] \| null` | No | Half-open Unicode code-point span `[start, end)` in `text` |
| `candidates` | `list[string] \| null` | No | Candidate labels; if present, must be unique and include `label` |
| `lang` | `string` | No (default `"en_US"`) | Must be `"en_US"` |
| `kind` | `string` | No (default `"unit"`) | `"unit"` or `"entity"` |
| `provenance` | `string` | Yes | Dataset origin identifier (e.g. `"clean-room-synthetic"`) |
| `license` | `string` | Yes | Verified permissive/compatible license (rejects empty/unknown/proprietary) |
| `split` | `"train" \| "val" \| "test" \| null` | No | Optional pre-assigned split |

`validate-data` rejects empty datasets, invalid spans, unsupported languages, unknown labels (when a label vocabulary is supplied), duplicate records, conflicting annotations for the same normalized context/span/surface, and cross-split leakage.

## 4. Reproducible CLI Workflow

Install the isolated package in a Python `>=3.10` environment:

```bash
pip install -e tools/training[torch,dev]
```

Run the pipeline on the clean-room smoke fixture [`tools/training/fixtures/smoke_units_en.json`](tools/training/fixtures/smoke_units_en.json):

```bash
# 1. Validate dataset schema, provenance, licenses, and leakage
quantulum-train validate-data tools/training/fixtures/smoke_units_en.json

# 2. Generate deterministic, leakage-free train/val/test splits + SHA-256 manifest
quantulum-train prepare tools/training/fixtures/smoke_units_en.json -o out/splits --seed 42

# 3. Train on CPU and export ONNX bundle (model.onnx, tokenizer.json, labels.json, config.json)
quantulum-train train --train out/splits/train.jsonl --val out/splits/val.jsonl -o out/potion_bundle --epochs 25

# 4. Validate exported bundle against the quantulum-potion contract
quantulum-train validate-bundle out/potion_bundle

# 5. Evaluate ONNX bundle (and compare against quantulum_rs heuristic + PotionBackend if installed)
quantulum-train evaluate out/potion_bundle out/splits/test.jsonl
```

## 5. Exported Artifact Bundle

`quantulum-train train` writes:

- `model.onnx`: Opset-17 ONNX model with dynamic `(batch, seq)` inputs `ids`, `flags`, `rel`, optional `case`, and output `logits` (`[batch, num_labels]`).
- `tokenizer.json`: HuggingFace `tokenizers` JSON (either `--tokenizer` or deterministically built offline).
- `labels.json`: Sorted canonical unit/entity label vocabulary.
- `config.json`: `{"text_mode": "raw", "use_case": true|false, "quantized": true|false}`.
- `training_manifest.json` and `checksums.sha256`: Hyperparameters, dataset SHA-256 hashes, metrics, and artifact checksums.
