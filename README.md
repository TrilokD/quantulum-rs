# quantulum-rs

[![Core CI](https://github.com/TrilokD/quantulum-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/ci.yml)
[![Neural CI](https://github.com/TrilokD/quantulum-rs/actions/workflows/neural.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/neural.yml)
[![Python CI](https://github.com/TrilokD/quantulum-rs/actions/workflows/python.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/python.yml)
[![Security Audit](https://github.com/TrilokD/quantulum-rs/actions/workflows/security.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/security.yml)

**`quantulum-rs`** (`v0.4.0` on [crates.io](https://crates.io/crates/quantulum-rs) · [`quantulum-potion`](https://crates.io/crates/quantulum-potion) · [PyPI](https://pypi.org/project/quantulum-rs/)) is a fast, deterministic, pure-Rust library (with Python bindings) for extracting measurements—numeric values, units, physical entities, uncertainties, and exact character spans—from unstructured text.

It is an unofficial, compatibility-first native Rust port of Python [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`, commit `b43222f`), preserving upstream attribution ([AUTHORS](AUTHORS), [LICENSE](LICENSE)).

## Why `quantulum-rs`?

- **Scientific & Technical Text**: Extract compound units (`9.8 m/s²`, `5 kg/(m*s^2)`), fractional dimensions (`10 m^(1/2)`), scientific notation (`1.2×10⁻³ A`, `1E3 m`), and uncertainties (`25 ± 2 °C`).
- **Document Processing & Data Extraction**: Normalize spelled-out numbers, ranges (`10 to 20 kg`), `155` active ISO 4217 currencies (`USD 100`, `($42.5M)`), and Unicode scalar spans (`text[start:end]`) across long documents.
- **Measurement Normalization & Conversion**: Convert extracted quantities and unit expressions natively (`kilometre per hour` -> `metre per second`, affine temperatures `°C` <-> `°F` <-> `K`) without external conversion libraries.
- **NLP Pipelines**: Deterministic offline heuristic disambiguation by default (`#![forbid(unsafe_code)]`, `5` direct Rust dependencies, zero Python/ML runtime requirements), with optional ONNX neural disambiguation (`quantulum-potion`).

---

## Quick Installation

### Rust

```bash
cargo add quantulum-rs
```

Optional ONNX neural disambiguation crate:

```bash
cargo add quantulum-potion
```

### Python (`abi3-py310`, CPython 3.10+)

```bash
pip install quantulum-rs
```

---

## Minimal Working Examples

### Rust

```rust
use quantulum_rs::{convert_value, parse, parse_structured, parse_with_language};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. English parsing (values, units, entities, ranges, spans)
    let en = parse("The cable is 12.5 km long and weighs between 10 and 20 kg.")?;
    assert_eq!(en.len(), 2);
    assert_eq!(en[0].value, 12.5);
    assert_eq!(en[0].unit.name, "kilometre");
    assert_eq!(en[0].unit.entity.name, "length");
    assert_eq!(en[1].value, 15.0);
    assert_eq!(en[1].uncertainty, Some(5.0));

    // 2. Spanish (es_ES) and Russian (ru_RU)
    let es = parse_with_language("El tren circula a 1.234,56 km/h.", "es_ES")?;
    assert_eq!(es[0].value, 1234.56);
    assert_eq!(es[0].unit.name, "kilometre per hour");

    let ru = parse_with_language("Масса посылки 12,5 кг.", "ru_RU")?;
    assert_eq!(ru[0].value, 12.5);
    assert_eq!(ru[0].unit.name, "kilogram");

    // 3. Native unit conversion
    let m_per_s = convert_value(72.0, "kilometre/hour", "metre/second")?;
    assert!((m_per_s - 20.0).abs() < 1e-12);

    // 4. Opt-in structured extraction (bare units, geometric dimensions, counted entities)
    let structured = parse_structured(
        "Measured in kilograms, the box is 10 cm x 20 cm and holds 50 electric cars.",
    )?;
    assert_eq!(structured.bare_units[0].unit.name, "kilogram");
    assert_eq!(structured.geometric_dimensions[0].axes.len(), 2);
    assert_eq!(structured.counted_entities[0].value, 50.0);
    Ok(())
}
```

### Python

```python
import quantulum_rs as qrs

# 1. English parsing
qs = qrs.parse("The cable is 12.5 km long and weighs between 10 and 20 kg.")
print([(q.value, q.uncertainty, q.unit.name, q.unit.entity.name, q.span) for q in qs])
# -> [(12.5, None, 'kilometre', 'length', (13, 20)), (15.0, 5.0, 'kilogram', 'mass', (37, 57))]

# 2. Spanish (es_ES) and Russian (ru_RU)
es = qrs.parse("El tren circula a 1.234,56 km/h.", lang="es_ES")
print(es[0].value, es[0].unit.name)
# -> 1234.56 kilometre per hour

ru = qrs.parse("Масса посылки 12,5 кг.", lang="ru_RU")
print(ru[0].value, ru[0].unit.name)
# -> 12.5 kilogram

# 3. Native unit conversion
print(qrs.convert_value(72.0, "kilometre/hour", "metre/second"))
# -> 20.0
q_f = qrs.parse("25 ± 2 °C")[0].convert_to("degree fahrenheit")
print((q_f.value, q_f.uncertainty, q_f.unit.name))
# -> (77.0, 3.6, 'degree fahrenheit')

# 4. Opt-in structured extraction
st = qrs.parse_structured(
    "Measured in kilograms, the box is 10 cm x 20 cm and holds 50 electric cars."
)
print(st.bare_units[0].unit.name, len(st.geometric_dimensions[0].axes), st.counted_entities[0].noun)
# -> kilogram 2 electric cars
```

---

## Feature Comparison vs. `Quantulum3 0.11.0`

`quantulum-rs` prioritizes behavioral compatibility and correctness over blind bug-for-bug parity, and does **not** claim complete parity with all optional or dataset-backed features of `quantulum3`.

| Capability | `quantulum-rs` `0.4.0` | `Quantulum3 0.11.0` | Notes |
| :--- | :---: | :---: | :--- |
| Numeric, spellout, range, & compound parsing | **Full** | Full | Deterministic (`GH #212`), fixes `GH #40`, `GH #87`, `GH #263`, `GH #264`, `GH #283` |
| Unicode scalar spans (`text[start:end]`) | **Full** | Full | Exact character indices in both Rust and Python |
| `155` active ISO 4217 currencies & `24` SI / `10` IEC prefixes | **Full** | Partial | Includes `ronna`/`quetta`/`ronto`/`quecto` & `GH #183` prefixed surfaces |
| Fractional unit exponents (`RationalPower`, `m^(1/2)`) | **Full** | Partial | Exact bounded rational algebra (`GH #6`) |
| Native unit conversion (`UnitConverter`) | **Full** | Partial (`disambiguate`/none) | `289 / 559` default units, SI/IEC prefixes, compounds, affine temperature |
| Structured extraction (`parse_structured`) | **Partial** | Partial (`GH #158`, `#205`, `#207`, `#226`, `#25`) | Opt-in; covers equivalent ranges, vague quantities, geometry, headings, temporal indices, conservative counted nouns |
| Multilingual support (`en_US`, `es_ES`, `ru_RU`) | **Partial** | `en_US` only | `es_ES` (`GH #156`, not full `es_CL`) and `ru_RU` (`GH #94`, `83` localized units) |
| Default heuristic disambiguation | **Different (Clean-Room)** | `wiki.json` + `usage.json` | MIT-safe lexical scorer; avoids bundling CC BY-SA Wikipedia prose ([LICENSING.md](LICENSING.md)) |
| Optional neural disambiguation (`PotionBackend`) | **Partial (`en_US` only)** | `en_US` (`model.onnx` bundled) | Feature-gated (`--features potion`); user supplies local ONNX Runtime `1.22+` & model artifacts |
| Legacy `sklearn` classifier & live Wikipedia scraping | **Unsupported** | Removed / Partial | Out of scope; isolated ONNX training lives in [`tools/training/`](tools/training/) |

---

## Benchmark Summary (Stage 29.5)

Measured sequentially in isolated Python virtual environments and `--release` Rust builds on **AMD Ryzen AI 9 HX 370** (`12` cores / `24` threads, `31.12 GiB` RAM, Windows `Turbo` AC, `rustc 1.100.0`, Python `3.11.0`, `quantulum3 0.11.0` commit `b43222f` heuristic mode).

| Workload | `quantulum-rs` `0.4.0` (Python) | `Quantulum3 0.11.0` (Python) | Speedup vs `0.11.0` |
| :--- | :---: | :---: | :---: |
| Cold init + first `parse` (`en_US`) | `16.895 ms` | `2,344.084 ms` | **138.7x** |
| `simple` (median) | `8.3 µs` | `810.0 µs` | **97.6x** |
| `compound` (median) | `22.7 µs` | `1,287.3 µs` | **56.7x** |
| `ranges` (median) | `27.7 µs` | `5,248.25 µs` | **189.5x** |
| `ambiguous` (median) | `19.1 µs` | `7,438.4 µs` | **389.4x** |
| `long_doc_4_5kb` (median) | `2,732.35 µs` | `141,694.6 µs` | **51.9x** |
| `batch_100` (`parse_many` vs loop) | `1.141 ms` (`87,673.3/s`) | `122.989 ms` (`813.1/s`) | **107.8x** |
| Cold subprocess Peak Working Set | `21.410 MiB` (`12.789 MiB` Private) | `55.633 MiB` (`48.402 MiB` Private) | **2.6x less RAM** |

- **Native Rust Throughput**: `10,000`-text batch at `36.07 µs/text`; `1,000,000`-text batch in `31.81 s` (`31,437.1 texts/s`); `8`-thread scaling `155,294.2 texts/s` (`5.03x` vs 1 thread); Rust subprocess Peak Working Set `8.586–10.621 MiB`.
- **Methodology & Limitations**: Rust and default Python use the clean-room lexical `HeuristicDisambiguator`, while `Quantulum3 0.11.0` uses `no_classifier` (`wiki.json` + `usage.json` + `common-words.txt`). Optional `PotionBackend` (`--features potion`, ORT `1.22.0`) runs warm ambiguous inference at `1,514.1 µs` median (`72.887 MiB` Peak WS). Sustained single-core Criterion runs can experience laptop thermal boost throttling (`~2.0–2.3 GHz`); see [BENCHMARKS.md](BENCHMARKS.md) for full Criterion, allocation, and `tools/bench/release_bench.py` reproduction details.

---

## Documentation & Community

- **API & Usage**: [Rust docs.rs](https://docs.rs/quantulum-rs) · [PYTHON_API.md](PYTHON_API.md) · [python/README.md](python/README.md)
- **Compatibility & Architecture**: [COMPATIBILITY.md](COMPATIBILITY.md) · [ARCHITECTURE.md](ARCHITECTURE.md) · [DESIGN_DECISIONS.md](DESIGN_DECISIONS.md) · [RELEASE_VALIDATION.md](RELEASE_VALIDATION.md)
- **Optional Neural Inference & Training**:
  - Default `quantulum-rs` Rust crates and PyPI wheels have **zero** ONNX Runtime or ML dependencies (`POTION_AVAILABLE == False`).
  - For neural disambiguation (`en_US` only), use `quantulum-potion` in Rust or build Python from source with `--features potion`, supplying ONNX Runtime `1.22+` and local model artifacts (`model.onnx`, `tokenizer.json`, `labels.json`, optional `config.json`).
  - For offline classifier training, dataset validation, and ONNX export, see [TRAINING.md](TRAINING.md) and [`tools/training/`](tools/training/).
- **Contributing & Security**:
  - Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, MSRV `1.85.0` rules, formatting/Clippy checks, and differential testing guidelines.
  - For security policy, fuzzing coverage, and vulnerability reporting, see [SECURITY.md](SECURITY.md) and [LICENSING.md](LICENSING.md).

## License & Attribution

Licensed under the [MIT License](LICENSE). Based on `quantulum` / `quantulum3` (see [AUTHORS](AUTHORS)).
