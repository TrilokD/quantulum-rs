# quantulum-rs (Python Bindings)

Fast, deterministic native Rust port of [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`) for extracting quantities, units, conversions, and uncertainties (`en_US`, `es_ES`, `ru_RU`), with optional ONNX `PotionBackend` support.

> **Installation**: Latest published release (`v0.3.0`) is available via `pip install quantulum-rs` ([PyPI](https://pypi.org/project/quantulum-rs/)). To build `0.4.0` from source locally, run `maturin build --release --manifest-path python/Cargo.toml` (or add `--features potion` for optional ONNX `PotionBackend` support).

## Quick Start

```python
from quantulum_rs import QuantulumParser, inline_parse, parse, parse_many

quantities = parse("The battery has a capacity of 65 Wh.")
for q in quantities:
    print(q.value, q.unit.name, q.unit.entity.name, q.span)

# Batch parsing (releases the Python GIL during Rust parsing)
batch = parse_many(["12.5 km", "Operating profit climbed to $1.85B"])

# Inline spoken annotation
print(inline_parse("I walked 5k miles"))
# -> "I walked 5k miles {five thousand miles}"

# Isolated custom parser instance
parser = QuantulumParser(common_words=["by", "unit"])

# Spanish (es_ES) and Russian (ru_RU) parsing
es_qs = parse("La distancia es de 1.234,56 kilómetros.", lang="es_ES")
print(es_qs[0].value, es_qs[0].unit.name)  # 1234.56 "kilometre"

ru_qs = parse("Высота башни 1\u00a0234,56 м.", lang="ru_RU")
print(ru_qs[0].value, ru_qs[0].unit.name)  # 1234.56 "metre"
```

> **Multilingual Notes**: `supported_languages()` returns `["en_US", "es_ES", "ru_RU"]`. Spanish support targets `es_ES` conventions and does not constitute complete `es_CL` coverage (`GH #156`). Russian support (`GH #94`) uses explicit case/paucal/plural surface tables and SI prefix propagation without Cyrillic/Latin transliteration. `PotionBackend` remains `en_US`-only.

## Features & Guarantees

- **Pure Rust core**: Zero Python runtime dependencies and zero ONNX Runtime requirement in the default wheel.
- **Stable ABI (`abi3-py310`)**: Compatible with CPython 3.10+.
- **Unicode scalar spans**: `Quantity.span` matches Python `str` character slicing (`text[start:end]`).
- **Thread-safe & GIL-free**: `parse`, `parse_many`, and `inline_parse*` release the Python GIL during Rust execution.
- **MIT Licensed**: Preserves upstream `quantulum` / `quantulum3` attribution (`LICENSE`, `AUTHORS`).

## Optional Neural Disambiguation (`PotionBackend`)

Default wheels are built without ONNX Runtime or HuggingFace `tokenizers` (`POTION_AVAILABLE == False`) and do not bundle model weights. To build a neural-enabled wheel from source:

```bash
maturin build --release --locked --manifest-path python/Cargo.toml --features potion
```

When using a neural-enabled wheel (`is_potion_available() == True`), provide a local Potion model directory (`model.onnx`, `tokenizer.json`, `labels.json`, optional `config.json`) and an ONNX Runtime (`1.22`+) shared library via `ort_dylib_path` or `ORT_DYLIB_PATH`:

```python
from quantulum_rs import POTION_AVAILABLE, PotionBackend, QuantulumParser

if POTION_AVAILABLE:
    backend = PotionBackend(
        "path/to/potion-model-dir",
        ort_dylib_path="path/to/onnxruntime.dll",  # or set ORT_DYLIB_PATH
    )
    parser = QuantulumParser(potion_backend=backend)
    print(parser.parse("Capacitor rated at 12.5 F.")[0].unit.name)  # -> "farad"
    print(parser.parse("The oven operates at 350 F.")[0].unit.name)  # -> "degree fahrenheit"
```

Note: Default `quantulum_rs` wheels only provide deterministic heuristic disambiguation (and optional ONNX `PotionBackend` inference with `--features potion`). Optional, isolated offline ONNX training and dataset preparation tooling is available separately in [`tools/training/`](../tools/training/) (see [`TRAINING.md`](../TRAINING.md)).


## Unit Conversion (Stage 27.2)

```python
from quantulum_rs import can_convert, convert_value, convert_temperature_difference, parse

assert can_convert("kilometre", "metre")
print(convert_value(72.0, "kilometre/hour", "metre/second"))  # 20.0
print(convert_temperature_difference(10.0, "degree Celsius", "degree fahrenheit"))  # 18.0

q = parse("25 ± 2 °C")[0]
q_f = q.convert_to("degree fahrenheit")  # 77.0 ± 3.6 degree fahrenheit
```
