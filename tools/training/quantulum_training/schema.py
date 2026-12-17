"""Dataset schema, loading, and validation for quantulum-training."""

from __future__ import annotations

import hashlib
import json
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable, Mapping, Optional, Sequence

SUPPORTED_LANGUAGES = frozenset({"en_US"})
SUPPORTED_KINDS = frozenset({"unit", "entity"})
SUPPORTED_SPLITS = frozenset({"train", "val", "test"})
DISALLOWED_LICENSES = frozenset({"", "unknown", "proprietary", "restricted", "all-rights-reserved"})
_WS_RE = re.compile(r"\s+")
_PUNCT_RE = re.compile(r"[^\w\s]+", re.UNICODE)


class DatasetValidationError(ValueError):
    """Raised when a training or evaluation dataset fails schema or integrity validation."""

    def __init__(self, errors: Sequence[str]) -> None:
        self.errors = list(errors)
        summary = f"Dataset validation failed with {len(self.errors)} error(s):\n" + "\n".join(
            f"  - {err}" for err in self.errors[:20]
        )
        if len(self.errors) > 20:
            summary += f"\n  ... and {len(self.errors) - 20} more"
        super().__init__(summary)


@dataclass(frozen=True)
class TrainingExample:
    """Canonical schema for a single disambiguation training or evaluation example."""

    text: str
    label: str
    surface: Optional[str] = None
    span: Optional[tuple[int, int]] = None
    candidates: Optional[tuple[str, ...]] = None
    lang: str = "en_US"
    provenance: str = ""
    license: str = ""
    kind: str = "unit"
    split: Optional[str] = None

    def to_dict(self) -> dict[str, Any]:
        out: dict[str, Any] = {
            "text": self.text,
            "surface": self.surface,
            "label": self.label,
            "span": list(self.span) if self.span is not None else None,
            "lang": self.lang,
            "provenance": self.provenance,
            "license": self.license,
            "kind": self.kind,
        }
        if self.candidates is not None:
            out["candidates"] = list(self.candidates)
        if self.split is not None:
            out["split"] = self.split
        return out


@dataclass(frozen=True)
class ValidationReport:
    """Summary returned after validating a dataset."""

    num_examples: int
    num_unique_labels: int
    label_counts: dict[str, int]
    warnings: tuple[str, ...] = field(default_factory=tuple)


def normalize_for_dedup(text: str) -> str:
    """Normalize text for duplicate and leakage detection."""
    lowered = text.lower().strip()
    no_punct = _PUNCT_RE.sub(" ", lowered)
    return _WS_RE.sub(" ", no_punct).strip()


def sha256_examples(examples: Sequence[TrainingExample]) -> str:
    """Compute a deterministic SHA-256 hash over canonicalized examples."""
    h = hashlib.sha256()
    for ex in examples:
        line = json.dumps(ex.to_dict(), sort_keys=True, ensure_ascii=False)
        h.update(line.encode("utf-8"))
        h.update(b"\n")
    return h.hexdigest()


def load_examples(path: str | Path) -> list[dict[str, Any]]:
    """Load raw example records from a `.json` array or `.jsonl` file."""
    p = Path(path)
    if not p.is_file():
        raise FileNotFoundError(f"Dataset file not found: {p}")
    raw = p.read_text(encoding="utf-8")
    if p.suffix.lower() == ".jsonl":
        records: list[dict[str, Any]] = []
        for idx, line in enumerate(raw.splitlines(), start=1):
            stripped = line.strip()
            if not stripped:
                continue
            obj = json.loads(stripped)
            if not isinstance(obj, dict):
                raise DatasetValidationError([f"{p}:{idx}: JSONL line must be an object"])
            records.append(obj)
        return records

    data = json.loads(raw)
    if isinstance(data, dict) and "examples" in data and isinstance(data["examples"], list):
        data = data["examples"]
    if not isinstance(data, list):
        raise DatasetValidationError([f"{p}: JSON dataset must be a list of objects or {{'examples': [...]}}"])
    for idx, obj in enumerate(data):
        if not isinstance(obj, dict):
            raise DatasetValidationError([f"{p}[{idx}]: record must be a JSON object"])
    return data


def _parse_span(raw_span: Any, text_len: int, idx: int, errors: list[str]) -> Optional[tuple[int, int]]:
    if raw_span is None:
        return None
    if (
        not isinstance(raw_span, (list, tuple))
        or len(raw_span) != 2
        or not isinstance(raw_span[0], int)
        or isinstance(raw_span[0], bool)
        or not isinstance(raw_span[1], int)
        or isinstance(raw_span[1], bool)
    ):
        errors.append(f"record[{idx}]: 'span' must be null or a 2-int [start, end] pair")
        return None
    start, end = raw_span
    if start < 0 or end <= start or end > text_len:
        errors.append(
            f"record[{idx}]: invalid span ({start}, {end}) for text length {text_len}"
        )
        return None
    return (start, end)


def validate_records(
    records: Sequence[Mapping[str, Any]],
    *,
    known_labels: Optional[Iterable[str]] = None,
    allow_duplicates: bool = False,
) -> tuple[list[TrainingExample], ValidationReport]:
    """Validate raw dataset records and return typed TrainingExample instances."""
    errors: list[str] = []
    warnings: list[str] = []
    known_set = set(known_labels) if known_labels is not None else None

    if not records:
        raise DatasetValidationError(["dataset is empty"])

    examples: list[TrainingExample] = []
    seen_exact: set[tuple[str, Optional[tuple[int, int]], Optional[str], str]] = set()
    conflict_map: dict[tuple[str, Optional[tuple[int, int]], Optional[str]], set[str]] = {}
    label_counts: dict[str, int] = {}

    for idx, rec in enumerate(records):
        text = rec.get("text")
        if not isinstance(text, str) or not text.strip():
            errors.append(f"record[{idx}]: 'text' must be a non-empty string")
            text_str = ""
        else:
            text_str = text

        label = rec.get("label")
        if not isinstance(label, str) or not label.strip():
            errors.append(f"record[{idx}]: 'label' must be a non-empty string")
            label_str = ""
        else:
            label_str = label.strip()
            if known_set is not None and label_str not in known_set:
                errors.append(f"record[{idx}]: unknown label {label_str!r}")

        lang = rec.get("lang", "en_US")
        if not isinstance(lang, str) or lang not in SUPPORTED_LANGUAGES:
            errors.append(
                f"record[{idx}]: unsupported language {lang!r}; supported: {sorted(SUPPORTED_LANGUAGES)}"
            )
            lang_str = "en_US"
        else:
            lang_str = lang

        kind = rec.get("kind", "unit")
        if not isinstance(kind, str) or kind not in SUPPORTED_KINDS:
            errors.append(
                f"record[{idx}]: unsupported kind {kind!r}; expected 'unit' or 'entity'"
            )
            kind_str = "unit"
        else:
            kind_str = kind

        surface = rec.get("surface")
        if surface is not None:
            if not isinstance(surface, str) or not surface.strip():
                errors.append(f"record[{idx}]: 'surface' must be null or a non-empty string")
                surface = None

        span = _parse_span(rec.get("span"), len(text_str), idx, errors)
        if span is not None and surface is not None and text_str:
            sliced = text_str[span[0] : span[1]]
            if surface not in sliced and surface.lower() not in sliced.lower():
                warnings.append(
                    f"record[{idx}]: surface {surface!r} does not appear inside span slice {sliced!r}"
                )

        raw_cands = rec.get("candidates")
        candidates: Optional[tuple[str, ...]] = None
        if raw_cands is not None:
            if not isinstance(raw_cands, list) or not raw_cands or not all(
                isinstance(c, str) and c.strip() for c in raw_cands
            ):
                errors.append(f"record[{idx}]: 'candidates' must be a non-empty list of strings")
            else:
                if len(set(raw_cands)) != len(raw_cands):
                    errors.append(f"record[{idx}]: 'candidates' contains duplicate entries")
                if label_str and label_str not in raw_cands:
                    errors.append(
                        f"record[{idx}]: 'candidates' {raw_cands!r} must include label {label_str!r}"
                    )
                if known_set is not None:
                    unknown_cands = [c for c in raw_cands if c not in known_set]
                    if unknown_cands:
                        errors.append(
                            f"record[{idx}]: unknown candidate label(s) {unknown_cands!r}"
                        )
                candidates = tuple(raw_cands)

        provenance = rec.get("provenance")
        if not isinstance(provenance, str) or not provenance.strip():
            errors.append(f"record[{idx}]: 'provenance' must be a non-empty string")
            prov_str = ""
        else:
            prov_str = provenance.strip()

        license_val = rec.get("license")
        if not isinstance(license_val, str) or license_val.strip().lower() in DISALLOWED_LICENSES:
            errors.append(
                f"record[{idx}]: 'license' must be a valid non-empty permissive/verified license string"
            )
            lic_str = ""
        else:
            lic_str = license_val.strip()

        split = rec.get("split")
        if split is not None and (not isinstance(split, str) or split not in SUPPORTED_SPLITS):
            errors.append(
                f"record[{idx}]: invalid split {split!r}; expected one of {sorted(SUPPORTED_SPLITS)}"
            )

        if text_str and label_str:
            norm_key = (normalize_for_dedup(text_str), span, surface)
            conflict_map.setdefault(norm_key, set()).add(label_str)
            exact_key = (text_str, span, surface, label_str)
            if exact_key in seen_exact:
                if not allow_duplicates:
                    errors.append(
                        f"record[{idx}]: duplicate example for text={text_str!r}, surface={surface!r}, label={label_str!r}"
                    )
                else:
                    warnings.append(f"record[{idx}]: duplicate example skipped/retained")
            seen_exact.add(exact_key)

            label_counts[label_str] = label_counts.get(label_str, 0) + 1
            examples.append(
                TrainingExample(
                    text=text_str,
                    label=label_str,
                    surface=surface,
                    span=span,
                    candidates=candidates,
                    lang=lang_str,
                    provenance=prov_str,
                    license=lic_str,
                    kind=kind_str,
                    split=split,
                )
            )

    for key, labs in conflict_map.items():
        if len(labs) > 1:
            errors.append(
                f"conflicting annotations for ({key[0]!r}, span={key[1]}, surface={key[2]!r}): labels={sorted(labs)}"
            )

    # Check pre-assigned split leakage if splits are present
    split_texts: dict[str, set[str]] = {}
    for ex in examples:
        if ex.split is not None:
            split_texts.setdefault(ex.split, set()).add(normalize_for_dedup(ex.text))
    split_names = sorted(split_texts.keys())
    for i, sa in enumerate(split_names):
        for sb in split_names[i + 1 :]:
            overlap = split_texts[sa] & split_texts[sb]
            if overlap:
                errors.append(
                    f"train/eval leakage between splits {sa!r} and {sb!r}: {len(overlap)} overlapping normalized text(s)"
                )

    if errors:
        raise DatasetValidationError(errors)

    return examples, ValidationReport(
        num_examples=len(examples),
        num_unique_labels=len(label_counts),
        label_counts=dict(sorted(label_counts.items())),
        warnings=tuple(warnings),
    )


def validate_dataset_file(
    path: str | Path,
    *,
    known_labels: Optional[Iterable[str]] = None,
    allow_duplicates: bool = False,
) -> tuple[list[TrainingExample], ValidationReport]:
    """Load and validate a dataset file in one step."""
    records = load_examples(path)
    return validate_records(
        records,
        known_labels=known_labels,
        allow_duplicates=allow_duplicates,
    )
