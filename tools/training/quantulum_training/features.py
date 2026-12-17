"""Feature extraction and offline tokenizer construction matching quantulum-potion."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional, Sequence

MAX_REL = 48
MAX_SPAN = 16
MAX_CHARS = 1500


@dataclass(frozen=True)
class PotionFeatures:
    """Featurized token sequence matching quantulum-potion's ONNX input contract."""

    ids: list[int]
    flags: list[int]
    rel: list[int]
    case: Optional[list[int]]


def window(
    text: str,
    span: Optional[tuple[int, int]],
    max_chars: int = MAX_CHARS,
) -> tuple[str, Optional[tuple[int, int]]]:
    """Crop `text` around `span` (Unicode scalar indices) to at most `max_chars`."""
    if span is None:
        return (text[:max_chars], None) if len(text) > max_chars else (text, None)
    start, end = span
    start = max(0, min(start, len(text)))
    end = max(start, min(end, len(text)))
    if len(text) > max_chars:
        half = max(0, (max_chars - (end - start)) // 2)
        cut = max(0, start - half)
        cropped = text[cut : end + half]
        return cropped, (start - cut, end - cut)
    return text, (start, end)


def token_case(s: str) -> int:
    """0 = lower/non-alpha, 1 = Title, 2 = UPPER, 3 = mixed."""
    if not any(c.isupper() for c in s):
        return 0
    if not any(c.islower() for c in s):
        return 2
    if len(s) > 1 and s[0].isupper() and not any(c.isupper() for c in s[1:]) and any(c.islower() for c in s[1:]):
        return 1
    return 3


def featurize(
    tokenizer,
    text: str,
    span: Optional[tuple[int, int]],
    *,
    with_case: bool = True,
    max_chars: int = MAX_CHARS,
) -> PotionFeatures:
    """Featurize `text` around `span` into `ids`, `flags`, `rel`, and optional `case`."""
    win_text, win_span = window(text, span, max_chars)
    enc = tokenizer.encode(win_text, add_special_tokens=False)
    ids = list(enc.ids)
    offsets = list(enc.offsets)

    if not ids:
        return PotionFeatures(
            ids=[0],
            flags=[0],
            rel=[MAX_REL],
            case=[0] if with_case else None,
        )

    if win_span is not None:
        cs, ce = win_span
        inside = [i for i, (s, e) in enumerate(offsets) if s < ce and e > cs]
    else:
        inside = []

    if inside:
        a = inside[0]
        b = min(inside[-1], a + MAX_SPAN - 1)
    else:
        mid = len(ids) // 2
        a = mid
        b = mid

    lo = max(0, a - MAX_REL)
    hi = min(len(ids), b + MAX_REL + 1)
    has_inside = bool(inside)

    out_ids: list[int] = []
    out_flags: list[int] = []
    out_rel: list[int] = []
    out_case: Optional[list[int]] = [] if with_case else None

    for idx in range(lo, hi):
        out_ids.append(int(ids[idx]))
        if idx < a:
            rel_val = idx - a
        elif idx > b:
            rel_val = idx - b
        else:
            rel_val = 0
        rel_clamped = max(-MAX_REL, min(MAX_REL, rel_val)) + MAX_REL
        out_rel.append(rel_clamped)
        out_flags.append(1 if (has_inside and a <= idx <= b) else 0)
        if out_case is not None:
            s, e = offsets[idx]
            out_case.append(token_case(win_text[s:e]))

    return PotionFeatures(ids=out_ids, flags=out_flags, rel=out_rel, case=out_case)


def build_offline_tokenizer(texts: Sequence[str]):
    """Build a deterministic offline WordLevel HuggingFace Tokenizer from `texts`."""
    from tokenizers import Tokenizer
    from tokenizers.models import WordLevel
    from tokenizers.pre_tokenizers import BertPreTokenizer

    pre = BertPreTokenizer()
    tokens: set[str] = set()
    for text in texts:
        for tok, _ in pre.pre_tokenize_str(text):
            tokens.add(tok)
            tokens.add(tok.lower())

    vocab: dict[str, int] = {"[UNK]": 0, "[PAD]": 1}
    for tok in sorted(tokens):
        if tok not in vocab:
            vocab[tok] = len(vocab)

    tok_obj = Tokenizer(WordLevel(vocab=vocab, unk_token="[UNK]"))
    tok_obj.pre_tokenizer = pre
    tok_obj.no_truncation()
    tok_obj.no_padding()
    return tok_obj
