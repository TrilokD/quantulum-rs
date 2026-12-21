#!/usr/bin/env python3
"""Reproducible release benchmark harness for quantulum-rs vs Quantulum3.

Measures:
- Wheel & installed footprint (via --wheel-info)
- Cold startup & steady-state latency (quantulum_rs vs quantulum3)
- Multilingual (en_US, es_ES, ru_RU) init & warm parsing
- Batch scaling (1, 10, 100, 1000, 10000) & large-input scaling (1 KiB..1 MiB)
- Concurrency / GIL release (1, 2, 4, 8 threads) with determinism check
- Optional Potion neural backend (cold load, first/warm inference, batch, diagnostics)
- Subprocess PeakWorkingSet / PrivateBytes memory footprint (Rust & Python)
"""

from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
import statistics
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


SAMPLE_SIMPLE = "The cable is 12.5 km long."
SAMPLE_COMPOUND = "Acceleration is 9.8 m/s^2 and power is 12.5 kW/m^2."
SAMPLE_RANGE = "Between 10 and 15 kg, or 5 +/- 0.2 kg and 10 to 20 m."
SAMPLE_AMBIGUOUS = "The capacitor is 12.5 F and the oven operates at 350 F."
SAMPLE_STRUCTURED = "Measured in kilograms, the box is 10 cm x 20 cm x 30 cm and weighs about 5 kg."
SAMPLE_ES = "El cable mide 12,5 kilómetros y pesa 3,2 kg."
SAMPLE_RU = "Длина кабеля составляет 12,5 км, масса 3,2 кг."

BATCH_CORPUS = [
    "The bridge spans 1250 m across the river.",
    "Capacitor rated at 12.5 F.",
    "The oven operates at 350 F.",
    "Acceleration is 9.8 m/s^2.",
    "The project cost USD 5000 last year.",
    "Between 10 and 15 kg of steel.",
    "The pipe diameter is 2.5 inches.",
    "Measured 450 km/h at altitude.",
    "The battery stores 100 kWh.",
    "Water boils at 100 degrees Celsius.",
]


class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("PageFaultCount", wintypes.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
    ]


def measure_subprocess_memory(cmd: list[str], env: dict[str, str] | None = None) -> dict[str, float]:
    """Run a subprocess and return wall time + Windows peak working set / private commit in MiB."""
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    t0 = time.perf_counter()
    proc = subprocess.Popen(cmd, env=merged_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    stdout, stderr = proc.communicate()
    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(
            f"Subprocess {cmd} failed ({proc.returncode}): {stderr.decode(errors='replace')}"
        )
    result: dict[str, float | str] = {
        "wall_ms": round(elapsed_ms, 3),
        "stdout": stdout.decode(errors="replace").strip(),
    }
    if os.name == "nt":
        # Re-run? No, we need process handle BEFORE WaitForExit/communicate closes it?
        # Popen keeps proc._handle open until proc.__del__ or CloseHandle!
        psapi = ctypes.WinDLL("psapi", use_last_error=True)
        counters = PROCESS_MEMORY_COUNTERS_EX()
        counters.cb = ctypes.sizeof(PROCESS_MEMORY_COUNTERS_EX)
        ok = psapi.GetProcessMemoryInfo(
            int(proc._handle), ctypes.byref(counters), counters.cb
        )
        if ok:
            mib = 1024.0 * 1024.0
            result["peak_working_set_mib"] = round(counters.PeakWorkingSetSize / mib, 3)
            result["peak_private_mib"] = round(counters.PeakPagefileUsage / mib, 3)
    return result  # type: ignore[return-value]


def bench_us(fn, iters: int, warmup: int = 20) -> dict[str, float]:
    for _ in range(warmup):
        fn()
    samples_us: list[float] = []
    t_total_0 = time.perf_counter()
    for _ in range(iters):
        t0 = time.perf_counter_ns()
        fn()
        samples_us.append((time.perf_counter_ns() - t0) / 1000.0)
    total_s = time.perf_counter() - t_total_0
    samples_us.sort()
    p95_idx = min(len(samples_us) - 1, int(0.95 * len(samples_us)))
    return {
        "iters": iters,
        "mean_us": round(statistics.fmean(samples_us), 3),
        "median_us": round(statistics.median(samples_us), 3),
        "p95_us": round(samples_us[p95_idx], 3),
        "ops_per_s": round(iters / total_s, 1) if total_s > 0 else 0.0,
    }


def make_doc(target_bytes: int) -> str:
    chunk = "The cable is 12.5 km long, weighs 4.2 kg, and carries 230 V at 50 Hz. "
    reps = max(1, (target_bytes + len(chunk) - 1) // len(chunk))
    return (chunk * reps)[:target_bytes]


def run_quantulum_rs(args: argparse.Namespace) -> dict:
    import quantulum_rs

    info = {
        "backend": "quantulum_rs",
        "version": getattr(quantulum_rs, "__version__", "unknown"),
        "file": str(Path(quantulum_rs.__file__).resolve()),
        "potion_available": bool(
            getattr(quantulum_rs, "is_potion_available", lambda: False)()
        ),
    }

    t0 = time.perf_counter()
    parser_en = quantulum_rs.QuantulumParser()
    _ = parser_en.parse(SAMPLE_SIMPLE)
    en_cold_ms = (time.perf_counter() - t0) * 1000.0

    results: dict = {"info": info, "cold_init_ms": {"en_US": round(en_cold_ms, 3)}}

    # Warm single-text workloads
    long_doc = make_doc(4500)
    results["workloads"] = {
        "simple": bench_us(lambda: parser_en.parse(SAMPLE_SIMPLE), 2000),
        "compound": bench_us(lambda: parser_en.parse(SAMPLE_COMPOUND), 1000),
        "ranges": bench_us(lambda: parser_en.parse(SAMPLE_RANGE), 1000),
        "ambiguous": bench_us(lambda: parser_en.parse(SAMPLE_AMBIGUOUS), 1000),
        "long_doc_4_5kb": bench_us(lambda: parser_en.parse(long_doc), 100, warmup=5),
    }

    if hasattr(parser_en, "parse_structured"):
        results["workloads"]["structured"] = bench_us(
            lambda: parser_en.parse_structured(SAMPLE_STRUCTURED), 1000
        )

    if hasattr(quantulum_rs, "UnitConverter"):
        conv = quantulum_rs.UnitConverter()
        results["workloads"]["convert_linear"] = bench_us(
            lambda: conv.convert_value(12.5, "kilometre", "metre"), 5000
        )
        results["workloads"]["convert_compound"] = bench_us(
            lambda: conv.convert_value(100.0, "kilometre per hour", "metre per second"), 1000
        )

    # Multilingual (if supported)
    try:
        quantulum_rs.QuantulumParser(lang="es_ES")
        has_lang = True
    except TypeError:
        has_lang = False
    if has_lang:
        ml = {}
        for lang, sample in [("es_ES", SAMPLE_ES), ("ru_RU", SAMPLE_RU)]:
            t0 = time.perf_counter()
            p_lang = quantulum_rs.QuantulumParser(lang=lang)
            _ = p_lang.parse(sample)
            init_ms = (time.perf_counter() - t0) * 1000.0
            ml[lang] = {
                "init_and_first_ms": round(init_ms, 3),
                "warm_simple": bench_us(lambda p=p_lang, s=sample: p.parse(s), 1000),
            }
        results["multilingual"] = ml

    # Batch scaling
    batch_results = {}
    for n in [1, 10, 100, 1000, 10000]:
        texts = [BATCH_CORPUS[i % len(BATCH_CORPUS)] for i in range(n)]
        iters = 50 if n <= 100 else (10 if n == 1000 else 3)
        warmup = 5 if n <= 1000 else 1
        t0 = time.perf_counter()
        for _ in range(warmup):
            parser_en.parse_many(texts)
        t0 = time.perf_counter()
        for _ in range(iters):
            out = parser_en.parse_many(texts)
        elapsed = time.perf_counter() - t0
        total_texts = n * iters
        batch_results[str(n)] = {
            "ms_per_batch": round((elapsed / iters) * 1000.0, 3),
            "us_per_text": round((elapsed / total_texts) * 1_000_000.0, 3),
            "texts_per_s": round(total_texts / elapsed, 1),
            "quantities_per_batch": sum(len(x) for x in out),
        }
    results["batch_scaling"] = batch_results

    # Large input scaling
    doc_results = {}
    for kb in [1, 10, 100, 1024]:
        doc = make_doc(kb * 1024)
        iters = 200 if kb == 1 else (30 if kb == 10 else (5 if kb == 100 else 2))
        warmup = 5 if kb <= 10 else 1
        for _ in range(warmup):
            parser_en.parse(doc)
        t0 = time.perf_counter()
        for _ in range(iters):
            q = parser_en.parse(doc)
        elapsed = time.perf_counter() - t0
        ms_per_doc = (elapsed / iters) * 1000.0
        mib_per_s = ((len(doc) / (1024.0 * 1024.0)) * iters) / elapsed
        doc_results[f"{kb}KiB"] = {
            "bytes": len(doc),
            "ms_per_doc": round(ms_per_doc, 3),
            "mib_per_s": round(mib_per_s, 3),
            "quantities": len(q),
        }
    results["doc_scaling"] = doc_results

    # Concurrency / GIL release
    conc_texts = [BATCH_CORPUS[i % len(BATCH_CORPUS)] for i in range(2000)]
    baseline_sig = [
        [(q.value, q.unit.name, q.span) for q in parser_en.parse(t)]
        for t in conc_texts[:20]
    ]
    conc_results = {}
    for threads in [1, 2, 4, 8]:
        chunk_size = len(conc_texts) // threads
        chunks = [
            conc_texts[i * chunk_size : (i + 1) * chunk_size]
            for i in range(threads)
        ]

        def worker(chunk: list[str]) -> list:
            return parser_en.parse_many(chunk)

        t0 = time.perf_counter()
        with ThreadPoolExecutor(max_workers=threads) as ex:
            parts = list(ex.map(worker, chunks))
        elapsed = time.perf_counter() - t0
        flat = [item for sub in parts for item in sub]
        check_sig = [
            [(q.value, q.unit.name, q.span) for q in qs] for qs in flat[:20]
        ]
        if check_sig != baseline_sig:
            raise AssertionError(f"Non-deterministic threaded output at threads={threads}")
        conc_results[str(threads)] = {
            "wall_ms": round(elapsed * 1000.0, 3),
            "texts_per_s": round(len(conc_texts) / elapsed, 1),
            "deterministic": True,
        }
    results["concurrency_2000_texts"] = conc_results

    # Optional Potion neural backend
    if args.potion_dir and getattr(quantulum_rs, "is_potion_available", lambda: False)():
        potion_dir = Path(args.potion_dir)
        ort_dll = args.ort_dll

        t0 = time.perf_counter()
        backend = quantulum_rs.PotionBackend(
            str(potion_dir),
            ort_dylib_path=ort_dll,
        )
        potion_parser = quantulum_rs.QuantulumParser(potion_backend=backend)
        cold_load_ms = (time.perf_counter() - t0) * 1000.0

        t0 = time.perf_counter()
        _ = potion_parser.parse(SAMPLE_AMBIGUOUS)
        first_inf_ms = (time.perf_counter() - t0) * 1000.0

        diag_texts = [
            "The capacitor is 12.5 F and the oven operates at 350 F.",
            "The bridge spans 1250 m and weighs 40 t.",
            "Motor draws 17.0 A at startup.",
            "The screen is 27 inches diagonal.",
            "Pressure reached 120 mmHg.",
        ]
        fallback_count = 0
        total_items = 0
        if hasattr(potion_parser, "parse_with_diagnostics"):
            for dt in diag_texts:
                _qs, items = potion_parser.parse_with_diagnostics(dt)
                total_items += len(items)
                for item in items:
                    method = str(getattr(item, "decision_source", getattr(item, "method", repr(item))))
                    if "neural" not in method.lower() and "potion" not in method.lower():
                        fallback_count += 1

        potion_batch_100 = [BATCH_CORPUS[i % len(BATCH_CORPUS)] for i in range(100)]
        t0 = time.perf_counter()
        for _ in range(3):
            potion_parser.parse_many(potion_batch_100)
        batch_elapsed = (time.perf_counter() - t0) / 3.0

        results["potion"] = {
            "ort_dll": ort_dll,
            "cold_load_ms": round(cold_load_ms, 3),
            "first_inference_ms": round(first_inf_ms, 3),
            "warm_ambiguous": bench_us(
                lambda: potion_parser.parse(SAMPLE_AMBIGUOUS), 50, warmup=5
            ),
            "warm_simple": bench_us(
                lambda: potion_parser.parse(SAMPLE_SIMPLE), 50, warmup=5
            ),
            "batch_100_ms": round(batch_elapsed * 1000.0, 3),
            "batch_100_texts_per_s": round(100.0 / batch_elapsed, 1),
            "diagnostics_items": total_items,
            "fallback_count": fallback_count,
        }

    return results


def run_quantulum3(_args: argparse.Namespace) -> dict:
    from quantulum3 import parser as q3_parser

    t0 = time.perf_counter()
    _ = q3_parser.parse(SAMPLE_SIMPLE)
    cold_ms = (time.perf_counter() - t0) * 1000.0

    long_doc = make_doc(4500)
    workloads = {
        "simple": bench_us(lambda: q3_parser.parse(SAMPLE_SIMPLE), 200, warmup=10),
        "compound": bench_us(lambda: q3_parser.parse(SAMPLE_COMPOUND), 100, warmup=5),
        "ranges": bench_us(lambda: q3_parser.parse(SAMPLE_RANGE), 100, warmup=5),
        "ambiguous": bench_us(lambda: q3_parser.parse(SAMPLE_AMBIGUOUS), 100, warmup=5),
        "long_doc_4_5kb": bench_us(lambda: q3_parser.parse(long_doc), 15, warmup=2),
    }

    texts_100 = [BATCH_CORPUS[i % len(BATCH_CORPUS)] for i in range(100)]
    t0 = time.perf_counter()
    for t in texts_100:
        q3_parser.parse(t)
    batch_100_s = time.perf_counter() - t0

    return {
        "info": {
            "backend": "quantulum3",
            "version": "0.11.0",
            "file": str(Path(q3_parser.__file__).resolve()),
        },
        "cold_init_ms": {"en_US": round(cold_ms, 3)},
        "workloads": workloads,
        "batch_scaling": {
            "100": {
                "ms_per_batch": round(batch_100_s * 1000.0, 3),
                "us_per_text": round((batch_100_s / 100.0) * 1_000_000.0, 3),
                "texts_per_s": round(100.0 / batch_100_s, 1),
            }
        },
    }


def measure_python_memory(py_exe: str, code: str) -> dict[str, float]:
    """Run a Python snippet in a fresh subprocess and measure its own Windows peak memory."""
    wrapper = (
        "import ctypes, json, os, time\n"
        "from ctypes import wintypes\n"
        "t0 = time.perf_counter()\n"
        f"{code}\n"
        "elapsed_ms = (time.perf_counter() - t0) * 1000.0\n"
        "res = {'wall_ms': round(elapsed_ms, 3)}\n"
        "if os.name == 'nt':\n"
        "    class PMC(ctypes.Structure):\n"
        "        _fields_ = [('cb', wintypes.DWORD), ('PageFaultCount', wintypes.DWORD),\n"
        "            ('PeakWorkingSetSize', ctypes.c_size_t), ('WorkingSetSize', ctypes.c_size_t),\n"
        "            ('QuotaPeakPagedPoolUsage', ctypes.c_size_t), ('QuotaPagedPoolUsage', ctypes.c_size_t),\n"
        "            ('QuotaPeakNonPagedPoolUsage', ctypes.c_size_t), ('QuotaNonPagedPoolUsage', ctypes.c_size_t),\n"
        "            ('PagefileUsage', ctypes.c_size_t), ('PeakPagefileUsage', ctypes.c_size_t),\n"
        "            ('PrivateUsage', ctypes.c_size_t)]\n"
        "    c = PMC(); c.cb = ctypes.sizeof(PMC)\n"
        "    k32 = ctypes.WinDLL('kernel32'); k32.GetCurrentProcess.restype = wintypes.HANDLE\n"
        "    psapi = ctypes.WinDLL('psapi')\n"
        "    psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(PMC), wintypes.DWORD]\n"
        "    h = k32.GetCurrentProcess()\n"
        "    if psapi.GetProcessMemoryInfo(h, ctypes.byref(c), c.cb):\n"
        "        mib = 1024.0 * 1024.0\n"
        "        res['peak_working_set_mib'] = round(c.PeakWorkingSetSize / mib, 3)\n"
        "        res['peak_private_mib'] = round(c.PeakPagefileUsage / mib, 3)\n"
        "print(json.dumps(res))\n"
    )
    proc = subprocess.run([py_exe, "-c", wrapper], capture_output=True, text=True, check=True)
    return json.loads(proc.stdout.strip().splitlines()[-1])


def run_memory_suite(args: argparse.Namespace) -> dict:
    mem: dict = {}
    if args.rust_bench_exe:
        rust_mem = {}
        for phase in ["registry", "parser", "workload"]:
            rust_mem[phase] = measure_subprocess_memory(
                [args.rust_bench_exe], env={"QUANTULUM_MEM_PHASE": phase}
            )
        mem["rust_bench_scale"] = rust_mem

    py = sys.executable
    py_probes = {
        "python_quantulum_rs_en": "import quantulum_rs; p=quantulum_rs.QuantulumParser(); p.parse('12.5 km')",
    }
    if args.include_ml_mem:
        py_probes["python_quantulum_rs_es"] = (
            "import quantulum_rs; p=quantulum_rs.QuantulumParser(lang='es_ES'); p.parse('12,5 km')"
        )
        py_probes["python_quantulum_rs_ru"] = (
            "import quantulum_rs; p=quantulum_rs.QuantulumParser(lang='ru_RU'); p.parse('12,5 км')"
        )
    if args.potion_dir and args.ort_dll:
        pdir = Path(args.potion_dir)
        py_probes["python_quantulum_rs_potion"] = (
            "import quantulum_rs; "
            f"b=quantulum_rs.PotionBackend({str(pdir)!r}, ort_dylib_path={args.ort_dll!r}); "
            "p=quantulum_rs.QuantulumParser(potion_backend=b); p.parse('The capacitor is 12.5 F.')"
        )
    if args.include_q3_mem:
        py_probes["python_quantulum3"] = (
            "from quantulum3 import parser; parser.parse('12.5 km')"
        )

    py_mem = {}
    for name, code in py_probes.items():
        py_mem[name] = measure_python_memory(py, code)
    mem["python_subprocesses"] = py_mem
    return mem


def wheel_stats(wheel_path: str) -> dict:
    p = Path(wheel_path)
    h = hashlib.sha256(p.read_bytes()).hexdigest()
    return {
        "path": str(p),
        "bytes": p.stat().st_size,
        "mib": round(p.stat().st_size / (1024.0 * 1024.0), 3),
        "sha256": h,
    }


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--mode", choices=["quantulum_rs", "quantulum3", "memory", "wheel_info"], required=True)
    ap.add_argument("--potion-dir", default=None)
    ap.add_argument("--ort-dll", default=None)
    ap.add_argument("--rust-bench-exe", default=None)
    ap.add_argument("--include-ml-mem", action="store_true")
    ap.add_argument("--include-q3-mem", action="store_true")
    ap.add_argument("--wheels", nargs="*", default=[])
    ap.add_argument("--out", default=None)
    args = ap.parse_args()

    if args.mode == "quantulum_rs":
        data = run_quantulum_rs(args)
    elif args.mode == "quantulum3":
        data = run_quantulum3(args)
    elif args.mode == "memory":
        data = run_memory_suite(args)
    elif args.mode == "wheel_info":
        data = {"wheels": [wheel_stats(w) for w in args.wheels]}
    else:
        raise ValueError(args.mode)

    payload = json.dumps(data, indent=2)
    if args.out:
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_text(payload, encoding="utf-8")
    print(payload)


if __name__ == "__main__":
    main()
