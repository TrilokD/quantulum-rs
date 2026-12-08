## Summary

<!-- Describe what this PR changes and which component(s) it touches: core, crates/quantulum-potion, python/, fuzz/, or docs. -->

## Checklist

- [ ] Preserves `#![forbid(unsafe_code)]`, Edition `2024`, and MSRV `1.85.0`
- [ ] Keeps `quantulum-rs` core free of Python and ONNX dependencies
- [ ] Adds regression tests (and updates `COMPATIBILITY.md` / `UPSTREAM_ISSUES.md` if fixing an upstream defect)
- [ ] Passes local `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test --locked`, and `cargo audit` / `cargo deny`
- [ ] Contains no restricted datasets (`wiki.json`, `usage.json`, `common-words.*`) or ONNX model weights
