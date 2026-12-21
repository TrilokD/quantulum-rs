# quantulum-rs (Python Bindings)

Fast, deterministic native Rust port of [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`, commit `b43222f`) for extracting quantities, units, conversions, and uncertainties (`en_US`, `es_ES`, `ru_RU`), with optional ONNX `PotionBackend` support.

> **Published on PyPI**: `quantulum-rs` `0.4.0` (`abi3-py310`, CPython 3.10+, zero runtime dependencies).

## Installation

```bash
pip install quantulum-rs
```

## Quick Start

```python
import quantulum_rs as qrs

# 1. English parsing (values, uncertainties, units, entities, Unicode spans)
qs = qrs.parse("The cable is 12.5 km long and weighs between 10 and 20 kg.")
print([(q.value, q.uncertainty, q.unit.name, q.unit.entity.name, q.span) for q in qs])
# -> [(12.5, None, 'kilometre', 'length', (13, 20)), (15.0, 5.0, 'kilogram', 'mass', (37, 57))]

# 2. Batch parsing (releases the Python GIL during Rust parsing)
batch = qrs.parse_many(["12.5 km", "The project cost USD 5000."])
print([[q.unit.name for q in row] for row in batch])
# -> [['kilometre'], ['united states dollar']]

# 3. Spanish (es_ES) and Russian (ru_RU)
es = qrs.parse("El tren circula a 1.234,56 km/h.", lang="es_ES")
print(es[0].value, es[0].unit.name)
# -> 1234.56 kilometre per hour

ru = qrs.parse("Масса посылки 12,5 кг.", lang="ru_RU")
print(ru[0].value, ru[0].unit.name)
# -> 12.5 kilogram

# 4. Native unit conversion
print(qrs.convert_value(72.0, "kilometre/hour", "metre/second"))
# -> 20.0
print(qrs.convert_temperature_difference(10.0, "degree Celsius", "degree fahrenheit"))
# -> 18.0
q_f = qrs.parse("25 ± 2 °C")[0].convert_to("degree fahrenheit")
print((q_f.value, q_f.uncertainty, q_f.unit.name))
# -> (77.0, 3.6, 'degree fahrenheit')

# 5. Opt-in structured extraction
st = qrs.parse_structured(
    "Measured in kilograms, the box is 10 cm x 20 cm and holds 50 electric cars."
)
print(st.bare_units[0].unit.name, len(st.geometric_dimensions[0].axes), st.counted_entities[0].noun)
# -> kilogram 2 electric cars
```

> **Multilingual Notes**: `supported_languages()` returns `["en_US", "es_ES", "ru_RU"]`. Spanish support targets `es_ES` conventions and does not constitute complete `es_CL` coverage (`GH #156`). Russian support (`GH #94`) uses explicit case/paucal/plural surface tables for `83` localized units plus SI prefix propagation without unrestricted Cyrillic/Latin transliteration. `PotionBackend` remains `en_US`-only.

## Features & Guarantees

- **Pure Rust core**: Zero Python runtime dependencies (`Requires-Dist: None`) and zero ONNX Runtime requirement in the default PyPI wheel.
- **Stable ABI (`abi3-py310`)**: Compatible with CPython 3.10+.
- **Unicode scalar spans**: `Quantity.span` matches Python `str` character slicing (`text[start:end]`).
- **Thread-safe & GIL-free**: `parse`, `parse_many`, `parse_structured`, and `inline_parse*` release the Python GIL during Rust execution (`2.28x` 8-thread Python speedup on `2,000` texts).
- **Performance**: `51.9x–389.4x` faster than `Quantulum3 0.11.0` across measured single-text and batch workloads (`21.410 MiB` vs `55.633 MiB` Peak Working Set; see [BENCHMARKS.md](../BENCHMARKS.md)).
- **MIT Licensed**: Preserves upstream `quantulum` / `quantulum3` attribution ([LICENSE](../LICENSE), [AUTHORS](../AUTHORS)).

## Optional Neural Disambiguation (`PotionBackend`)

Default PyPI wheels are built without ONNX Runtime or HuggingFace `tokenizers` (`POTION_AVAILABLE == False`) and do not bundle model weights. To build a neural-enabled wheel from source:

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

Optional offline ONNX training and dataset preparation tooling lives separately in [`tools/training/`](../tools/training/) (see [TRAINING.md](../TRAINING.md)).

## Documentation & Links

- [Python API Reference](../PYTHON_API.md) · [Root README](../README.md) · [Compatibility Guide](../COMPATIBILITY.md)
- [Benchmarks](../BENCHMARKS.md) · [Contributing](../CONTRIBUTING.md) · [Security Policy](../SECURITY.md)
