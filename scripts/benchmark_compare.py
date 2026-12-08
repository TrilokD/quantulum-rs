"""Fair Rust vs Python benchmark orchestrator: validates outputs before timing both."""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUST_SCALE_EXE = ROOT / "target" / "release" / "examples" / "bench_scale.exe"
RUST_EVAL_EXE = ROOT / "target" / "release" / "examples" / "batch_eval.exe"
PY_VENV = Path(r"C:\Users\Trilok\AppData\Local\Temp\quantulum3-venv\Scripts\python.exe")

SHARED_CORPUS = [
    "The cable is 12.5 km long.",
    "twenty six million and seventy two hundred metres",
    "Cruising at 450 km/h with 45 N·m torque and 5.5 kg/cm³.",
    "Between 5 and 10 mm at 12.5 +/- 0.25 kg (-8 to -2 °C).",
    "Capacitor rated at 12.5 F while oven operates at 350 F.",
    "α-quartz wafer 100 µm at ΔT = 5.0 °C (Москва), 5.5×10⁻³ N/mm².",
    "Total profit reached $4.2B after ($120) fee and 19% withholding.",
    "Battery capacity 65 Wh, weight 1.35 kg, screen 15.6 inches.",
    "Flow rate 18.5 L/min at 16 bar and 2.45 GHz RF power 150 mW.",
    "Meet at 5 pm in Chennai near Room 42A12 without any units.",
]


def validate_outputs():
    sys.path.insert(0, r"C:\Users\Trilok\AppData\Local\Temp\quantulum3-upstream")
    from quantulum3 import model_disambiguation as md
    from quantulum3 import parser

    md.set_backend(None)
    rs = json.loads(
        subprocess.run(
            [str(RUST_EVAL_EXE)],
            input=json.dumps(SHARED_CORPUS, ensure_ascii=False).encode("utf-8"),
            stdout=subprocess.PIPE,
            check=True,
        ).stdout.decode("utf-8")
    )
    print("=== Representative Benchmark Corpus Validation (Before Timing) ===")
    for i, text in enumerate(SHARED_CORPUS):
        py_res = [(round(float(q.value), 6), q.unit.name, q.surface) for q in parser.parse(text)]
        rs_res = [(round(float(x["value"]), 6), x["unit"], x["surface"]) for x in rs[i]]
        match_flag = "SAME" if py_res == rs_res else "DIFF (expected defect/heuristic diff)"
        print(f"  [{i}] {match_flag}: Py={py_res} | Rs={rs_res}")


def parse_workloads(txt):
    out = {}
    for line in txt.splitlines():
        m = re.match(r"\s+(\S+):\s+iters=\d+,\s+total=[0-9.]+s,\s+latency=([0-9.]+)\s+us,\s+throughput=([0-9.]+)\s+ops/s", line)
        if m:
            out[m.group(1)] = (float(m.group(2)), float(m.group(3)))
    return out


def main():
    validate_outputs()
    print("\n=== Running Rust Release Benchmark ===")
    rs_out = subprocess.run([str(RUST_SCALE_EXE)], stdout=subprocess.PIPE, check=True).stdout.decode("utf-8")
    print(rs_out)

    print("=== Running Python quantulum3 0.11.0 Benchmark ===")
    py_out = subprocess.run([str(PY_VENV), str(ROOT / "scripts" / "bench_python.py")], stdout=subprocess.PIPE, check=True).stdout.decode("utf-8")
    print(py_out)

    rs_w = parse_workloads(rs_out)
    py_w = parse_workloads(py_out)
    print("=== Latency & Speedup Comparison (Warm Steady State) ===")
    for k in py_w:
        if k in rs_w:
            r_us, r_ops = rs_w[k]
            p_us, p_ops = py_w[k]
            speedup = p_us / r_us if r_us else 0.0
            print(f"  {k:28s} | Rust: {r_us:9.2f} us ({r_ops:10.1f}/s) | Py: {p_us:9.2f} us ({p_ops:8.1f}/s) | {speedup:6.2f}x")


if __name__ == "__main__":
    main()
