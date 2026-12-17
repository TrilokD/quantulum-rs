"""Evaluation utilities comparing trained Potion models against heuristic disambiguation."""

from __future__ import annotations

import json
import time
from collections import defaultdict
from pathlib import Path
from typing import Any, Optional, Sequence

import numpy as np

from .features import featurize
from .schema import TrainingExample


def _compute_classification_metrics(
    truths: Sequence[str],
    preds: Sequence[Optional[str]],
) -> dict[str, Any]:
    labels = sorted({t for t in truths} | {p for p in preds if p is not None})
    confusion: dict[str, dict[str, int]] = {t: {p: 0 for p in labels} for t in labels}
    missing_preds = 0
    correct = 0

    for t, p in zip(truths, preds):
        if p is None:
            missing_preds += 1
            continue
        confusion[t][p] = confusion[t].get(p, 0) + 1
        if p == t:
            correct += 1

    per_class: dict[str, dict[str, float]] = {}
    f1_scores: list[float] = []
    for lab in labels:
        tp = confusion[lab][lab]
        fp = sum(confusion[other][lab] for other in labels if other != lab)
        fn = sum(confusion[lab][other] for other in labels if other != lab)
        # Include missed predictions in FN for true label
        fn += sum(1 for t, p in zip(truths, preds) if t == lab and p is None)
        precision = tp / (tp + fp) if (tp + fp) > 0 else 0.0
        recall = tp / (tp + fn) if (tp + fn) > 0 else 0.0
        f1 = (2 * precision * recall / (precision + recall)) if (precision + recall) > 0 else 0.0
        per_class[lab] = {
            "precision": round(precision, 6),
            "recall": round(recall, 6),
            "f1": round(f1, 6),
            "support": float(sum(1 for t in truths if t == lab)),
        }
        if per_class[lab]["support"] > 0:
            f1_scores.append(f1)

    total = len(truths)
    accuracy = correct / total if total > 0 else 0.0
    macro_f1 = sum(f1_scores) / len(f1_scores) if f1_scores else 0.0
    return {
        "total": total,
        "correct": correct,
        "accuracy": round(accuracy, 6),
        "macro_f1": round(macro_f1, 6),
        "no_prediction_count": missing_preds,
        "per_class": per_class,
        "confusion_matrix": confusion,
    }


def _match_quantity(quantities: Sequence[Any], ex: TrainingExample) -> Optional[Any]:
    if not quantities:
        return None
    if ex.span is not None:
        s0, e0 = ex.span
        best = None
        best_overlap = -1
        for q in quantities:
            qs, qe = q.span
            overlap = min(e0, qe) - max(s0, qs)
            if overlap > best_overlap:
                best_overlap = overlap
                best = q
        if best is not None and best_overlap > 0:
            return best
    if ex.surface is not None:
        for q in quantities:
            if ex.surface in q.surface or ex.surface == q.unit.name:
                return q
    return quantities[0]


def evaluate_bundle(
    model_dir: str | Path,
    examples: Sequence[TrainingExample],
    *,
    ort_dylib_path: Optional[str | Path] = None,
) -> dict[str, Any]:
    """
    Evaluate a Potion ONNX bundle on `examples` and compare against heuristic `quantulum_rs`
    when `quantulum_rs` is importable.
    """
    import onnxruntime as ort
    from tokenizers import Tokenizer

    root = Path(model_dir)
    labels: list[str] = json.loads((root / "labels.json").read_text(encoding="utf-8"))
    label_to_idx = {lab: idx for idx, lab in enumerate(labels)}
    cfg_path = root / "config.json"
    cfg = json.loads(cfg_path.read_text(encoding="utf-8")) if cfg_path.is_file() else {}
    use_case = bool(cfg.get("use_case", True))

    tok = Tokenizer.from_file(str(root / "tokenizer.json"))
    tok.no_truncation()
    tok.no_padding()
    sess = ort.InferenceSession(str(root / "model.onnx"), providers=["CPUExecutionProvider"])

    truths = [ex.label for ex in examples]
    onnx_preds: list[Optional[str]] = []
    onnx_latencies_ms: list[float] = []
    onnx_fallback_count = 0

    for ex in examples:
        t0 = time.perf_counter()
        feat = featurize(tok, ex.text, ex.span, with_case=use_case)
        feed = {
            "ids": np.array([feat.ids], dtype=np.int64),
            "flags": np.array([feat.flags], dtype=np.int64),
            "rel": np.array([feat.rel], dtype=np.int64),
        }
        if use_case:
            assert feat.case is not None
            feed["case"] = np.array([feat.case], dtype=np.int64)
        (logits,) = sess.run(["logits"], feed)
        logits_row = logits[0]

        if ex.candidates:
            known_cands = [c for c in ex.candidates if c in label_to_idx]
            if not known_cands:
                onnx_fallback_count += 1
                pred = ex.candidates[0]
            else:
                pred = max(known_cands, key=lambda c: float(logits_row[label_to_idx[c]]))
        else:
            pred = labels[int(np.argmax(logits_row))]
        onnx_latencies_ms.append((time.perf_counter() - t0) * 1000.0)
        onnx_preds.append(pred)

    report: dict[str, Any] = {
        "model_dir": str(root),
        "num_examples": len(examples),
        "onnx_candidate_eval": {
            **_compute_classification_metrics(truths, onnx_preds),
            "fallback_count": onnx_fallback_count,
            "fallback_rate": round(onnx_fallback_count / max(1, len(examples)), 6),
            "mean_latency_ms": round(float(np.mean(onnx_latencies_ms)) if onnx_latencies_ms else 0.0, 4),
            "p95_latency_ms": round(float(np.percentile(onnx_latencies_ms, 95)) if onnx_latencies_ms else 0.0, 4),
        },
    }

    # Optional end-to-end comparison with quantulum_rs heuristic and PotionBackend
    try:
        import quantulum_rs  # type: ignore
    except ImportError:
        report["quantulum_rs_comparison"] = {"available": False, "reason": "quantulum_rs not installed"}
        return report

    heuristic_parser = quantulum_rs.QuantulumParser()
    heur_preds: list[Optional[str]] = []
    heur_entity_preds: list[Optional[str]] = []
    heur_lat_ms: list[float] = []
    for ex in examples:
        t0 = time.perf_counter()
        qs = heuristic_parser.parse(ex.text)
        heur_lat_ms.append((time.perf_counter() - t0) * 1000.0)
        m = _match_quantity(qs, ex)
        heur_preds.append(m.unit.name if m is not None else None)
        heur_entity_preds.append(m.unit.entity.name if m is not None else None)

    comp: dict[str, Any] = {
        "available": True,
        "potion_available": bool(getattr(quantulum_rs, "POTION_AVAILABLE", False)),
        "heuristic": {
            **_compute_classification_metrics(truths, heur_preds),
            "mean_latency_ms": round(float(np.mean(heur_lat_ms)) if heur_lat_ms else 0.0, 4),
            "p95_latency_ms": round(float(np.percentile(heur_lat_ms, 95)) if heur_lat_ms else 0.0, 4),
        },
    }

    if getattr(quantulum_rs, "POTION_AVAILABLE", False):
        backend = quantulum_rs.PotionBackend(
            str(root),
            ort_dylib_path=str(ort_dylib_path) if ort_dylib_path is not None else None,
        )
        potion_parser = quantulum_rs.QuantulumParser(potion_backend=backend)
        pot_preds: list[Optional[str]] = []
        pot_lat_ms: list[float] = []
        entity_matches = 0
        for ex, heur_ent in zip(examples, heur_entity_preds):
            t0 = time.perf_counter()
            qs = potion_parser.parse(ex.text)
            pot_lat_ms.append((time.perf_counter() - t0) * 1000.0)
            m = _match_quantity(qs, ex)
            pot_preds.append(m.unit.name if m is not None else None)
            if m is not None and heur_ent is not None and m.unit.entity.name == heur_ent:
                entity_matches += 1
        comp["potion_e2e"] = {
            **_compute_classification_metrics(truths, pot_preds),
            "mean_latency_ms": round(float(np.mean(pot_lat_ms)) if pot_lat_ms else 0.0, 4),
            "p95_latency_ms": round(float(np.percentile(pot_lat_ms, 95)) if pot_lat_ms else 0.0, 4),
            "entity_agreement_with_heuristic": round(entity_matches / max(1, len(examples)), 6),
        }

    report["quantulum_rs_comparison"] = comp
    return report
