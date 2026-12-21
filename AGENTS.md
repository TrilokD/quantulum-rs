# AGENTS.md — Repository Working Rules for `quantulum-rs`

This file defines the engineering rules, scope boundaries, and conventions for AI agents and human contributors working on `quantulum-rs`.

## Project Identity

- **Project**: `quantulum-rs` (unofficial, compatibility-first native Rust port of Python `quantulum3`)
- **Upstream Baseline**: `https://github.com/nielstron/quantulum3` — version `0.11.0`, commit `b43222fe450512346d443696a4dcdfec7817c292` (MIT)
- **Proposed Python Package**: `quantulum_rs` (PyO3 bindings in a later stage)

## Non-Negotiable Engineering Principles

1. **Behavioral compatibility before performance**: Match `quantulum3` `0.11.0` outputs, spans, and edge-case semantics first. Never silently simplify upstream behavior to make the port easier.
2. **Pure Rust core**: No Python runtime dependency in the core Rust crate.
3. **Memory safety & thread safety**: No unnecessary `unsafe` Rust. Registries and caches must be thread-safe (`Send + Sync`) without global mutable-state races.
4. **Offline operation**: Zero network calls at runtime. All bundled datasets must be embedded or loaded from local files.
5. **Deterministic heuristic backend**: When using the heuristic disambiguator (`no_classifier` equivalent), output must be 100% deterministic across platforms and runs.
6. **Optional ML disambiguation**: Keep the deterministic parser completely independent of ONNX / ML inference dependencies (feature-gated).
7. **Cross-platform**: Support Windows, Linux, and macOS.
8. **Licensing hygiene**: Preserve upstream attribution (`AUTHORS`, `LICENSE`) and third-party notices. Never bundle or redistribute datasets or model weights whose license is incompatible or unverified (see [LICENSING.md](LICENSING.md)).
9. **Evidence-based claims**: Never claim compatibility, feature parity, test pass rates, or performance numbers without reproducible command output.
10. **Compatibility-first, not bug-for-bug forever**: Confirm upstream defects against the pinned Python `0.11.0` baseline before fixing them, add regression tests for every confirmed defect addressed, and document all intentional compatibility deviations in [COMPATIBILITY.md](COMPATIBILITY.md) and [UPSTREAM_ISSUES.md](UPSTREAM_ISSUES.md).
11. **Sound system design**: Apply appropriate software design principles (clear module boundaries, determinism, thread safety, explicit error propagation) while avoiding unnecessary complexity and speculative infrastructure.

## Repository Hygiene

- **Do not** commit upstream git clones, Python virtual environments, or downloaded model weights into this repository.
- **No `unsafe` Rust**: Keep `#![forbid(unsafe_code)]` in the Rust crate.
- **Edition & MSRV**: Rust Edition `2024`, MSRV `1.85.0`, package `quantulum-rs`, library `quantulum_rs`.
- **Isolated Subprojects**: `fuzz/` is an isolated `cargo-fuzz` workspace (run on nightly in WSL2/Linux); `benches/` uses `criterion 0.7.0` (compatible with MSRV `1.85.0`).
- **Do not** commit, push, or publish crates/packages without explicit authorization.

## Key Technical Invariants for Future Implementation

- **Offsets**: `Quantity::span` in `quantulum3` uses **Unicode scalar (Python `str` character) offsets**, NOT UTF-8 byte offsets. Every span returned by Rust APIs must be converted to Unicode scalar indices when matching Python behavior.
- **Regex semantics**: Upstream relies heavily on lookarounds (`(?=...)`, `(?!...)`, `(?<=...)`, `(?<!...)`) which Rust's `regex` crate does not support. Use `regex` + explicit boundary/token logic or `fancy-regex` with bounded input/complexity safeguards.
- **State management**: Upstream uses module-level globals (`USE_GENERAL_UNITS`, `ADDITIONAL_UNITS`, `_CACHE_DICT`, `_BACKEND`). In Rust, encapsulate this in an explicit `Parser` / `Registry` struct with immutable snapshots or `Arc`-backed copy-on-write state, while optionally offering a thread-safe default instance.
- **Isolated subprojects**: `crates/quantulum-potion/` (optional ONNX neural backend) and `python/` (optional PyO3/Maturin `abi3-py310` bindings) are isolated crates outside root `Cargo.toml` so default `quantulum-rs` retains 5 direct runtime dependencies, zero Python/ONNX linkage, and MSRV `1.85.0`.

## Open-Source Project Lifecycle Checklist (Reusable)

The following lifecycle gates apply across releases and can be reused as a template for open-source Rust projects:

### 1. Repository Foundation
- [ ] Configure repository description, topics, and documentation URL.
- [ ] Verify `README.md` installation commands and usage examples against the target release.
- [ ] Provide `LICENSE`, upstream attribution (`AUTHORS` / notices), `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, and issue/PR templates.
- [ ] Enable `main` branch protection and release tag protection.
- [ ] Configure a professional social preview image.

### 2. Security Infrastructure
- [ ] Enable the dependency graph, Dependabot alerts, and Dependabot security updates.
- [ ] Enable CodeQL or appropriate static analysis workflows.
- [ ] Enable private vulnerability reporting.
- [ ] Enable secret scanning and push protection.
- [ ] Run dependency vulnerability (`cargo-audit` / `pip-audit` where applicable) and license (`cargo-deny`) audits.
- [ ] Require manual review of all automated dependency update PRs before merging.

### 3. Engineering Quality
- [ ] Maintain architecture and compatibility specifications.
- [ ] Conduct and document an upstream defect audit where applicable.
- [ ] Maintain regression tests, cross-platform CI (Windows, Linux, macOS), and MSRV checks.
- [ ] Run risk-appropriate fuzzing and mutation testing.
- [ ] Maintain reproducible benchmarks with documented hardware, methodology, and limitations.
- [ ] Document known limitations explicitly.

### 4. Release Engineering
- [ ] Enforce semantic versioning and synchronize all manifests and lockfiles.
- [ ] Finalize `CHANGELOG.md` and write meaningful release notes (beyond autogenerated commit summaries).
- [ ] Run package validation (`cargo package`, wheel/`sdist` checks) and configure OIDC trusted publishing.
- [ ] Complete a release dry run and verify all required CI workflows pass.
- [ ] Obtain explicit owner approval before publishing.
- [ ] Run independent post-publication installation and smoke tests from public registries.

### 5. Discoverability and Adoption
- [ ] Keep documentation approachable with practical, tested examples.
- [ ] Share public announcements in relevant communities (only with explicit approval).
- [ ] Record baseline repository traffic and package download statistics.
- [ ] Monitor real-world user feedback and adoption.

### 6. Maintenance
- [ ] Review upstream issues, security alerts, and dependency PRs regularly.
- [ ] Fix reproducible defects with targeted regression tests.
- [ ] Monitor scheduled security and CI campaigns.
- [ ] Avoid speculative optimization and feature creep.
- [ ] Publish maintenance updates when justified.

### Mandatory Agent Lifecycle Rules
- **Never treat publication alone as project completion**: Post-release verification, security posture, discoverability, and maintenance gates remain mandatory.
- **Report incomplete checklist items explicitly**: Clearly distinguish verified items from pending or unverified items.
- **Never claim unverified test results or security guarantees**: Every reported check must reflect observed tool output on the current state.
- **Never bypass failed CI gates**: Resolve root causes rather than skipping, weakening, or overriding failing checks.
- **Reuse valid verification evidence**: Do not repeat expensive campaigns when no relevant code or dependency inputs have changed.
- **Obtain explicit approval**: Always get explicit owner approval before publication, public announcements, or repository permission/protection changes.
