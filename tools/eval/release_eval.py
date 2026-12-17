#!/usr/bin/env python3
"""Reproducible accuracy, semantic-equivalence, and backend evaluation harness for quantulum-rs."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any, Optional, Sequence

REPO_ROOT = Path(__file__).resolve().parents[2]

# Documented semantic-equivalence pairs (distinct from arbitrary dimensional equality).
SEMANTIC_UNIT_EQUIVALENTS: dict[str, frozenset[str]] = {
    "millilitre": frozenset({"millilitre", "cubic centimetre"}),
    "cubic centimetre": frozenset({"millilitre", "cubic centimetre"}),
    "millimetre of mercury": frozenset({"millimetre of mercury", "millimeter of mercury"}),
    "millimeter of mercury": frozenset({"millimetre of mercury", "millimeter of mercury"}),
    "milliampere-hour": frozenset({"milliampere-hour", "milliampere hour"}),
    "milliampere hour": frozenset({"milliampere-hour", "milliampere hour"}),
    "ton": frozenset({"ton", "short ton"}),
    "short ton": frozenset({"ton", "short ton"}),
    "standard litre per minute": frozenset({"standard litre per minute", "litre per minute"}),
    "litre per minute": frozenset({"standard litre per minute", "litre per minute"}),
}

SEMANTIC_ENTITY_EQUIVALENTS: dict[str, frozenset[str]] = {
    "current": frozenset({"current", "electric current"}),
    "electric current": frozenset({"current", "electric current"}),
}

METRIC_DEFINITIONS = {
    "value_tolerance": "abs(pred - exp) <= 1e-6 * max(1.0, abs(exp))",
    "uncertainty_tolerance": "abs(pred_unc - exp_unc) <= 1e-6 * max(1.0, abs(exp_unc))",
    "span_match": "exact Unicode code-point half-open interval (start, end)",
    "semantic_unit_equivalents": {k: sorted(v) for k, v in SEMANTIC_UNIT_EQUIVALENTS.items()},
    "semantic_entity_equivalents": {k: sorted(v) for k, v in SEMANTIC_ENTITY_EQUIVALENTS.items()},
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def git_head_commit() -> str:
    try:
        res = subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=True,
        )
        return res.stdout.strip()
    except Exception:
        return "unknown"


def _as_list(val: Any) -> list[str]:
    if val is None:
        return []
    if isinstance(val, str):
        return [val]
    if isinstance(val, list):
        return [str(x) for x in val]
    return [str(val)]


def _spans_overlap(a: Sequence[int], b: Sequence[int]) -> bool:
    return min(a[1], b[1]) > max(a[0], b[0])


def _close(a: Optional[float], b: Optional[float]) -> bool:
    if a is None or b is None:
        return a is None and b is None
    return abs(a - b) <= 1e-6 * max(1.0, abs(b))


def _unit_semantic_match(pred: str, allowed: Sequence[str]) -> bool:
    if pred in allowed:
        return True
    equivs = SEMANTIC_UNIT_EQUIVALENTS.get(pred)
    if not equivs:
        return False
    return any(a in equivs for a in allowed)


def _entity_semantic_match(pred: str, allowed: Sequence[str]) -> bool:
    if pred in allowed:
        return True
    equivs = SEMANTIC_ENTITY_EQUIVALENTS.get(pred)
    if not equivs:
        return False
    return any(a in equivs for a in allowed)


def _extract_cases(path: Path) -> tuple[list[dict[str, Any]], str]:
    raw = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(raw, dict):
        cases = list(raw.get("cases") or raw.get("items") or [])
        lang = str(raw.get("lang") or "en_US")
    else:
        cases = list(raw)
        lang = "en_US"
    name = path.name
    if name.startswith("es_"):
        lang = "es_ES"
    elif name.startswith("ru_"):
        lang = "ru_RU"
    return cases, lang


def _run_parse_backend(
    backend_kind: str,
    text: str,
    lang: str,
    *,
    rs_parser: Any = None,
    upstream_parser: Any = None,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]], Optional[dict[str, Any]]]:
    """Return (quantities, diagnostics, structured_dict)."""
    if backend_kind in ("heuristic", "potion"):
        qs, diags = rs_parser.parse_with_diagnostics(text)
        q_dicts = [
            {
                "value": float(q.value),
                "unit": str(q.unit.name),
                "entity": str(q.unit.entity.name),
                "surface": str(q.surface) if q.surface is not None else None,
                "span": list(q.span) if q.span is not None else None,
                "uncertainty": float(q.uncertainty) if q.uncertainty is not None else None,
            }
            for q in qs
        ]
        d_dicts = [
            {
                "backend": str(d.backend),
                "used_fallback": bool(d.used_fallback),
                "selected_unit": str(d.selected_unit),
                "selected_entity": str(d.selected_entity),
                "num_unit_candidates": len(d.unit_candidates),
                "num_entity_candidates": len(d.entity_candidates),
            }
            for d in diags
        ]
        return q_dicts, d_dicts, None

    if backend_kind == "upstream":
        qs = upstream_parser.parse(text, lang=lang)
        q_dicts = [
            {
                "value": float(q.value),
                "unit": str(q.unit.name),
                "entity": str(q.unit.entity.name),
                "surface": str(q.surface) if q.surface is not None else None,
                "span": list(q.span) if q.span is not None else None,
                "uncertainty": float(q.uncertainty) if q.uncertainty is not None else None,
            }
            for q in qs
        ]
        return q_dicts, [], None

    raise ValueError(f"Unsupported backend_kind: {backend_kind}")


def evaluate_corpus(
    path: Path,
    backend_kind: str,
    *,
    rs_parser: Any = None,
    rs_parser_potion: Any = None,
    upstream_parser: Any = None,
) -> dict[str, Any]:
    cases, lang = _extract_cases(path)
    tp = 0
    fp = 0
    fn = 0
    total_expected = 0
    value_ok = 0
    unit_exact_ok = 0
    unit_semantic_ok = 0
    entity_exact_ok = 0
    entity_exact_total = 0
    entity_semantic_ok = 0
    uncertainty_ok = 0
    uncertainty_total = 0
    span_ok = 0
    span_total = 0

    structured_ok = 0
    structured_total = 0

    # Diagnostics / neural counters
    diag_count = 0
    ambiguous_diag_count = 0
    backend_invocations = 0
    fallback_count = 0
    incorrect_fallback_count = 0
    per_class: dict[str, dict[str, int]] = defaultdict(lambda: {"tp": 0, "fp": 0, "fn": 0})
    failures: list[dict[str, Any]] = []

    for idx, case in enumerate(cases):
        text = case["text"]
        mode = case.get("mode", "parse")
        has_structured_fields = any(
            k in case for k in ("expected_bare", "expected_preceding", "expected_counted", "expected_geometric", "expected_equivalent_ranges", "expected_vague")
        ) or mode == "structured"

        if has_structured_fields and backend_kind in ("heuristic", "potion"):
            structured_total += 1
            st = rs_parser.parse_structured(text)
            passed = False
            if "expected_bare" in case:
                exp_units = [e["unit"] for e in case["expected_bare"]]
                got_units = [b.unit.name for b in st.bare_units]
                passed = got_units == exp_units
            elif case.get("kind") == "bare_units":
                exp_units = [e["unit"] for e in case.get("expected", [])]
                got_units = [b.unit.name for b in st.bare_units]
                passed = got_units == exp_units
            elif "expected_preceding" in case:
                exp_pairs = [(e["unit"], e.get("index", e.get("value"))) for e in case["expected_preceding"]]
                got_pairs = [(p.unit.name, p.index) for p in st.preceding_units]
                passed = got_pairs == exp_pairs
            elif "expected_counted" in case:
                exp_pairs = [(e["value"], e["noun"]) for e in case["expected_counted"]]
                got_pairs = [(c.value, c.noun) for c in st.counted_entities]
                passed = got_pairs == exp_pairs
            elif "expected_geometric" in case:
                exp_axes = case["expected_geometric"]
                got_axes = [[(a.value, a.unit.name) for a in g.axes] for g in st.geometric_dimensions]
                if exp_axes and isinstance(exp_axes[0], dict) and "axes" in exp_axes[0]:
                    exp_norm = [[(a["value"], a["unit"]) for a in g["axes"]] for g in exp_axes]
                    passed = got_axes == exp_norm
                else:
                    passed = len(got_axes) == len(exp_axes) and all(
                        [(e["value"], e["unit"]) for e in ea] == ga for ea, ga in zip(exp_axes, got_axes)
                    )
            elif "expected_vague" in case:
                exp_v = [(e["unit"], e.get("precision")) for e in case["expected_vague"]]
                got_v = [
                    (v.unit.name, v.precision if e.get("precision") is not None else None)
                    for v, e in zip(st.vague_quantities, case["expected_vague"])
                ]
                passed = len(st.vague_quantities) == len(exp_v) and got_v == exp_v
            elif case.get("kind") == "preceding_units":
                exp_pairs = [(e["unit"], e.get("index", e.get("value"))) for e in case.get("expected", [])]
                got_pairs = [(p.unit.name, p.index) for p in st.preceding_units]
                passed = got_pairs == exp_pairs
            elif case.get("kind") == "counted_entities":
                exp_pairs = [(e["value"], e["noun"]) for e in case.get("expected", [])]
                got_pairs = [(c.value, c.noun) for c in st.counted_entities]
                passed = got_pairs == exp_pairs
            elif case.get("kind") == "geometric_dimensions":
                exp_axes = case.get("expected", [])
                got_axes = [[(a.value, a.unit.name) for a in g.axes] for g in st.geometric_dimensions]
                passed = len(got_axes) == len(exp_axes) and all(
                    [(a["value"], a["unit"]) for a in ea.get("axes", [])] == ga
                    for ea, ga in zip(exp_axes, got_axes)
                )
            if passed:
                structured_ok += 1
            else:
                failures.append({"case_index": idx, "type": "structured", "text": text})
            continue

        if mode == "structured" and backend_kind == "upstream":
            continue

        expected = case.get("expected") or []
        total_expected += len(expected)
        active_parser = rs_parser
        if backend_kind in ("heuristic", "potion") and (
            case.get("category") == "aggregation" or case.get("aggregate_compounds")
        ):
            import quantulum_rs  # type: ignore

            active_parser = quantulum_rs.QuantulumParser(
                lang=lang,
                aggregate_compounds=True,
                potion_backend=rs_parser_potion if backend_kind == "potion" else None,
            )
        actual, diags, _ = _run_parse_backend(
            backend_kind, text, lang, rs_parser=active_parser, upstream_parser=upstream_parser
        )

        matched_actual = [False] * len(actual)
        for exp in expected:
            exp_val = exp.get("value")
            exp_surf = exp.get("surface")
            exp_span = exp.get("span")
            allowed_units = _as_list(exp.get("unit"))
            allowed_entities = _as_list(exp.get("entity"))
            exp_unc = exp.get("uncertainty")

            match_idx = None
            for ai, act in enumerate(actual):
                if matched_actual[ai]:
                    continue
                surf_match = exp_surf is not None and act["surface"] == exp_surf
                span_match = (
                    exp_span is not None
                    and act["span"] is not None
                    and _spans_overlap(exp_span, act["span"])
                )
                val_match = exp_val is not None and _close(act["value"], float(exp_val))
                if (surf_match and val_match) or (span_match and val_match) or (
                    exp_surf is None and exp_span is None and val_match
                ):
                    match_idx = ai
                    break

            if match_idx is None:
                fn += 1
                if allowed_units:
                    per_class[allowed_units[0]]["fn"] += 1
                failures.append(
                    {"case_index": idx, "type": "FN", "text": text, "expected": exp, "got": actual}
                )
                continue

            matched_actual[match_idx] = True
            act = actual[match_idx]
            tp += 1
            if exp_val is not None and _close(act["value"], float(exp_val)):
                value_ok += 1

            u_exact = not allowed_units or (act["unit"] in allowed_units)
            u_sem = not allowed_units or _unit_semantic_match(act["unit"], allowed_units)
            if u_exact:
                unit_exact_ok += 1
                if allowed_units:
                    per_class[act["unit"]]["tp"] += 1
            else:
                if allowed_units:
                    per_class[allowed_units[0]]["fn"] += 1
                    per_class[act["unit"]]["fp"] += 1
                failures.append(
                    {
                        "case_index": idx,
                        "type": "unit_mismatch",
                        "text": text,
                        "expected_unit": allowed_units,
                        "got_unit": act["unit"],
                        "semantic_equivalent": u_sem,
                    }
                )
            if u_sem:
                unit_semantic_ok += 1

            if allowed_entities:
                entity_exact_total += 1
                if act["entity"] in allowed_entities:
                    entity_exact_ok += 1
                if _entity_semantic_match(act["entity"], allowed_entities):
                    entity_semantic_ok += 1

            if exp_unc is not None:
                uncertainty_total += 1
                if _close(act["uncertainty"], float(exp_unc)):
                    uncertainty_ok += 1

            if exp_span is not None:
                span_total += 1
                if act["span"] == list(exp_span):
                    span_ok += 1

            if match_idx < len(diags):
                d = diags[match_idx]
                diag_count += 1
                is_ambig = d["num_unit_candidates"] > 1 or d["num_entity_candidates"] > 1
                if is_ambig:
                    ambiguous_diag_count += 1
                    if d["backend"] == "potion":
                        backend_invocations += 1
                    if d["used_fallback"]:
                        fallback_count += 1
                        if not u_exact:
                            incorrect_fallback_count += 1

        for ai, used in enumerate(matched_actual):
            if not used:
                fp += 1
                per_class[actual[ai]["unit"]]["fp"] += 1
                failures.append(
                    {"case_index": idx, "type": "FP", "text": text, "got": actual[ai]}
                )

    precision = tp / (tp + fp) if (tp + fp) > 0 else 1.0
    recall = tp / (tp + fn) if (tp + fn) > 0 else 1.0
    f1 = (2 * precision * recall / (precision + recall)) if (precision + recall) > 0 else 0.0

    # Macro F1 over classes with support > 0
    f1s: list[float] = []
    for stats in per_class.values():
        c_tp, c_fp, c_fn = stats["tp"], stats["fp"], stats["fn"]
        if c_tp + c_fn == 0:
            continue
        p = c_tp / (c_tp + c_fp) if (c_tp + c_fp) > 0 else 0.0
        r = c_tp / (c_tp + c_fn) if (c_tp + c_fn) > 0 else 0.0
        f1s.append((2 * p * r / (p + r)) if (p + r) > 0 else 0.0)
    macro_f1 = sum(f1s) / len(f1s) if f1s else 0.0

    return {
        "corpus": str(path.relative_to(REPO_ROOT)).replace("\\", "/"),
        "sha256": sha256_file(path),
        "lang": lang,
        "backend": backend_kind,
        "num_cases": len(cases),
        "counts": {
            "total_expected": total_expected,
            "tp": tp,
            "fp": fp,
            "fn": fn,
            "value_ok": value_ok,
            "unit_exact_ok": unit_exact_ok,
            "unit_semantic_ok": unit_semantic_ok,
            "entity_exact_ok": entity_exact_ok,
            "entity_semantic_ok": entity_semantic_ok,
            "entity_total": entity_exact_total,
            "uncertainty_ok": uncertainty_ok,
            "uncertainty_total": uncertainty_total,
            "span_ok": span_ok,
            "span_total": span_total,
            "structured_ok": structured_ok,
            "structured_total": structured_total,
        },
        "metrics": {
            "precision": round(precision, 6),
            "recall": round(recall, 6),
            "f1": round(f1, 6),
            "value_acc_cond": round(value_ok / tp, 6) if tp else None,
            "value_acc_total": round(value_ok / total_expected, 6) if total_expected else None,
            "unit_exact_acc_cond": round(unit_exact_ok / tp, 6) if tp else None,
            "unit_exact_acc_total": round(unit_exact_ok / total_expected, 6) if total_expected else None,
            "unit_semantic_acc_cond": round(unit_semantic_ok / tp, 6) if tp else None,
            "unit_semantic_acc_total": round(unit_semantic_ok / total_expected, 6) if total_expected else None,
            "entity_exact_acc": round(entity_exact_ok / entity_exact_total, 6) if entity_exact_total else None,
            "entity_semantic_acc": round(entity_semantic_ok / entity_exact_total, 6) if entity_exact_total else None,
            "uncertainty_acc": round(uncertainty_ok / uncertainty_total, 6) if uncertainty_total else None,
            "span_acc": round(span_ok / span_total, 6) if span_total else None,
            "structured_acc": round(structured_ok / structured_total, 6) if structured_total else None,
            "macro_f1_over_units": round(macro_f1, 6),
        },
        "diagnostics": {
            "matched_diagnostics": diag_count,
            "ambiguous_items": ambiguous_diag_count,
            "potion_invocations": backend_invocations,
            "fallback_count": fallback_count,
            "incorrect_fallback_count": incorrect_fallback_count,
        },
        "failures": failures,
    }


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="Reproducible evaluation harness for quantulum-rs.")
    parser.add_argument("--corpora", nargs="+", required=True, help="Relative paths to corpus JSON files")
    parser.add_argument(
        "--backends",
        nargs="+",
        choices=["heuristic", "potion", "upstream"],
        default=["heuristic"],
    )
    parser.add_argument("--potion-dir", default=os.environ.get("QUANTULUM_POTION_DIR"))
    parser.add_argument("--ort-dylib-path", default=os.environ.get("ORT_DYLIB_PATH"))
    parser.add_argument("--out-json", default=None, help="Optional output JSON report path")
    args = parser.parse_args(argv)

    import quantulum_rs  # type: ignore

    potion_backend = None
    if "potion" in args.backends:
        if not getattr(quantulum_rs, "POTION_AVAILABLE", False):
            raise RuntimeError("quantulum_rs built without --features potion")
        if not args.potion_dir:
            raise RuntimeError("--potion-dir or QUANTULUM_POTION_DIR is required for potion backend")
        potion_backend = quantulum_rs.PotionBackend(
            args.potion_dir,
            ort_dylib_path=args.ort_dylib_path,
        )

    upstream_parser = None
    upstream_ver = None
    if "upstream" in args.backends:
        from quantulum3 import model_disambiguation as md  # type: ignore
        from quantulum3 import parser as u_parser  # type: ignore

        md.set_backend(None)
        upstream_parser = u_parser
        upstream_ver = "0.11.0"

    rs_parsers: dict[tuple[str, str], Any] = {}
    results: list[dict[str, Any]] = []

    for c_rel in args.corpora:
        path = (REPO_ROOT / c_rel).resolve()
        _, lang = _extract_cases(path)
        for backend in args.backends:
            if backend == "potion" and lang != "en_US":
                continue
            if backend == "upstream" and lang != "en_US":
                continue
            rs_p = None
            if backend in ("heuristic", "potion"):
                key = (backend, lang)
                if key not in rs_parsers:
                    rs_parsers[key] = quantulum_rs.QuantulumParser(
                        lang=lang,
                        potion_backend=potion_backend if backend == "potion" else None,
                    )
                rs_p = rs_parsers[key]
            results.append(
                evaluate_corpus(
                    path,
                    backend,
                    rs_parser=rs_p,
                    rs_parser_potion=potion_backend,
                    upstream_parser=upstream_parser,
                )
            )

    payload = {
        "git_commit": git_head_commit(),
        "environment": {
            "python": platform.python_version(),
            "platform": platform.platform(),
            "quantulum_rs": getattr(quantulum_rs, "__version__", "unknown"),
            "potion_available": bool(getattr(quantulum_rs, "POTION_AVAILABLE", False)),
            "quantulum3": upstream_ver,
        },
        "metric_definitions": METRIC_DEFINITIONS,
        "results": results,
    }
    text_out = json.dumps(payload, indent=2, ensure_ascii=False)
    if args.out_json:
        out_p = Path(args.out_json)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        out_p.write_text(text_out + "\n", encoding="utf-8")
    else:
        print(text_out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
