# quantulum-rs

[![Core CI](https://github.com/TrilokD/quantulum-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/ci.yml)
[![Neural CI](https://github.com/TrilokD/quantulum-rs/actions/workflows/neural.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/neural.yml)
[![Python CI](https://github.com/TrilokD/quantulum-rs/actions/workflows/python.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/python.yml)
[![Security Audit](https://github.com/TrilokD/quantulum-rs/actions/workflows/security.yml/badge.svg)](https://github.com/TrilokD/quantulum-rs/actions/workflows/security.yml)

Unofficial, compatibility-first native Rust port of Python [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`, commit `b43222f`).

> **Status: `v0.3.0` Release Candidate (Latest Published: `v0.2.0` on [crates.io](https://crates.io/crates/quantulum-rs) · [`quantulum-potion`](https://crates.io/crates/quantulum-potion) · [PyPI](https://pypi.org/project/quantulum-rs/))**
> Provides end-to-end `quantulum_rs::parse()`, zero-overhead ordinary parsing paired with opt-in `parse_with_metadata()` / `AnnotatedQuantity` (`SourceMetadata`, including `significant_digits()` for `GH #56`), opt-in `strict_compound_delimiters` (`GH #175`), opt-in `UnitPreferences` (`GH #151`), registry-driven ISO currency code prefixes (`USD 100`, `EUR 50.25`, `INR 5,000`), bounded nested/grouped compound units (`5 kg/(m*(s^2))`, `10 (N*m)/s`, `10 (m/s)^2`), custom registry `"all_SI"` / `"all_binary"` prefix macros (`GH #184`), `QuantulumParser`, `Quantity::to_spoken()`, `inline_parse*`, immutable thread-safe `en_US` registries, JSON serialization, O(n) Unicode `OffsetMap` normalization, isolated ONNX neural crate [`crates/quantulum-potion`](crates/quantulum-potion/Cargo.toml) (`PotionDisambiguator`, `0.3.0`), and isolated PyO3/Maturin Python bindings [`python/`](python/Cargo.toml) (`abi3-py310`, `0.3.0`).
> Install `v0.2.0` in Rust (`cargo add quantulum-rs`) or Python (`pip install quantulum-rs`), or build `0.3.0` from source (`cargo build --release`). See [RELEASE.md](RELEASE.md), [RELEASE_VALIDATION_V0.3.0.md](RELEASE_VALIDATION_V0.3.0.md), and [CONTRIBUTING.md](CONTRIBUTING.md).

## Quick Examples

```rust
// 1. Basic & multiple measurements
let quantities = quantulum_rs::parse("The cable is 12.5 km long and weighs 4 kg.").unwrap();
assert_eq!(quantities.len(), 2);
assert_eq!(quantities[0].to_spoken(), "twelve point five kilometres");

// 2. Inline annotation & expansion
let annotated = quantulum_rs::inline_parse("I walked 5k miles").unwrap();
assert_eq!(annotated, "I walked 5k miles {five thousand miles}");

let expanded = quantulum_rs::inline_parse_and_expand("The distance is 1km").unwrap();
assert_eq!(expanded, "The distance is one kilometre");

// 3. Spanish (es_ES) and Russian (ru_RU) parsing
let es_qs = quantulum_rs::parse_with_language("El tren circula a 1.234,56 km/h.", "es_ES").unwrap();
assert_eq!(es_qs.len(), 1);
assert_eq!(es_qs[0].value, 1234.56);
assert_eq!(es_qs[0].unit.name, "kilometre per hour");

let ru_qs = quantulum_rs::parse_with_language("Масса посылки 12,5 кг.", "ru_RU").unwrap();
assert_eq!(ru_qs.len(), 1);
assert_eq!(ru_qs[0].value, 12.5);
assert_eq!(ru_qs[0].unit.name, "kilogram");
```

> **Multilingual Notes**: `supported_languages()` currently includes `"en_US"`, `"es_ES"` (`"es"`, `"es-ES"`), and `"ru_RU"` (`"ru"`, `"ru-RU"`). Spanish support targets `es_ES` formatting/terminology and does not constitute complete `es_CL` (Chilean Spanish) coverage requested in `GH #156`. Russian support (`GH #94`) uses explicit case/number inflection tables for `83` localized units plus SI prefix propagation without unrestricted Cyrillic/Latin transliteration. The optional `PotionDisambiguator` neural backend remains `en_US`-only.

> **Neural Training**: Optional, isolated offline ONNX disambiguator training, dataset validation, and evaluation tooling is available in [`tools/training/`](tools/training/) (see [TRAINING.md](TRAINING.md)), keeping default Rust and Python packages free of ML dependencies.

## Design Goals

- Behavioral compatibility with `quantulum3` `0.11.0` (commit `b43222fe450512346d443696a4dcdfec7817c292`)
- Pure Rust core with `#![forbid(unsafe_code)]` and no Python runtime dependency
- Immutable, thread-safe (`Send + Sync`) registries without global mutable state
- Rust Edition `2024`, MSRV `1.85.0`
- MIT licensed, with strict asset provenance hygiene (no CC BY-SA Wikipedia prose or unverified model weights bundled)

## License & Attribution

Licensed under the [MIT License](LICENSE). Based on `quantulum` / `quantulum3` (see [AUTHORS](AUTHORS)).
