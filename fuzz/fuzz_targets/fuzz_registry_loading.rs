#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use quantulum_rs::{RegistryBuilder, RegistryLimits};

#[derive(Arbitrary, Debug)]
struct RegInput {
    entities_json: String,
    units_json: String,
    use_general_entities: bool,
    use_general_units: bool,
}

fuzz_target!(|input: RegInput| {
    if input.entities_json.len() > 4096 || input.units_json.len() > 4096 {
        return;
    }
    let limits = RegistryLimits {
        max_json_bytes: 8192,
        max_entities: 256,
        max_units: 1024,
        max_dimensions_per_item: 16,
        max_prefixes_per_unit: 32,
        max_graph_depth: 16,
    };
    let _ = RegistryBuilder::new("en_US")
        .use_general_entities(input.use_general_entities)
        .use_language_entities(false)
        .use_general_units(input.use_general_units)
        .use_language_units(false)
        .with_custom_entities_json(&input.entities_json)
        .with_custom_units_json(&input.units_json)
        .with_limits(limits)
        .build();
});
