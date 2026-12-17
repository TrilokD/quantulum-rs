"""Command-line interface for quantulum-training."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Optional, Sequence

from .evaluate import evaluate_bundle
from .prepare import prepare_splits, write_prepared_splits
from .schema import validate_dataset_file
from .train import TrainConfig, train_and_export
from .validate import validate_bundle


def _cmd_validate_data(args: argparse.Namespace) -> int:
    examples, report = validate_dataset_file(
        args.data,
        allow_duplicates=args.allow_duplicates,
    )
    print(
        json.dumps(
            {
                "valid": True,
                "num_examples": report.num_examples,
                "num_unique_labels": report.num_unique_labels,
                "label_counts": report.label_counts,
                "warnings": list(report.warnings),
            },
            indent=2,
        )
    )
    return 0


def _cmd_prepare(args: argparse.Namespace) -> int:
    examples, _ = validate_dataset_file(args.data, allow_duplicates=args.allow_duplicates)
    splits = prepare_splits(
        examples,
        seed=args.seed,
        train_ratio=args.train_ratio,
        val_ratio=args.val_ratio,
        test_ratio=args.test_ratio,
        min_class_count=args.min_class_count,
        rare_class_policy=args.rare_class_policy,
    )
    manifest_path = write_prepared_splits(splits, args.out_dir)
    print(json.dumps({"manifest": str(manifest_path), **splits.manifest}, indent=2))
    return 0


def _cmd_train(args: argparse.Namespace) -> int:
    train_examples, _ = validate_dataset_file(args.train)
    val_examples = ()
    if args.val:
        val_examples, _ = validate_dataset_file(args.val)
    cfg = TrainConfig(
        epochs=args.epochs,
        batch_size=args.batch_size,
        lr=args.lr,
        embed_dim=args.embed_dim,
        num_heads=args.num_heads,
        seed=args.seed,
        use_case=not args.no_case,
        opset_version=args.opset,
        quantize=args.quantize,
    )
    manifest = train_and_export(
        train_examples,
        args.out_dir,
        val_examples=val_examples,
        tokenizer_path=args.tokenizer,
        config=cfg,
    )
    bundle = validate_bundle(args.out_dir)
    print(
        json.dumps(
            {
                "status": "ok",
                "out_dir": str(Path(args.out_dir)),
                "opset_versions": bundle.opset_versions,
                "sample_logits_shape": list(bundle.sample_logits_shape),
                "manifest": manifest,
            },
            indent=2,
        )
    )
    return 0


def _cmd_validate_bundle(args: argparse.Namespace) -> int:
    res = validate_bundle(args.model_dir)
    print(
        json.dumps(
            {
                "valid": True,
                "model_dir": str(res.model_dir),
                "num_labels": res.num_labels,
                "use_case": res.use_case,
                "quantized": res.quantized,
                "opset_versions": res.opset_versions,
                "sample_logits_shape": list(res.sample_logits_shape),
            },
            indent=2,
        )
    )
    return 0


def _cmd_evaluate(args: argparse.Namespace) -> int:
    examples, _ = validate_dataset_file(args.data)
    report = evaluate_bundle(
        args.model_dir,
        examples,
        ort_dylib_path=args.ort_dylib_path,
    )
    print(json.dumps(report, indent=2))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="quantulum-train",
        description="Optional offline neural disambiguator training and evaluation CLI for quantulum-rs.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_val_data = sub.add_parser("validate-data", help="Validate a training/evaluation dataset")
    p_val_data.add_argument("data", help="Path to .json or .jsonl dataset")
    p_val_data.add_argument("--allow-duplicates", action="store_true")
    p_val_data.set_defaults(func=_cmd_validate_data)

    p_prep = sub.add_parser("prepare", help="Create deterministic leakage-free train/val/test splits")
    p_prep.add_argument("data", help="Path to .json or .jsonl dataset")
    p_prep.add_argument("-o", "--out-dir", required=True, help="Output directory for splits and manifest")
    p_prep.add_argument("--seed", type=int, default=42)
    p_prep.add_argument("--train-ratio", type=float, default=0.7)
    p_prep.add_argument("--val-ratio", type=float, default=0.15)
    p_prep.add_argument("--test-ratio", type=float, default=0.15)
    p_prep.add_argument("--min-class-count", type=int, default=1)
    p_prep.add_argument(
        "--rare-class-policy",
        choices=["warn", "drop", "error", "keep"],
        default="warn",
    )
    p_prep.add_argument("--allow-duplicates", action="store_true")
    p_prep.set_defaults(func=_cmd_prepare)

    p_train = sub.add_parser("train", help="Train and export a Potion-compatible ONNX bundle")
    p_train.add_argument("--train", required=True, help="Path to training .json/.jsonl")
    p_train.add_argument("--val", default=None, help="Optional validation .json/.jsonl")
    p_train.add_argument("-o", "--out-dir", required=True, help="Output bundle directory")
    p_train.add_argument("--tokenizer", default=None, help="Optional existing tokenizer.json")
    p_train.add_argument("--epochs", type=int, default=25)
    p_train.add_argument("--batch-size", type=int, default=16)
    p_train.add_argument("--lr", type=float, default=3e-3)
    p_train.add_argument("--embed-dim", type=int, default=64)
    p_train.add_argument("--num-heads", type=int, default=4)
    p_train.add_argument("--seed", type=int, default=42)
    p_train.add_argument("--opset", type=int, default=17)
    p_train.add_argument("--no-case", action="store_true")
    p_train.add_argument("--quantize", action="store_true")
    p_train.set_defaults(func=_cmd_train)

    p_val_b = sub.add_parser("validate-bundle", help="Validate an exported ONNX Potion bundle")
    p_val_b.add_argument("model_dir", help="Path to exported bundle directory")
    p_val_b.set_defaults(func=_cmd_validate_bundle)

    p_eval = sub.add_parser("evaluate", help="Evaluate a Potion bundle against heuristic disambiguation")
    p_eval.add_argument("model_dir", help="Path to exported bundle directory")
    p_eval.add_argument("data", help="Path to evaluation .json/.jsonl dataset")
    p_eval.add_argument("--ort-dylib-path", default=None, help="Optional ONNX Runtime shared library path")
    p_eval.set_defaults(func=_cmd_evaluate)

    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
