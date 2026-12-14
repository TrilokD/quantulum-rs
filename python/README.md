# quantulum-rs (Python Bindings)

Fast, deterministic native Rust port of [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`) for extracting quantities, units, and uncertainties from English (`en_US`) text.

> **Installation**: Latest published release (`v0.2.0`) is available via `pip install quantulum-rs` ([PyPI](https://pypi.org/project/quantulum-rs/)). To build the `0.3.0` release candidate from source locally, run `maturin build --release --manifest-path python/Cargo.toml`.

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
```

## Features & Guarantees

- **Pure Rust core**: Zero Python runtime dependencies and zero ONNX Runtime requirement in the default wheel.
- **Stable ABI (`abi3-py310`)**: Compatible with CPython 3.10+.
- **Unicode scalar spans**: `Quantity.span` matches Python `str` character slicing (`text[start:end]`).
- **Thread-safe & GIL-free**: `parse`, `parse_many`, and `inline_parse*` release the Python GIL during Rust execution.
- **MIT Licensed**: Preserves upstream `quantulum` / `quantulum3` attribution (`LICENSE`, `AUTHORS`).
