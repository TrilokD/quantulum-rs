"""Tests for the isolated quantulum-training pipeline."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from quantulum_training.cli import main as cli_main
from quantulum_training.evaluate import evaluate_bundle
from quantulum_training.prepare import prepare_splits, write_prepared_splits
from quantulum_training.schema import (
    DatasetValidationError,
    validate_dataset_file,
    validate_records,
)
from quantulum_training.train import TrainConfig, train_and_export
from quantulum_training.validate import validate_bundle

FIXTURE_PATH = Path(__file__).resolve().parents[1] / "fixtures" / "smoke_units_en.json"


def _base_record(**overrides):
    rec = {
        "text": "The oven temperature is 350 F.",
        "surface": "F",
        "span": [24, 29],
        "label": "degree fahrenheit",
        "candidates": ["degree fahrenheit", "farad"],
        "lang": "en_US",
        "kind": "unit",
        "provenance": "unit-test",
        "license": "MIT",
    }
    rec.update(overrides)
    return rec


def test_smoke_fixture_validates_cleanly() -> None:
    examples, report = validate_dataset_file(FIXTURE_PATH)
    assert report.num_examples == 16
    assert report.num_unique_labels == 4
    assert len(examples) == 16


def test_schema_rejects_invalid_records() -> None:
    with pytest.raises(DatasetValidationError):
        validate_records([])

    with pytest.raises(DatasetValidationError, match="unsupported language"):
        validate_records([_base_record(lang="es_ES")])

    with pytest.raises(DatasetValidationError, match="invalid span"):
        validate_records([_base_record(span=[10, 999])])

    with pytest.raises(DatasetValidationError, match="non-empty string"):
        validate_records([_base_record(text="   ")])

    with pytest.raises(DatasetValidationError, match="unknown label"):
        validate_records([_base_record(label="nonexistent unit")], known_labels={"farad", "degree fahrenheit"})

    with pytest.raises(DatasetValidationError, match="license"):
        validate_records([_base_record(license="unknown")])


def test_schema_rejects_duplicates_conflicts_and_leakage() -> None:
    r1 = _base_record()
    with pytest.raises(DatasetValidationError, match="duplicate example"):
        validate_records([r1, r1])

    r_conflict = _base_record(label="farad")
    with pytest.raises(DatasetValidationError, match="conflicting annotations"):
        validate_records([r1, r_conflict])

    r_train = _base_record(split="train")
    r_test = _base_record(text="The oven temperature is 350 F!", split="test")
    with pytest.raises(DatasetValidationError, match="leakage"):
        validate_records([r_train, r_test])


def test_prepare_splits_is_deterministic_and_leakage_free(tmp_path: Path) -> None:
    examples, _ = validate_dataset_file(FIXTURE_PATH)
    s1 = prepare_splits(examples, seed=7, train_ratio=0.6, val_ratio=0.2, test_ratio=0.2)
    s2 = prepare_splits(examples, seed=7, train_ratio=0.6, val_ratio=0.2, test_ratio=0.2)

    assert s1.manifest["sha256"] == s2.manifest["sha256"]
    assert len(s1.train) + len(s1.val) + len(s1.test) == len(examples)
    assert len(s1.train) > 0 and len(s1.test) > 0

    manifest_path = write_prepared_splits(s1, tmp_path / "splits")
    assert manifest_path.is_file()
    assert (tmp_path / "splits" / "train.jsonl").is_file()


def test_end_to_end_smoke_train_validate_and_evaluate(tmp_path: Path) -> None:
    examples, _ = validate_dataset_file(FIXTURE_PATH)
    splits = prepare_splits(examples, seed=42, train_ratio=0.75, val_ratio=0.0, test_ratio=0.25)

    out_dir = tmp_path / "potion_smoke"
    manifest = train_and_export(
        splits.train,
        out_dir,
        val_examples=splits.test,
        config=TrainConfig(epochs=20, batch_size=4, lr=5e-3, embed_dim=32, num_heads=2, seed=42),
    )

    assert (out_dir / "model.onnx").is_file()
    assert (out_dir / "tokenizer.json").is_file()
    assert (out_dir / "labels.json").is_file()
    assert (out_dir / "config.json").is_file()
    assert (out_dir / "checksums.sha256").is_file()
    assert (out_dir / "training_manifest.json").is_file()
    assert manifest["metrics"]["train_accuracy"] is not None

    bundle = validate_bundle(out_dir)
    assert bundle.num_labels == 4
    assert bundle.use_case is True
    assert bundle.sample_logits_shape == (1, 4)

    eval_report = evaluate_bundle(out_dir, splits.test)
    assert eval_report["onnx_candidate_eval"]["total"] == len(splits.test)
    assert 0.0 <= eval_report["onnx_candidate_eval"]["accuracy"] <= 1.0


def test_cli_smoke_workflow(tmp_path: Path) -> None:
    splits_dir = tmp_path / "splits"
    bundle_dir = tmp_path / "bundle"

    assert cli_main(["validate-data", str(FIXTURE_PATH)]) == 0
    assert (
        cli_main(
            [
                "prepare",
                str(FIXTURE_PATH),
                "-o",
                str(splits_dir),
                "--seed",
                "123",
                "--train-ratio",
                "0.75",
                "--val-ratio",
                "0.0",
                "--test-ratio",
                "0.25",
            ]
        )
        == 0
    )
    assert (
        cli_main(
            [
                "train",
                "--train",
                str(splits_dir / "train.jsonl"),
                "--val",
                str(splits_dir / "test.jsonl"),
                "-o",
                str(bundle_dir),
                "--epochs",
                "10",
                "--embed-dim",
                "32",
                "--num-heads",
                "2",
            ]
        )
        == 0
    )
    assert cli_main(["validate-bundle", str(bundle_dir)]) == 0
    assert cli_main(["evaluate", str(bundle_dir), str(splits_dir / "test.jsonl")]) == 0


def test_training_security_malformed_inputs_and_checksums(tmp_path: Path) -> None:
    from quantulum_training.validate import BundleValidationError

    # Reject unexpected JSON types (string/list of ints)
    bad_json = tmp_path / "bad.json"
    bad_json.write_text('{"text": 123}', encoding="utf-8")
    with pytest.raises(DatasetValidationError):
        validate_dataset_file(bad_json)

    bad_list = tmp_path / "bad_list.json"
    bad_list.write_text("[1, 2, 3]", encoding="utf-8")
    with pytest.raises(DatasetValidationError):
        validate_dataset_file(bad_list)

    # Reject invalid split ratios
    examples, _ = validate_dataset_file(FIXTURE_PATH)
    with pytest.raises(ValueError, match="equal 1.0"):
        prepare_splits(examples, train_ratio=0.5, val_ratio=0.1, test_ratio=0.1)

    # Reject tampered/invalid bundle config
    bad_bundle = tmp_path / "bad_bundle"
    bad_bundle.mkdir()
    for fname in ("model.onnx", "tokenizer.json", "labels.json"):
        (bad_bundle / fname).write_bytes(b"x")
    (bad_bundle / "config.json").write_text('{"text_mode": "cleaned"}', encoding="utf-8")
    with pytest.raises(BundleValidationError, match="text_mode"):
        validate_bundle(bad_bundle)
