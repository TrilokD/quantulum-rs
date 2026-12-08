"""Python quantulum3 0.11.0 benchmark runner mirroring Rust workloads and scaling."""

import hashlib
import json
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, r"C:\Users\Trilok\AppData\Local\Temp\quantulum3-upstream")

from quantulum3 import load, parser, speak
from quantulum3 import model_disambiguation as md
from quantulum3.classes import Quantity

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


def bench(iters, fn):
    t0 = time.perf_counter()
    for _ in range(iters):
        fn()
    return time.perf_counter() - t0


def main():
    md.set_backend(None)
    corpus_sha = hashlib.sha256(
        json.dumps(SHARED_CORPUS, ensure_ascii=False).encode("utf-8")
    ).hexdigest()
    print(f"CORPUS_SHA256={corpus_sha}")

    # Cold init (including wiki.json/usage.json load on first parse)
    t0 = time.perf_counter()
    _ = parser.parse("1 km")
    cold_first_ms = (time.perf_counter() - t0) * 1e3
    print(f"COLD_INIT: first_parse_including_lazy_loads={cold_first_ms:.3f} ms")

    long_doc = ("Laser wavelength 532 nm, pulse energy 1.2 mJ, pressure 150 kPa. " * 75)
    multi_doc = ("5 kg, 12.5 km/h, 350 F, $4.2B, 250 ml, " * 5)
    unicode_doc = "α-quartz wafer width 100 µm at ΔT = 5.0 °C (Москва), 5.5×10⁻³ N/mm² and 2⁴ Ω."
    sample_qty = parser.parse("12.5 km")[0]
    sample_json = sample_qty.to_json(include_unit_dict=True, include_entity_dict=True)

    # Warmup
    for s in SHARED_CORPUS:
        parser.parse(s)

    cases = [
        ("04_simple_unambiguous", 200, lambda: parser.parse("The cable is 12.5 km long.")),
        ("05_spelled_out", 200, lambda: parser.parse("two and one-half metres plus three hundred fifty grams")),
        ("06_compound_units", 200, lambda: parser.parse("Speed 450 km/h, torque 45 N·m, flux 20 Wh/m².")),
        ("07_ranges_uncertainties", 200, lambda: parser.parse("Between 5 and 10 mm with 12.5 +/- 0.25 kg and -8 to -2 °C.")),
        ("08_ambiguous_contextual", 200, lambda: parser.parse("Capacitor rated at 12.5 F while oven operates at 350 F.")),
        ("09_long_document_4_5kb", 10, lambda: parser.parse(long_doc)),
        ("10_multi_quantity_25x", 20, lambda: parser.parse(multi_doc)),
        ("11_unicode_heavy", 100, lambda: parser.parse(unicode_doc)),
        ("13_spoken_expansion", 2000, lambda: sample_qty.to_spoken()),
        ("14_inline_parse", 200, lambda: (parser.inline_parse("Walked 5 km in 45 minutes."), parser.inline_parse_and_expand("Walked 5 km in 45 minutes."))),
        ("15a_serialize_nested", 2000, lambda: sample_qty.to_json(include_unit_dict=True, include_entity_dict=True)),
        ("15b_deserialize_nested", 2000, lambda: Quantity.from_json(sample_json)),
    ]

    print("WORKLOADS:")
    for name, iters, fn in cases:
        secs = bench(iters, fn)
        us = (secs * 1e6) / iters
        ops = iters / secs
        print(f"  {name}: iters={iters}, total={secs:.4f}s, latency={us:.2f} us, throughput={ops:.1f} ops/s")

    print("BATCH_SCALING:")
    for count in [1, 100, 1000, 10000]:
        t0 = time.perf_counter()
        total_q = 0
        for i in range(count):
            total_q += len(parser.parse(SHARED_CORPUS[i % len(SHARED_CORPUS)]))
        elapsed = time.perf_counter() - t0
        tput = count / elapsed
        us = (elapsed * 1e6) / count
        print(f"  texts={count}: elapsed={elapsed:.4f}s, us_per_text={us:.2f}, throughput={tput:.1f} texts/s, q={total_q}")


if __name__ == "__main__":
    main()
