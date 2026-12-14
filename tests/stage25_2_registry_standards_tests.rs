//! Stage 25.2 — Registry Completeness and Standards tests.

use std::sync::Arc;

use quantulum_rs::{
    AnnotatedQuantity, BINARY_PREFIXES, METRIC_PREFIXES, QuantulumError, QuantulumParser, Registry,
    RegistryBuilder, RegistryLimits, SI_PREFIXES, parse, parse_with_metadata,
};

fn slice_chars(text: &str, span: (usize, usize)) -> String {
    text.chars().skip(span.0).take(span.1 - span.0).collect()
}

fn assert_metadata_invariants(text: &str, ann: &AnnotatedQuantity) {
    assert_eq!(
        slice_chars(text, ann.quantity.span.expect("span")),
        ann.quantity.surface.as_deref().expect("surface")
    );
    if let (Some(ns), Some(surf)) = (ann.numeric_span(), ann.numeric_surface()) {
        assert_eq!(slice_chars(text, ns), surf);
    }
    if let (Some(us), Some(raw)) = (ann.unit_span(), ann.raw_unit()) {
        assert_eq!(slice_chars(text, us), raw);
    }
}

#[test]
fn stage_25_2_hectare_area_extraction_and_dimensions() {
    for (input, exp_val, exp_raw) in [
        ("12.5 hectares", 12.5, "hectares"),
        ("12.5 ha", 12.5, "ha"),
        ("1 hectare", 1.0, "hectare"),
        ("5 ha", 5.0, "ha"),
    ] {
        let anns = parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input}");
        assert!((anns[0].quantity.value - exp_val).abs() < 1e-12);
        assert_eq!(anns[0].quantity.unit.name, "hectare");
        assert_eq!(anns[0].quantity.unit.entity.name, "area");
        assert_eq!(anns[0].quantity.unit.dimensions.len(), 1);
        assert_eq!(anns[0].quantity.unit.dimensions[0].base, "hectometre");
        assert_eq!(anns[0].quantity.unit.dimensions[0].power, 2);
        assert_eq!(anns[0].raw_unit(), Some(exp_raw));
        assert_metadata_invariants(input, &anns[0]);
    }
}

#[test]
fn stage_25_2_prefixed_unit_surfaces_and_case_sensitivity() {
    for (input, exp_val, exp_unit, exp_entity, exp_raw) in [
        (
            "15 Mlitre/day",
            15.0,
            "megalitre per day",
            "volumetric flow",
            "Mlitre/day",
        ),
        (
            "15 Mliter/day",
            15.0,
            "megalitre per day",
            "volumetric flow",
            "Mliter/day",
        ),
        ("2 megawatts", 2.0, "megawatt", "power", "megawatts"),
        (
            "15 mlitre/day",
            15.0,
            "millilitre per day",
            "volumetric flow",
            "mlitre/day",
        ),
    ] {
        let anns = parse_with_metadata(input).expect("parse");
        assert_eq!(anns.len(), 1, "input={input}");
        assert!((anns[0].quantity.value - exp_val).abs() < 1e-12);
        assert_eq!(anns[0].quantity.unit.name, exp_unit, "input={input}");
        assert_eq!(
            anns[0].quantity.unit.entity.name, exp_entity,
            "input={input}"
        );
        assert_eq!(anns[0].raw_unit(), Some(exp_raw), "input={input}");
        assert_metadata_invariants(input, &anns[0]);
    }

    // Built-in "5 kilolitres" resolves to volume ("cubic metre" / "kilolitre")
    let kl = parse_with_metadata("5 kilolitres").expect("parse");
    assert_eq!(kl.len(), 1);
    assert_eq!(kl[0].quantity.unit.entity.name, "volume");
    assert!(matches!(
        kl[0].quantity.unit.name.as_str(),
        "kilolitre" | "cubic metre"
    ));
    assert_eq!(kl[0].raw_unit(), Some("kilolitres"));
    assert_metadata_invariants("5 kilolitres", &kl[0]);

    // Strict compound delimiters mode preserves registered prefixed surfaces
    let strict = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .expect("strict");
    let qs = strict.parse("15 Mlitre/day").expect("parse");
    assert_eq!(qs.len(), 1);
    assert_eq!(qs[0].unit.name, "megalitre per day");

    // Mixed invalid case and arbitrary prose/identifiers must not match
    let bad_case = parse("15 MlItRe/day").expect("parse");
    assert_ne!(
        bad_case.first().map(|q| q.unit.name.as_str()),
        Some("megalitre per day")
    );
    assert!(parse("Min value").expect("parse").is_empty());
    assert!(parse("5 Munknown/day").expect("parse").len() == 1);
    assert_eq!(
        parse("5 Munknown/day").unwrap()[0].unit.name,
        "dimensionless"
    );
}

#[test]
fn stage_25_2_modern_si_and_iec_prefixes_and_macros() {
    assert_eq!(SI_PREFIXES.len(), 24);
    assert_eq!(BINARY_PREFIXES.len(), 10);
    assert_eq!(METRIC_PREFIXES.len(), 34);

    for expected in [
        ("R", "ronna"),
        ("Q", "quetta"),
        ("r", "ronto"),
        ("q", "quecto"),
    ] {
        assert!(SI_PREFIXES.contains(&expected));
        assert!(METRIC_PREFIXES.contains(&expected));
    }
    for expected in [("Ri", "robi"), ("Qi", "quebi")] {
        assert!(BINARY_PREFIXES.contains(&expected));
        assert!(METRIC_PREFIXES.contains(&expected));
    }

    // Built-in litre (all_SI) supports modern 2022 SI prefixes; metre preserves its explicit list
    for (input, exp_unit) in [
        ("5 Rlitre", "ronnalitre"),
        ("2 Qlitre", "quettalitre"),
        ("3 rlitre", "rontolitre"),
        ("4 qlitre", "quectolitre"),
        ("7 ronnalitres", "ronnalitre"),
        ("8 quectolitres", "quectolitre"),
    ] {
        let qs = parse(input).expect("parse");
        assert_eq!(qs.len(), 1, "input={input}");
        assert_eq!(qs[0].unit.name, exp_unit, "input={input}");
    }

    // Custom unit with all_SI + all_binary expands all 24 SI + 10 IEC prefixes
    let custom = r#"{
        "quark": {
            "entity": "mass",
            "URI": "Quark",
            "surfaces": ["quark"],
            "symbols": ["qk"],
            "prefixes": ["all_SI"]
        },
        "packet": {
            "entity": "data storage",
            "URI": "Packet",
            "surfaces": ["packet"],
            "symbols": ["pkt"],
            "prefixes": ["all_binary"]
        }
    }"#;
    let reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom)
            .build()
            .expect("custom reg"),
    );
    let parser = QuantulumParser::builder().registry(reg).build().unwrap();
    assert_eq!(parser.parse("3 Rqk").unwrap()[0].unit.name, "ronnaquark");
    assert_eq!(parser.parse("3 Qqk").unwrap()[0].unit.name, "quettaquark");
    assert_eq!(parser.parse("3 rqk").unwrap()[0].unit.name, "rontoquark");
    assert_eq!(parser.parse("3 qqk").unwrap()[0].unit.name, "quectoquark");
    assert_eq!(parser.parse("3 Ripkt").unwrap()[0].unit.name, "robipacket");
    assert_eq!(parser.parse("3 Qipkt").unwrap()[0].unit.name, "quebipacket");
}

#[test]
fn stage_25_2_iso_4217_currency_completeness_and_prose_safety() {
    let currencies = [
        ("SEK", "swedish krona"),
        ("NOK", "norwegian krone"),
        ("DKK", "danish krone"),
        ("SGD", "singapore dollar"),
        ("HKD", "hong kong dollar"),
        ("PLN", "polish zloty"),
        ("TRY", "turkish lira"),
        ("AED", "united arab emirates dirham"),
        ("SAR", "saudi riyal"),
        ("THB", "thai baht"),
        ("IDR", "indonesian rupiah"),
        ("MYR", "malaysian ringgit"),
        ("PHP", "philippine peso"),
        ("VND", "vietnamese dong"),
    ];

    for (code, exp_unit) in currencies {
        let pref = format!("{code} 250");
        let qs_p = parse_with_metadata(&pref).expect("parse");
        assert_eq!(qs_p.len(), 1, "pref={pref}");
        assert!((qs_p[0].quantity.value - 250.0).abs() < 1e-12);
        assert_eq!(qs_p[0].quantity.unit.name, exp_unit);
        assert_eq!(qs_p[0].quantity.unit.currency_code.as_deref(), Some(code));
        assert_metadata_invariants(&pref, &qs_p[0]);

        let suff = format!("250 {code}");
        let qs_s = parse_with_metadata(&suff).expect("parse");
        assert_eq!(qs_s.len(), 1, "suff={suff}");
        assert!((qs_s[0].quantity.value - 250.0).abs() < 1e-12);
        assert_eq!(qs_s[0].quantity.unit.name, exp_unit);
        assert_eq!(qs_s[0].quantity.unit.currency_code.as_deref(), Some(code));
        assert_metadata_invariants(&suff, &qs_s[0]);
    }

    // Currency symbols
    for (input, exp_unit) in [
        ("100 zł", "polish zloty"),
        ("100 ₺", "turkish lira"),
        ("100 ฿", "thai baht"),
        ("100 ₱", "philippine peso"),
    ] {
        let qs = parse(input).expect("parse");
        assert_eq!(qs.len(), 1, "input={input}");
        assert_eq!(qs[0].unit.name, exp_unit);
    }

    // Lowercase ISO codes in prose must NOT match currency units
    for prose in [
        "100 try", "100 sar", "100 nok", "100 php", "100 idr", "try 100", "usd 100",
    ] {
        let qs = parse(prose).expect("parse");
        assert!(
            qs.iter().all(|q| q.unit.entity.name != "currency"),
            "prose should not match currency: {prose} -> {qs:?}"
        );
    }

    // Ambiguous "kr" still yields currency candidates, and mAh canonical name is preserved
    let kr_qs = parse("100 kr").expect("parse");
    assert_eq!(kr_qs.len(), 1);
    assert_eq!(kr_qs[0].unit.entity.name, "currency");

    let mah = parse("5000 mAh").expect("parse");
    assert_eq!(mah.len(), 1);
    assert_eq!(mah[0].unit.name, "milliampere-hour");
}

#[test]
fn stage_25_2_registry_counts_limits_and_collisions() {
    let reg = Registry::default_en_us().expect("default registry");
    assert_eq!(reg.entities.names.len(), 74);
    assert_eq!(reg.units.names.len(), 559);
    assert_eq!(reg.units.derived.len(), 612);

    // Custom currency collision & limits still enforced deterministically
    let err = RegistryBuilder::new("en_US")
        .with_limits(RegistryLimits {
            max_units: 559,
            ..Default::default()
        })
        .with_custom_units_json(r#"{"zcoin": {"entity": "currency", "surfaces": ["zcoin"]}}"#)
        .build()
        .unwrap_err();
    assert!(matches!(
        err,
        QuantulumError::ResourceLimitExceeded { kind: "units", .. }
    ));
}
