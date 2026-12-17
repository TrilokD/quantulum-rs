"""PyTorch training and ONNX export compatible with quantulum-potion."""

from __future__ import annotations

import hashlib
import json
import random
from dataclasses import dataclass
from pathlib import Path
from typing import Optional, Sequence

import numpy as np

from .features import MAX_REL, MAX_SPAN, PotionFeatures, build_offline_tokenizer, featurize
from .schema import TrainingExample, sha256_examples


@dataclass(frozen=True)
class TrainConfig:
    """Configuration for training a Potion-compatible ONNX disambiguator."""

    epochs: int = 25
    batch_size: int = 16
    lr: float = 3e-3
    embed_dim: int = 64
    num_heads: int = 4
    seed: int = 42
    use_case: bool = True
    opset_version: int = 17
    quantize: bool = False


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def _build_model(
    vocab_size: int,
    num_labels: int,
    embed_dim: int,
    num_heads: int,
    use_case: bool,
):
    import torch
    import torch.nn as nn

    class PotionEncoderClassifier(nn.Module):
        def __init__(self) -> None:
            super().__init__()
            self.use_case = use_case
            self.tok_emb = nn.Embedding(vocab_size, embed_dim)
            self.rel_emb = nn.Embedding(2 * MAX_REL + 1, embed_dim)
            self.flag_emb = nn.Embedding(2, embed_dim)
            self.span_pos_emb = nn.Embedding(MAX_SPAN + 1, embed_dim)
            if use_case:
                self.case_emb = nn.Embedding(4, embed_dim)
            else:
                self.case_emb = None

            self.num_heads = num_heads
            self.head_dim = embed_dim // num_heads
            if self.head_dim * num_heads != embed_dim:
                raise ValueError(f"embed_dim ({embed_dim}) must be divisible by num_heads ({num_heads})")
            self.qkv = nn.Linear(embed_dim, embed_dim * 3)
            self.out_proj = nn.Linear(embed_dim, embed_dim)
            self.norm1 = nn.LayerNorm(embed_dim)
            self.ffn = nn.Sequential(
                nn.Linear(embed_dim, embed_dim * 2),
                nn.GELU(),
                nn.Linear(embed_dim * 2, embed_dim),
            )
            self.norm2 = nn.LayerNorm(embed_dim)
            self.cls = nn.Linear(embed_dim, num_labels)

        def encode_features(
            self,
            ids: torch.Tensor,
            flags: torch.Tensor,
            rel: torch.Tensor,
            case: Optional[torch.Tensor] = None,
            pad_mask: Optional[torch.Tensor] = None,
        ) -> torch.Tensor:
            import math
            import torch.nn.functional as F

            span_pos = (flags.cumsum(1) * flags).clamp(max=MAX_SPAN)
            h = (
                self.tok_emb(ids)
                + self.rel_emb(rel)
                + self.flag_emb(flags)
                + self.span_pos_emb(span_pos)
            )
            if self.case_emb is not None and case is not None:
                h = h + self.case_emb(case)

            bsz, seq_len, dim = h.shape
            qkv = self.qkv(h).reshape(bsz, seq_len, 3, self.num_heads, self.head_dim)
            q, k, v = qkv.unbind(dim=2)
            q = q.transpose(1, 2)  # (B, H, T, D)
            k = k.transpose(1, 2)
            v = v.transpose(1, 2)
            scores = torch.matmul(q, k.transpose(-2, -1)) / math.sqrt(self.head_dim)
            if pad_mask is not None:
                scores = scores.masked_fill(pad_mask.unsqueeze(1).unsqueeze(2), float("-inf"))
            attn = F.softmax(scores, dim=-1)
            ctx = torch.matmul(attn, v).transpose(1, 2).reshape(bsz, seq_len, dim)
            h = self.norm1(h + self.out_proj(ctx))
            h = self.norm2(h + self.ffn(h))
            return h

        def pool(
            self,
            h: torch.Tensor,
            flags: torch.Tensor,
            pad_mask: Optional[torch.Tensor] = None,
        ) -> torch.Tensor:
            weight = flags.float()
            valid = torch.ones_like(weight) if pad_mask is None else (~pad_mask).float()
            weight = torch.where(weight.sum(1, keepdim=True) > 0, weight, valid)
            denom = weight.sum(1, keepdim=True).clamp(min=1.0)
            return (h * weight.unsqueeze(-1)).sum(1) / denom

        def forward_batch(
            self,
            ids: torch.Tensor,
            flags: torch.Tensor,
            rel: torch.Tensor,
            case: Optional[torch.Tensor] = None,
            pad_mask: Optional[torch.Tensor] = None,
        ) -> torch.Tensor:
            h = self.encode_features(ids, flags, rel, case=case, pad_mask=pad_mask)
            return self.cls(self.pool(h, flags, pad_mask=pad_mask))

    class ExportWithCase(nn.Module):
        def __init__(self, core: PotionEncoderClassifier) -> None:
            super().__init__()
            self.core = core

        def forward(
            self,
            ids: torch.Tensor,
            flags: torch.Tensor,
            rel: torch.Tensor,
            case: torch.Tensor,
        ) -> torch.Tensor:
            return self.core.forward_batch(ids, flags, rel, case=case, pad_mask=None)

    class ExportWithoutCase(nn.Module):
        def __init__(self, core: PotionEncoderClassifier) -> None:
            super().__init__()
            self.core = core

        def forward(
            self,
            ids: torch.Tensor,
            flags: torch.Tensor,
            rel: torch.Tensor,
        ) -> torch.Tensor:
            return self.core.forward_batch(ids, flags, rel, case=None, pad_mask=None)

    core = PotionEncoderClassifier()
    return core, ExportWithCase, ExportWithoutCase


def _collate_batch(
    feats: Sequence[PotionFeatures],
    indices: Sequence[int],
    use_case: bool,
):
    import torch

    width = max(len(feats[i].ids) for i in indices)
    bs = len(indices)
    ids = np.zeros((bs, width), dtype=np.int64)
    flags = np.zeros((bs, width), dtype=np.int64)
    rel = np.full((bs, width), MAX_REL, dtype=np.int64)
    pad = np.ones((bs, width), dtype=bool)
    case = np.zeros((bs, width), dtype=np.int64) if use_case else None

    for row, idx in enumerate(indices):
        f = feats[idx]
        n = len(f.ids)
        ids[row, :n] = f.ids
        flags[row, :n] = f.flags
        rel[row, :n] = f.rel
        pad[row, :n] = False
        if case is not None and f.case is not None:
            case[row, :n] = f.case

    return (
        torch.tensor(ids, dtype=torch.int64),
        torch.tensor(flags, dtype=torch.int64),
        torch.tensor(rel, dtype=torch.int64),
        torch.tensor(case, dtype=torch.int64) if case is not None else None,
        torch.tensor(pad, dtype=torch.bool),
    )


def train_and_export(
    train_examples: Sequence[TrainingExample],
    out_dir: str | Path,
    *,
    val_examples: Sequence[TrainingExample] = (),
    tokenizer_path: Optional[str | Path] = None,
    config: TrainConfig = TrainConfig(),
) -> dict[str, object]:
    """Train a Potion-compatible classifier on CPU and export a validated ONNX bundle."""
    try:
        import torch
        import torch.nn.functional as F
        from tokenizers import Tokenizer
    except ImportError as exc:
        raise RuntimeError(
            "Training requires optional ML dependencies (torch, tokenizers, onnx, onnxruntime). "
            "Install tools/training with .[torch]."
        ) from exc

    if not train_examples:
        raise ValueError("train_examples must not be empty")

    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)

    if tokenizer_path is not None:
        tok = Tokenizer.from_file(str(tokenizer_path))
        tok.no_truncation()
        tok.no_padding()
    else:
        all_texts = [ex.text for ex in train_examples] + [ex.text for ex in val_examples]
        tok = build_offline_tokenizer(all_texts)

    labels_set = {ex.label for ex in train_examples} | {ex.label for ex in val_examples}
    for ex in list(train_examples) + list(val_examples):
        if ex.candidates:
            labels_set.update(ex.candidates)
    labels = sorted(labels_set)
    label_to_idx = {lab: idx for idx, lab in enumerate(labels)}

    train_feats = [
        featurize(tok, ex.text, ex.span, with_case=config.use_case)
        for ex in train_examples
    ]
    val_feats = [
        featurize(tok, ex.text, ex.span, with_case=config.use_case)
        for ex in val_examples
    ]

    random.seed(config.seed)
    np.random.seed(config.seed)
    torch.manual_seed(config.seed)

    vocab_size = max(2, tok.get_vocab_size())
    core, ExportWithCase, ExportWithoutCase = _build_model(
        vocab_size=vocab_size,
        num_labels=len(labels),
        embed_dim=config.embed_dim,
        num_heads=config.num_heads,
        use_case=config.use_case,
    )

    opt = torch.optim.AdamW(core.parameters(), lr=config.lr, weight_decay=0.01)
    order = list(range(len(train_examples)))
    rng = random.Random(config.seed)

    final_loss = 0.0
    for _ in range(max(1, config.epochs)):
        rng.shuffle(order)
        core.train()
        epoch_loss = 0.0
        batches = 0
        for start in range(0, len(order), max(1, config.batch_size)):
            batch_idx = order[start : start + max(1, config.batch_size)]
            ids_t, flags_t, rel_t, case_t, pad_t = _collate_batch(
                train_feats, batch_idx, config.use_case
            )
            logits = core.forward_batch(ids_t, flags_t, rel_t, case=case_t, pad_mask=pad_t)

            mask = torch.zeros_like(logits)
            for row, ex_i in enumerate(batch_idx):
                cands = train_examples[ex_i].candidates
                if cands:
                    mask[row, :] = float("-inf")
                    for c in cands:
                        mask[row, label_to_idx[c]] = 0.0

            target = torch.tensor(
                [label_to_idx[train_examples[i].label] for i in batch_idx],
                dtype=torch.int64,
            )
            loss = F.cross_entropy(logits + mask, target)
            opt.zero_grad()
            loss.backward()
            opt.step()
            epoch_loss += float(loss.item())
            batches += 1
        final_loss = epoch_loss / max(1, batches)

    core.eval()

    def _eval_acc(exs: Sequence[TrainingExample], fts: Sequence[PotionFeatures]) -> Optional[float]:
        if not exs:
            return None
        correct = 0
        with torch.no_grad():
            for ex, f in zip(exs, fts):
                ids_t = torch.tensor([f.ids], dtype=torch.int64)
                flags_t = torch.tensor([f.flags], dtype=torch.int64)
                rel_t = torch.tensor([f.rel], dtype=torch.int64)
                case_t = torch.tensor([f.case], dtype=torch.int64) if f.case is not None else None
                logits = core.forward_batch(ids_t, flags_t, rel_t, case=case_t, pad_mask=None)[0]
                if ex.candidates:
                    best = max(ex.candidates, key=lambda c: float(logits[label_to_idx[c]].item()))
                else:
                    best = labels[int(torch.argmax(logits).item())]
                if best == ex.label:
                    correct += 1
        return correct / len(exs)

    train_acc = _eval_acc(train_examples, train_feats)
    val_acc = _eval_acc(val_examples, val_feats)

    sample = train_feats[0]
    if config.use_case:
        export_mod = ExportWithCase(core).eval()
        dummy = (
            torch.tensor([sample.ids], dtype=torch.int64),
            torch.tensor([sample.flags], dtype=torch.int64),
            torch.tensor([sample.rel], dtype=torch.int64),
            torch.tensor([sample.case], dtype=torch.int64),
        )
        in_names = ["ids", "flags", "rel", "case"]
    else:
        export_mod = ExportWithoutCase(core).eval()
        dummy = (
            torch.tensor([sample.ids], dtype=torch.int64),
            torch.tensor([sample.flags], dtype=torch.int64),
            torch.tensor([sample.rel], dtype=torch.int64),
        )
        in_names = ["ids", "flags", "rel"]

    dyn = {name: {0: "batch", 1: "seq"} for name in in_names}
    dyn["logits"] = {0: "batch"}

    model_path = out / "model.onnx"
    raw_model_path = out / "model_fp32.onnx" if config.quantize else model_path

    torch.onnx.export(
        export_mod,
        dummy,
        str(raw_model_path),
        input_names=in_names,
        output_names=["logits"],
        dynamic_axes=dyn,
        opset_version=config.opset_version,
        dynamo=False,
    )

    quantized_ok = False
    if config.quantize:
        from onnxruntime.quantization import QuantType, quantize_dynamic

        quantize_dynamic(
            str(raw_model_path),
            str(model_path),
            weight_type=QuantType.QInt8,
        )
        raw_model_path.unlink(missing_ok=True)
        quantized_ok = True

    tok_out = out / "tokenizer.json"
    tok.save(str(tok_out))

    labels_out = out / "labels.json"
    labels_out.write_text(json.dumps(labels, indent=2) + "\n", encoding="utf-8")

    cfg_out = out / "config.json"
    cfg_payload = {
        "text_mode": "raw",
        "use_case": bool(config.use_case),
        "quantized": bool(quantized_ok),
    }
    cfg_out.write_text(json.dumps(cfg_payload, indent=2) + "\n", encoding="utf-8")

    checksums = {
        "model.onnx": _sha256_file(model_path),
        "tokenizer.json": _sha256_file(tok_out),
        "labels.json": _sha256_file(labels_out),
        "config.json": _sha256_file(cfg_out),
    }
    (out / "checksums.sha256").write_text(
        "\n".join(f"{digest}  {name}" for name, digest in sorted(checksums.items())) + "\n",
        encoding="utf-8",
    )

    manifest = {
        "format_version": 1,
        "lang": "en_US",
        "config": cfg_payload,
        "train_config": {
            "epochs": config.epochs,
            "batch_size": config.batch_size,
            "lr": config.lr,
            "embed_dim": config.embed_dim,
            "num_heads": config.num_heads,
            "seed": config.seed,
            "opset_version": config.opset_version,
            "quantize": quantized_ok,
        },
        "dataset": {
            "train_count": len(train_examples),
            "val_count": len(val_examples),
            "train_sha256": sha256_examples(train_examples),
            "val_sha256": sha256_examples(val_examples) if val_examples else None,
            "num_labels": len(labels),
        },
        "metrics": {
            "final_train_loss": final_loss,
            "train_accuracy": train_acc,
            "val_accuracy": val_acc,
        },
        "artifacts_sha256": checksums,
    }
    (out / "training_manifest.json").write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return manifest
