"""Compatibility-oriented parser namespace mirroring ``quantulum3.parser``."""

from ._native import (
    inline_parse,
    inline_parse_and_expand,
    inline_parse_and_replace,
    parse,
    parse_many,
)

__all__ = [
    "inline_parse",
    "inline_parse_and_expand",
    "inline_parse_and_replace",
    "parse",
    "parse_many",
]
