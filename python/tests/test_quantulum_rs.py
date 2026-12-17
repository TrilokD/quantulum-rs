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


def test_stage12_raw_unit_and_granular_source_spans():
    from quantulum_rs import Quantity, QuantulumParser, SourceMetadata, parse_many, parse_many_with_metadata, parse_with_metadata

    # Ordinary parse() and parse_many() omit metadata for zero overhead
    plain = parse("150 km/h")[0]
    assert plain.raw_unit is None
    assert plain.numeric_surface is None
    assert plain.numeric_span is None
    assert plain.unit_span is None
    assert plain.source_metadata is None
    assert parse_many(["150 km/h"])[0][0].source_metadata is None

    def assert_slices(text: str, q):
        if q.span is not None:
            s, e = q.span
            assert text[s:e] == q.surface
        if q.numeric_span is not None:
            ns, ne = q.numeric_span
            assert text[ns:ne] == q.numeric_surface
        if q.unit_span is not None:
            us, ue = q.unit_span
            assert text[us:ue] == q.raw_unit
        if q.source_metadata is not None:
            m = q.source_metadata
            assert len(m.numeric_spans) == len(m.numeric_surfaces)
            for (ns, ne), nsurf in zip(m.numeric_spans, m.numeric_surfaces):
                assert text[ns:ne] == nsurf
            assert len(m.unit_spans) == len(m.raw_units)
            for (us, ue), usurf in zip(m.unit_spans, m.raw_units):
                assert text[us:ue] == usurf

    contiguous_cases = [
        ("150 km/h", "150", "km/h"),
        ("10kg", "10", "kg"),
        ("$250", "250", "$"),
        ("€1,500", "1,500", "€"),
        ("42.5 kilometres", "42.5", "kilometres"),
        ("one and one half miles", "one and one half", "miles"),
        ("10^-12 barns", "10^-12", "barns"),
        ("0.25 W/(m*k)", "0.25", "W/(m*k)"),
        ("5 ± 0.2 kg", "5 ± 0.2", "kg"),
        ("Café 🚀 €1,500", "1,500", "€"),
    ]
    for text, exp_num, exp_unit in contiguous_cases:
        qs = parse_with_metadata(text)
        assert len(qs) == 1, text
        q = qs[0]
        assert q.numeric_surface == exp_num
        assert q.raw_unit == exp_unit
        assert q.numeric_span is not None
        assert q.unit_span is not None
        assert_slices(text, q)

    # Batch opt-in metadata
    batch = parse_many_with_metadata(["150 km/h", "$250"])
    assert batch[0][0].raw_unit == "km/h"
    assert batch[1][0].raw_unit == "$"
    p = QuantulumParser()
    assert p.parse_with_metadata("150 km/h")[0].raw_unit == "km/h"
    assert p.parse_many_with_metadata(["150 km/h"])[0][0].raw_unit == "km/h"

    # Non-contiguous ranges and inherited/synthetic/absent metadata
    for r_text in ["between 1 and 2 million dollars", "2in-100in"]:
        q = parse_with_metadata(r_text)[0]
        assert q.numeric_span is None
        assert q.numeric_surface is None
        assert q.unit_span is not None
        assert len(q.source_metadata.numeric_spans) == 2
        assert_slices(r_text, q)

    coord = parse_with_metadata("10 and 20 kg")
    assert len(coord) == 2
    assert coord[0].raw_unit == "kg"
    assert coord[0].source_metadata.unit_inherited is True
    assert coord[1].source_metadata.unit_inherited is False
    assert_slices("10 and 20 kg", coord[0])

    syn = parse_with_metadata("absolute 20")[0]
    assert syn.raw_unit is None and syn.unit_span is None
    assert syn.source_metadata.unit_synthetic is True
    assert_slices("absolute 20", syn)

    dimless = parse_with_metadata("Count is 42")[0]
    assert dimless.raw_unit is None and dimless.unit_span is None
    assert_slices("Count is 42", dimless)

    split = parse_with_metadata("$5/kg")[0]
    assert split.unit_span is None and split.raw_unit is None
    assert split.source_metadata.raw_units == ["$", "kg"]
    assert_slices("$5/kg", split)

    # Default serialization omits source_metadata; opt-in includes & round-trips it
    q = parse_with_metadata("150 km/h")[0]
    assert "source_metadata" not in q.to_dict()
    d_ext = q.to_dict(include_unit_dict=True, include_entity_dict=True, include_source_metadata=True)
    assert d_ext["raw_unit"] == "km/h"
    assert "source_metadata" in d_ext
    q2 = Quantity.from_json(q.to_json(include_unit_dict=True, include_entity_dict=True, include_source_metadata=True))
    assert q2 == q
    assert q2.raw_unit == "km/h"
    assert q2.numeric_span == (0, 3)
    assert q2.unit_span == (4, 8)
    sm = SourceMetadata(raw_unit="km/h", numeric_surface="150", numeric_span=(0, 3), unit_span=(4, 8))
    assert sm.raw_unit == "km/h"


def test_stage13_strict_compound_delimiters():
    from quantulum_rs import QuantulumParser

    default_p = QuantulumParser()
    strict_p = QuantulumParser(strict_compound_delimiters=True)
    assert default_p.strict_compound_delimiters is False
    assert strict_p.strict_compound_delimiters is True

    assert default_p.parse("a gin")[0].unit.name == "gram inch"
    assert strict_p.parse("a gin") == []
    assert strict_p.parse("1 PayPal")[0].unit.name == "dimensionless"
    assert strict_p.parse("1 pplga")[0].unit.name == "dimensionless"

    for text, exp_unit in [
        ("10km", "kilometre"),
        ("100kWh", "kilowatt hour"),
        ("9.8 m/s²", "metre per square second"),
        ("0.25 W/(m*K)", "watt per metre per kelvin"),
        ("10 N m", "newton metre"),
        ("10 N*m", "newton metre"),
    ]:
        assert strict_p.parse(text)[0].unit.name == exp_unit

    ann = strict_p.parse_with_metadata("0.25 W/(m*K)")[0]
    assert ann.raw_unit == "W/(m*K)"
    assert ann.numeric_span == (0, 4)
    assert ann.unit_span == (5, 12)


def test_stage14_unit_preferences():
    from quantulum_rs import QuantulumParser, UnitPreferenceLimits

    p_arc = QuantulumParser(unit_preferences={'"': ["second of arc", "inch"]})
    assert p_arc.parse('24"')[0].unit.name == "second of arc"
    assert p_arc.parse('It is 24" long.')[0].unit.name == "inch"

    p_farad = QuantulumParser(unit_preferences={"F": ["farad", "degree fahrenheit"]})
    assert p_farad.parse("12.5 F")[0].unit.name == "farad"
    assert p_farad.parse("The temperature is 350 F.")[0].unit.name == "degree fahrenheit"

    p_global = QuantulumParser(unit_preferences=["second of arc", "farad"])
    assert p_global.parse('24"')[0].unit.name == "second of arc"
    assert p_global.parse("12.5 F")[0].unit.name == "farad"

    with pytest.raises(ValueError):
        QuantulumParser(unit_preferences={"m": ["nonexistent_unit"]})

    with pytest.raises(MemoryError):
        QuantulumParser(
            unit_preferences={"m": ["metre", "minute"]},
            unit_preference_limits=UnitPreferenceLimits(max_units_per_entry=1),
        )


def test_stage19_iso_currency_prefixes():
    from quantulum_rs import parse_with_metadata

    q = parse("USD 100")[0]
    assert q.value == 100.0
    assert q.unit.name == "united states dollar"
    assert q.unit.currency_code == "USD"
    assert q.span == (0, 7)

    q_eur = parse("EUR 50.25")[0]
    assert q_eur.value == 50.25
    assert q_eur.unit.name == "euro"
    assert q_eur.unit.currency_code == "EUR"

    q_meta = parse_with_metadata("INR 5,000")[0]
    assert q_meta.value == 5000.0
    assert q_meta.unit.name == "indian rupee"
    assert q_meta.raw_unit == "INR"
    assert q_meta.unit_span == (0, 3)
    assert q_meta.numeric_span == (4, 9)

    assert parse("usd 100")[0].unit.name == "dimensionless"
    assert parse("XYZ 100")[0].unit.name == "dimensionless"


def test_stage20_grouped_compounds():
    from quantulum_rs import QuantulumParser, parse_with_metadata

    q1 = parse_with_metadata("5 kg/(m*(s^2))")[0]
    assert q1.value == 5.0
    assert q1.raw_unit == "kg/(m*(s^2))"
    assert q1.unit_span == (2, 14)
    dims1 = sorted((d.base, d.power) for d in q1.unit.dimensions)
    assert dims1 == [("kilogram", 1), ("metre", -1), ("second", -2)]

    q2 = parse_with_metadata("10 (N*m)/s")[0]
    assert q2.raw_unit == "(N*m)/s"
    assert q2.unit_span == (3, 10)

    q3 = parse("10 (m/s)^2")[0]
    dims3 = sorted((d.base, d.power) for d in q3.unit.dimensions)
    assert dims3 == [("metre", 2), ("second", -2)]

    strict_p = QuantulumParser(strict_compound_delimiters=True)
    q4 = strict_p.parse("5 (kg*m)/(s^2)")[0]
    dims4 = sorted((d.base, d.power) for d in q4.unit.dimensions)
    assert dims4 == [("kilogram", 1), ("metre", 1), ("second", -2)]


def test_stage21_registry_macros_and_significant_digits():
    import json
    from quantulum_rs import QuantulumParser, SourceMetadata, parse_with_metadata

    units_json = json.dumps(
        {
            "widget": {
                "entity": "length",
                "URI": "Widget",
                "surfaces": ["widget"],
                "symbols": ["wdg"],
                "prefixes": ["all_SI"],
            },
            "blob": {
                "entity": "data storage",
                "URI": "Blob",
                "surfaces": ["blob"],
                "symbols": ["blb"],
                "prefixes": ["k", "all_binary", "k"],
            },
        }
    )
    parser = QuantulumParser(units_json=units_json)
    parsed = parser.parse("12 µwdg and 5 Kiblb")
    assert len(parsed) == 2
    assert parsed[0].unit.name == "microwidget"
    assert parsed[1].unit.name == "kibiblob"

    # Significant digits via parse_with_metadata and SourceMetadata
    sig_cases = [
        ("1.200 m", 4),
        ("0.00450 kg", 3),
        ("1.20e3 m", 3),
        ("1.20 × 10^3 m", 3),
        ("1200.0 m", 5),
        ("1200 m", None),
        ("1,200.0 m", 5),
        ("0 m", 1),
        ("0.00 m", 2),
        ("1 1/2 cups", None),
        ("five metres", None),
        ("between 1 and 2 million dollars", None),
    ]
    for text, expected in sig_cases:
        qs = parse_with_metadata(text)
        assert len(qs) == 1, f"unexpected count for {text!r}: {qs}"
        assert qs[0].significant_digits() == expected, f"text={text!r}"
        assert qs[0].source_metadata.significant_digits() == expected, f"text={text!r}"

    assert SourceMetadata(numeric_surface="1.200").significant_digits() == 4
    assert SourceMetadata().significant_digits() is None


def test_stage25_1_core_correctness():
    from quantulum_rs import parse, parse_with_metadata

    # DEF-01: stere preserved, genuine ordinals filtered
    st = parse("11st")
    assert len(st) == 1 and st[0].value == 11.0 and st[0].unit.name == "stere"
    assert parse("1st") == [] and parse("21st") == [] and parse("11th") == []

    # DEF-02: capital-E scientific notation preserved, codes rejected
    sci = parse("2.5E-4 kg")
    assert len(sci) == 1 and abs(sci[0].value - 0.00025) < 1e-12 and sci[0].unit.name == "kilogram"
    assert parse("42A12") == [] and parse("A1E3") == []

    # DEF-03: attached lowercase k range propagation
    rng = parse("2-3k m")
    assert len(rng) == 1 and rng[0].value == 2500.0 and rng[0].uncertainty == 500.0
    assert rng[0].unit.name == "metre"
    kelvin = parse("300 K")
    assert len(kelvin) == 1 and kelvin[0].unit.name == "kelvin"

    # DEF-04: Unicode scientific notation with attached unit
    amp = parse_with_metadata("1.2×10⁻³ A")
    assert len(amp) == 1 and abs(amp[0].value - 0.0012) < 1e-12
    assert amp[0].unit.name == "ampere" and amp[0].raw_unit == "A"

    # DEF-05: trailing dot trimmed when non-dot unit selected
    c_qs = parse("The ambient temperature was 23 C.")
    assert len(c_qs) == 1 and c_qs[0].unit.name == "degree Celsius" and c_qs[0].surface == "23 C"

    # DEF-06: hyphenated prose not absorbed into unit
    yr = parse("Temperatures average 14 to 18 °C year-round.")
    assert len(yr) == 1 and yr[0].value == 16.0 and yr[0].uncertainty == 2.0
    assert yr[0].unit.name == "degree Celsius" and yr[0].surface == "14 to 18 °C"

    # DEF-07: accounting parenthesized negative currency not merged across "to"
    acc = parse("Revenue fell by (£18.5K) to £410K")
    assert len(acc) == 2 and acc[0].value == -18500.0 and acc[1].value == 410000.0


def test_stage25_2_registry_standards():
    from quantulum_rs import QuantulumParser, parse, parse_with_metadata

    # Hectare recognition & dimensions
    for txt, val, raw in [("12.5 hectares", 12.5, "hectares"), ("12.5 ha", 12.5, "ha"), ("1 hectare", 1.0, "hectare")]:
        qs = parse_with_metadata(txt)
        assert len(qs) == 1 and qs[0].value == val
        assert qs[0].unit.name == "hectare" and qs[0].unit.entity.name == "area"
        assert qs[0].raw_unit == raw

    # GH #183 prefixed unit surfaces + case sensitivity + strict mode
    for txt, exp_u in [
        ("15 Mlitre/day", "megalitre per day"),
        ("15 Mliter/day", "megalitre per day"),
        ("5 kilolitres", "cubic metre"),
        ("2 megawatts", "megawatt"),
        ("15 mlitre/day", "millilitre per day"),
    ]:
        qs = parse(txt)
        assert len(qs) == 1 and qs[0].unit.name == exp_u, f"{txt}: {qs}"

    strict = QuantulumParser(strict_compound_delimiters=True)
    assert strict.parse("15 Mlitre/day")[0].unit.name == "megalitre per day"

    # 2022 CGPM SI prefixes
    for txt, exp_u in [("5 Rlitre", "ronnalitre"), ("2 Qlitre", "quettalitre"), ("3 rlitre", "rontolitre"), ("4 qlitre", "quectolitre")]:
        qs = parse(txt)
        assert len(qs) == 1 and qs[0].unit.name == exp_u

    # Extended ISO 4217 currencies (prefix + suffix + lowercase prose rejection)
    for code, exp_u in [("SEK", "swedish krona"), ("NOK", "norwegian krone"), ("DKK", "danish krone"), ("SGD", "singapore dollar"), ("TRY", "turkish lira"), ("AED", "united arab emirates dirham"), ("VND", "vietnamese dong")]:
        assert parse(f"{code} 100")[0].unit.name == exp_u
        assert parse(f"100 {code}")[0].unit.name == exp_u
    assert parse("100 try")[0].unit.entity.name != "currency"
    assert strict.parse("100 try")[0].unit.name == "dimensionless"


def test_stage25_3_registry_completeness():
    from quantulum_rs import QuantulumParser, parse, parse_with_metadata

    strict = QuantulumParser(strict_compound_delimiters=True)

    # Ambiguous & newly added ISO 4217 currencies (exact uppercase vs lowercase prose)
    for code in ["ALL", "AMD", "BAM", "MAD", "TOP", "TRY", "PEN", "COP", "GEL", "XAF", "XCD", "XCG", "XOF", "XPF", "ZWG"]:
        assert parse(f"{code} 50")[0].unit.currency_code == code
        assert parse(f"50 {code}")[0].unit.currency_code == code
        assert all(q.unit.entity.name != "currency" for q in strict.parse(f"50 {code.lower()}"))

    # Excluded non-circulating codes (metals, funds, testing)
    for ex in ["XAU", "XAG", "XTS", "XXX", "XDR", "CLF", "BOV"]:
        assert all(q.unit.entity.name != "currency" for q in parse(f"100 {ex}"))

    # Manually defined prefixed-unit surface aliases
    for txt, exp_u, exp_raw in [
        ("5 kjoule", "kilojoule", "kjoule"),
        ("64 Mbyte", "megabyte", "Mbyte"),
        ("4 Kibyte", "kibibyte", "Kibyte"),
        ("5 kgram", "kilogram", "kgram"),
        ("100 kpascal", "kilopascal", "kpascal"),
    ]:
        qs = parse_with_metadata(txt)
        assert len(qs) == 1 and qs[0].unit.name == exp_u and qs[0].raw_unit == exp_raw
        assert strict.parse(txt)[0].unit.name == exp_u
    assert parse("5 Kjoule")[0].unit.name != "kilojoule"


def test_stage26_1_compound_aggregation():
    from quantulum_rs import QuantulumParser, parse

    default_p = QuantulumParser()
    agg_p = QuantulumParser(aggregate_compounds=True)
    assert default_p.aggregate_compounds is False
    assert agg_p.aggregate_compounds is True

    # Default parser preserves prior separate quantities
    assert len(parse("1 hour 30 minutes")) == 2
    assert len(default_p.parse("5 feet 8 inches")) == 2

    cases = [
        ("6ft2in", 6.0 + 2.0 / 12.0, "foot", "length"),
        ("6'2\"", 6.0 + 2.0 / 12.0, "foot", "length"),
        ("5 feet 8 inches", 5.0 + 8.0 / 12.0, "foot", "length"),
        ("3 m 25 cm", 3.25, "metre", "length"),
        ("1 hour 30 minutes", 1.5, "hour", "time"),
        ("2 hours 15 minutes 30 seconds", 2.0 + 15.0 / 60.0 + 30.0 / 3600.0, "hour", "time"),
        ("90 minutes 15 seconds", 90.25, "minute", "time"),
        ("4 years and 6 months", 4.5, "year", "time"),
        ("2 kg 500 g", 2.5, "kilogram", "mass"),
        ("5 lb 4 oz", 5.25, "pound-mass", "mass"),
    ]
    for txt, exp_val, exp_unit, exp_entity in cases:
        qs = agg_p.parse_with_metadata(txt)
        assert len(qs) == 1, f"{txt}: {qs}"
        assert abs(qs[0].value - exp_val) < 1e-10
        assert qs[0].unit.name == exp_unit
        assert qs[0].unit.entity.name == exp_entity
        assert qs[0].surface == txt
        assert len(qs[0].source_metadata.numeric_spans) >= 2

    # Negative / non-aggregating cases
    assert len(agg_p.parse("5 kg and 10 metres")) == 2
    assert len(agg_p.parse("2 hours or 30 minutes")) == 2
    assert len(agg_p.parse("100 USD and 50 EUR")) == 2
    assert len(agg_p.parse("20 °C and 5 °C")) == 2
    assert len(agg_p.parse("6 ft × 2 ft")) == 2
    assert len(agg_p.parse("1 year 30 minutes")) == 2


def test_stage26_2_advanced_measurements():
    from quantulum_rs import QuantulumParser, parse, parse_structured

    # GH #207: Interleaved equivalent-unit ranges
    temp = parse_structured("30 °F (−1.1 °C) to 40 °F (4.4 °C)")
    assert len(temp.equivalent_ranges) == 1
    r = temp.equivalent_ranges[0]
    assert r.low.primary.unit.name == "degree fahrenheit"
    assert r.low.equivalent is not None and r.low.equivalent.unit.name == "degree Celsius"
    assert r.high.primary.unit.name == "degree fahrenheit"
    assert r.high.equivalent is not None and r.high.equivalent.unit.name == "degree Celsius"
    assert "30 °F (−1.1 °C) to 40 °F (4.4 °C)"[r.span[0]:r.span[1]] == r.surface

    dist = parse_structured("10 miles (16.1 km) to 20 miles (32.2 km)")
    assert len(dist.equivalent_ranges) == 1

    # Negative GH #207: unrelated parenthesized measurements
    assert len(parse_structured("10 miles (5 kg) to 20 miles (10 kg)").equivalent_ranges) == 0
    assert len(parse_structured("30 °F (100 °C) to 40 °F (200 °C)").equivalent_ranges) == 0

    # GH #205: Vague lexical expressions
    v1 = parse_structured("a couple hundred years ago")
    assert len(v1.vague_quantities) == 1
    assert v1.vague_quantities[0].precision == "approximate"
    assert v1.vague_quantities[0].approximate_value == 200.0
    assert v1.vague_quantities[0].unit.name == "year"

    v2 = parse_structured("hundreds of kilometres")
    assert len(v2.vague_quantities) == 1
    assert v2.vague_quantities[0].precision == "indeterminate"
    assert v2.vague_quantities[0].approximate_value is None
    assert v2.vague_quantities[0].bounds is None
    assert v2.vague_quantities[0].unit.name == "kilometre"

    assert len(parse_structured("several people attended").vague_quantities) == 0

    # GH #158: Multi-axis geometric dimensions
    g1 = parse_structured("16 by 18 inches")
    assert len(g1.geometric_dimensions) == 1
    assert [a.value for a in g1.geometric_dimensions[0].axes] == [16.0, 18.0]
    assert all(a.unit.name == "inch" for a in g1.geometric_dimensions[0].axes)

    g2 = parse_structured("10 × 20 × 30 cm")
    assert len(g2.geometric_dimensions) == 1
    assert [a.value for a in g2.geometric_dimensions[0].axes] == [10.0, 20.0, 30.0]

    # Negative GH #158: scientific notation / compound multiplication
    for neg in ["1.2 × 10^3 m", "5 kg × 2", "10 N*m", "2^4"]:
        assert len(parse_structured(neg).geometric_dimensions) == 0

    # Backward compatibility with parse() and parser options
    sample = "Room is 16 × 18 inches and 10 miles (16.1 km) to 20 miles (32.2 km)."
    assert parse(sample) == parse_structured(sample).quantities
    p = QuantulumParser(strict_compound_delimiters=True, aggregate_compounds=True)
    assert len(p.parse_structured(sample).geometric_dimensions) == 1


def test_stage26_3_contextual_units():
    from quantulum_rs import QuantulumParser, parse, parse_structured

    # GH #226: Bare unit recognition
    for txt, exp_u, exp_surf in [
        ("measured in kilograms", "kilogram", "kilograms"),
        ("expressed in metres per second", "metre per second", "metres per second"),
        ("temperature in degrees Celsius", "degree Celsius", "degrees Celsius"),
        ("capacity in litres", "litre", "litres"),
        ("distance in kilometres", "kilometre", "kilometres"),
        ("pressure in pascals", "pascal", "pascals"),
        ("intake (g/day)", "gram per day", "g/day"),
    ]:
        assert parse(txt) == []
        res = parse_structured(txt)
        assert len(res.bare_units) == 1
        assert res.bare_units[0].unit.name == exp_u
        assert res.bare_units[0].surface == exp_surf
        s, e = res.bare_units[0].span
        assert txt[s:e] == exp_surf

    for neg in ["in the car", "in May", "measured in F", "expressed in m"]:
        assert len(parse_structured(neg).bare_units) == 0

    # GH #168: Preceding temporal index units
    for txt, exp_u, exp_idx, exp_surf in [
        ("on day 5", "day", 5.0, "day 5"),
        ("day 12", "day", 12.0, "day 12"),
        ("week 3", "week", 3.0, "week 3"),
        ("month 6", "month", 6.0, "month 6"),
        ("year 2", "year", 2.0, "year 2"),
        ("hour 4", "hour", 4.0, "hour 4"),
    ]:
        res = parse_structured(txt)
        assert len(res.preceding_units) == 1
        pu = res.preceding_units[0]
        assert pu.unit.name == exp_u and pu.index == exp_idx
        assert pu.kind == "temporal_index" and pu.surface == exp_surf
        assert txt[pu.span[0]:pu.span[1]] == exp_surf

    for neg in ["chapter 5", "room 12", "version 2", "day 5A", "day 5/12/2024", "5 days"]:
        assert len(parse_structured(neg).preceding_units) == 0

    # GH #25: Conservative counted entities & custom registry precedence
    for txt, exp_val, exp_noun in [
        ("50 cars", 50.0, "cars"),
        ("12 books", 12.0, "books"),
        ("3 computers", 3.0, "computers"),
        ("200 people", 200.0, "people"),
        ("5 apples", 5.0, "apples"),
        ("10 machines", 10.0, "machines"),
    ]:
        assert parse(txt)[0].unit.name == "dimensionless"
        res = parse_structured(txt)
        assert len(res.counted_entities) == 1
        ce = res.counted_entities[0]
        assert ce.value == exp_val and ce.noun == exp_noun and ce.surface == txt
        assert txt[ce.span[0]:ce.span[1]] == txt

    for neg in ["50 went home", "12 are ready", "50 metres", "50 cars-per-day"]:
        assert len(parse_structured(neg).counted_entities) == 0

    custom_p = QuantulumParser(
        entities_json='{"manufacturing": {"dimensions": []}}',
        units_json='{"widget": {"entity": "manufacturing", "surfaces": ["widget", "widgets"], "symbols": []}}',
    )
    cres = custom_p.parse_structured("5 widgets and 3 machines")
    assert cres.quantities[0].unit.name == "widget"
    assert len(cres.counted_entities) == 1 and cres.counted_entities[0].noun == "machines"


def test_stage26_4_fractional_exponents():
    from fractions import Fraction
    from quantulum_rs import Dimension, QuantulumParser, parse

    # Fractional exponent parsing & rational Dimension inspection
    q1 = parse("5 m^0.5")[0]
    assert q1.value == 5.0
    assert q1.unit.dimensions[0].power == 0.5
    assert q1.unit.dimensions[0].numerator == 1
    assert q1.unit.dimensions[0].denominator == 2
    assert q1.unit.dimensions[0].is_integer is False
    assert q1.unit.dimensions[0].to_fraction() == Fraction(1, 2)

    q2 = parse("10 m^(1/2)")[0]
    assert q2.unit.dimensions == q1.unit.dimensions

    q3 = parse("3 m^(-1/2)")[0]
    assert q3.unit.dimensions[0].to_fraction() == Fraction(-1, 2)

    q4 = parse("4 m^-0.5")[0]
    assert q4.unit.dimensions == q3.unit.dimensions

    q5 = parse("10 (m/s)^(1/2)")[0]
    assert [(d.base, d.to_fraction()) for d in q5.unit.dimensions] == [
        ("metre", Fraction(1, 2)),
        ("second", Fraction(-1, 2)),
    ]

    # Dimensional cancellation & equivalence
    assert parse("2 (m^2)^(1/2)")[0].unit.name == "metre"
    assert parse("5 m^(1/2)*m^(1/2)")[0].unit.name == "metre"
    assert parse("5 m^(1/2)/m^(1/2)")[0].unit.name == "dimensionless"
    assert parse("5 m^(2/4)")[0].unit.dimensions == q1.unit.dimensions

    # Python Dimension construction & dict serialization
    d_int = Dimension("metre", 2)
    assert isinstance(d_int.power, int) and d_int.power == 2 and d_int.is_integer is True
    assert d_int.to_dict() == {"base": "metre", "power": 2}
    assert Dimension.from_dict(d_int.to_dict()) == d_int

    d_frac = Dimension("metre", Fraction(1, 2))
    assert d_frac.to_fraction() == Fraction(1, 2)
    assert d_frac.to_dict() == {"base": "metre", "power": "1/2"}
    assert Dimension.from_dict(d_frac.to_dict()) == d_frac

    # Malformed fractional exponents do not partially consume base unit
    for bad in ["5 m^(1/0)", "5 m^(0/0)", "5 m^(1/-2)", "5 m^0.1234567890123"]:
        assert all(q.unit.name == "dimensionless" for q in parse(bad))

    # Custom fractional unit via JSON
    cp = QuantulumParser(
        entities_json='{"root_length": {"dimensions": [{"base": "length", "power": "1/2"}]}}',
        units_json='{"root_metre": {"entity": "root_length", "surfaces": ["root metre"], "symbols": ["rm"], "dimensions": [{"base": "metre", "power": "1/2"}]}}',
    )
    assert cp.parse("3 m^0.5")[0].unit.name == "root_metre"


def test_stage27_1_potion_backend():
    import os
    from concurrent.futures import ThreadPoolExecutor
    from pathlib import Path
    import tempfile
    import pytest
    from quantulum_rs import (
        POTION_AVAILABLE,
        PotionBackend,
        QuantulumParser,
        is_potion_available,
        parse,
    )

    assert isinstance(POTION_AVAILABLE, bool)
    assert is_potion_available() == POTION_AVAILABLE

    # Default heuristic parsing always works regardless of neural feature
    assert parse("The cable is 12.5 km long.")[0].unit.name == "kilometre"

    if not POTION_AVAILABLE:
        with pytest.raises(RuntimeError, match="potion"):
            PotionBackend(".")
        return

    model_dir_str = os.environ.get(
        "QUANTULUM_POTION_DIR",
        r"C:\Users\Trilok\AppData\Local\Temp\quantulum3-potion-0.11.0",
    )
    model_dir = Path(model_dir_str)
    if not (model_dir / "model.onnx").is_file():
        pytest.fail(f"POTION_AVAILABLE=True but Potion model dir missing at {model_dir}")

    ort_dylib = os.environ.get("ORT_DYLIB_PATH")

    # Error handling before/during initialization
    with pytest.raises(RuntimeError, match="not found"):
        PotionBackend(model_dir, ort_dylib_path=model_dir / "missing_ort.dll")

    with pytest.raises(ValueError, match="fallback_policy"):
        PotionBackend(model_dir, fallback_policy="invalid")

    with pytest.raises(ValueError, match="either model_dir"):
        PotionBackend(model_dir, model_path=model_dir / "model.onnx")

    with pytest.raises(FileNotFoundError):
        PotionBackend(model_dir / "nonexistent_dir", ort_dylib_path=ort_dylib)

    with tempfile.TemporaryDirectory() as td:
        td_path = Path(td)
        # Missing tokenizer
        (td_path / "model.onnx").write_bytes(b"dummy")
        (td_path / "labels.json").write_text('["metre"]', encoding="utf-8")
        with pytest.raises(FileNotFoundError):
            PotionBackend(td_path, ort_dylib_path=ort_dylib)

        # Invalid model bytes
        (td_path / "tokenizer.json").write_bytes((model_dir / "tokenizer.json").read_bytes())
        with pytest.raises(RuntimeError):
            PotionBackend(td_path, ort_dylib_path=ort_dylib)

    # Successful initialization via model_dir and via explicit paths
    backend = PotionBackend(model_dir, ort_dylib_path=ort_dylib, intra_threads=2)
    assert len(backend.labels) > 0
    assert backend.text_mode == "raw"
    assert isinstance(backend.use_case, bool)
    assert isinstance(backend.quantized, bool)

    backend_paths = PotionBackend(
        model_path=model_dir / "model.onnx",
        tokenizer_path=model_dir / "tokenizer.json",
        labels_path=model_dir / "labels.json",
        config_path=model_dir / "config.json",
        ort_dylib_path=ort_dylib,
    )
    assert backend_paths.labels == backend.labels

    # Ambiguous unit disambiguation, batch parsing, structured extraction, aggregation, strict & fractional
    p_neural = QuantulumParser(potion_backend=backend)
    assert p_neural.parse("Capacitor rated at 12.5 F.")[0].unit.name == "farad"
    assert p_neural.parse("The oven operates at 350 F.")[0].unit.name == "degree fahrenheit"
    assert p_neural.parse('The board is 24" long.')[0].unit.name == "inch"

    batch = p_neural.parse_many(["12.5 F capacitor", "350 F oven", "5 m^0.5"])
    assert batch[0][0].unit.name == "farad"
    assert batch[1][0].unit.name == "degree fahrenheit"
    assert batch[2][0].unit.dimensions[0].denominator == 2

    st = p_neural.parse_structured("measured in kilograms with 50 cars and 16 × 18 inches")
    assert len(st.bare_units) == 1 and st.bare_units[0].unit.name == "kilogram"
    assert len(st.counted_entities) == 1 and st.counted_entities[0].noun == "cars"
    assert len(st.geometric_dimensions) == 1

    # Repeated parser construction reusing single backend & concurrent inference
    p_agg = QuantulumParser(potion_backend=backend, aggregate_compounds=True, strict_compound_delimiters=True)
    assert abs(p_agg.parse("6ft2in")[0].value - (6.0 + 2.0 / 12.0)) < 1e-10

    inputs = ["12.5 F capacitor", "350 F oven"] * 8
    with ThreadPoolExecutor(max_workers=4) as ex:
        results = list(ex.map(p_neural.parse, inputs))
    assert all(
        r[0].unit.name == ("farad" if i % 2 == 0 else "degree fahrenheit")
        for i, r in enumerate(results)
    )


def test_stage27_2_unit_conversion():
    from quantulum_rs import (
        QuantulumParser,
        can_convert,
        convert_quantity,
        convert_temperature_difference,
        convert_value,
        parse,
    )

    # Top-level linear & compound conversions
    assert can_convert("kilometre", "metre")
    assert abs(convert_value(2.5, "kilometre", "metre") - 2500.0) < 1e-12
    assert abs(convert_value(72.0, "kilometre/hour", "metre/second") - 20.0) < 1e-12
    assert abs(convert_value(1.0, "kilowatt-hour", "joule") - 3_600_000.0) < 1e-9
    assert abs(convert_value(1.0, "cm^(1/2)", "m^(1/2)") - 0.1) < 1e-12

    # Affine temperature & temperature difference
    assert abs(convert_value(100.0, "degree Celsius", "degree fahrenheit") - 212.0) < 1e-12
    assert abs(convert_temperature_difference(10.0, "degree Celsius", "degree fahrenheit") - 18.0) < 1e-12

    # Quantity.convert_to and convert_quantity
    q = parse("25 ± 2 °C")[0]
    q_f = q.convert_to("degree fahrenheit")
    assert q_f.unit.name == "degree fahrenheit"
    assert abs(q_f.value - 77.0) < 1e-12
    assert abs(q_f.uncertainty - 3.6) < 1e-12
    assert q_f.surface == q.surface
    assert q_f.span == q.span
    assert convert_quantity(q, "kelvin").value == pytest.approx(298.15, rel=1e-12)

    # QuantulumParser methods
    p = QuantulumParser()
    assert p.can_convert("mile", "kilometre")
    assert p.convert_value(1.0, "mile", "kilometre") == pytest.approx(1.609344, rel=1e-12)
    assert p.convert_temperature_difference(18.0, "degree fahrenheit", "kelvin") == pytest.approx(10.0, rel=1e-12)
    assert p.convert_quantity(parse("5 km")[0], "metre").value == pytest.approx(5000.0, rel=1e-12)

    # Rejections
    assert not can_convert("kilogram", "metre")
    assert not can_convert("month", "second")
    assert not can_convert("decibel", "decibel")
    with pytest.raises(ValueError):
        convert_value(1.0, "kilogram", "metre")
    with pytest.raises(ValueError):
        convert_value(-300.0, "degree Celsius", "kelvin")
    with pytest.raises(ValueError):
        convert_value(float("nan"), "metre", "kilometre")


def test_stage27_3_disambiguation_and_diagnostics():
    from quantulum_rs import (
        DisambiguationCandidateScore,
        DisambiguationDiagnostic,
        QuantulumParser,
        parse,
        parse_structured,
        parse_with_diagnostics,
    )

    qs = parse("The oven operates at 350 F, near the 10 F capacitor.")
    assert [q.unit.name for q in qs] == ["degree fahrenheit", "farad"]

    qs_d, diags = parse_with_diagnostics("Preheat the kiln to 450 F.")
    assert len(qs_d) == 1 and len(diags) == 1
    d = diags[0]
    assert isinstance(d, DisambiguationDiagnostic)
    assert d.selected_unit == "degree fahrenheit"
    assert d.selected_entity == "temperature"
    assert d.backend == "heuristic"
    assert d.used_fallback is False
    assert any(t in ("preheat", "kiln") for t in d.evidence_tokens)
    assert isinstance(d.unit_candidates[0], DisambiguationCandidateScore)

    p = QuantulumParser()
    _, diags_fb = p.parse_with_diagnostics("Value: 20 F")
    assert diags_fb[0].used_fallback is True

    st = parse_structured("Temperature (°C), 50 electric cars, on day 5.")
    assert [b.unit.name for b in st.bare_units] == ["degree Celsius"]
    assert [c.noun for c in st.counted_entities] == ["electric cars"]
    assert [u.unit.name for u in st.preceding_units] == ["day"]


def test_stage28_1_language_and_locale_architecture():
    from quantulum_rs import QuantulumParser, parse, supported_languages

    assert supported_languages() == ["en_US", "es_ES", "ru_RU"]

    p_default = QuantulumParser()
    assert p_default.language == "en_US"
    assert p_default.decimal_separator == "."
    assert p_default.grouping_separator == ","
    assert parse("12.5 km")[0].lang == "en_US"

    with pytest.raises(ValueError):
        QuantulumParser(lang="de_DE")
    with pytest.raises(ValueError):
        QuantulumParser(lang="fr_FR")
    with pytest.raises(ValueError):
        QuantulumParser(decimal_separator=".", grouping_separator=".")

    p_comma = QuantulumParser(decimal_separator=",", grouping_separator=".")
    assert p_comma.decimal_separator == ","
    assert p_comma.grouping_separator == "."
    qs = p_comma.parse("🚀 1.234,56 km")
    assert len(qs) == 1
    assert abs(qs[0].value - 1234.56) < 1e-12
    assert qs[0].surface == "1.234,56 km"
    assert qs[0].span == (2, 13)


def test_stage28_2_spanish_support():
    from quantulum_rs import (
        QuantulumParser,
        convert_quantity,
        parse,
        parse_many,
        parse_structured,
        parse_with_diagnostics,
        parse_with_metadata,
        supported_languages,
    )

    assert "es_ES" in supported_languages()

    p = QuantulumParser(lang="es_ES", aggregate_compounds=True)
    assert p.language == "es_ES"
    assert p.decimal_separator == ","
    assert p.grouping_separator == "."

    # Alias canonicalization
    assert QuantulumParser(lang="es").language == "es_ES"
    assert QuantulumParser(lang="es-ES").language == "es_ES"

    # Module-level parse, parse_many, parse_with_metadata, parse_with_diagnostics
    qs = parse("La distancia es de 1.234,56 kilómetros.", lang="es_ES")
    assert len(qs) == 1
    assert abs(qs[0].value - 1234.56) < 1e-9
    assert qs[0].unit.name == "kilometre"
    assert qs[0].lang == "es_ES"
    assert qs[0].surface == "1.234,56 kilómetros"

    batch = parse_many(["5 metros", "treinta y cinco años"], lang="es_ES")
    assert len(batch) == 2
    assert batch[0][0].unit.name == "metre"
    assert abs(batch[1][0].value - 35.0) < 1e-9
    assert batch[1][0].unit.name == "year"

    meta_qs = parse_with_metadata("🚀 12,5 metros", lang="es_ES")
    assert len(meta_qs) == 1
    assert meta_qs[0].span == (2, 13)
    assert meta_qs[0].numeric_span == (2, 6)
    assert meta_qs[0].unit_span == (7, 13)

    diag_qs, diags = parse_with_diagnostics("El horno alcanza 350 F.", lang="es_ES")
    assert len(diag_qs) == 1
    assert diag_qs[0].unit.name == "degree fahrenheit"
    assert len(diags) == 1

    # Aggregation & structured extraction
    agg = p.parse("La película dura una hora y treinta minutos.")
    assert len(agg) == 1
    assert abs(agg[0].value - 1.5) < 1e-9
    assert agg[0].unit.name == "hour"

    st = parse_structured(
        "Masa (kg). Vendieron 50 coches eléctricos. La caja mide 16 por 18 centímetros.",
        lang="es_ES",
    )
    assert len(st.bare_units) == 1
    assert st.bare_units[0].unit.name == "kilogram"
    assert len(st.counted_entities) == 1
    assert st.counted_entities[0].noun == "coches eléctricos"
    assert len(st.geometric_dimensions) == 1
    assert len(st.geometric_dimensions[0].axes) == 2

    # Conversion compatibility
    out = convert_quantity(qs[0], "metre")
    assert abs(out.value - 1234560.0) < 1e-6


def test_stage28_3_russian_support():
    from quantulum_rs import (
        QuantulumParser,
        convert_quantity,
        parse,
        parse_many,
        parse_structured,
        parse_with_diagnostics,
        parse_with_metadata,
        supported_languages,
    )

    assert "ru_RU" in supported_languages()

    p = QuantulumParser(lang="ru_RU", aggregate_compounds=True)
    assert p.language == "ru_RU"
    assert p.decimal_separator == ","
    assert p.grouping_separator == "\u00a0"

    assert QuantulumParser(lang="ru").language == "ru_RU"
    assert QuantulumParser(lang="ru-RU").language == "ru_RU"

    qs = parse("Высота башни 1\u00a0234,56 м.", lang="ru_RU")
    assert len(qs) == 1
    assert abs(qs[0].value - 1234.56) < 1e-9
    assert qs[0].unit.name == "metre"
    assert qs[0].lang == "ru_RU"
    assert qs[0].surface == "1\u00a0234,56 м"

    batch = parse_many(["12,5 кг", "двадцать пять километров"], lang="ru_RU")
    assert len(batch) == 2
    assert batch[0][0].unit.name == "kilogram"
    assert abs(batch[1][0].value - 25.0) < 1e-9
    assert batch[1][0].unit.name == "kilometre"

    meta_qs = parse_with_metadata("🚀 12,5 кг", lang="ru_RU")
    assert len(meta_qs) == 1
    assert meta_qs[0].span == (2, 9)
    assert meta_qs[0].numeric_span == (2, 6)
    assert meta_qs[0].unit_span == (7, 9)

    diag_qs, diags = parse_with_diagnostics("Напряжение 220 В.", lang="ru_RU")
    assert len(diag_qs) == 1
    assert diag_qs[0].unit.name == "volt"
    assert len(diags) == 1

    agg = p.parse("Фильм длится два часа тридцать минут.")
    assert len(agg) == 1
    assert abs(agg[0].value - 2.5) < 1e-9
    assert agg[0].unit.name == "hour"

    st = parse_structured(
        "Масса (кг). Выпустили 50 электрических автомобилей. Коробка 16 на 18 сантиметров.",
        lang="ru_RU",
    )
    assert len(st.bare_units) == 1
    assert st.bare_units[0].unit.name == "kilogram"
    assert len(st.counted_entities) == 1
    assert st.counted_entities[0].noun == "электрических автомобилей"
    assert len(st.geometric_dimensions) == 1
    assert len(st.geometric_dimensions[0].axes) == 2

    speed = parse("Скорость 90 км/ч.", lang="ru_RU")[0]
    out = convert_quantity(speed, "metre per second")
    assert abs(out.value - 25.0) < 1e-9


def test_stage29_1_correctness_and_neural_proof():
    import os
    from pathlib import Path
    from quantulum_rs import (
        POTION_AVAILABLE,
        PotionBackend,
        QuantulumParser,
        parse,
        parse_structured,
        parse_with_diagnostics,
    )

    # CD-01: Ordinary volumetric flow across EN/ES/RU + preserved SLM
    assert parse("20 litres/minute")[0].unit.name == "litre per minute"
    assert parse("20 litros/minuto", lang="es_ES")[0].unit.name == "litre per minute"
    assert parse("20 литров/мин", lang="ru_RU")[0].unit.name == "litre per minute"
    assert parse("20 SLM")[0].unit.name == "standard litre per minute"

    # CD-02: Specific energy vs radiation absorbed dose
    assert parse("4.184 J/g")[0].unit.entity.name == "unknown"
    assert parse("Specific energy of 4.184 J/g")[0].unit.entity.name == "unknown"
    assert parse("Radiation absorbed dose of 4.184 J/g")[0].unit.entity.name == "radiation absorbed dose"

    # CD-04: "100 try" not decomposed into ton of refrigeration year
    q_try = parse("100 try")
    assert len(q_try) == 1 and q_try[0].unit.name == "dimensionless"

    # CD-05: Clause-local disambiguation
    qs, diags = parse_with_diagnostics('Board width is 18" at compass bearing 15" north.')
    assert [q.unit.name for q in qs] == ["inch", "second of arc"]
    assert all(d.backend == "heuristic" and not d.used_fallback for d in diags)

    # CD-06 & CD-07: Short heading bare symbols & Russian prepositional plurals
    assert parse_structured("Length (m) of the bridge.").bare_units[0].unit.name == "metre"
    assert parse_structured("Longitud (m) del puente.", lang="es_ES").bare_units[0].unit.name == "metre"
    assert parse_structured("Длина (м) моста.", lang="ru_RU").bare_units[0].unit.name == "metre"
    assert parse_structured("Давление измеряется в паскалях.", lang="ru_RU").bare_units[0].unit.name == "pascal"

    # Neural inference proof (live ONNX Potion backend reports backend='potion' and used_fallback=False)
    model_dir = os.environ.get("QUANTULUM_POTION_DIR")
    if POTION_AVAILABLE and model_dir and Path(model_dir).is_dir():
        backend = PotionBackend(model_dir, ort_dylib_path=os.environ.get("ORT_DYLIB_PATH"))
        p_pot = QuantulumParser(potion_backend=backend)
        pot_qs, pot_diags = p_pot.parse_with_diagnostics("The oven operates at 350 F.")
        assert len(pot_qs) == 1
        assert pot_qs[0].unit.name == "degree fahrenheit"
        assert pot_diags[0].backend == "potion"
        assert pot_diags[0].used_fallback is False
