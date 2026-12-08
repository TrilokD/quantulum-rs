# LICENSING.md — Licensing, Provenance & Redistribution Audit

## Summary

While `quantulum3` itself is licensed under the **MIT License** (`LICENSE:1-9`), **not all bundled or build-time assets are covered by MIT**. Several training/evaluation datasets and pretraining pipelines involve **CC BY-SA 4.0** (Wikipedia), **ODC-BY 1.0** (FineWeb-Edu), or **LLM-generated text** (`"source": "claude"` in `usage.json`), which require careful separation from the core MIT-licensed `quantulum-rs` crate.

## Asset-by-Asset Provenance Audit

| Asset | Location / Source | Provenance | License | Redistribution Verdict |
| :--- | :--- | :--- | :--- | :--- |
| Core Python source | `quantulum3/*.py`, `_lang/en_US/*.py` | Marco Lagi, `nielstron`, contributors | **MIT** | **OK** — Preserve `LICENSE` and `AUTHORS` |
| Unit & entity definitions | `units.json`, `entities.json`, `_lang/en_US/units.json`, `entities.json` | Authored for `quantulum` / `quantulum3` (contains Wikipedia URI slugs like `"Dimensionless_quantity"`, `"Kibibyte"`, not article text) | **MIT** (part of upstream repo) | **OK** — Safe to embed in `quantulum-rs` |
| Common words list | `_lang/en_US/common-words.txt` | `first20hours/google-10000-english` (per line 1 comment) | **MIT** (verified via GitHub/web search) | **OK** — Include upstream attribution |
| `minishlab/potion-base-8M` | HuggingFace (`PotionBackend.HF_MODEL`) | Minish Lab Model2Vec static embeddings & `tokenizer.json` | **MIT** (verified on HuggingFace) | **OK** — Compatible with MIT |
| `wiki.json` | `_lang/en_US/train/wiki.json` | Scraped English Wikipedia articles (`https://en.wikipedia.org/wiki/...`) via `scripts/download_wiki.py` | **CC BY-SA 4.0** (Wikipedia text) | **BLOCKER for MIT core** — Do NOT embed `wiki.json` in an MIT crate! |
| `usage.json` | `_lang/en_US/train/usage.json` | Curated & synthetic sentences, many tagged `"source": "claude"` | **Unclear / Mixed provenance** (upstream MIT repo, but AI-generated text + unclear third-party terms) | **CAUTION** — Do NOT embed in core crate; use only as offline reference/training if verified |
| `pretrain_potion.py` corpus | `HuggingFaceFW/fineweb-edu` + `wikimedia/wikipedia` | FineWeb-Edu (ODC-BY 1.0) + Wikipedia (CC BY-SA 4.0) | **ODC-BY 1.0 / CC BY-SA 4.0** | **N/A at runtime** (pretraining only; not needed in Rust core) |
| `model.onnx` (PyPI wheel) | `quantulum3/_lang/en_US/potion/model.onnx` | Int8 ONNX weights trained on `potion-base-8M` + FineWeb-Edu + `wiki.json` + `usage.json` | **MIT** (per wheel metadata), though trained on CC BY-SA / ODC-BY text | **CONDITIONAL** — Keep out of core crate; load optionally from user-supplied path or separate feature/artifact with clear notice |

## Impact on Heuristic Disambiguation (`no_classifier.py`)

**Important Blocker Identified**:
In `quantulum3`, the fallback heuristic (`no_classifier.py:19`, `load.py:586-595`) calls `load.training_set(lang)`, which reads **both** `train/usage.json` and `train/wiki.json` at runtime to compute word-overlap counts!

If `quantulum-rs` embeds `wiki.json` directly in the MIT-licensed crate, it would redistribute **CC BY-SA 4.0** Wikipedia text inside an MIT crate, creating a ShareAlike / license-compatibility conflict.

### Proposed Alternatives for `quantulum-rs`
1. **Independently Authored Default Lexical Heuristic + Optional External `ContextDataset` (Implemented in Stage 5)**: `HeuristicDisambiguator` uses an independently authored MIT-safe lexical scorer by default, and accepts externally supplied `ContextDataset` JSON files (`ContextDataset::from_json_with_limits`) at runtime without embedding `wiki.json` or `usage.json`.
2. **External Data Pack**: For strict differential testing against `quantulum3 0.11.0`, load the upstream training JSONs from a user-provided path (outside the crate's published source).
3. **Optional Neural Backend (`crates/quantulum-potion`)**: Do not bundle `model.onnx` inside `quantulum-rs` or `crates/quantulum-potion` (also avoids the ~11 MB binary bloat). `crates/quantulum-potion` is an isolated crate that loads `model.onnx`, `tokenizer.json`, `labels.json`, and `config.json` from a user-supplied local directory (`PotionDisambiguator::from_dir`) with zero runtime network calls.

## Rust Dependency License Compatibility

Core `quantulum-rs` (5 direct dependencies, 50 locked packages) uses only permissive licenses (`MIT`, `Apache-2.0`, `Unicode-3.0`):
- `indexmap`, `regex`, `serde`, `serde_json`, `thiserror` (`MIT OR Apache-2.0`)

Optional isolated `crates/quantulum-potion` adds:
- `ort` (`2.0.0-rc.10`, `MIT OR Apache-2.0`, `load-dynamic` CPU provider)
- `tokenizers` (`0.21.4`, `Apache-2.0`, `default-features = false, features = ["fancy-regex"]`)
- `libloading` (`0.8.9`, `ISC` — OSI & FSF approved, transitive via `ort` `load-dynamic`)
- `pyo3` (`0.30.1`, `MIT OR Apache-2.0`, isolated `python/` bindings crate)
- `target-lexicon` (`0.13.6`, `Apache-2.0 WITH LLVM-exception`, transitive build dep of `pyo3-build-config`)
