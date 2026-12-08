"""Fair side-by-side 1-to-1 evaluation of quantulum3 0.11.0 heuristic vs quantulum-rs."""

import hashlib
import json
import subprocess
from pathlib import Path
from quantulum3 import model_disambiguation as md
from quantulum3 import parser

md.set_backend(None)

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "tests" / "fixtures"
RUST_EXE = ROOT / "target" / "release" / "examples" / "batch_eval.exe"


def run_rust_batch(texts):
    proc = subprocess.run(
        [str(RUST_EXE)],
        input=json.dumps(texts, ensure_ascii=False).encode("utf-8"),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=True,
    )
    return json.loads(proc.stdout.decode("utf-8"))


def run_python_batch(texts):
    out = []
    for text in texts:
        parsed = parser.parse(text)
        out.append(
            [
                {
                    "value": float(q.value),
                    "unit": q.unit.name,
                    "entity": q.unit.entity.name,
                    "surface": q.surface,
                    "span": list(q.span),
                    "uncertainty": float(q.uncertainty) if q.uncertainty is not None else None,
                }
                for q in parsed
            ]
        )
    return out


def score_outputs(cases, predicted_lists):
    tp = fp = fn = unit_ok = ent_ok = span_ok = 0
    for case, actual in zip(cases, predicted_lists):
        text = case["text"]
        expected = case["expected"]
        matched = [False] * len(actual)
        for exp in expected:
            exp_val = float(exp["value"])
            exp_surf = exp["surface"]
            exp_span = exp.get("span")
            if exp_span is None:
                idx_s = text.find(exp_surf)
                exp_span = [idx_s, idx_s + len(exp_surf)] if idx_s >= 0 else None
            allowed_units = exp["unit"]
            allowed_entities = exp["entity"]

            hit = None
            for i, act in enumerate(actual):
                if (
                    not matched[i]
                    and act["surface"] == exp_surf
                    and abs(float(act["value"]) - exp_val) <= 1e-6 * max(abs(exp_val), 1.0)
                ):
                    hit = (i, act)
                    break

            if hit is not None:
                i, act = hit
                matched[i] = True
                tp += 1
                if exp_span is not None and act["span"] == list(exp_span):
                    span_ok += 1
                if act["unit"] in allowed_units:
                    unit_ok += 1
                if act["entity"] in allowed_entities:
                    ent_ok += 1
            else:
                fn += 1

        for used in matched:
            if not used:
                fp += 1

    prec = tp / (tp + fp) if (tp + fp) else 0.0
    rec = tp / (tp + fn) if (tp + fn) else 0.0
    f1 = 2 * prec * rec / (prec + rec) if (prec + rec) else 0.0
    return {
        "tp": tp,
        "fp": fp,
        "fn": fn,
        "precision": prec,
        "recall": rec,
        "f1": f1,
        "unit_ok": unit_ok,
        "unit_acc": unit_ok / tp if tp else 0.0,
        "entity_ok": ent_ok,
        "entity_acc": ent_ok / tp if tp else 0.0,
        "span_ok": span_ok,
        "span_acc": span_ok / tp if tp else 0.0,
    }


def compute_agreement(rust_lists, py_lists):
    exact_extract_texts = 0
    exact_semantic_texts = 0
    for rs, py in zip(rust_lists, py_lists):
        rs_ext = [
            (round(x["value"], 9), x["surface"], tuple(x["span"] or [])) for x in rs
        ]
        py_ext = [
            (round(x["value"], 9), x["surface"], tuple(x["span"] or [])) for x in py
        ]
        if rs_ext == py_ext:
            exact_extract_texts += 1
            rs_sem = [(x["unit"], x["entity"]) for x in rs]
            py_sem = [(x["unit"], x["entity"]) for x in py]
            if rs_sem == py_sem:
                exact_semantic_texts += 1
    n = len(rust_lists)
    return exact_extract_texts, exact_semantic_texts, n


def main():
    for name in ["eval_corpus.json", "expanded_eval_corpus.json", "holdout_eval_corpus.json", "final_holdout_corpus.json"]:
        p = FIXTURES / name
        sha = hashlib.sha256(p.read_bytes()).hexdigest()
        data = json.loads(p.read_text(encoding="utf-8"))
        cases = data["cases"]
        texts = [c["text"] for c in cases]
        rs_out = run_rust_batch(texts)
        py_out = run_python_batch(texts)
        rs_m = score_outputs(cases, rs_out)
        py_m = score_outputs(cases, py_out)
        ext_agree, sem_agree, total = compute_agreement(rs_out, py_out)
        print(f"=== {name} (cases={len(cases)}, exp={sum(len(c['expected']) for c in cases)}, sha256={sha}) ===")
        for label, m in [("Rust Heuristic", rs_m), ("Py 0.11.0 Heur", py_m)]:
            print(
                f"  {label}: TP={m['tp']} FP={m['fp']} FN={m['fn']} "
                f"P={m['precision']:.4f} R={m['recall']:.4f} F1={m['f1']:.4f} "
                f"unit={m['unit_ok']}/{m['tp']} ({m['unit_acc']:.4f}) "
                f"entity={m['entity_ok']}/{m['tp']} ({m['entity_acc']:.4f}) "
                f"span={m['span_ok']}/{m['tp']} ({m['span_acc']:.4f})"
            )
        print(
            f"  Agreement: extraction={ext_agree}/{total} ({ext_agree/total:.4f}), "
            f"full_semantic={sem_agree}/{total} ({sem_agree/total:.4f})"
        )


if __name__ == "__main__":
    main()
