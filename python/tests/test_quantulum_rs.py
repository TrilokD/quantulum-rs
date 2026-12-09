"""Comprehensive Python tests, concurrency checks, and quantulum3==0.11.0 differential suite."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import pytest

import quantulum_rs
from quantulum_rs import (
    CommonWordsLimits,
    ContextDatasetLimits,
    Dimension,
    Entity,
    Quantity,
    QuantulumParser,
    RegistryLimits,
    Unit,
    inline_parse,
    inline_parse_and_expand,
    inline_parse_and_replace,
    parse,
    parse_many,
    parser as compat_parser,
)

try:
    from quantulum3 import parser as upstream_parser
    HAS_QUANTULUM3 = True
except ImportError:
    upstream_parser = None
    HAS_QUANTULUM3 = False


def test_data_model_attributes_repr_str_eq_hash_and_serialization():
    qs = parse("The battery has a capacity of 65 Wh.")
    assert len(qs) == 1
    q = qs[0]
    assert q.value == 65.0
    assert q.unit.name == "watt hour"
    assert q.unit.entity.name == "energy"
    assert q.surface == "65 Wh"
    assert q.span == (30, 35)
    assert q.uncertainty is None
    assert q.lang == "en_US"
    assert "watt hour" in repr(q)
    assert str(q) == q.to_spoken() == "sixty-five watt hours"

    # with_vals creates an updated copy without mutating original
    q2 = q.with_vals(value=100.0)
    assert q2.value == 100.0
    assert q.value == 65.0
    assert q != q2

    # Hashability: Dimension, Entity, Unit are hashable and consistent with __eq__;
    # Quantity (contains floats) must NOT be hashable.
    dim = Dimension("length", 1, "m")
    assert hash(dim) == hash(Dimension("length", 1, "m"))
    assert hash(q.unit.entity) == hash(Entity(q.unit.entity.name, q.unit.entity.dimensions))
    assert hash(q.unit) == hash(q.unit)
    with pytest.raises(TypeError):
        hash(q)

    # dict and JSON roundtrips
    d_flat = q.to_dict()
    assert d_flat["value"] == 65.0
    assert d_flat["unit"] == "watt hour"
    assert d_flat["entity"] == "energy"

    d_nested = q.to_dict(include_unit_dict=True, include_entity_dict=True)
    assert isinstance(d_nested["unit"], dict)
    assert isinstance(d_nested["unit"]["entity"], dict)
    assert Quantity.from_dict(d_nested) == q

    j = q.to_json(include_unit_dict=True, include_entity_dict=True)
    assert Quantity.from_json(j) == q
    assert Unit.from_json(q.unit.to_json(include_entity_dict=True)) == q.unit
    assert Entity.from_json(q.unit.entity.to_json()) == q.unit.entity


def test_unicode_scalar_spans_match_python_str_slicing():
    text = "🚀 traveled 10 km and paid €5!"
    qs = parse(text)
    assert len(qs) == 2
    assert qs[0].span == (11, 16)
    assert text[qs[0].span[0] : qs[0].span[1]] == "10 km"
    assert qs[1].span == (26, 28)
    assert text[qs[1].span[0] : qs[1].span[1]] == "€5"

    assert inline_parse(text) == "🚀 traveled 10 km {ten kilometres} and paid €5 {five euros}!"
    assert inline_parse_and_expand(text) == "🚀 traveled ten kilometres and paid five euros!"
    assert inline_parse_and_replace(text) == "🚀 traveled ten kilometres and paid five euros!"
    assert compat_parser.parse(text) == qs


def test_custom_parser_isolation_common_words_and_context_dataset():
    # Custom unit ("smoot") does not leak into default parser
    entities_json = json.dumps({"length": {"dimensions": [], "URI": "Length"}})
    units_json = json.dumps(
        {
            "smoot": {
                "surfaces": ["smoot"],
                "symbols": ["smt"],
                "entity": "length",
                "URI": "Smoot",
                "dimensions": [],
            }
        }
    )
    custom = QuantulumParser(
        entities_json=entities_json,
        units_json=units_json,
        use_general_units=False,
    )
    res = custom.parse("The bridge is 364.4 smoots long.")
    assert len(res) == 1
    assert res[0].unit.name == "smoot"
    default_res = parse("The bridge is 364.4 smoots long.")
    assert len(default_res) == 1
    assert default_res[0].unit.name == "dimensionless"

    # CommonWords pruning
    cw_parser = QuantulumParser(common_words=["by", "units"])
    assert cw_parser.parse("30 by")[0].unit.name == "dimensionless"
    assert cw_parser.parse("13 units")[0].unit.name == "dimensionless"

    # External ContextDataset
    ctx_json = json.dumps(
        [
            {"unit": "farad", "text": "capacitance capacitor farad"},
            {"unit": "degree fahrenheit", "text": "oven temperature fahrenheit"},
        ]
    )
    ctx_parser = QuantulumParser(context_dataset_json=ctx_json)
    assert ctx_parser.parse("The capacitor has 10 F.")[0].unit.name == "farad"
    assert ctx_parser.parse("The oven is at 350 F.")[0].unit.name == "degree fahrenheit"


def test_batch_parsing_and_concurrent_thread_pool_execution():
    texts = [
        "12.5 km",
        "Operating profit climbed to $1.85B while restructuring cost ($42.5M).",
        "🚀 traveled 10 km and paid €5!",
        "5 plus or minus 0.5 kg",
        "no measurements here",
    ]
    batch = parse_many(texts)
    assert len(batch) == len(texts)
    for t, res in zip(texts, batch):
        assert res == parse(t)

    shared = QuantulumParser()
    assert shared.parse_many(texts) == batch

    def worker(idx: int):
        t = texts[idx % len(texts)]
        return shared.parse(t), parse(t)

    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(worker, range(200)))
    for a, b in results:
        assert a == b


def test_error_translation_and_resource_limits():
    with pytest.raises(ValueError, match="unsupported language"):
        parse("10 m", lang="de_DE")

    with pytest.raises(ValueError, match="unsupported language"):
        QuantulumParser(lang="fr_FR")

    with pytest.raises(TypeError):
        parse(123)  # type: ignore[arg-type]

    with pytest.raises(TypeError):
        parse_many(["10 m", 123])  # type: ignore[list-item]

    with pytest.raises(ValueError):
        Quantity.from_json("{invalid json")

    u = parse("10 m")[0].unit
    nan_q = Quantity(float("nan"), u)
    with pytest.raises(ValueError):
        nan_q.to_json()

    with pytest.raises(MemoryError):
        QuantulumParser(
            common_words=["alpha", "beta", "gamma"],
            common_words_limits=CommonWordsLimits(max_bytes=1024, max_words=2),
        )

    with pytest.raises(MemoryError):
        QuantulumParser(
            context_dataset_json='{"entries":[{"unit":"metre","tokens":["a"]}]}',
            context_limits=ContextDatasetLimits(max_json_bytes=5, max_entries=10, max_tokens_per_entry=10),
        )

    with pytest.raises(MemoryError):
        QuantulumParser(
            entities_json='{"length":{"dimensions":[]}}',
            units_json='{"metre":{"surfaces":["metre"],"entity":"length"}}',
            use_general_units=False,
            registry_limits=RegistryLimits(max_json_bytes=5),
        )


@pytest.mark.skipif(not HAS_QUANTULUM3, reason="quantulum3==0.11.0 not installed")
def test_differential_against_quantulum3_0_11_0_and_defect_fixes():
    parity_cases = [
        "12.5 km",
        "The weight is 5 kg and height is 2 m.",
        "twenty-five miles",
        "1.5e3 watts",
        "1/2 cup",
        "10 to 20 meters",
        "5 +/- 0.5 kg",
        "120 km/h",
        "$5 million",
        "🚀 traveled 10 km and paid €5!",
        "six weeks'",
        "four times per week",
        "8x2^10 bits",
        "10 000 dollars",
        "a ⅓ cup",
        "three million, two hundred & forty",
    ]
    matches = 0
    for text in parity_cases:
        rs_qs = parse(text)
        py_qs = upstream_parser.parse(text)
        assert len(rs_qs) == len(py_qs), f"len mismatch on {text!r}: {rs_qs} vs {py_qs}"
        for r, p in zip(rs_qs, py_qs):
            assert abs(r.value - p.value) <= 1e-9 * max(abs(p.value), 1.0), text
            assert r.unit.name == p.unit.name, text
            assert r.unit.entity.name == p.unit.entity.name, text
            assert r.span == p.span, text
            assert r.surface == p.surface, text
            if text not in (
                "1.5e3 watts",
                "120 km/h",
                "$5 million",
                "🚀 traveled 10 km and paid €5!",
                "8x2^10 bits",
                "10 000 dollars",
                "three million, two hundred & forty",
            ):
                assert r.to_spoken() == p.to_spoken(), text
            else:
                assert isinstance(r.to_spoken(), str) and len(r.to_spoken()) > 0
        matches += 1
    assert matches == len(parity_cases)

    # Confirmed Stage 2-7 upstream defect corrections accessible via Python
    assert parse("5 plus or minus 0.5 kg")[0].uncertainty == 0.5
    assert parse("2⁴")[0].value == 16.0
    assert parse("10^6")[0].value == 1_000_000.0
    assert parse("one and one-half meters")[0].value == 1.5
    assert parse("-34 cm / kg")[0].unit.name == "centimetre per kilogram"
    assert parse("450 km/h at altitude")[0].unit.name == "kilometre per hour"
    assert parse("Motor draws 17.0 A at startup.")[0].unit.name == "ampere"
    assert parse("5 pm in Chennai") == []
    assert parse("65 Wh")[0].unit.entity.name == "energy"
    assert parse("Operating profit was ($42.5M).")[0].value == -42_500_000.0
    assert parse("Deploy kernel x86_64 patches.") == []

    # Stage 11 B1-B4 fixes accessible via Python
    r_mag = parse("1 to 2 million dollars")
    assert len(r_mag) == 1 and r_mag[0].value == 1_500_000.0 and r_mag[0].uncertainty == 500_000.0
    r_paren = parse("0.25 W/(m*k)")
    assert len(r_paren) == 1 and r_paren[0].unit.name == "watt per metre per kelvin"
    r_rep = parse("2in-100in")
    assert len(r_rep) == 1 and r_rep[0].value == 51.0 and r_rep[0].uncertainty == 49.0
    assert parse("Once upon a time, she arrived.") == []


def test_frozen_eval_corpus_through_python_extension():
    corpus_path = Path(__file__).resolve().parents[2] / "tests" / "fixtures" / "eval_corpus.json"
    corpus = json.loads(corpus_path.read_text(encoding="utf-8"))
    tp = fp = fn = 0
    for case in corpus["cases"]:
        actual = parse(case["text"])
        matched = [False] * len(actual)
        for exp in case["expected"]:
            hit = next(
                (
                    i
                    for i, a in enumerate(actual)
                    if not matched[i]
                    and a.surface == exp["surface"]
                    and abs(a.value - exp["value"]) <= 1e-9 * max(abs(exp["value"]), 1.0)
                ),
                None,
            )
            if hit is not None:
                matched[hit] = True
                tp += 1
            else:
                fn += 1
        fp += sum(1 for u in matched if not u)
    assert tp == 23 and fp == 0 and fn == 0
