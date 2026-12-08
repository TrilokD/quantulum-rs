# UPSTREAM.md — Upstream Baseline & Reference

## Verified Upstream Metadata

| Field | Value | Verification Source |
| :--- | :--- | :--- |
| Repository | `https://github.com/nielstron/quantulum3` | `git clone` + `pyproject.toml` |
| Target Version | `0.11.0` | `pyproject.toml:7`, `git tag --points-at HEAD` |
| Pinned Commit | `b43222fe450512346d443696a4dcdfec7817c292` | `git checkout` (`Fix cfg dict unpacking in _build_pat_torch`) |
| License | MIT | `LICENSE:1-9`, `pyproject.toml:10` |
| Python Requirement | `>=3.11` | `pyproject.toml:14` |
| Core Runtime Dependencies | `inflect`, `num2words` | `pyproject.toml:15-18` |
| Optional `potion` / `classifier` Dependencies | `numpy`, `onnxruntime` (`python_version < '3.15'`), `tokenizers` | `pyproject.toml:50-61` |
| Optional `train` Dependencies | `huggingface-hub`, `numpy`, `onnx`, `onnxruntime`, `tokenizers`, `torch`, `wikipedia` | `pyproject.toml:64-72` |

## Upstream Authors & Attribution

From `AUTHORS:1-4` and `LICENSE:3`:
- Original author: Marco Lagi (`Quantulum`)
- Contributors/amendments: `sohrabtowfighi`, `grhawk`, `Rodrigo Castro`
- Maintainer (`quantulum3`): Niels Mündler (`nielstron`)

## Repository vs. PyPI Wheel Assets

A critical finding of this audit is that **the pinned git commit does not contain all runtime assets shipped in the PyPI wheel**:

- **In Git (`b43222f`)**:
  - Core Python modules: `quantulum3/*.py` and `quantulum3/_lang/en_US/*.py`
  - Unit & entity JSONs: `quantulum3/units.json` (74,311 B), `quantulum3/entities.json` (13,961 B), `quantulum3/_lang/en_US/units.json` (1,113 B), `quantulum3/_lang/en_US/entities.json` (2 B)
  - Word lists: `quantulum3/_lang/en_US/common-words.txt` (86,000 B), `quantulum3/_lang/en_US/common-units.txt` (143 B)
  - Training data: `quantulum3/_lang/en_US/train/usage.json` (1,081,977 B), `quantulum3/_lang/en_US/train/wiki.json` (553,635 B)
  - Test fixtures: `quantulum3/_lang/en_US/tests/quantities.json` (35,897 B), `quantities.ambiguity.json` (8,826 B), `expand.json` (720 B), `errors.json` (56 B), plus `data/test/disambiguation_challenge.json` and `data/test/natural_sentences.json`
- **Generated at build time (`scripts/build.py` / `.github/workflows/publish.yml`) and shipped in `quantulum3-0.11.0-py3-none-any.whl`**:
  - `quantulum3/_lang/en_US/common-words.json` (196,448 B)
  - `quantulum3/_lang/en_US/potion/model.onnx` (10,981,625 B — int8-quantized Potion+Attention ONNX model)
  - `quantulum3/_lang/en_US/potion/tokenizer.json` (683,666 B — from `minishlab/potion-base-8M`)
  - `quantulum3/_lang/en_US/potion/labels.json` (864 B)
  - `quantulum3/_lang/en_US/potion/config.json` (57 B)

## Supported Languages

`quantulum3` discovers languages dynamically from `quantulum3/_lang/` (`language.py:15-23`). In `0.11.0`, only **`en_US`** (aliased as `en`) is implemented.
