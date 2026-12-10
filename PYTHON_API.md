# PYTHON_API.md — `quantulum_rs` Python API & Compatibility Matrix

> **Distribution Status**: Published on [PyPI](https://pypi.org/project/quantulum-rs/) as `quantulum-rs` (`0.2.0`, `pip install quantulum-rs`; `abi3-py310` wheels). Local source builds use `maturin build --release --manifest-path python/Cargo.toml`.

## 1. Quick Usage

```python
from quantulum_rs import (
    QuantulumParser,
    inline_parse,
    inline_parse_and_expand,
    inline_parse_and_replace,
    parse,
    parse_many,
    parser as compat_parser,
)

quantities = parse("The battery has a capacity of 65 Wh.")
for q in quantities:
    print(q.value, q.unit.name, q.unit.entity.name, q.span)

# Batch parsing (releases the Python GIL during Rust parsing)
results = parse_many(["12.5 km", "Operating profit climbed to $1.85B."])

# Custom isolated parser (never mutates global state)
custom = QuantulumParser(common_words=["by", "units"])
```

## 2. Upstream `quantulum3` (`0.11.0`) API Compatibility Matrix

| Upstream `quantulum3` API | `quantulum_rs` Status | Classification | Notes |
| :--- | :--- | :--- | :--- |
| `parser.parse(text, lang="en_US")` | `quantulum_rs.parse` & `quantulum_rs.parser.parse` | **Directly supported** | `lang="en_US"` only; `classifier_path` omitted (use `QuantulumParser`) |
| `parser.inline_parse(text)` | `quantulum_rs.inline_parse` & `parser.inline_parse` | **Directly supported** | Preserves Unicode scalar offsets |
| `parser.inline_parse_and_replace(text)` | `quantulum_rs.inline_parse_and_replace` | **Directly supported** | Replaces spans with spoken strings |
| `parser.inline_parse_and_expand(text)` | `quantulum_rs.inline_parse_and_expand` | **Directly supported** | Alias of `inline_parse_and_replace` |
| `parse_many(texts)` | `quantulum_rs.parse_many` & `QuantulumParser.parse_many` | **Rust/Python adaptation** | Order-preserving batch parsing, releases GIL, bounded to `1_000_000` texts |
| `Quantity`, `Unit`, `Entity`, `Dimension` | Exposed in `quantulum_rs` | **Directly supported (frozen)** | `Quantity` is intentionally unhashable (`f64`); `Dimension`/`Entity`/`Unit` are hashable |
| `to_dict`, `from_dict`, `to_json`, `from_json`, `to_spoken`, `with_vals` | Exposed on `Quantity`/`Unit`/`Entity`/`Dimension` | **Directly supported / minor spoken diff** | Rejects non-finite floats (`NaN`/`Inf`) with `ValueError`; minor `to_spoken` `and`/comma/`, zero cents` diffs |
| Custom units/entities & `common-words` | `QuantulumParser(entities_json=..., units_json=..., common_words=..., context_dataset_json=...)` | **Idiomatic adaptation** | Isolated immutable instances with `RegistryLimits`, `CommonWordsLimits`, `ContextDatasetLimits` |
| `USE_GENERAL_UNITS` / global mutable state | Removed (`use_general_units` per `QuantulumParser`) | **Intentional deviation** | Thread-safe isolated parser instances instead of mutable module globals |
| `classifier_path` / `PotionBackend` | Deferred for Python | **Optional neural (deferred in Python)** | Preserved in isolated Rust crate `crates/quantulum-potion`; default wheel has zero ONNX Runtime deps |
| `load.*`, `disambiguate.*`, internal regex helpers | Not exposed | **Unsupported / deferred** | Internal pipeline helpers are encapsulated in Rust |

## 3. Error Translation

- Invalid `lang != "en_US"`, malformed JSON, invalid custom registries, non-finite floats (`NaN`/`±Infinity`), or invalid spans raise `ValueError`.
- Invalid Python argument types (e.g., non-`str` input or batch element) raise `TypeError`.
- Resource-limit violations (`RegistryLimits`, `CommonWordsLimits`, `ContextDatasetLimits`, `MAX_BATCH_TEXTS = 1_000_000`) raise `MemoryError`.

## 4. Thread Safety & GIL Management

All parsing methods (`parse`, `parse_many`, `inline_parse*`, and `QuantulumParser.*`) detach from the Python GIL via `py.detach(...)` during Rust computation and reattach only to construct Python objects or raise exceptions. `QuantulumParser` is immutable (`frozen`) and safe to share across threads (`ThreadPoolExecutor`).
