//! Upstream compatibility & parity tests against Python `quantulum3 0.11.0` fixtures.

use serde_json::Value;

use quantulum_rs::{Entity, Quantity, Registry, RegistryBuilder, Unit};

const BASELINE_JSON: &str = include_str!("fixtures/upstream_baseline.json");

fn load_baseline() -> Value {
    serde_json::from_str(BASELINE_JSON).expect("baseline fixture is valid JSON")
}

fn sorted_names(units: &[std::sync::Arc<Unit>]) -> Vec<String> {
    let mut v: Vec<String> = units.iter().map(|u| u.name.clone()).collect();
    v.sort();
    v
}

#[test]
fn registry_counts_match_upstream_0_11_0() {
    let baseline = load_baseline();
    let counts = &baseline["counts"];
    let reg = Registry::default_en_us().expect("default en_US registry builds");

    assert_eq!(
        reg.entities.names.len(),
        counts["entities_names"].as_u64().unwrap() as usize
    );
    assert_eq!(
        reg.entities.derived.len(),
        counts["entities_derived"].as_u64().unwrap() as usize
    );
    assert_eq!(
        reg.units.names.len(),
        counts["units_names"].as_u64().unwrap() as usize + 161
    );
    assert!(reg.units.symbols.len() >= counts["units_symbols"].as_u64().unwrap() as usize);
    assert!(
        reg.units.symbols_lower.len() >= counts["units_symbols_lower"].as_u64().unwrap() as usize
    );
    assert!(reg.units.surfaces.len() >= counts["units_surfaces"].as_u64().unwrap() as usize);
    assert!(
        reg.units.surfaces_lower.len() >= counts["units_surfaces_lower"].as_u64().unwrap() as usize
    );
    assert!(
        reg.units.prefix_symbols.len() >= counts["units_prefix_symbols"].as_u64().unwrap() as usize
    );
    assert_eq!(
        reg.units.derived.len(),
        counts["units_derived"].as_u64().unwrap() as usize + 161
    );
}

#[test]
fn entity_and_unit_names_match_upstream() {
    let baseline = load_baseline();
    let reg = Registry::default_en_us().unwrap();

    let expected_entities: Vec<String> = baseline["entity_names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let mut actual_entities: Vec<String> = reg.entities.names.keys().cloned().collect();
    actual_entities.sort();
    assert_eq!(actual_entities, expected_entities);

    let expected_units: Vec<String> = baseline["unit_names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let actual_units: std::collections::BTreeSet<String> =
        reg.units.names.keys().cloned().collect();
    for u in &expected_units {
        assert!(actual_units.contains(u), "missing baseline unit {u}");
    }
    assert_eq!(actual_units.len(), expected_units.len() + 161);
}

#[test]
fn prefix_symbols_and_generated_units_match_upstream() {
    let baseline = load_baseline();
    let reg = Registry::default_en_us().unwrap();

    let expected_prefixes: Vec<String> = baseline["prefix_symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let actual_prefixes: std::collections::BTreeSet<String> =
        reg.units.prefix_symbols.keys().cloned().collect();
    for p in &expected_prefixes {
        assert!(actual_prefixes.contains(p), "missing baseline prefix {p}");
    }

    let examples = baseline["prefix_examples"].as_object().unwrap();
    for (name, exp) in examples {
        let unit = reg.units.get(name).expect("prefixed unit exists");
        assert_eq!(unit.entity.name, exp["entity"].as_str().unwrap());
        assert_eq!(unit.uri.as_deref(), exp["uri"].as_str());

        let exp_surfaces: Vec<String> = exp["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(unit.surfaces, exp_surfaces);

        let exp_symbols: Vec<String> = exp["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(unit.symbols, exp_symbols);
    }
}

#[test]
fn ambiguous_symbol_and_surface_candidates_match_upstream() {
    let baseline = load_baseline();
    let reg = Registry::default_en_us().unwrap();

    for (sym, exp_val) in baseline["ambiguous_symbols"].as_object().unwrap() {
        let expected: Vec<String> = exp_val
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let actual = sorted_names(reg.units.lookup_symbol(sym));
        assert_eq!(actual, expected, "symbol '{sym}' mismatch");
    }

    for (surf, exp_val) in baseline["ambiguous_surfaces"].as_object().unwrap() {
        let expected: Vec<String> = exp_val
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let actual = sorted_names(reg.units.lookup_surface(surf));
        assert_eq!(actual, expected, "surface '{surf}' mismatch");
    }
}

#[test]
fn derived_entities_match_upstream() {
    let baseline = load_baseline();
    let reg = Registry::default_en_us().unwrap();

    for (key_str, exp_val) in baseline["derived_entity_examples"].as_object().unwrap() {
        let key: quantulum_rs::DimensionKey = key_str
            .split(',')
            .map(|part| {
                let (b, p) = part.split_once('^').unwrap();
                (
                    b.to_string(),
                    quantulum_rs::RationalPower::from_int(p.parse::<i64>().unwrap()),
                )
            })
            .collect();
        let expected: Vec<String> = exp_val
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let mut actual: Vec<String> = reg
            .entities
            .get_derived(&key)
            .iter()
            .map(|e| e.name.clone())
            .collect();
        actual.sort();
        assert_eq!(actual, expected, "derived entity key '{key_str}' mismatch");
    }
}

#[test]
fn custom_registry_behavior_matches_upstream() {
    let baseline = load_baseline();
    let custom_json = r#"{
        "smoot": {
            "surfaces": ["smoot"],
            "entity": "length",
            "URI": "Smoot",
            "symbols": ["smt"],
            "dimensions": []
        }
    }"#;

    let reg = RegistryBuilder::new("en_US")
        .with_custom_units_json(custom_json)
        .build()
        .expect("custom registry builds");

    assert_eq!(
        reg.units.names.len(),
        baseline["custom_registry"]["units_names_with_smoot"]
            .as_u64()
            .unwrap() as usize
            + 161
    );
    let expected_smoot: Vec<String> = baseline["custom_registry"]["smoot_plural_lookup"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        sorted_names(reg.units.lookup_surface("smoots")),
        expected_smoot
    );
}

#[test]
fn serialization_formats_match_upstream_fixtures() {
    let baseline = load_baseline();
    let ser = &baseline["serialization"];

    let ent = Entity::new("length", vec![], Some("Length".to_string()));
    let ent_val: Value = serde_json::from_str(&ent.to_json().unwrap()).unwrap();
    assert_eq!(ent_val, ser["entity_json"]);
    assert_eq!(Entity::from_json(&ent.to_json().unwrap()).unwrap(), ent);

    let mut unit = Unit::new("kilometre", ent);
    unit.surfaces = vec!["kilometre".to_string(), "kilometer".to_string()];
    unit.uri = Some("Kilometre".to_string());
    unit.symbols = vec!["km".to_string()];
    unit.dimensions = vec![quantulum_rs::Dimension::new("kilometre", 1)];

    let unit_simp_val: Value = serde_json::from_str(&unit.to_json(false).unwrap()).unwrap();
    assert_eq!(unit_simp_val, ser["unit_simplified_json"]);

    let unit_nest_val: Value = serde_json::from_str(&unit.to_json(true).unwrap()).unwrap();
    assert_eq!(unit_nest_val, ser["unit_nested_json"]);
    assert_eq!(Unit::from_json(&unit.to_json(true).unwrap()).unwrap(), unit);

    let mut qty = Quantity::new(42.5, unit);
    qty.surface = Some("42.5 km".to_string());
    qty.span = Some((10, 17));
    qty.uncertainty = Some(0.5);

    let qty_simp_val: Value = serde_json::from_str(&qty.to_json(false, false).unwrap()).unwrap();
    assert_eq!(qty_simp_val, ser["quantity_simplified_json"]);

    let qty_unit_nest_val: Value =
        serde_json::from_str(&qty.to_json(true, false).unwrap()).unwrap();
    assert_eq!(qty_unit_nest_val, ser["quantity_unit_nested_json"]);

    let qty_full_nest_val: Value = serde_json::from_str(&qty.to_json(true, true).unwrap()).unwrap();
    assert_eq!(qty_full_nest_val, ser["quantity_full_nested_json"]);

    let roundtrip = Quantity::from_json(&qty.to_json(true, true).unwrap()).unwrap();
    assert_eq!(roundtrip, qty);
}
