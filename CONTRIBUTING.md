# Contributing to `quantulum-rs`

`quantulum-rs` is an unofficial, compatibility-first native Rust port of Python [`quantulum3`](https://github.com/nielstron/quantulum3) (`0.11.0`, commit `b43222f`).

## Engineering Rules

1. **Compatibility first**: Match `quantulum3 0.11.0` spans (Unicode scalar offsets), units, entities, and edge-case behavior. Document any intentional upstream defect fix in `COMPATIBILITY.md` and `UPSTREAM_ISSUES.md` with regression tests.
2. **Pure Rust core**: Keep `#![forbid(unsafe_code)]`, Rust Edition `2024`, MSRV `1.85.0`, and zero Python/ONNX dependencies in the root crate (`Cargo.toml`).
3. **Deterministic & thread-safe**: Avoid mutable global state and non-deterministic hash iteration.
4. **Licensing hygiene**: Never commit or embed `wiki.json` (CC BY-SA 4.0), `usage.json`, `common-words.*`, ONNX weights (`*.onnx`), or local virtual environments.

## Local Verification

Run the 7 standard checks for the native core:

```bash
cargo +stable fmt --all -- --check
cargo +stable check --locked --all-targets
cargo +stable clippy --locked --all-targets -- -D warnings
cargo +stable test --locked
cargo +stable test --locked --release
cargo +stable doc --locked --no-deps
cargo +1.85.0 test --locked
```

For `crates/quantulum-potion` and `python/`:
- `cd crates/quantulum-potion && cargo fmt --all -- --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked`
- `cd python && cargo fmt --all -- --check && cargo clippy --locked --all-targets -- -D warnings && maturin build --release && pytest -v tests/test_quantulum_rs.py`
