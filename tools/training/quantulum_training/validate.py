"""Bundle validation for exported quantulum-potion ONNX models."""

from __future__ import annotations

import json
import math
from dataclasses import dataclass
from pathlib import Path
from typing import Optional

import numpy as np

from .features import featurize

# Keep aligned with crates/quantulum-potion/src/lib.rs
MAX_CONFIG_BYTES = 64 * 1024
MAX_LABELS_BYTES = 10 * 1024 * 1024
MAX_TOKENIZER_BYTES = 64 * 1024 * 1024
MAX_MODEL_BYTES = 256 * 1024 * 1024


class BundleValidationError(ValueError):
    """Raised when an exported Potion model bundle fails contract checks."""


@dataclass(frozen=True)
class BundleValidationResult:
    """Validated metadata for an exported Potion artifact bundle."""

    model_dir: Path
    num_labels: int
    use_case: bool
    quantized: bool
    opset_versions: list[int]
    sample_logits_shape: tuple[int, ...]


def validate_bundle(
    model_dir: str | Path,
    *,
    sample_text: str = "The temperature is 100 F in the oven.",
    sample_span: Optional[tuple[int, int]] = (19, 24),
) -> BundleValidationResult:
    """Validate an exported Potion bundle against the quantulum-potion inference contract."""
    import onnx
    import onnxruntime as ort
    from tokenizers import Tokenizer

    root = Path(model_dir)
    if not root.is_dir():
        raise BundleValidationError(f"model directory does not exist: {root}")

    required_files = {
        "model.onnx": MAX_MODEL_BYTES,
        "tokenizer.json": MAX_TOKENIZER_BYTES,
        "labels.json": MAX_LABELS_BYTES,
    }
    for name, limit in required_files.items():
        p = root / name
        if not p.is_file():
            raise BundleValidationError(f"missing required artifact: {p}")
        size = p.stat().st_size
        if size == 0 or size > limit:
            raise BundleValidationError(f"{name} size {size} out of bounds (1..={limit})")

    cfg_path = root / "config.json"
    if cfg_path.is_file():
        if cfg_path.stat().st_size > MAX_CONFIG_BYTES:
            raise BundleValidationError("config.json exceeds size limit")
        cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
    else:
        cfg = {"text_mode": "raw", "use_case": True, "quantized": False}

    if cfg.get("text_mode") != "raw":
        raise BundleValidationError(f"unsupported text_mode {cfg.get('text_mode')!r}; expected 'raw'")
    use_case = bool(cfg.get("use_case", True))
    quantized = bool(cfg.get("quantized", False))

    labels = json.loads((root / "labels.json").read_text(encoding="utf-8"))
    if not isinstance(labels, list) or not labels or not all(isinstance(x, str) for x in labels):
        raise BundleValidationError("labels.json must be a non-empty list of strings")
    if len(set(labels)) != len(labels):
        raise BundleValidationError("labels.json contains duplicate labels")

    tok = Tokenizer.from_file(str(root / "tokenizer.json"))
    tok.no_truncation()
    tok.no_padding()

    model_proto = onnx.load(str(root / "model.onnx"))
    onnx.checker.check_model(model_proto)
    opsets = [int(op.version) for op in model_proto.opset_import if op.domain in ("", "ai.onnx")]

    sess = ort.InferenceSession(str(root / "model.onnx"), providers=["CPUExecutionProvider"])
    in_names = {i.name for i in sess.get_inputs()}
    for req in ("ids", "flags", "rel"):
        if req not in in_names:
            raise BundleValidationError(f"missing required ONNX input {req!r}")
    if use_case and "case" not in in_names:
        raise BundleValidationError("config.json has use_case=true but model lacks 'case' input")

    out_names = {o.name for o in sess.get_outputs()}
    if "logits" not in out_names:
        raise BundleValidationError("missing required ONNX output 'logits'")

    feat = featurize(tok, sample_text, sample_span, with_case=use_case)
    feed = {
        "ids": np.array([feat.ids], dtype=np.int64),
        "flags": np.array([feat.flags], dtype=np.int64),
        "rel": np.array([feat.rel], dtype=np.int64),
    }
    if use_case:
        assert feat.case is not None
        feed["case"] = np.array([feat.case], dtype=np.int64)

    (logits,) = sess.run(["logits"], feed)
    if logits.shape[-1] != len(labels):
        raise BundleValidationError(
            f"logits last dimension {logits.shape[-1]} != len(labels) {len(labels)}"
        )
    if not all(math.isfinite(float(v)) for v in logits.reshape(-1)):
        raise BundleValidationError("model produced non-finite logits")

    return BundleValidationResult(
        model_dir=root,
        num_labels=len(labels),
        use_case=use_case,
        quantized=quantized,
        opset_versions=opsets,
        sample_logits_shape=tuple(int(d) for d in logits.shape),
    )
