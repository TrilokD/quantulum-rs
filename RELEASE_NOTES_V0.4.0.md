# `quantulum-rs` v0.4.0 Release Notes

`quantulum-rs` `0.4.0` delivers major parser correctness fixes, full ISO 4217 & modern SI/IEC registry coverage, rational dimensional algebra, native unit conversion, structured extraction, production Spanish (`es_ES`) and Russian (`ru_RU`) support, optional Python `PotionBackend` neural inference, and isolated offline neural training tooling — while keeping the core Rust crate pure-Rust (`#![forbid(unsafe_code)]`, `5` direct dependencies, MSRV `1.85.0`) and default Python wheels free of ML/ONNX Runtime dependencies.

## Highlights

- **Parser Correctness & Disambiguation**: Fixed `GH #264` ordinal/stone/stere filtering, `GH #263` capital-`E` scientific notation, `GH #283` comma-range handling, volumetric flow & specific energy reconciliation (`CD-01`, `CD-02`), custom unit conversion overrides (`CD-03`), `"100 try"` / `"a unit"` pruning (`CD-04`, `CD-12`), clause-local disambiguation (`CD-05`), and 3-tier distance-weighted context scoring + `parse_with_diagnostics`.
- **Registry Completeness**: Added `"hectare"`/`"ha"`, `24` SI prefixes (including `ronna`, `quetta`, `ronto`, `quecto`) + `10` IEC prefixes (`Ri`, `Qi`), `GH #183` case-sensitive prefixed unit surfaces (`"15 Mlitre/day"`), and all `155` active circulating ISO 4217 currency codes.
- **Rational Dimensional Algebra (`RationalPower`, `GH #6`)**: Exact bounded rational exponents (`m^0.5`, `m^(1/2)`, `(m/s)^(1/2)`) with GCD reduction and overflow protection.
- **Native Unit Conversion (`GH #133`, `GH #3`)**: `UnitConverter` / `convert_value` / `convert_temperature_difference` / `can_convert` / `convert_quantity` (`289 / 559` default units, SI/IEC prefixes, compounds, `RationalPower`, affine temperatures).
- **Compound Aggregation & Structured Extraction**: Opt-in `aggregate_compounds` (`6ft2in`, `1 hour 30 minutes`) and `parse_structured` (`EquivalentRange`, `VagueQuantity`, `GeometricDimension`, `BareUnit`, `PrecedingUnit`, `CountedEntity`).
- **Multilingual Support (`en_US`, `es_ES`, `ru_RU`)**: Extensible `LanguagePack` / `LocaleFormat` architecture with production Spanish (`GH #156`) and Russian (`GH #94`) support.
- **Optional Python `PotionBackend` & Training Tooling (`GH #116`)**: Default PyPI wheels remain lightweight (`POTION_AVAILABLE == False`); build with `maturin build --release --locked --manifest-path python/Cargo.toml --features potion` and supply ONNX Runtime `1.22+` + local model artifacts for neural inference. Optional offline training lives in `tools/training/`.
- **Performance & Security**: `51.9x–389.4x` Python speedups over `Quantulum3 0.11.0`, `1,000,000` WSL2 ASAN fuzz executions across `10` targets (`0` crashes/timeouts), and `cargo-deny` / `cargo-audit` clean.

## Breaking API Changes & Migration

1. **`Dimension::power` & `DimensionKey` (Rust)**: `Dimension::power` changed from `i64` to `RationalPower`, and `DimensionKey` changed from `Vec<(String, i64)>` to `Vec<(String, RationalPower)>`. `Dimension::new`, `Dimension::with_surface`, `From<i64>`, and `PartialEq<i64>` remain source-compatible; direct `i64` reads should migrate:
   ```rust
   // Before (0.3.0):
   let p: i64 = dim.power;
   // After (0.4.0):
   let p: Option<i64> = dim.power.as_i64();
   let (num, den) = (dim.power.numerator(), dim.power.denominator());
   ```
2. **`QuantulumError` (Rust)**: Exhaustive `match` statements on `QuantulumError` must handle the two new variants `InvalidLocaleFormat { reason: &'static str }` and `InvalidLanguageConfig { reason: &'static str }`.
3. **`Dimension.power` (Python)**: Returns `int` when `is_integer` is `True` and `float` when fractional (use `.to_fraction()`, `.numerator`, `.denominator` for exact rationals).

## Installation

- **Rust**: `cargo add quantulum-rs@0.4.0` (and optionally `cargo add quantulum-potion@0.4.0`)
- **Python**: `pip install quantulum-rs==0.4.0` (`abi3-py310`, CPython 3.10+)
