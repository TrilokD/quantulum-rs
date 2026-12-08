# quantulum-rs

Unofficial, compatibility-first native Rust port of Python [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`).

> **Status: Stage 9 (Python Bindings, Interoperability & Distribution — Complete)**
> Currently implemented: end-to-end `quantulum_rs::parse()`, configurable `QuantulumParser`, `Quantity::to_spoken()`, `inline_parse*`, immutable thread-safe `en_US` registries, JSON serialization, O(n) Unicode `OffsetMap` normalization, isolated ONNX neural crate [`crates/quantulum-potion`](crates/quantulum-potion/Cargo.toml) (`PotionDisambiguator`), and isolated PyO3/Maturin Python bindings [`python/`](python/Cargo.toml) (`abi3-py310`, `parse`, `parse_many`, `QuantulumParser`, `Quantity`, `Unit`, `Entity`, `Dimension`, type stubs, `py.typed`).
> Not yet implemented: Cross-platform CI & PyPI/crates.io release automation (Stage 10).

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
```

## Design Goals

- Behavioral compatibility with `quantulum3` `0.11.0` (commit `b43222fe450512346d443696a4dcdfec7817c292`)
- Pure Rust core with `#![forbid(unsafe_code)]` and no Python runtime dependency
- Immutable, thread-safe (`Send + Sync`) registries without global mutable state
- Rust Edition `2024`, MSRV `1.85.0`
- MIT licensed, with strict asset provenance hygiene (no CC BY-SA Wikipedia prose or unverified model weights bundled)

## License & Attribution

Licensed under the [MIT License](LICENSE). Based on `quantulum` / `quantulum3` (see [AUTHORS](AUTHORS)).
