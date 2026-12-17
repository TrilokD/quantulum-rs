"""Deterministic dataset splitting, leakage prevention, and manifest generation."""

from __future__ import annotations

import json
import random
from collections import Counter
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence

from .schema import (
    DatasetValidationError,
    TrainingExample,
    normalize_for_dedup,
    sha256_examples,
)


@dataclass(frozen=True)
class PreparedSplits:
    """Deterministic train/val/test splits and reproducibility metadata."""

    train: list[TrainingExample]
    val: list[TrainingExample]
    test: list[TrainingExample]
    manifest: dict[str, object]


def _check_cross_split_leakage(
    train: Sequence[TrainingExample],
    val: Sequence[TrainingExample],
    test: Sequence[TrainingExample],
) -> None:
    sets = {
        "train": {normalize_for_dedup(ex.text) for ex in train},
        "val": {normalize_for_dedup(ex.text) for ex in val},
        "test": {normalize_for_dedup(ex.text) for ex in test},
    }
    names = ["train", "val", "test"]
    for i, a in enumerate(names):
        for b in names[i + 1 :]:
            overlap = sets[a] & sets[b]
            if overlap:
                raise DatasetValidationError(
                    [f"split leakage detected between {a} and {b}: {len(overlap)} shared normalized text(s)"]
                )


def prepare_splits(
    examples: Sequence[TrainingExample],
    *,
    seed: int = 42,
    train_ratio: float = 0.7,
    val_ratio: float = 0.15,
    test_ratio: float = 0.15,
    min_class_count: int = 1,
    rare_class_policy: str = "warn",
) -> PreparedSplits:
    """
    Split validated examples into deterministic, leakage-free train/val/test sets.

    Near-duplicate normalized texts are grouped so identical or punctuation-variant
    contexts are never split across train, val, and test.
    """
    if abs((train_ratio + val_ratio + test_ratio) - 1.0) > 1e-6:
        raise ValueError("train_ratio + val_ratio + test_ratio must equal 1.0")
    if min(train_ratio, val_ratio, test_ratio) < 0.0:
        raise ValueError("split ratios must be non-negative")
    if rare_class_policy not in {"warn", "drop", "error", "keep"}:
        raise ValueError(f"unsupported rare_class_policy: {rare_class_policy!r}")

    counts = Counter(ex.label for ex in examples)
    rare_labels = sorted(lab for lab, cnt in counts.items() if cnt < min_class_count)
    warnings: list[str] = []
    filtered: list[TrainingExample]
    if rare_labels:
        msg = f"rare classes with count < {min_class_count}: {rare_labels}"
        if rare_class_policy == "error":
            raise DatasetValidationError([msg])
        if rare_class_policy == "drop":
            rare_set = set(rare_labels)
            filtered = [ex for ex in examples if ex.label not in rare_set]
            warnings.append(f"dropped {msg}")
        else:
            filtered = list(examples)
            if rare_class_policy == "warn":
                warnings.append(msg)
    else:
        filtered = list(examples)

    if not filtered:
        raise DatasetValidationError(["no examples remain after rare-class filtering"])

    # If all examples have explicit pre-assigned splits, honor them and verify zero leakage.
    if all(ex.split is not None for ex in filtered):
        train = [ex for ex in filtered if ex.split == "train"]
        val = [ex for ex in filtered if ex.split == "val"]
        test = [ex for ex in filtered if ex.split == "test"]
        _check_cross_split_leakage(train, val, test)
    else:
        # Group by normalized text to prevent near-duplicate leakage across splits.
        groups_by_key: dict[str, list[TrainingExample]] = {}
        for ex in filtered:
            groups_by_key.setdefault(normalize_for_dedup(ex.text), []).append(ex)

        # Deterministic sort before seeded shuffle.
        grouped_items = sorted(groups_by_key.items(), key=lambda kv: kv[0])
        # Group-level primary label for stratified distribution across splits.
        by_primary_label: dict[str, list[list[TrainingExample]]] = {}
        for _, grp in grouped_items:
            primary_label = sorted(ex.label for ex in grp)[0]
            by_primary_label.setdefault(primary_label, []).append(grp)

        rng = random.Random(seed)
        train = []
        val = []
        test = []

        for label in sorted(by_primary_label.keys()):
            label_groups = list(by_primary_label[label])
            rng.shuffle(label_groups)
            n = len(label_groups)
            if n == 1:
                train.extend(label_groups[0])
                continue
            if n == 2:
                train.extend(label_groups[0])
                if test_ratio >= val_ratio:
                    test.extend(label_groups[1])
                else:
                    val.extend(label_groups[1])
                continue

            n_val = int(round(n * val_ratio)) if val_ratio > 0 else 0
            n_test = int(round(n * test_ratio)) if test_ratio > 0 else 0
            if val_ratio > 0 and n_val == 0:
                n_val = 1
            if test_ratio > 0 and n_test == 0 and n - n_val >= 2:
                n_test = 1
            while n_val + n_test >= n:
                if n_val >= n_test and n_val > 0:
                    n_val -= 1
                elif n_test > 0:
                    n_test -= 1
                else:
                    break
            n_train = n - n_val - n_test
            for grp in label_groups[:n_train]:
                train.extend(grp)
            for grp in label_groups[n_train : n_train + n_val]:
                val.extend(grp)
            for grp in label_groups[n_train + n_val :]:
                test.extend(grp)

        _check_cross_split_leakage(train, val, test)

    manifest: dict[str, object] = {
        "seed": seed,
        "ratios": {"train": train_ratio, "val": val_ratio, "test": test_ratio},
        "min_class_count": min_class_count,
        "rare_class_policy": rare_class_policy,
        "warnings": warnings,
        "counts": {
            "total": len(filtered),
            "train": len(train),
            "val": len(val),
            "test": len(test),
        },
        "label_distribution": {
            "overall": dict(sorted(Counter(ex.label for ex in filtered).items())),
            "train": dict(sorted(Counter(ex.label for ex in train).items())),
            "val": dict(sorted(Counter(ex.label for ex in val).items())),
            "test": dict(sorted(Counter(ex.label for ex in test).items())),
        },
        "sha256": {
            "overall": sha256_examples(filtered),
            "train": sha256_examples(train),
            "val": sha256_examples(val),
            "test": sha256_examples(test),
        },
    }
    return PreparedSplits(train=train, val=val, test=test, manifest=manifest)


def write_prepared_splits(splits: PreparedSplits, out_dir: str | Path) -> Path:
    """Write train/val/test JSONL files and dataset_manifest.json into `out_dir`."""
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    for name, items in (("train", splits.train), ("val", splits.val), ("test", splits.test)):
        lines = [
            json.dumps(ex.to_dict(), sort_keys=True, ensure_ascii=False)
            for ex in items
        ]
        (out / f"{name}.jsonl").write_text(
            ("\n".join(lines) + "\n") if lines else "",
            encoding="utf-8",
        )
    manifest_path = out / "dataset_manifest.json"
    manifest_path.write_text(
        json.dumps(splits.manifest, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return manifest_path
