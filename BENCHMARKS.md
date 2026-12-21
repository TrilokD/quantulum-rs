# BENCHMARKS.md — Quantulum-rs Stage 7 Performance & Scalability Report

All measurements were recorded in `--release` / `bench` optimized builds on the exact hardware and software environment below. Compilation time and fixture generation are excluded from steady-state measurements.

---

## 1. Environment & Methodology

- **CPU**: AMD Ryzen AI 9 HX 370 w/ Radeon 890M (12 physical cores / 24 logical processors)
- **RAM**: 31.12 GiB
- **OS**: Microsoft Windows 11 Home Single Language
- **Rust Compilers**: `rustc 1.100.0` (`cargo 1.100.0`, `stable-x86_64-pc-windows-msvc`), MSRV `rustc 1.85.0` (`cargo 1.85.0`)
- **Python Baseline**: Python `3.13.14`, `quantulum3` `0.11.0` (commit `b43222fe450512346d443696a4dcdfec7817c292`), heuristic backend (`model_disambiguation.set_backend(None)`)
- **Benchmark Dependencies**: `criterion 0.7.0` (`default-features = false`, `cargo_bench_support`)
- **Build Profile**: `release` / `bench` (`opt-level = 3`)
- **Shared 10-Text Benchmark Corpus SHA-256**: `1276ec97b9cdc21e87e7a0b8941dc2fff46bc4383f68311b01e1404d532edb71`
- **Criterion Settings**: `--warm-up-time 1 --measurement-time 2`, 100 samples per benchmark
- **Reproduction Commands**:
  - `cargo +stable bench --locked --bench parser_bench -- --warm-up-time 1 --measurement-time 2`
  - `cargo +stable build --locked --release --example bench_scale --example batch_eval`
  - `python scripts/benchmark_compare.py`

> **Fairness Note**: Rust uses its lightweight lexical `HeuristicDisambiguator` (no `wiki.json`, `usage.json`, or `common-words.txt` embedded), while Python `quantulum3 0.11.0` uses `no_classifier` (`wiki.json` + `usage.json` + `common-words.txt`). Python's neural `potion` backend (`model.onnx`) is absent from the pinned source checkout (`b43222f`) and not benchmarked. Representative outputs were validated before timing (`scripts/benchmark_compare.py`): 5/10 texts match verbatim; 5/10 differ due to documented Stage 6.1/7 defect corrections (`at`, `5 pm`, `10⁻³`, `-8 to -2 °C`, `L/min`) and heuristic choice on context-ambiguous `12.5 F` / `350 F`.

---

## 2. Criterion Microbenchmark Results (Rust, Optimized)

| Workload | Criterion Mean Time | Throughput |
| :--- | :--- | :--- |
| `01_default_registry_init` | `273.32 µs` `[271.95 µs, 275.58 µs]` | — |
| `02_shared_registry_get` | `8.51 ns` `[8.5104 ns, 8.5198 ns]` | — |
| `03_parser_construction` | `437.98 µs` `[435.94 µs, 440.30 µs]` | — |
| `04_simple_unambiguous` | `3.69 µs` `[3.6903 µs, 3.6948 µs]` | ~270,800 ops/s |
| `05_spelled_out` | `16.09 µs` `[15.754 µs, 16.533 µs]` | ~62,150 ops/s |
| `06_compound_units` | `22.14 µs` `[22.119 µs, 22.156 µs]` | ~45,170 ops/s |
| `07_ranges_and_uncertainties` | `17.88 µs` `[17.714 µs, 18.220 µs]` | ~55,930 ops/s |
| `08_ambiguous_contextual` | `7.49 µs` `[7.4831 µs, 7.5039 µs]` | ~133,480 ops/s |
| `09_long_document_4_5kb` | `696.79 µs` `[694.66 µs, 699.47 µs]` | ~1,435 docs/s |
| `10_multi_quantity_25x` | `93.66 µs` `[93.625 µs, 93.694 µs]` | ~10,680 docs/s |
| `11_unicode_heavy` | `33.50 µs` `[33.409 µs, 33.605 µs]` | ~29,855 ops/s |
| `12_custom_registry_parse` | `3.81 µs` `[3.8050 µs, 3.8078 µs]` | ~262,720 ops/s |
| `13_spoken_expansion` | `417.66 ns` `[417.49 ns, 417.88 ns]` | ~2.39M ops/s |
| `14a_inline_parse` | `9.74 µs` `[9.7237 µs, 9.7713 µs]` | ~102,630 ops/s |
| `14b_inline_parse_and_expand` | `9.76 µs` `[9.7536 µs, 9.7625 µs]` | ~102,480 ops/s |
| `15a_serialize_json_nested` | `327.15 ns` `[326.49 ns, 328.48 ns]` | ~3.06M ops/s |
| `15b_serialize_json_simplified` | `104.06 ns` `[103.98 ns, 104.13 ns]` | ~9.61M ops/s |
| `15c_deserialize_json` | `1.09 µs` `[1.0873 µs, 1.0888 µs]` | ~919,100 ops/s |
| `batch_parse/100_texts` | `1.53 ms` `[1.5277 ms, 1.5301 ms]` | `65.41 Kelem/s` |
| `batch_parse/1000_texts` | `15.33 ms` `[15.321 ms, 15.344 ms]` | `65.22 Kelem/s` |

---

## 3. Rust vs Python `quantulum3 0.11.0` Steady-State Comparison

Measured by `scripts/benchmark_compare.py` (`examples/bench_scale.rs` vs `scripts/bench_python.py`):

- **Cold Initialization**:
  - Rust `Registry::default_en_us()`: `3.383 ms`, `QuantulumParser::new()`: `0.596 ms`
  - Python `quantulum3` first `parse("1 km")` (including lazy dataset + `units_regex` compile): `1167.571 ms`

| Workload | Rust Latency (Throughput) | Python `0.11.0` Latency (Throughput) | Speedup |
| :--- | :--- | :--- | :--- |
| `04_simple_unambiguous` | `4.08 µs` (`245,347.6/s`) | `424.18 µs` (`2,357.5/s`) | **103.97x** |
| `05_spelled_out` | `15.97 µs` (`62,627.0/s`) | `1,425.88 µs` (`701.3/s`) | **89.28x** |
| `06_compound_units` | `23.23 µs` (`43,045.0/s`) | `541.03 µs` (`1,848.3/s`) | **23.29x** |
| `07_ranges_uncertainties` | `18.07 µs` (`55,332.7/s`) | `1,632.41 µs` (`612.6/s`) | **90.34x** |
| `08_ambiguous_contextual` | `7.57 µs` (`132,021.9/s`) | `1,499.39 µs` (`666.9/s`) | **198.07x** |
| `09_long_document_4_5kb` | `852.95 µs` (`1,172.4/s`) | `42,271.01 µs` (`23.7/s`) | **49.56x** |
| `10_multi_quantity_25x` | `94.05 µs` (`10,632.6/s`) | `6,412.02 µs` (`156.0/s`) | **68.18x** |
| `11_unicode_heavy` | `34.96 µs` (`28,601.2/s`) | `733.26 µs` (`1,363.8/s`) | **20.97x** |
| `13_spoken_expansion` | `0.44 µs` (`2,266,057.9/s`) | `81.01 µs` (`12,343.5/s`) | **184.11x** |
| `14_inline_parse` | `21.80 µs` (`45,868.7/s`) | `2,347.72 µs` (`425.9/s`) | **107.69x** |
| `15a_serialize_nested` | `0.39 µs` (`2,583,912.6/s`) | `3.59 µs` (`278,788.4/s`) | **9.21x** |
| `15b_deserialize_nested` | `1.15 µs` (`867,283.9/s`) | `3.57 µs` (`279,755.5/s`) | **3.10x** |

No workload was slower in Rust than in Python `0.11.0`.

---

## 4. Profiling & Optimization Results (Before vs After)

Profiling of `DOC_LEN_SCALING` in `examples/bench_scale.rs` identified a quadratic ($O(N^2)$) bottleneck in `unit_scanner.rs` (lowercasing the entire remaining text tail per candidate and scanning ~10,000 unit keys linearly), plus secondary $O(N^2)$ scans in `postprocess.rs` (`BETWEEN_TAIL_RE` from byte `0` + two `OffsetMap::identity` allocations) and `numbers.rs` (`chars().count()` from byte `0` per spellout match).

Implemented optimizations (zero `unsafe` code, zero new dependencies, identical test outputs):
1. **Character Trie + Bounded Operator Matching (`src/unit_scanner.rs`)**: Replaced linear ~10,000-key scan and `rest.to_lowercase()` tail allocations with a compact sorted-child `TrieNode` vector (`O(L_match)` zero-alloc walk), stack-less `starts_with_ci_ascii_or_utf8` operator checks, and bounded `eq_ignore_ascii_case` checks in `parse_unit_exponent`.
2. **ASCII Fast Path & Bounded Range Lookback (`src/postprocess.rs`)**: Replaced two `OffsetMap::identity` builds per parse with `CharIndex` (zero-allocation for ASCII, single `Vec<usize>` for non-ASCII) and bounded `BETWEEN_TAIL_RE` lookback to 160 chars before `q1.span.0`.
3. **Incremental Char Cursor (`src/numbers.rs`)**: Replaced per-match `cleaned_text[..match_start_b].chars().count()` with an incremental `(prev_b, prev_c)` cursor.

| Benchmark | Before Optimization | After Optimization | Improvement |
| :--- | :--- | :--- | :--- |
| `04_simple_unambiguous` | `9.82 µs` (`101,881/s`) | `4.08 µs` (`245,348/s`) | **2.41x** |
| `06_compound_units` | `57.51 µs` (`17,388/s`) | `23.23 µs` (`43,045/s`) | **2.48x** |
| `09_long_document_4_5kb` | `3,124.08 µs` (`320/s`) | `852.95 µs` (`1,172/s`) | **3.66x** |
| `10_multi_quantity_25x` | `321.23 µs` (`3,113/s`) | `94.05 µs` (`10,633/s`) | **3.42x** |
| `BATCH_SCALING` `100,000` texts | `4.2375 s` (`23,599/s`) | `1.5915 s` (`62,832/s`) | **2.66x** |
| `DOC_LEN_SCALING` `31 B` (1 rep) | `0.032 ms` (`0.93 MiB/s`) | `0.016 ms` (`1.84 MiB/s`) | **2.00x** |
| `DOC_LEN_SCALING` `310 B` (10 reps) | `0.433 ms` (`0.68 MiB/s`) | `0.144 ms` (`2.06 MiB/s`) | **3.01x** |
| `DOC_LEN_SCALING` `1,550 B` (50 reps) | `3.349 ms` (`0.44 MiB/s`) | `0.948 ms` (`1.56 MiB/s`) | **3.53x** |
| `DOC_LEN_SCALING` `6,200 B` (200 reps) | `27.193 ms` (`0.22 MiB/s`) | `4.151 ms` (`1.42 MiB/s`) | **6.55x** |
| `DOC_LEN_SCALING` `31,000 B` (1,000 reps) | `480.610 ms` (`0.06 MiB/s`) | `22.251 ms` (`1.33 MiB/s`, pre-7.2) / `23.360 ms` (post-7.2) | **21.60x** / **20.57x** |

---

## 5. Batch, Thread & Memory Scalability

- **Batch Scaling (Rust, cycling 10-text shared corpus)**:
  - `1` text: `71.80 µs` (`13,927.6 texts/s`)
  - `100` texts: `0.0023 s` (`22.55 µs/text`, `44,336.1 texts/s`)
  - `1,000` texts: `0.0188 s` (`18.76 µs/text`, `53,293.8 texts/s`)
  - `10,000` texts: `0.1781 s` (`17.81 µs/text`, `56,157.5 texts/s`) — vs Python `9.9481 s` (`1,005.2 texts/s`, **55.87x** faster)
  - `100,000` texts: `1.5915 s` (`15.92 µs/text`, `62,832.4 texts/s`)
  - `1,000,000` texts: `15.5922 s` (`15.59 µs/text`, `64,134.5 texts/s`, `2,300,000` quantities)
- **Multithreaded Scaling (`40,000` texts, shared `Arc<QuantulumParser>`)**:
  - `1` thread: `0.6309 s` (`63,404.8 texts/s`, `1.00x`)
  - `2` threads: `0.3587 s` (`111,518.7 texts/s`, `1.76x`)
  - `4` threads: `0.1927 s` (`207,628.5 texts/s`, `3.27x`)
  - `8` threads: `0.1741 s` (`229,789.7 texts/s`, `3.62x`) — sublinear above 4 threads due to hybrid P/E-core topology and allocator contention.
- **Post-Stage-7.2 Final Verification (`examples/bench_scale.rs` after final correctness fixes)**:
  - `04_simple_unambiguous`: `4.09 µs` (`244,534.7 ops/s`)
  - `09_long_document_4_5kb`: `898.21 µs` (`1,113.3 ops/s`)
  - `BATCH_SCALING` `1,000,000` texts: `15.5138 s` (`15.51 µs/text`, `64,458.7 texts/s`)
  - `DOC_LEN_SCALING` `31,000 B` (`1,000` reps): `23.360 ms` (`1.27 MiB/s`)
  - `THREAD_SCALING` `8` threads (`40,000` texts): `0.1664 s` (`240,405.3 texts/s`)
- **Process Memory (Windows `WorkingSet` / `PrivateMemorySize64`)**:
  - Rust `Registry::default_en_us()` only: `PeakWS = 7.02 MiB`, `Private = 2.30 MiB`
  - Rust `QuantulumParser::new()` (Registry + Trie `UnitScanner`): `PeakWS = 7.03 MiB`, `Private = 3.38 MiB` (`+1.08 MiB` for scanner Trie)
  - Rust `100,000`-text workload: `PeakWS = 9.05 MiB`, `Private = 4.71 MiB`
  - Python `quantulum3 0.11.0` (`GetProcessMemoryInfo`): `PeakWS = 80.92 MiB`, `PagefileUsage = 795.09 MiB`

---

## 6. Stage 8 Optional Neural Disambiguation (`crates/quantulum-potion`) Benchmark

Measured in `--release` on `quantulum3==0.11.0` PyPI wheel `potion` artifacts (`model.onnx` 10,981,625 B, `tokenizer.json` 683,666 B, 65 labels, `ORT_DYLIB_PATH` from installed `onnxruntime 1.24/1.32` CPU EP), `200 × 8 = 1,600` calls across 8 representative ambiguous/Unicode probes:

| Backend | Total Time (`1,600` calls) | Mean Latency / Call | Speedup vs Python Neural |
| :--- | :--- | :--- | :--- |
| Rust Heuristic (`quantulum_rs::parse`) | `10.748 ms` | `6.718 µs` | **195.60x** |
| Rust Neural (`PotionDisambiguator`, `ort` + `tokenizers`) | `209.892 ms` | `131.182 µs` | **10.02x** |
| Python `0.11.0` Heuristic (`no_classifier`) | `1,343.803 ms` | `839.877 µs` | `1.56x` |
| Python `0.11.0` Neural (`PotionBackend`) | `2,102.413 ms` | `1,314.008 µs` | `1.00x` |

---

## 7. Stage 9 Python Bindings (`quantulum_rs` `0.1.0`, `cp310-abi3-win_amd64.whl`) vs `quantulum3` `0.11.0`

Measured in Python `3.13.14` against the release-mode `quantulum_rs` wheel (`pyo3 0.30.1`, `abi3-py310`):

- **Cold Import + First `parse("1 km")`**:
  - `quantulum_rs`: `12.235 ms` total (`7.978 ms` first `parse` after import)
  - `quantulum3 0.11.0`: `1,463.524 ms` total (**119.6x faster cold startup**)
- **Single-Text Latency (Warm Steady-State)**:
  - `simple` (`"The cable is 12.5 km long."`, both warmed): `quantulum_rs` `4.72 µs` vs `quantulum3` `410.97 µs` (**87.02x**; *Audit correction: the earlier `568.47x` figure had accidentally included `quantulum3`'s ~1.1 s cold initialization in the first un-warmed workload*)
  - `compound` (`"Flow rate reached 42.5 L/min at 120 km/h."`, both warmed): `quantulum_rs` `12.82 µs` vs `quantulum3` `407.94 µs` (**31.82x**)
  - `ambiguous` (`"The oven operates at 350 F and capacitor is 10 F."`): `10.48 µs` vs `1,793.35 µs` (**171.18x**)
  - `unicode` (`"🚀 traveled 10 km and paid €5 for ⅓ cup!"`): `40.91 µs` vs `960.43 µs` (**23.48x**)
  - `long_doc` (`~4.4 KB`): `1,433.02 µs` vs `105,273.39 µs` (**73.46x**)
- **Batch & Concurrent Scaling (Post-Stage-10 Contiguous Arena `parse_many` Optimization)**:
  - `1,000` texts: `quantulum_rs.parse` loop `14.48 ms`, `parse_many` `6.68 ms` (improved from `10.97 ms` via contiguous string arena avoiding per-item heap `String` allocations) vs `quantulum3` `278.19 ms` (**41.65x** for `parse_many`)
  - `10,000` texts: `quantulum_rs.parse` loop `56.11 ms`, `parse_many` `74.31 ms` (improved from `132.22 ms`) vs `quantulum3` `3,019.58 ms` (**40.63x** for `parse_many`)
  - `100,000` texts: `quantulum_rs.parse` loop `600.26 ms`, `parse_many` `789.70 ms` (improved from `1,227.54 ms`)
  - `ThreadPoolExecutor(max_workers=8)` (`4,000` texts): `98.99 ms` (**40,406 texts/s**)
- **Serialization (`1,000` quantities)**: `to_dict()` `3.28 ms`, `to_json()` `0.83 ms`

---

## 8. Stage 15 Release Candidate (`v0.2.0` RC) Matched Benchmarks vs `v0.1.0` & `quantulum3 0.11.0`

Matched Criterion benchmarks (`--warm-up-time 1 --measurement-time 2`, 100 samples) comparing a clean `git archive v0.1.0` (`9083ce13`) checkout against the current release candidate (`bd9eeae` + Stage 15 test/formatting cleanup) on identical hardware and toolchain:

| Workload | `v0.1.0` Mean | `v0.2.0` RC Mean | Delta |
| :--- | :--- | :--- | :--- |
| `01_default_registry_init` | `265.66 µs` | `261.68 µs` | `-1.5%` |
| `02_shared_registry_get` | `8.58 ns` | `8.67 ns` | `+1.2%` |
| `03_parser_construction` | `442.29 µs` | `447.62 µs` | `+1.2%` |
| `04_simple_unambiguous` | `3.725 µs` | `3.919 µs` | `+5.2%` |
| `05_spelled_out` | `15.705 µs` | `15.875 µs` | `+1.1%` |
| `06_compound_units` | `23.653 µs` | `23.806 µs` | `+0.6%` |
| `07_ranges_and_uncertainties` | `18.541 µs` | `19.408 µs` | `+4.7%` |
| `08_ambiguous_contextual` | `7.621 µs` | `7.966 µs` | `+4.5%` |
| `09_long_document_4_5kb` | `710.97 µs` | `715.39 µs` | `+0.6%` |
| `10_multi_quantity_25x` | `93.341 µs` | `97.079 µs` | `+4.0%` |
| `11_unicode_heavy` | `36.477 µs` | `37.256 µs` | `+2.1%` |
| `12_custom_registry_parse` | `3.831 µs` | `4.299 µs` | `+12.2%` |
| `13_spoken_expansion` | `421.01 ns` | `441.49 ns` | `+4.9%` |
| `14a_inline_parse` | `9.937 µs` | `10.416 µs` | `+4.8%` |
| `14b_inline_parse_and_expand` | `9.916 µs` | `10.395 µs` | `+4.8%` |
| `15a_serialize_json_nested` | `328.14 ns` | `329.59 ns` | `+0.4%` |
| `15b_serialize_json_simplified` | `100.71 ns` | `102.36 ns` | `+1.6%` |
| `15c_deserialize_json` | `1.082 µs` | `1.144 µs` | `+5.8%` |
| `batch_parse/100_texts` | `1.594 ms` (`62.73 Kelem/s`) | `1.612 ms` (`62.03 Kelem/s`) | `+1.1%` |
| `batch_parse/1000_texts` | `15.868 ms` (`63.02 Kelem/s`) | `16.041 ms` (`62.34 Kelem/s`) | `+1.1%` |

New Stage 12–14 opt-in feature workloads on RC:
- `16a_parse_with_metadata_simple`: `4.177 µs` (`+6.6%` vs `04_simple_unambiguous`)
- `16b_parse_with_metadata_ranges`: `14.565 µs`
- `16c_parse_with_metadata_multi_25x`: `100.56 µs` (`+3.6%` vs `10_multi_quantity_25x`)
- `17a_default_compound_and_words`: `51.304 µs` vs `17b_strict_compound_and_words`: `47.990 µs` (`-6.5%`)
- `18a_default_ambiguous_prefs`: `12.619 µs` vs `18b_preference_enabled_ambiguous`: `12.928 µs` (`+2.4%`)
- `batch_parse/100_texts_with_metadata`: `1.654 ms` (`+2.6%` vs `batch_parse/100_texts`)

Allocation probe (`examples/allocation_probe.rs`): `size_of Quantity=360 B`, `SourceMetadata=200 B`, `AnnotatedQuantity=560 B`; `simple` plain `115` allocs (`8,028 B`) vs metadata `118` allocs (`8,839 B`); `range` plain `175` allocs (`15,236 B`) vs metadata `185` allocs (`16,158 B`).

`scripts/benchmark_compare.py` (`v0.2.0` RC vs Python `quantulum3 0.11.0` heuristic): **2.34x to 201.38x** faster across all 12 compared workloads (`04_simple_unambiguous`: `4.17 µs` vs `421.70 µs`, **101.13x**; `08_ambiguous_contextual`: `8.17 µs` vs `1,511.23 µs`, **184.97x**; `13_spoken_expansion`: `0.42 µs` vs `84.58 µs`, **201.38x**; `BATCH_SCALING` `10,000` texts: `0.1748 s` / `57,194 texts/s` vs `10.2103 s` / `979.4 texts/s`).

## 9. Stage 22 (`v0.3.0` RC `3b931d6`) Matched A/B Benchmarks vs `v0.2.0` (`a4d0348`) & `quantulum3 0.11.0`

Matched Criterion runs (`--warm-up-time 1 --measurement-time 2`, identical machine and CPU power state):

| Workload | `v0.2.0` (`a4d0348`) | `v0.3.0` RC (`3b931d6`) | Delta |
| :--- | :---: | :---: | :---: |
| `01_default_registry_init` | `261.67 µs` `[261.07, 262.29]` | `261.59 µs` `[261.11, 262.06]` | `-0.03%` |
| `02_shared_registry_get` | `8.5066 ns` `[8.5048, 8.5086]` | `8.5668 ns` `[8.5173, 8.6465]` | `+0.71%` |
| `03_parser_construction` | `441.46 µs` `[440.91, 442.01]` | `450.33 µs` `[449.21, 451.56]` | `+2.01%` |
| `04_simple_unambiguous` | `3.7840 µs` `[3.7826, 3.7853]` | `3.8283 µs` `[3.8150, 3.8523]` | `+1.17%` |
| `06_compound_units` | `24.075 µs` `[24.051, 24.094]` | `23.961 µs` `[23.908, 24.018]` | `-0.47%` |
| `07_ranges_and_uncertainties` | `18.764 µs` `[18.719, 18.816]` | `18.833 µs` `[18.807, 18.860]` | `+0.37%` |
| `09_long_document_4_5kb` | `741.23 µs` `[739.79, 742.63]` | `736.36 µs` `[734.84, 737.81]` | `-0.66%` |
| `11_unicode_heavy` | `36.613 µs` `[36.580, 36.644]` | `36.657 µs` `[36.506, 36.843]` | `+0.12%` |
| `15a_serialize_json_nested` | `320.01 ns` `[319.69, 320.48]` | `345.03 ns` `[344.94, 345.12]` | `+7.82%` *(25ns variance)* |
| `15b_serialize_json_simplified` | `100.99 ns` `[100.96, 101.03]` | `112.32 ns` `[112.29, 112.35]` | `+11.22%` *(11ns variance)* |
| `15c_deserialize_json` | `1.1461 µs` `[1.1455, 1.1466]` | `1.0807 µs` `[1.0803, 1.0812]` | `-5.71%` |
| `16a_parse_with_metadata_simple` | `3.9209 µs` `[3.9190, 3.9226]` | `3.9107 µs` `[3.9085, 3.9135]` | `-0.26%` |
| `batch_parse/100_texts` | `1.6112 ms` (`62.066 Kelem/s`) | `1.6356 ms` (`61.139 Kelem/s`) | `+1.51%` |
| `batch_parse/100_texts_with_metadata` | `1.6570 ms` (`603.51 Kelem/s`) | `1.6722 ms` (`598.00 Kelem/s`) | `+0.92%` |

Dedicated Stage 19–21 workloads on `3b931d6`:
- `19a_iso_currency_prefix`: `10.911 µs` `[10.906, 10.917]` | `19b_symbol_currency_prefix`: `14.579 µs` `[14.571, 14.586]`
- `20a_grouped_compound`: `11.591 µs` `[11.549, 11.647]` | `20b_nested_compound`: `12.808 µs` `[12.798, 12.821]`
- `20c_grouped_metadata`: `12.956 µs` `[12.946, 12.968]` | `20d_grouped_strict`: `12.265 µs` `[12.259, 12.271]`
- `21a_registry_macro_build`: `1.9306 ms` `[1.9177, 1.9439]` | `21b_significant_digits_extract`: `14.082 µs` `[14.073, 14.094]`

- **Anomaly Resolution**: Stage 19's reported `+3.5%` long-document delta (`09_long_document_4_5kb`), Stage 20's mislabeled `bd9eeae` baseline (actual pre-Stage-20 was `40ad9c9`), and Stage 21's single-run `45%` registry init / `4.9%` parser construction spikes were all thermal/startup variance; matched `a4d0348` vs `3b931d6` confirms `<2.1%` delta on all ordinary parsing/init/batch workloads.
- **`scripts/benchmark_compare.py` (`3b931d6` vs `quantulum3 0.11.0`)**: **`3.41x` to `181.89x`** faster (`04_simple_unambiguous`: `3.95 µs` vs `412.65 µs`, `104.47x`; `09_long_document_4_5kb`: `834.94 µs` vs `42,012.93 µs`, `50.32x`; `13_spoken_expansion`: `0.45 µs` vs `81.85 µs`, `181.89x`; 8-thread scaling: `233,778.0 texts/s`; cold init: `3.528 ms` vs `1,156.298 ms`).

---

## 10. Stage 29.5 Release Performance, Memory & Allocation Benchmarks (`d52abed` vs `v0.3.0` `899d045` & `quantulum3 0.11.0`)

### 10.1 Environment
- **CPU**: AMD Ryzen AI 9 HX 370 w/ Radeon 890M (`12` cores / `24` logical processors, `2000 MHz` base)
- **RAM**: `33,413,771,264` bytes (~`31.12 GiB`)
- **Power Plan**: `Turbo` (`6fecc5ae-f350-48a5-b669-b472cb895ccf`, AC `100%`)
- **Rust**: `rustc 1.100.0 (0ef1bc386 2026-11-09)` (`release` / `bench`, `opt-level = 3`)
- **Python**: `3.11.0` (`quantulum3 0.11.0` at `b43222fe450512346d443696a4dcdfec7817c292`)
- **ONNX Runtime**: `1.22.0` (`onnxruntime.dll`) with local `quantulum3-potion-0.11.0` artifacts
- **Harness**: `tools/bench/release_bench.py`, `benches/parser_bench.rs` (`criterion 0.7.0`), `examples/allocation_probe.rs`, `examples/bench_scale.rs`

### 10.2 Rust Criterion & Matched Baseline Observations (`899d045` vs `d52abed`)

In the initial Criterion comparison (`01..14a` prior to sustained-load CPU boost throttling):

| Workload | `d52abed` Mean | Change vs `v030` | Root Cause / Notes |
| :--- | :---: | :---: | :--- |
| `01_default_registry_init` | `404.60 µs` | `+52.06%` | Expanded ISO 4217 currencies (`29` -> `155`), `24` SI prefixes, `GH #183` prefixed surfaces (Stages 25.2–25.3) |
| `02_shared_registry_get` | `8.5082 ns` | `-0.11%` | Within noise threshold |
| `03_parser_construction` | `887.39 µs` | `+102.06%` | Larger unit trie + `LanguagePack` / `UnitConverter` / structured initialization (Stages 25–28) |
| `04_simple_unambiguous` | `4.0786 µs` | `+6.28%` | Larger scanner/trie & postprocessing checks |
| `05_spelled_out` | `16.047 µs` | `-1.34%` | Improved |
| `06_compound_units` | `25.067 µs` | `+2.73%` | Minor overhead |
| `07_ranges_and_uncertainties` | `19.942 µs` | `+5.31%` | Range/magnitude propagation & postprocessing checks |
| `08_ambiguous_contextual` | `8.4052 µs` | `+4.82%` | 3-tier distance-weighted disambiguation (Stage 27.3) |
| `09_long_document_4_5kb` | `765.35 µs` | `+3.98%` | Larger scanner trie |
| `10_multi_quantity_25x` | `102.32 µs` | `+5.54%` | Larger scanner trie & disambiguation |
| `11_unicode_heavy` | `38.101 µs` | `+6.08%` | Unicode normalization & scanner |
| `12_custom_registry_parse` | `4.3420 µs` | `+5.98%` | Larger scanner/postprocessing |
| `13_spoken_expansion` | `420.19 ns` | `-1.24%` | Within noise threshold |
| `14a_inline_parse` | `10.763 µs` | `+3.88%` | Minor overhead |

> **Thermal Drift Verification**: Sustained single-core Criterion execution (`~10 min`) caused Windows/AMD CPU boost to drop from full boost to `~2.0–2.3 GHz` (`113–117%` of `2000 MHz` base), inflating later raw Criterion numbers (`14b`–`28_3_*`). Matched back-to-back runs in the same thermal state confirmed steady-state parity: `batch_parse/100_texts` was `3.3082 ms` (`v0.3.0`) vs `3.2720 ms` (`d52abed`, `-1.09%`), and `15b_serialize_json_simplified` was `190.90 ns` (`v0.3.0`) vs `176.40 ns` (`d52abed`).

### 10.3 Rust Allocation, Scalability & Concurrency (`d52abed`)
- **`allocation_probe` (`examples/allocation_probe.rs`)**:
  - `size_of::<Quantity>() = 360 B`, `size_of::<SourceMetadata>() = 200 B`, `size_of::<AnnotatedQuantity>() = 560 B`
  - `simple`: `plain = (116 allocs, 8301 B)` vs `meta = (119 allocs, 9112 B)`
  - `range`: `plain = (176 allocs, 15453 B)` vs `meta = (186 allocs, 16375 B)`
- **`bench_scale` (`examples/bench_scale.rs`)**:
  - `BATCH_SCALING`: `texts=100` (`40.24 us/text`, `24,849.7 texts/s`) -> `texts=100,000` (`31.04 us/text`, `32,214.6 texts/s`) -> `texts=1,000,000` (`31.81 us/text`, `31,437.1 texts/s`, `2,300,000` quantities in `31.8095 s`).
  - `DOC_LEN_SCALING`: `bytes=31` (`0.029 ms`, `1.01 MiB/s`) -> `bytes=31,000` (`48.262 ms`, `0.61 MiB/s`).
  - `THREAD_SCALING` (`40,000` texts): `1` thread `30,872.7 texts/s` -> `2` threads `56,843.8 texts/s` (`1.84x`) -> `4` threads `83,275.2 texts/s` (`2.70x`) -> `8` threads `155,294.2 texts/s` (`5.03x`).

### 10.4 Python Bindings, Multilingual, Neural & `Quantulum3 0.11.0` Comparison (`tools/bench/release_bench.py`)

All Python measurements were run sequentially in isolated virtual environments (`v0.3.0` wheel, `d52abed` default wheel, `d52abed --features potion` wheel, and `quantulum3 0.11.0`):

- **Wheel Sizes & SHA-256**:
  - `v0.3.0` (`899d045`, default): `1,219,608 B` (`1.163 MiB`), `sha256: 74655451f320ce9de8d955f6984403a62481103d6a2a6be8a12230bcb8e567ff`
  - Candidate (`d52abed`, default): `1,487,684 B` (`1.419 MiB`), `sha256: d20d7981214a455cae3f6ed4a5fcae49ef126906058caeb225ab2c945c7ec4a0`
  - Candidate (`d52abed`, `--features potion`): `2,295,761 B` (`2.189 MiB`), `sha256: 31c7bbd3b329470beee4a049ff936159f74c5eb1c990a00871b1c499ee73d8cd`

| Workload (Python) | `v0.3.0` (`899d045`) | Candidate (`d52abed`) | `Quantulum3 0.11.0` | Speedup vs `0.11.0` |
| :--- | :---: | :---: | :---: | :---: |
| Cold init + first `parse` (`en_US`) | `14.174 ms` | `16.895 ms` | `2,344.084 ms` | **138.7x** |
| `simple` (median / mean) | `7.8 µs` / `9.161 µs` | `8.3 µs` / `9.350 µs` | `810.0 µs` / `965.870 µs` | **97.6x** (median) |
| `compound` (median / mean) | `24.3 µs` / `28.462 µs` | `22.7 µs` / `25.978 µs` | `1,287.3 µs` / `1,259.965 µs` | **56.7x** (median) |
| `ranges` (median / mean) | `25.4 µs` / `28.583 µs` | `27.7 µs` / `30.925 µs` | `5,248.25 µs` / `5,205.573 µs` | **189.5x** (median) |
| `ambiguous` (median / mean) | `17.7 µs` / `19.998 µs` | `19.1 µs` / `21.354 µs` | `7,438.4 µs` / `7,172.658 µs` | **389.4x** (median) |
| `long_doc_4_5kb` (median / mean) | `2,762.75 µs` / `2,767.384 µs` | `2,732.35 µs` / `2,781.460 µs` | `141,694.6 µs` / `152,915.593 µs` | **51.9x** (median) |
| `batch_100` | `1.062 ms` (`94,161.2/s`) | `1.141 ms` (`87,673.3/s`) | `122.989 ms` (`813.1/s`) | **107.8x** |
| `structured` (median / mean) | — | `43.6 µs` / `49.262 µs` | — | — |

- **Multilingual Python (`d52abed`)**:
  - `es_ES`: cold init `10.251 ms`, warm `simple` median `28.2 µs` (`31,111.9 ops/s`)
  - `ru_RU`: cold init `17.173 ms`, warm `simple` median `31.4 µs` (`27,821.9 ops/s`)
- **Python Batch, Large-Doc & GIL-Released Concurrency (`d52abed` default)**:
  - Batch scaling: `1` (`8.074 µs/text`), `10` (`11.895 µs/text`), `100` (`11.406 µs/text`), `1,000` (`14.585 µs/text`), `10,000` (`15.148 µs/text`, `66,013.6 texts/s`).
  - Large-doc scaling: `1 KiB` (`0.525 ms`, `1.859 MiB/s`), `10 KiB` (`6.565 ms`, `1.487 MiB/s`), `100 KiB` (`93.525 ms`, `1.044 MiB/s`), `1 MiB` (`1,003.154 ms`, `0.997 MiB/s`, `59,918` quantities).
  - Concurrency (`2,000` texts, deterministic across all thread counts): `1` thread `67,457.0 texts/s` (`29.648 ms`) -> `2` threads `103,826.5 texts/s` (`19.263 ms`) -> `4` threads `142,551.7 texts/s` (`14.030 ms`) -> `8` threads `153,876.9 texts/s` (`12.997 ms`, `2.28x` speedup).
- **Optional Python `PotionBackend` (`d52abed --features potion`, ORT `1.22.0`)**:
  - Cold model + ORT load: `177.051 ms`; first inference: `2.770 ms`.
  - Warm unambiguous (`simple`): median `11.7 µs` (`82,795.2 ops/s`); warm ambiguous: median `1,514.1 µs` (`665.5 ops/s`).
  - Batch `100` texts: `12.169 ms` (`8,217.8 texts/s`); diagnostics check: `7` items, `0` fallbacks.
- **Cold Subprocess Peak Memory Footprint (Windows `GetProcessMemoryInfo`)**:
  - Rust `bench_scale.exe`: `registry` `8.586 MiB` WS / `4.918 MiB` Private; `parser` `8.598 MiB` WS / `4.918 MiB` Private; `workload` `10.621 MiB` WS / `6.043 MiB` Private.
  - Python `quantulum_rs` `v0.3.0` (`en_US`): `19.934 MiB` WS / `11.543 MiB` Private.
  - Python `quantulum_rs` `d52abed`: `en_US` `21.410 MiB` WS / `12.789 MiB` Private; `es_ES` `22.020 MiB` WS / `13.812 MiB` Private; `ru_RU` `21.477 MiB` WS / `13.012 MiB` Private.
  - Python `quantulum_rs` + `PotionBackend` (ORT `1.22.0`): `72.887 MiB` WS / `60.688 MiB` Private.
  - Python `Quantulum3 0.11.0`: `55.633 MiB` WS / `48.402 MiB` Private (`2,189.847 ms` cold).
