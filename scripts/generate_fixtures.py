#!/usr/bin/env python3
"""
Reproducible fixture & en_US pluralization-table generator for quantulum-rs Stage 1.
Run using the isolated quantulum3==0.11.0 Python reference environment.
"""

import json
import platform
from importlib.metadata import version
from pathlib import Path

from quantulum3 import classes as cls
from quantulum3 import load
from quantulum3 import model_disambiguation as md
from quantulum3 import parser as p
from quantulum3._lang.en_US.parser import extract_spellout_values

ROOT = Path(__file__).resolve().parent.parent
DATA_DIR = ROOT / "src" / "data"
FIXTURES_DIR = ROOT / "tests" / "fixtures"
UPSTREAM_COMMIT = "b43222fe450512346d443696a4dcdfec7817c292"


def generate_en_us_plurals():
    """
    Generate non-trivial (+s exceptions) English pluralization overrides for
    quantulum3's en_US unit surfaces using MIT-licensed inflect.
    """
    units = load.units("en_US")
    overrides = {}
    for unit in units.names.values():
        for surface in unit.surfaces:
            plural = load.pluralize(surface, lang="en_US")
            if plural != surface + "s":
                overrides[surface] = plural

    out_path = DATA_DIR / "en_US_plurals.json"
    out_path.write_text(
        json.dumps(dict(sorted(overrides.items())), indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"Wrote {len(overrides)} plural overrides to {out_path}")


def generate_fixtures():
    FIXTURES_DIR.mkdir(parents=True, exist_ok=True)
    load.clear_caches()
    load.reset_quantities()

    u = load.units("en_US")
    e = load.entities("en_US")

    # Serialization fixtures
    ent_sample = cls.Entity(
        name="length",
        dimensions=[],
        uri="Length",
    )
    unit_sample = cls.Unit(
        name="kilometre",
        entity=ent_sample,
        surfaces=["kilometre", "kilometer"],
        uri="Kilometre",
        symbols=["km"],
        dimensions=[{"base": "kilometre", "power": 1}],
        currency_code=None,
        original_dimensions=None,
        lang="en_US",
    )
    qty_sample = cls.Quantity(
        value=42.5,
        unit=unit_sample,
        surface="42.5 km",
        span=(10, 17),
        uncertainty=0.5,
        lang="en_US",
    )

    ambiguous_symbols = {}
    for sym in ["'", '"', "m", "s", "in", "C", "kt", "K", "T", "$", "£"]:
        ambiguous_symbols[sym] = sorted(x.name for x in u.symbols.get(sym, set()))

    ambiguous_surfaces = {}
    for surf in ["minute", "minutes", "pound", "pounds", "ton", "tons", "second", "seconds", "ounce"]:
        ambiguous_surfaces[surf] = sorted(x.name for x in u.surfaces.get(surf, set()))

    prefix_examples = {}
    for name in ["kilometre", "millisecond", "kibibyte", "megabyte", "gigawatt"]:
        unit = u.names[name]
        prefix_examples[name] = {
            "entity": unit.entity.name,
            "uri": unit.uri,
            "surfaces": unit.surfaces,
            "symbols": unit.symbols,
            "dimensions": unit.dimensions,
        }

    derived_entity_examples = {}
    for key_dims in [
        [("length", 2)],
        [("length", 1), ("time", -1)],
        [("length", 1), ("time", -2)],
        [("mass", 1), ("length", -3)],
    ]:
        key = tuple(key_dims)
        key_str = ",".join(f"{b}^{p}" for b, p in key_dims)
        derived_entity_examples[key_str] = sorted(x.name for x in e.derived.get(key, set()))

    # Custom registry behavior fixture
    custom_units_json = json.dumps({
        "smoot": {
            "surfaces": ["smoot"],
            "entity": "length",
            "URI": "Smoot",
            "symbols": ["smt"],
            "dimensions": [],
        }
    })
    with load.CustomQuantities(
        custom_units=[custom_units_json],
        use_general_units=True,
        use_language_units=True,
        use_additional_units=False,
    ):
        u_custom = load.units("en_US")
        custom_unit_count = len(u_custom.names)
        smoot_surfaces = sorted(x.name for x in u_custom.surfaces.get("smoots", set()))

    fixture = {
        "metadata": {
            "python_version": platform.python_version(),
            "quantulum3_version": version("quantulum3"),
            "upstream_commit": UPSTREAM_COMMIT,
            "inflect_version": version("inflect"),
        },
        "counts": {
            "entities_names": len(e.names),
            "entities_derived": len(e.derived),
            "units_names": len(u.names),
            "units_symbols": len(u.symbols),
            "units_symbols_lower": len(u.symbols_lower),
            "units_surfaces": len(u.surfaces),
            "units_surfaces_lower": len(u.surfaces_lower),
            "units_prefix_symbols": len(u.prefix_symbols),
            "units_derived": len(u.derived),
        },
        "entity_names": sorted(e.names.keys()),
        "unit_names": sorted(u.names.keys()),
        "prefix_symbols": sorted(u.prefix_symbols.keys()),
        "prefix_examples": prefix_examples,
        "ambiguous_symbols": ambiguous_symbols,
        "ambiguous_surfaces": ambiguous_surfaces,
        "derived_entity_examples": derived_entity_examples,
        "custom_registry": {
            "units_names_with_smoot": custom_unit_count,
            "smoot_plural_lookup": smoot_surfaces,
        },
        "serialization": {
            "entity_json": json.loads(ent_sample.to_json()),
            "unit_simplified_json": json.loads(unit_sample.to_json(include_entity_dict=False)),
            "unit_nested_json": json.loads(unit_sample.to_json(include_entity_dict=True)),
            "quantity_simplified_json": json.loads(qty_sample.to_json(include_unit_dict=False, include_entity_dict=False)),
            "quantity_unit_nested_json": json.loads(qty_sample.to_json(include_unit_dict=True, include_entity_dict=False)),
            "quantity_full_nested_json": json.loads(qty_sample.to_json(include_unit_dict=True, include_entity_dict=True)),
        },
    }

    out_path = FIXTURES_DIR / "upstream_baseline.json"
    out_path.write_text(
        json.dumps(fixture, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"Wrote baseline fixture to {out_path}")


def generate_numeric_fixtures():
    """
    Generate Stage 2 differential fixtures for clean_text, extract_spellout_values,
    and numeric extraction (value, uncertainty, span) from quantulum3 0.11.0.
    """
    md.set_backend(None)

    spellout_inputs = [
        "one hundred and five",
        "a million",
        "a million and one",
        "million",
        "million and one",
        "one hundred million",
        "one hundred and five million",
        "half",
        "two and a half",
        "two and a half million",
        "twenty six million and seventy two hundred",
        "twenty",
        "zero",
        "zero point five",
        "zero point zero million",
        "minus twenty one point zero five",
        "two point oh five million",
        "one point five and two point six",
        "ONE POINT FIVE AND TWO POINT SIX",
        "One Point Five, Two Point Six",
        "at this point five people left",
        "several hundred years",
        "Zero is a small number.",
        "a million and a half",
        "one and a half million",
        "two hundred fifty thousand and twenty two",
        "ninety nine",
        "two thousand six hundred forty five",
        "seven million five hundred twenty thousand",
        "twenty thirty fifty hundred",
        "one, two, three",
        "one, two and three",
        "one and two and three",
        "one two and three",
        "twenty five and thirty six",
        "twenty five thirty six one hundred",
        "hundred and five hundred and six",
        "hundred and five twenty two",
        "hundred and five twenty two million",
        "minus ten",
        "minus a million and a half",
        "negative million and a half",
        "minus twenty five and thirty six",
        "twenty five and minus thirty six",
        "negative twenty five and minus thirty six",
    ]
    spellout_cases = [
        {
            "input": s,
            "expected": [
                {
                    "old_surface": v["old_surface"],
                    "old_span": list(v["old_span"]),
                    "new_surface": v["new_surface"],
                }
                for v in extract_spellout_values(s)
            ],
        }
        for s in spellout_inputs
    ]

    clean_text_inputs = [
        "5 × 10",
        "10–20",
        "10 − 5",
        "John's 5 apples and the dogs' 3 bones",
        "🚀 10 × 20",
        "café's 5",
    ]
    clean_text_cases = [
        {"input": s, "cleaned": p.clean_text(s, "en_US")} for s in clean_text_inputs
    ]

    numeric_inputs = [
        "42",
        "-17",
        "+3.14",
        "1,234,567.89",
        "2.5e-4",
        "5.5x10^-3",
        "2^4",
        "1/4",
        "18 1/4",
        "2½",
        "1-2",
        "-1 - 2",
        "1 - -2",
        "5 to 6",
        "5 +/- 0.5",
        "5 ± 0.5",
        "café 5.50",
        "🚀 traveled 10",
        "e\u0301 7.25",
        "Area51",
        "1/0",
        "5-2",
        "twenty-one thousand five hundred and three",
    ]
    numeric_cases = []
    for s in numeric_inputs:
        qs = p.parse(s, "en_US")
        numeric_cases.append(
            {
                "input": s,
                "expected": [
                    {
                        "value": q.value,
                        "uncertainty": q.uncertainty,
                        "surface": q.surface,
                        "span": list(q.span) if q.span is not None else None,
                    }
                    for q in qs
                ],
            }
        )

    out_path = FIXTURES_DIR / "numeric_baseline.json"
    out_path.write_text(
        json.dumps(
            {
                "metadata": {
                    "python_version": platform.python_version(),
                    "quantulum3_version": version("quantulum3"),
                    "upstream_commit": UPSTREAM_COMMIT,
                    "inflect_version": version("inflect"),
                },
                "clean_text_cases": clean_text_cases,
                "spellout_cases": spellout_cases,
                "numeric_cases": numeric_cases,
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"Wrote numeric baseline fixture to {out_path}")


def generate_unit_fixtures():
    """
    Generate Stage 3 differential fixtures for unit scanning, compound units,
    dimensional reconciliation, currency prefixes, and ambiguity preservation.
    """
    md.set_backend(None)
    load.clear_caches()
    load.reset_quantities()

    unit_inputs = [
        # Simple units & symbols/surfaces
        ("simple", "10 metres"),
        ("simple", "5 kilograms"),
        ("simple", "20 seconds"),
        ("simple", "10 m"),
        ("simple", "100 W"),
        # Case sensitivity
        ("case", "10 KM"),
        ("case", "5 M"),
        # SI/IEC prefixes
        ("prefix", "10 km"),
        ("prefix", "5 ms"),
        ("prefix", "16 KiB"),
        ("prefix", "256 MB"),
        ("prefix", "1.5 GW"),
        # Compound units & powers
        ("compound", "120 km/h"),
        ("compound", "9.81 m/s²"),
        ("compound", "5 kg/m³"),
        ("compound", "20 N·m"),
        ("compound", "100 W/m²"),
        ("compound", "-34 cm / kg"),
        ("compound", "25 square metres"),
        ("compound", "10 cubic centimetres"),
        ("compound", "20 Wh/m²"),
        ("compound", "10 m^2"),
        ("compound", "5 m squared"),
        ("compound", "3 m cubed"),
        ("compound", "9.8 m/s/s"),
        # Currency prefixes
        ("currency", "$20/h"),
        ("currency", "€5.50"),
        ("currency", "£2,000"),
        # Ambiguous candidate sets
        ("ambiguous", "2½'"),
        ("ambiguous", "7 minutes"),
        ("ambiguous", "20 kt"),
        ("ambiguous", "100 C"),
        ("ambiguous", "5 oz"),
        # Unicode spans & adjacent measurements
        ("unicode", "🚀 traveled 10 km"),
        ("unicode", "café costs €5.50"),
        ("unicode", "5.5x10-3 kg/cm³"),
        ("adjacent", "18 1/4 x 4 1/4"),
        ("adjacent", "5 kg and 10 m"),
        ("adjacent", "100 W/m² and 20 N·m"),
        # Invalid / non-matching
        ("invalid", "Area51"),
        ("invalid", "1/0 kg"),
        ("invalid", "5-2 kg"),
    ]

    cases = []
    for category, text in unit_inputs:
        qs = p.parse(text, "en_US")
        cases.append(
            {
                "category": category,
                "input": text,
                "expected": [
                    {
                        "value": q.value,
                        "uncertainty": q.uncertainty,
                        "unit": q.unit.name,
                        "entity": q.unit.entity.name,
                        "surface": q.surface,
                        "span": list(q.span) if q.span is not None else None,
                        "dimensions": q.unit.dimensions,
                        "original_dimensions": q.unit.original_dimensions,
                    }
                    for q in qs
                ],
            }
        )

    # Custom unit fixture (use add_custom_unit so units_regex cache is also invalidated)
    load.add_custom_unit(
        name="smoot",
        surfaces=["smoot"],
        entity="length",
        URI="Smoot",
        symbols=["smt"],
        dimensions=[],
    )
    custom_qs = p.parse("The bridge is 364.4 smoots and 10 smt", "en_US")
    custom_case = [
        {
            "value": q.value,
            "unit": q.unit.name,
            "entity": q.unit.entity.name,
            "surface": q.surface,
            "span": list(q.span),
        }
        for q in custom_qs
    ]
    load.remove_custom_unit("smoot")

    out_path = FIXTURES_DIR / "unit_baseline.json"
    out_path.write_text(
        json.dumps(
            {
                "metadata": {
                    "python_version": platform.python_version(),
                    "quantulum3_version": version("quantulum3"),
                    "upstream_commit": UPSTREAM_COMMIT,
                    "inflect_version": version("inflect"),
                },
                "cases": cases,
                "custom_unit_case": {
                    "input": "The bridge is 364.4 smoots and 10 smt",
                    "expected": custom_case,
                },
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"Wrote unit baseline fixture to {out_path}")


def generate_postprocess_fixtures():
    """
    Generate Stage 4 differential fixtures for build_quantity post-processing,
    false-positive filtering, ranges, uncertainties, and consecutive coordination.
    """
    md.set_backend(None)
    load.clear_caches()
    load.reset_quantities()

    stage4_inputs = [
        # Ranges & coordination
        ("range", "Between 10 and 15 kg"),
        ("range", "Between five and six kilograms"),
        ("range", "between just under 5 and 6 kg"),
        ("range", "between approx. 5 and 6 kg"),
        ("range", "The gaps between shelves were 5 and 6 cm, respectively."),
        ("range", "The in-between values 5 and 6 cm, respectively, were selected."),
        ("range", "5 to 10 metres"),
        ("range", "10 and 20 kg"),
        ("range", "10 or 20 kg"),
        ("range", "10 kg and 20 kg"),
        ("range", "10 kg and 20 metres"),
        # Uncertainties
        ("uncertainty", "5 ± 0.2 kg"),
        ("uncertainty", "5 +/- 0.2 kg"),
        # Modifiers & suffixes
        ("modifier", "absolute 273"),
        ("suffix", "5k miles"),
        ("suffix", "$3T"),
        ("currency", "($99.99)"),
        # False-positive & decade/time/identifier filters
        ("decade", "1990s"),
        ("time", "1am"),
        ("time", "5.12 pm"),
        ("time_unit", "5 minutes"),
        ("preposition", "5 in"),
        ("preposition", "5 in the box"),
        ("determiner", "5 my"),
        ("determiner", "5 my house"),
        ("time_word", "5 time"),
        ("ordinal", "1st place"),
        ("code", "42A12"),
        ("meaningless", "a second"),
        ("meaningless", "a"),
        ("meaningless", "one"),
        # Quote artifacts
        ("quote", 'She said "10" and left'),
        ("quote", 'my boat is 2" long'),
    ]

    cases = []
    for category, text in stage4_inputs:
        qs = p.parse(text, "en_US")
        cases.append(
            {
                "category": category,
                "input": text,
                "expected": [
                    {
                        "value": q.value,
                        "uncertainty": q.uncertainty,
                        "unit": q.unit.name,
                        "entity": q.unit.entity.name,
                        "surface": q.surface,
                        "span": list(q.span) if q.span is not None else None,
                    }
                    for q in qs
                ],
            }
        )

    out_path = FIXTURES_DIR / "postprocess_baseline.json"
    out_path.write_text(
        json.dumps(
            {
                "metadata": {
                    "python_version": platform.python_version(),
                    "quantulum3_version": version("quantulum3"),
                    "upstream_commit": UPSTREAM_COMMIT,
                    "inflect_version": version("inflect"),
                },
                "cases": cases,
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"Wrote postprocess baseline fixture to {out_path}")


def generate_disambiguation_fixtures():
    """
    Generate Stage 5 differential fixtures from Python quantulum3 0.11.0
    (heuristic backend=None) for end-to-end parser and disambiguation comparison.
    """
    md.set_backend(None)
    load.clear_caches()
    load.reset_quantities()

    probe_inputs = [
        ("ambig_mass", "The package weighs 20 pounds."),
        ("ambig_currency", "The ticket costs 20 pounds."),
        ("unambig_currency", "The company raised $5M."),
        ("unambig_length", "The cable is 5 m long."),
        ("ambig_angle", "Rotate the shaft by 10 degrees."),
        ("ambig_temp", "The temperature increased by 10 degrees."),
        ("unambig_time", "The race lasted 30 seconds."),
        ("unambig_charge", "The battery capacity is 20 Ah."),
        ("unambig_compound", "The average speed was 120 km/h and acceleration 9.81 m/s²."),
    ]

    cases = []
    for category, text in probe_inputs:
        qs = p.parse(text, "en_US")
        cases.append(
            {
                "category": category,
                "input": text,
                "expected_heuristic": [
                    {
                        "value": q.value,
                        "uncertainty": q.uncertainty,
                        "unit": q.unit.name,
                        "entity": q.unit.entity.name,
                        "surface": q.surface,
                        "span": list(q.span) if q.span is not None else None,
                    }
                    for q in qs
                ],
            }
        )

    out_path = FIXTURES_DIR / "disambiguation_baseline.json"
    out_path.write_text(
        json.dumps(
            {
                "metadata": {
                    "python_version": platform.python_version(),
                    "quantulum3_version": version("quantulum3"),
                    "upstream_commit": UPSTREAM_COMMIT,
                    "inflect_version": version("inflect"),
                },
                "cases": cases,
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"Wrote disambiguation baseline fixture to {out_path}")


def generate_stage6_fixtures():
    """
    Generate Stage 6 differential fixtures for spoken expansion (expand.json),
    inline_parse*, errors.json, and full Quantity field comparison.
    """
    md.set_backend(None)
    load.clear_caches()
    load.reset_quantities()

    expand_inputs = [
        "I walked 5k miles",
        "The facility produced 20e9 GW this year",
        "The distance to Munich is 1km",
        "I want 5!",
        "That's $2.45",
        "That's 2.45 yen",
        "The solar production is 20 Wh/m²",
    ]
    expand_cases = [
        {
            "input": s,
            "inline_parse": p.inline_parse(s),
            "inline_parse_and_replace": p.inline_parse_and_replace(s),
            "inline_parse_and_expand": p.inline_parse_and_expand(s),
        }
        for s in expand_inputs
    ]

    spoken_edge_inputs = [
        "5 +/- 0.5 kg",
        "-10 m",
        "0.25 kg",
        "2.5e-4 m",
        "1/4 kg",
    ]
    spoken_edges = [
        {
            "input": s,
            "spoken": [q.to_spoken() for q in p.parse(s, "en_US")],
        }
        for s in spoken_edge_inputs
    ]

    errors_inputs = ["20/2030 and", "1 '2", "$99(", "($99"]
    errors_cases = [
        {
            "input": s,
            "count": len(p.parse(s, "en_US")),
        }
        for s in errors_inputs
    ]

    full_field_inputs = [
        "120 km/h",
        "9.81 m/s²",
        "($99.99)",
        "🚀 traveled 10 km",
    ]
    full_fields = []
    for s in full_field_inputs:
        qs = p.parse(s, "en_US")
        full_fields.append(
            {
                "input": s,
                "quantities": [
                    {
                        "value": q.value,
                        "uncertainty": q.uncertainty,
                        "surface": q.surface,
                        "span": list(q.span),
                        "unit": q.unit.name,
                        "entity": q.unit.entity.name,
                        "currency_code": q.unit.currency_code,
                        "uri": q.unit.uri,
                        "dimensions": q.unit.dimensions,
                        "original_dimensions": q.unit.original_dimensions,
                    }
                    for q in qs
                ],
            }
        )

    out_path = FIXTURES_DIR / "stage6_baseline.json"
    out_path.write_text(
        json.dumps(
            {
                "metadata": {
                    "python_version": platform.python_version(),
                    "quantulum3_version": version("quantulum3"),
                    "upstream_commit": UPSTREAM_COMMIT,
                    "inflect_version": version("inflect"),
                },
                "expand_cases": expand_cases,
                "spoken_edges": spoken_edges,
                "errors_cases": errors_cases,
                "full_fields": full_fields,
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"Wrote stage6 baseline fixture to {out_path}")


if __name__ == "__main__":
    generate_en_us_plurals()
    generate_fixtures()
    generate_numeric_fixtures()
    generate_unit_fixtures()
    generate_postprocess_fixtures()
    generate_disambiguation_fixtures()
    generate_stage6_fixtures()
