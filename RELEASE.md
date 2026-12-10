# Release Engineering Guide (`RELEASE.md`)

`quantulum-rs` uses GitHub Actions OIDC Trusted Publishing ([`.github/workflows/release.yml`](.github/workflows/release.yml)) with protected environments and zero long-lived publishing tokens.

## Publication Order

1. **`quantulum-rs` (crates.io)**: Core pure-Rust crate (must be published first).
2. **`quantulum-potion` (crates.io)**: Depends on `quantulum-rs` matching its release version (e.g., `0.2.0`; cannot pass `cargo publish --dry-run` until that version of `quantulum-rs` is live on crates.io).
3. **`quantulum-rs` (PyPI)**: `abi3-py310` wheels (`windows-x64`, `linux-x64`, `linux-aarch64`, `macos-arm64`, `macos-x64`) + `sdist`.
4. **GitHub Release**: Attaches all built wheels, sdist, and `SHA256SUMS.txt`.

## Manual GitHub & Registry Setup Required Before First Release

1. **crates.io Trusted Publishing**: Register GitHub repository `TrilokD/quantulum-rs` (workflow `release.yml`, environment `crates-io`) on crates.io for `quantulum-rs` and `quantulum-potion`.
2. **PyPI Trusted Publishing**: Register `TrilokD/quantulum-rs` (workflow `release.yml`, environment `pypi`) on PyPI for `quantulum-rs`.
3. **GitHub Environments**: Create protected environments `crates-io`, `pypi`, and `github-release` requiring manual reviewer approval.
4. **Dry-Run First**: Trigger `.github/workflows/release.yml` via `workflow_dispatch` with `dry_run=true` before creating a release tag (e.g., `v0.2.0`).
