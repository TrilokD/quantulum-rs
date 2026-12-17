//! Immutable, thread-safe unit and entity registries (`Send + Sync`).
//!
//! Mirrors `quantulum3.load` without global mutable state.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock};

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer};

use crate::dimension::{Dimension, DimensionKey, RationalPower, key_from_dimensions};
use crate::entity::Entity;
use crate::error::QuantulumError;
use crate::unit::Unit;

const GENERAL_ENTITIES_JSON: &str = include_str!("data/entities.json");
const GENERAL_UNITS_JSON: &str = include_str!("data/units.json");
const EN_US_ENTITIES_JSON: &str = include_str!("data/en_US_entities.json");
const EN_US_UNITS_JSON: &str = include_str!("data/en_US_units.json");
const ES_ES_UNITS_JSON: &str = include_str!("data/es_ES_units.json");
const RU_RU_UNITS_JSON: &str = include_str!("data/ru_RU_units.json");
const EN_US_PLURALS_JSON: &str = include_str!("data/en_US_plurals.json");

static EN_US_PLURAL_OVERRIDES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(EN_US_PLURALS_JSON).expect("embedded en_US_plurals.json is valid")
});

/// SI metric prefixes per BIPM SI Brochure (9th ed., 2022 CGPM Resolution 3).
///
/// Covers all 24 official SI prefixes (`quetta` `Q` 10^30 through `quecto` `q` 10^-30),
/// including the four prefixes introduced in 2022 (`ronna` `R`, `quetta` `Q`,
/// `ronto` `r`, `quecto` `q`).
pub const SI_PREFIXES: &[(&str, &str)] = &[
    ("Q", "quetta"),
    ("R", "ronna"),
    ("Y", "yotta"),
    ("Z", "zetta"),
    ("E", "exa"),
    ("P", "peta"),
    ("T", "tera"),
    ("G", "giga"),
    ("M", "mega"),
    ("k", "kilo"),
    ("h", "hecto"),
    ("da", "deca"),
    ("d", "deci"),
    ("c", "centi"),
    ("m", "milli"),
    ("µ", "micro"),
    ("n", "nano"),
    ("p", "pico"),
    ("f", "femto"),
    ("a", "atto"),
    ("z", "zepto"),
    ("y", "yocto"),
    ("r", "ronto"),
    ("q", "quecto"),
];

/// IEC binary prefixes per IEC 80000-13 (`kibi` `Ki` 2^10 through `quebi` `Qi` 2^100).
pub const BINARY_PREFIXES: &[(&str, &str)] = &[
    ("Ki", "kibi"),
    ("Mi", "mebi"),
    ("Gi", "gibi"),
    ("Ti", "tebi"),
    ("Pi", "pebi"),
    ("Ei", "exbi"),
    ("Zi", "zebi"),
    ("Yi", "yobi"),
    ("Ri", "robi"),
    ("Qi", "quebi"),
];

/// Combined SI and IEC binary metric prefixes (34 entries).
pub const METRIC_PREFIXES: &[(&str, &str)] = &[
    ("Q", "quetta"),
    ("R", "ronna"),
    ("Y", "yotta"),
    ("Z", "zetta"),
    ("E", "exa"),
    ("P", "peta"),
    ("T", "tera"),
    ("G", "giga"),
    ("M", "mega"),
    ("k", "kilo"),
    ("h", "hecto"),
    ("da", "deca"),
    ("d", "deci"),
    ("c", "centi"),
    ("m", "milli"),
    ("µ", "micro"),
    ("n", "nano"),
    ("p", "pico"),
    ("f", "femto"),
    ("a", "atto"),
    ("z", "zepto"),
    ("y", "yocto"),
    ("r", "ronto"),
    ("q", "quecto"),
    ("Ki", "kibi"),
    ("Mi", "mebi"),
    ("Gi", "gibi"),
    ("Ti", "tebi"),
    ("Pi", "pebi"),
    ("Ei", "exbi"),
    ("Zi", "zebi"),
    ("Yi", "yobi"),
    ("Ri", "robi"),
    ("Qi", "quebi"),
];

/// Expands registry prefix macros (`"all_SI"`, `"all_binary"`) and deduplicates
/// prefixes deterministically while enforcing configured resource limits.
fn expand_unit_prefixes(
    raw_prefixes: &[String],
    enforce_limit: Option<usize>,
) -> Result<Vec<String>, QuantulumError> {
    if let Some(limit) = enforce_limit {
        let pre_cap = limit.saturating_mul(2).max(128);
        if raw_prefixes.len() > pre_cap {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "prefixes per unit",
                limit,
                actual: raw_prefixes.len(),
            });
        }
    }

    let mut expanded = Vec::with_capacity(raw_prefixes.len());
    let mut seen = std::collections::HashSet::with_capacity(raw_prefixes.len());

    let mut push_unique = |p: &str| {
        if seen.insert(p.to_string()) {
            expanded.push(p.to_string());
        }
    };

    for entry in raw_prefixes {
        match entry.as_str() {
            "all_SI" => {
                for &(sym, _) in SI_PREFIXES {
                    push_unique(sym);
                }
            }
            "all_binary" => {
                for &(sym, _) in BINARY_PREFIXES {
                    push_unique(sym);
                }
            }
            other => push_unique(other),
        }
    }

    if let Some(limit) = enforce_limit {
        if expanded.len() > limit {
            return Err(QuantulumError::ResourceLimitExceeded {
                kind: "prefixes per unit",
                limit,
                actual: expanded.len(),
            });
        }
    }

    Ok(expanded)
}

#[derive(Debug, Deserialize)]
struct RawDimension {
    base: String,
    power: serde_json::Value,
}

#[derive(Debug, Default, Deserialize)]
struct RawEntityDef {
    dimensions: Option<Vec<RawDimension>>,
    #[serde(rename = "URI")]
    uri: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawUnitDef {
    surfaces: Option<Vec<String>>,
    entity: Option<String>,
    #[serde(rename = "URI")]
    uri: Option<String>,
    symbols: Option<Vec<String>>,
    dimensions: Option<Vec<RawDimension>>,
    prefixes: Option<Vec<String>>,
    currency_code: Option<String>,
}

/// Parses a JSON object preserving insertion order while rejecting duplicate keys
/// in the same object (`object_pairs_hook_defer_duplicate_keys` equivalent).
fn parse_json_object_no_dups<V>(
    json_str: &str,
    _kind: &'static str,
) -> Result<IndexMap<String, V>, QuantulumError>
where
    V: serde::de::DeserializeOwned,
{
    let mut deserializer = serde_json::Deserializer::from_str(json_str);
    struct UniqueMapVisitor<V>(std::marker::PhantomData<V>);
    impl<'de, V> serde::de::Visitor<'de> for UniqueMapVisitor<V>
    where
        V: serde::de::Deserialize<'de>,
    {
        type Value = IndexMap<String, V>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a JSON object without duplicate keys")
        }
        fn visit_map<M>(self, mut access: M) -> Result<Self::Value, M::Error>
        where
            M: serde::de::MapAccess<'de>,
        {
            let mut map = IndexMap::with_capacity(access.size_hint().unwrap_or(0));
            while let Some((k, v)) = access.next_entry::<String, V>()? {
                if map.contains_key(&k) {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate key '{k}' in JSON object"
                    )));
                }
                map.insert(k, v);
            }
            Ok(map)
        }
    }
    deserializer
        .deserialize_map(UniqueMapVisitor::<V>(std::marker::PhantomData))
        .map_err(QuantulumError::Json)
}

fn parse_raw_dimensions(
    raw: &[RawDimension],
    context: &str,
) -> Result<Vec<Dimension>, QuantulumError> {
    let mut dims = Vec::with_capacity(raw.len());
    for d in raw {
        let power = if let Some(i) = d.power.as_i64() {
            RationalPower::from_int(i)
        } else if let Some(s) = d.power.as_str() {
            RationalPower::parse_str(s).ok_or_else(|| QuantulumError::InvalidDimensionPower {
                context: context.to_string(),
                power: f64::NAN,
            })?
        } else if let Some(f) = d.power.as_f64() {
            if f.is_finite() {
                if f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
                    RationalPower::from_int(f as i64)
                } else {
                    let s = format!("{f}");
                    RationalPower::from_decimal_str(&s).ok_or_else(|| {
                        QuantulumError::InvalidDimensionPower {
                            context: context.to_string(),
                            power: f,
                        }
                    })?
                }
            } else {
                return Err(QuantulumError::InvalidDimensionPower {
                    context: context.to_string(),
                    power: f,
                });
            }
        } else {
            return Err(QuantulumError::InvalidDimensionPower {
                context: context.to_string(),
                power: f64::NAN,
            });
        };
        dims.push(Dimension::new(d.base.clone(), power));
    }
    Ok(dims)
}

/// Deterministic English pluralization for `en_US` unit surfaces.
///
/// Uses the `en_US_plurals.json` override table for irregular/idiomatic `inflect` forms
/// on built-in surfaces, and falls back to clean-room English pluralization rules
/// for custom unit surfaces.
#[must_use]
pub fn pluralize_en_us(singular: &str) -> String {
    if let Some(overridden) = EN_US_PLURAL_OVERRIDES.get(singular) {
        return overridden.clone();
    }
    if singular.is_empty() {
        return String::new();
    }
    let lower = singular.to_ascii_lowercase();
    if lower.ends_with('s')
        || lower.ends_with('x')
        || lower.ends_with('z')
        || lower.ends_with("ch")
        || lower.ends_with("sh")
    {
        format!("{singular}es")
    } else if lower.ends_with('y')
        && singular.len() >= 2
        && !matches!(
            lower.as_bytes()[lower.len() - 2],
            b'a' | b'e' | b'i' | b'o' | b'u'
        )
    {
        let stem = &singular[..singular.len() - 1];
        format!("{stem}ies")
    } else {
        format!("{singular}s")
    }
}

/// Deterministic Spanish pluralization for `es_ES` unit surfaces.
#[must_use]
pub fn pluralize_es_es(singular: &str) -> String {
    let trimmed = singular.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Compound prepositional phrases: pluralize the head noun before " por " / " de "
    for prep in [" por ", " de "] {
        if let Some((head, tail)) = trimmed.split_once(prep) {
            return format!("{}{}{}", pluralize_es_es(head), prep, tail);
        }
    }
    // Multi-word unit phrases: pluralize noun + agreeing adjective (e.g. "metro cuadrado" -> "metros cuadrados"),
    // while keeping proper nouns / invariable modifiers singular ("grado Celsius" -> "grados Celsius").
    if let Some((first, rest)) = trimmed.split_once(' ') {
        if matches!(
            rest,
            "cuadrado"
                | "cuadrada"
                | "cúbico"
                | "cubico"
                | "líquida"
                | "liquida"
                | "náutica"
                | "nautica"
                | "astronómica"
                | "astronomica"
                | "corta"
                | "métrica"
                | "metrica"
                | "mexicano"
                | "argentino"
                | "colombiano"
                | "estadounidense"
                | "japonés"
                | "japones"
                | "sexagesimal"
        ) {
            return format!("{} {}", pluralize_es_es(first), pluralize_es_es(rest));
        }
        return format!("{} {}", pluralize_es_es(first), rest);
    }
    pluralize_es_word(trimmed)
}

fn pluralize_es_word(word: &str) -> String {
    let lower = word.to_lowercase();
    // Invariant foreign/SI terms ending in s/x/z
    if matches!(
        lower.as_str(),
        "hertz" | "siemens" | "lux" | "kelvin" | "newton" | "pascal" | "bit" | "watt"
    ) {
        // Note: pascal -> pascales, newton -> newtons, bit -> bits, kelvin -> kelvins, watt -> watts
        return match lower.as_str() {
            "hertz" | "siemens" | "lux" => word.to_string(),
            "pascal" => format!("{word}es"),
            _ => format!("{word}s"),
        };
    }
    if lower.ends_with('s') {
        return format!("{word}es");
    }
    if lower.ends_with('z') {
        let stem = &word[..word.len() - 1];
        return format!("{stem}ces");
    }
    // Accented oxytones ending in -án / -én / -ín / -ón / -ún drop accent and add -es
    for (acc, plain) in [
        ("án", "anes"),
        ("én", "enes"),
        ("ín", "ines"),
        ("ón", "ones"),
        ("ún", "unes"),
        ("és", "eses"),
    ] {
        if let Some(stem) = word.strip_suffix(acc) {
            return format!("{stem}{plain}");
        }
    }
    if let Some(last) = word.chars().last() {
        if matches!(
            last.to_ascii_lowercase(),
            'a' | 'e' | 'i' | 'o' | 'u' | 'á' | 'é' | 'ó'
        ) {
            return format!("{word}s");
        }
        return format!("{word}es");
    }
    word.to_string()
}

fn capitalize_ascii(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// Default resource limits for externally supplied registry definitions.
///
/// Built-in embedded upstream datasets are trusted and exempt from input-size/count
/// caps unless custom limits are explicitly applied, while dimension graph cycle
/// detection always runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryLimits {
    /// Maximum byte length of a single custom JSON layer (default: 10 MiB).
    pub max_json_bytes: usize,
    /// Maximum total entities allowed when custom entity layers are provided (default: 10,000).
    pub max_entities: usize,
    /// Maximum total units (including prefix-expanded units) when custom unit layers are provided (default: 50,000).
    pub max_units: usize,
    /// Maximum number of dimensions per entity or unit definition (default: 32).
    pub max_dimensions_per_item: usize,
    /// Maximum number of prefixes per unit definition (default: 64).
    pub max_prefixes_per_unit: usize,
    /// Maximum dimension graph traversal depth (default: 64).
    pub max_graph_depth: usize,
}

impl Default for RegistryLimits {
    fn default() -> Self {
        Self {
            max_json_bytes: 10 * 1024 * 1024,
            max_entities: 10_000,
            max_units: 50_000,
            max_dimensions_per_item: 32,
            max_prefixes_per_unit: 64,
            max_graph_depth: 64,
        }
    }
}

/// Iterative 3-color DFS cycle and depth validator for dimension graphs.
fn validate_dimension_graph<'a, I>(
    nodes: impl Iterator<Item = (&'a str, I)>,
    kind: &'static str,
    max_depth: usize,
) -> Result<(), QuantulumError>
where
    I: IntoIterator<Item = &'a str>,
{
    let adj: IndexMap<&'a str, Vec<&'a str>> = nodes
        .map(|(name, edges)| (name, edges.into_iter().collect()))
        .collect();

    // 0 = unvisited, 1 = visiting (on stack), 2 = visited
    let mut state: HashMap<&'a str, u8> = HashMap::with_capacity(adj.len());
    let mut stack: Vec<(&'a str, usize)> = Vec::new();
    let mut path: Vec<&'a str> = Vec::new();

    for &start in adj.keys() {
        if state.get(start).copied().unwrap_or(0) != 0 {
            continue;
        }
        state.insert(start, 1);
        stack.push((start, 0));
        path.push(start);

        while let Some((node, edge_idx)) = stack.last_mut() {
            let current = *node;
            let idx = *edge_idx;
            let neighbors = &adj[current];
            if idx < neighbors.len() {
                *edge_idx += 1;
                let next = neighbors[idx];
                if !adj.contains_key(next) {
                    return Err(QuantulumError::UnknownDimensionBase {
                        context: format!("{kind} '{current}'"),
                        base: next.to_string(),
                    });
                }
                match state.get(next).copied().unwrap_or(0) {
                    1 => {
                        let cycle_start = path.iter().position(|&n| n == next).unwrap_or(0);
                        let mut cycle: Vec<String> = path[cycle_start..]
                            .iter()
                            .map(|s| (*s).to_string())
                            .collect();
                        cycle.push(next.to_string());
                        return Err(QuantulumError::CyclicDimension {
                            context: format!("{kind} '{current}'"),
                            cycle,
                        });
                    }
                    0 => {
                        if path.len() >= max_depth {
                            return Err(QuantulumError::DimensionDepthExceeded {
                                context: format!("{kind} '{next}'"),
                                max_depth,
                            });
                        }
                        state.insert(next, 1);
                        stack.push((next, 0));
                        path.push(next);
                    }
                    _ => {}
                }
            } else {
                state.insert(current, 2);
                stack.pop();
                path.pop();
            }
        }
    }

    Ok(())
}

/// Immutable, thread-safe (`Send + Sync`) entity registry.
#[derive(Debug, Clone)]
pub struct EntityRegistry {
    /// Entities indexed by canonical name (insertion order preserved).
    pub names: IndexMap<String, Arc<Entity>>,
    /// Entities indexed by canonical [`DimensionKey`], preserving deterministic sorted names.
    pub derived: HashMap<DimensionKey, Vec<Arc<Entity>>>,
}

impl EntityRegistry {
    /// Looks up an entity by exact name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Arc<Entity>> {
        self.names.get(name)
    }

    /// Looks up candidate entities matching a [`DimensionKey`] in deterministic sorted order.
    #[must_use]
    pub fn get_derived(&self, key: &[(String, RationalPower)]) -> &[Arc<Entity>] {
        self.derived.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    fn from_layers(
        layers: &[(&str, bool)],
        limits: RegistryLimits,
        enforce_custom_limits: bool,
    ) -> Result<Self, QuantulumError> {
        let mut merged: IndexMap<String, (Vec<Dimension>, Option<String>)> = IndexMap::new();

        for &(layer, is_custom) in layers {
            if is_custom && layer.len() > limits.max_json_bytes {
                return Err(QuantulumError::ResourceLimitExceeded {
                    kind: "custom entity JSON bytes",
                    limit: limits.max_json_bytes,
                    actual: layer.len(),
                });
            }
            let parsed: IndexMap<String, RawEntityDef> =
                parse_json_object_no_dups(layer, "entities")?;
            for (name, def) in parsed {
                let entry = merged
                    .entry(name.clone())
                    .or_insert_with(|| (Vec::new(), None));
                if let Some(raw_dims) = def.dimensions {
                    if is_custom && raw_dims.len() > limits.max_dimensions_per_item {
                        return Err(QuantulumError::ResourceLimitExceeded {
                            kind: "dimensions per entity",
                            limit: limits.max_dimensions_per_item,
                            actual: raw_dims.len(),
                        });
                    }
                    entry.0 = parse_raw_dimensions(&raw_dims, &format!("entity '{name}'"))?;
                }
                if let Some(uri) = def.uri {
                    entry.1 = Some(uri);
                }
                if enforce_custom_limits && merged.len() > limits.max_entities {
                    return Err(QuantulumError::ResourceLimitExceeded {
                        kind: "entities",
                        limit: limits.max_entities,
                        actual: merged.len(),
                    });
                }
            }
        }

        let mut names = IndexMap::with_capacity(merged.len());
        for (name, (dimensions, uri)) in merged {
            names.insert(name.clone(), Arc::new(Entity::new(name, dimensions, uri)));
        }

        validate_dimension_graph(
            names
                .iter()
                .map(|(k, v)| (k.as_str(), v.dimensions.iter().map(|d| d.base.as_str()))),
            "entity",
            limits.max_graph_depth,
        )?;

        // Validate dimension base references and build derived index
        let mut derived_sets: HashMap<DimensionKey, BTreeMap<String, Arc<Entity>>> = HashMap::new();
        for entity in names.values() {
            if entity.dimensions.is_empty() {
                continue;
            }
            let perms = dimension_permutations(&names, &entity.name, &entity.dimensions)?;
            for perm in perms {
                let key = key_from_dimensions(&perm);
                derived_sets
                    .entry(key)
                    .or_default()
                    .insert(entity.name.clone(), Arc::clone(entity));
            }
        }

        let derived = derived_sets
            .into_iter()
            .map(|(k, map)| (k, map.into_values().collect()))
            .collect();

        Ok(Self { names, derived })
    }
}

fn dimension_permutations(
    names: &IndexMap<String, Arc<Entity>>,
    entity_name: &str,
    derived: &[Dimension],
) -> Result<Vec<Vec<Dimension>>, QuantulumError> {
    let mut expanded_counts: BTreeMap<String, RationalPower> = BTreeMap::new();
    for item in derived {
        let base_entity =
            names
                .get(&item.base)
                .ok_or_else(|| QuantulumError::UnknownDimensionBase {
                    context: format!("entity '{entity_name}'"),
                    base: item.base.clone(),
                })?;
        if !base_entity.dimensions.is_empty() {
            for new_item in &base_entity.dimensions {
                let prod = new_item.power.checked_mul(item.power).ok_or_else(|| {
                    QuantulumError::InvalidDimensionPower {
                        context: format!("entity '{entity_name}'"),
                        power: f64::INFINITY,
                    }
                })?;
                let entry = expanded_counts
                    .entry(new_item.base.clone())
                    .or_insert(RationalPower::ZERO);
                *entry = entry.checked_add(prod).ok_or_else(|| {
                    QuantulumError::InvalidDimensionPower {
                        context: format!("entity '{entity_name}'"),
                        power: f64::INFINITY,
                    }
                })?;
            }
        } else {
            let entry = expanded_counts
                .entry(item.base.clone())
                .or_insert(RationalPower::ZERO);
            *entry = entry.checked_add(item.power).ok_or_else(|| {
                QuantulumError::InvalidDimensionPower {
                    context: format!("entity '{entity_name}'"),
                    power: f64::INFINITY,
                }
            })?;
        }
    }

    let expanded: Vec<Dimension> = expanded_counts
        .into_iter()
        .map(|(base, power)| Dimension::new(base, power))
        .collect();

    let mut original_sorted = derived.to_vec();
    original_sorted.sort_by(|a, b| a.base.cmp(&b.base));

    let mut candidates = Vec::with_capacity(2);
    candidates.push(expanded);
    if original_sorted != candidates[0] {
        candidates.push(original_sorted);
    }
    Ok(candidates)
}

/// Immutable, thread-safe (`Send + Sync`) unit registry.
#[derive(Debug, Clone)]
pub struct UnitRegistry {
    /// Language code of this registry (e.g., `"en_US"`).
    pub lang: String,
    /// Units indexed by canonical name (insertion order preserved).
    pub names: IndexMap<String, Arc<Unit>>,
    /// Exact symbol -> deterministic candidate units (sorted by unit name).
    pub symbols: HashMap<String, Vec<Arc<Unit>>>,
    /// Lowercased symbol -> deterministic candidate units (sorted by unit name).
    pub symbols_lower: HashMap<String, Vec<Arc<Unit>>>,
    /// Exact surface (including plurals) -> deterministic candidate units (sorted by unit name).
    pub surfaces: HashMap<String, Vec<Arc<Unit>>>,
    /// Lowercased surface (including plurals) -> deterministic candidate units (sorted by unit name).
    pub surfaces_lower: HashMap<String, Vec<Arc<Unit>>>,
    /// Currency prefix symbols -> deterministic candidate units (sorted by unit name).
    pub prefix_symbols: HashMap<String, Vec<Arc<Unit>>>,
    /// Canonical dimension key -> reconciled unit.
    pub derived: HashMap<DimensionKey, Arc<Unit>>,
}

impl UnitRegistry {
    /// Looks up a unit by canonical name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Arc<Unit>> {
        self.names.get(name)
    }

    /// Looks up candidate units for an exact symbol.
    #[must_use]
    pub fn lookup_symbol(&self, symbol: &str) -> &[Arc<Unit>] {
        self.symbols.get(symbol).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Looks up candidate units for a case-insensitive symbol.
    #[must_use]
    pub fn lookup_symbol_lower(&self, symbol: &str) -> &[Arc<Unit>] {
        self.symbols_lower
            .get(&symbol.to_lowercase())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Looks up candidate units for an exact surface.
    #[must_use]
    pub fn lookup_surface(&self, surface: &str) -> &[Arc<Unit>] {
        self.surfaces.get(surface).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Looks up candidate units for a case-insensitive surface.
    #[must_use]
    pub fn lookup_surface_lower(&self, surface: &str) -> &[Arc<Unit>] {
        self.surfaces_lower
            .get(&surface.to_lowercase())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Looks up candidate currency units for an exact prefix symbol.
    #[must_use]
    pub fn lookup_prefix_symbol(&self, symbol: &str) -> &[Arc<Unit>] {
        self.prefix_symbols
            .get(symbol)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Looks up a unit by canonical [`DimensionKey`].
    #[must_use]
    pub fn lookup_derived(&self, key: &[(String, RationalPower)]) -> Option<&Arc<Unit>> {
        self.derived.get(key)
    }

    fn from_layers(
        layers: &[(&str, bool)],
        entities: &EntityRegistry,
        lang: &str,
        limits: RegistryLimits,
        enforce_custom_limits: bool,
    ) -> Result<Self, QuantulumError> {
        #[derive(Default, Clone)]
        struct MergedUnit {
            surfaces: Vec<String>,
            entity: Option<String>,
            uri: Option<String>,
            symbols: Vec<String>,
            extra_symbols: Vec<String>,
            dimensions: Vec<Dimension>,
            currency_code: Option<String>,
        }

        let mut merged: IndexMap<String, MergedUnit> = IndexMap::new();

        for &(layer, is_custom) in layers {
            if is_custom && layer.len() > limits.max_json_bytes {
                return Err(QuantulumError::ResourceLimitExceeded {
                    kind: "custom unit JSON bytes",
                    limit: limits.max_json_bytes,
                    actual: layer.len(),
                });
            }
            let parsed: IndexMap<String, RawUnitDef> = parse_json_object_no_dups(layer, "units")?;
            for (name, def) in parsed {
                let expanded_prefixes = match &def.prefixes {
                    Some(raw_prefixes) => {
                        let limit = is_custom.then_some(limits.max_prefixes_per_unit);
                        Some(expand_unit_prefixes(raw_prefixes, limit)?)
                    }
                    None => None,
                };
                if is_custom {
                    if let Some(raw_dims) = &def.dimensions {
                        if raw_dims.len() > limits.max_dimensions_per_item {
                            return Err(QuantulumError::ResourceLimitExceeded {
                                kind: "dimensions per unit",
                                limit: limits.max_dimensions_per_item,
                                actual: raw_dims.len(),
                            });
                        }
                    }
                }
                let dims = match &def.dimensions {
                    Some(raw_dims) => parse_raw_dimensions(raw_dims, &format!("unit '{name}'"))?,
                    None => Vec::new(),
                };

                // Base unit update
                {
                    let entry = merged.entry(name.clone()).or_default();
                    if let Some(s) = &def.surfaces {
                        entry.surfaces = s.clone();
                    }
                    if let Some(e) = &def.entity {
                        entry.entity = Some(e.clone());
                    }
                    if let Some(u) = &def.uri {
                        entry.uri = Some(u.clone());
                    }
                    if let Some(sym) = &def.symbols {
                        entry.symbols = sym.clone();
                    }
                    if def.dimensions.is_some() {
                        entry.dimensions = dims.clone();
                    }
                    if let Some(cc) = &def.currency_code {
                        entry.currency_code = Some(cc.clone());
                    }
                }

                // Prefix expansion (upstream load.py:510-531)
                if let Some(prefixes) = &expanded_prefixes {
                    if dims.len() > 1 {
                        return Err(QuantulumError::PrefixWithMultipleDimensions { unit: name });
                    }
                    let base_entity = def.entity.as_ref().ok_or_else(|| {
                        QuantulumError::MissingRequiredField {
                            kind: "unit",
                            name: name.clone(),
                            field: "entity",
                        }
                    })?;
                    let base_uri =
                        def.uri
                            .as_ref()
                            .ok_or_else(|| QuantulumError::MissingRequiredField {
                                kind: "unit",
                                name: name.clone(),
                                field: "URI",
                            })?;
                    let base_surfaces = def.surfaces.as_deref().unwrap_or(&[]);
                    let base_symbols = def.symbols.as_deref().unwrap_or(&[]);

                    for prefix in prefixes {
                        let (_, prefix_word) = METRIC_PREFIXES
                            .iter()
                            .find(|(p, _)| p == &prefix.as_str())
                            .ok_or_else(|| QuantulumError::UnsupportedPrefix {
                                unit: name.clone(),
                                prefix: prefix.clone(),
                            })?;

                        let prefixed_name = format!("{prefix_word}{name}");
                        let uri = format!(
                            "{}{}",
                            capitalize_ascii(prefix_word),
                            base_uri.to_lowercase()
                        )
                        .replace("_(unit)", "");

                        let entry = merged.entry(prefixed_name).or_default();
                        entry.surfaces = base_surfaces
                            .iter()
                            .map(|s| format!("{prefix_word}{s}"))
                            .collect();
                        entry.entity = Some(base_entity.clone());
                        entry.uri = Some(uri);
                        entry.dimensions = Vec::new();
                        entry.symbols = base_symbols
                            .iter()
                            .map(|s| format!("{prefix}{s}"))
                            .collect();
                        entry.extra_symbols = base_surfaces
                            .iter()
                            .filter(|s| !s.contains(' '))
                            .flat_map(|s| {
                                let singular = format!("{prefix}{s}");
                                if matches!(lang, "en_US" | "en-US") {
                                    vec![singular, format!("{prefix}{}", pluralize_en_us(s))]
                                } else if matches!(lang, "es_ES" | "es-ES") {
                                    vec![singular, format!("{prefix}{}", pluralize_es_es(s))]
                                } else {
                                    vec![singular]
                                }
                            })
                            .collect();
                        if enforce_custom_limits && merged.len() > limits.max_units {
                            return Err(QuantulumError::ResourceLimitExceeded {
                                kind: "units",
                                limit: limits.max_units,
                                actual: merged.len(),
                            });
                        }
                    }
                }
                if enforce_custom_limits && merged.len() > limits.max_units {
                    return Err(QuantulumError::ResourceLimitExceeded {
                        kind: "units",
                        limit: limits.max_units,
                        actual: merged.len(),
                    });
                }
            }
        }

        // Validate dimension graph for missing bases, cycles, and depth BEFORE
        // synthesizing self-referential [{base: name, power: 1}] for primitive units.
        validate_dimension_graph(
            merged
                .iter()
                .map(|(k, m)| (k.as_str(), m.dimensions.iter().map(|d| d.base.as_str()))),
            "unit",
            limits.max_graph_depth,
        )?;

        // Stage 25.3 (GH #183): Extend case-sensitive {prefix_sym}{surface} / {prefix_sym}{plural}
        // aliases to manually defined prefixed units (e.g. kilojoule -> kjoule, megabyte -> Mbyte).
        let manual_aliases: Vec<(String, Vec<String>)> = merged
            .iter()
            .filter(|(_, m)| m.extra_symbols.is_empty())
            .filter_map(|(name, m)| {
                for &(prefix_sym, prefix_word) in METRIC_PREFIXES {
                    if let Some(base_name) = name.strip_prefix(prefix_word) {
                        if let Some(base) = merged.get(base_name) {
                            if base.entity.is_some() && base.entity == m.entity {
                                let mut aliases = Vec::new();
                                for s in &base.surfaces {
                                    if !s.contains(' ') {
                                        aliases.push(format!("{prefix_sym}{s}"));
                                        if matches!(lang, "en_US" | "en-US") {
                                            aliases.push(format!(
                                                "{prefix_sym}{}",
                                                pluralize_en_us(s)
                                            ));
                                        } else if matches!(lang, "es_ES" | "es-ES") {
                                            aliases.push(format!(
                                                "{prefix_sym}{}",
                                                pluralize_es_es(s)
                                            ));
                                        }
                                    }
                                }
                                if !aliases.is_empty() {
                                    return Some((name.clone(), aliases));
                                }
                            }
                        }
                    }
                }
                None
            })
            .collect();
        for (name, aliases) in manual_aliases {
            if let Some(m) = merged.get_mut(&name) {
                m.extra_symbols = aliases;
            }
        }

        if matches!(lang, "es_ES" | "es-ES") {
            let es_prefixed_surfaces: Vec<(String, Vec<String>, Vec<String>)> = merged
                .iter()
                .filter_map(|(name, m)| {
                    for &(prefix_sym, prefix_word) in METRIC_PREFIXES {
                        if let Some(base_name) = name.strip_prefix(prefix_word) {
                            if let Some(base) = merged.get(base_name) {
                                if base.entity.is_some() && base.entity == m.entity {
                                    let es_prefix = match prefix_word {
                                        "milli" => "mili",
                                        other => other,
                                    };
                                    let mut additions = Vec::new();
                                    let mut extra_syms = Vec::new();
                                    for s in &base.surfaces {
                                        if !s.contains(' ') {
                                            let sym_sg = format!("{prefix_sym}{s}");
                                            let sym_pl =
                                                format!("{prefix_sym}{}", pluralize_es_es(s));
                                            if !m.extra_symbols.contains(&sym_sg)
                                                && !extra_syms.contains(&sym_sg)
                                            {
                                                extra_syms.push(sym_sg);
                                            }
                                            if !m.extra_symbols.contains(&sym_pl)
                                                && !extra_syms.contains(&sym_pl)
                                            {
                                                extra_syms.push(sym_pl);
                                            }
                                        }
                                        let candidate = format!("{es_prefix}{s}");
                                        if !m.surfaces.contains(&candidate)
                                            && !additions.contains(&candidate)
                                        {
                                            additions.push(candidate);
                                        }
                                        // Spanish proparoxytone metro -> -ómetro / -ímetro (kilómetro, milímetro, etc.)
                                        if s == "metro" {
                                            let accented = match prefix_word {
                                                "kilo" => Some("kilómetro"),
                                                "hecto" => Some("hectómetro"),
                                                "deca" => Some("decámetro"),
                                                "deci" => Some("decímetro"),
                                                "centi" => Some("centímetro"),
                                                "milli" => Some("milímetro"),
                                                "micro" => Some("micrómetro"),
                                                "nano" => Some("nanómetro"),
                                                "pico" => Some("picómetro"),
                                                "femto" => Some("femtómetro"),
                                                "atto" => Some("attómetro"),
                                                _ => None,
                                            };
                                            if let Some(acc) = accented {
                                                let acc_str = acc.to_string();
                                                if !m.surfaces.contains(&acc_str)
                                                    && !additions.contains(&acc_str)
                                                {
                                                    additions.push(acc_str);
                                                }
                                            }
                                        }
                                        if es_prefix != prefix_word {
                                            let alt = format!("{prefix_word}{s}");
                                            if !m.surfaces.contains(&alt)
                                                && !additions.contains(&alt)
                                            {
                                                additions.push(alt);
                                            }
                                        }
                                    }
                                    if !additions.is_empty() || !extra_syms.is_empty() {
                                        return Some((name.clone(), additions, extra_syms));
                                    }
                                }
                            }
                        }
                    }
                    None
                })
                .collect();
            for (name, additions, extra_syms) in es_prefixed_surfaces {
                if let Some(m) = merged.get_mut(&name) {
                    m.surfaces.extend(additions);
                    m.extra_symbols.extend(extra_syms);
                }
            }
        } else if matches!(lang, "ru_RU" | "ru-RU" | "ru") {
            let ru_prefix_word = |pw: &str| -> Option<&'static str> {
                match pw {
                    "kilo" => Some("кило"),
                    "mega" => Some("мега"),
                    "giga" => Some("гига"),
                    "tera" => Some("тера"),
                    "milli" => Some("милли"),
                    "micro" => Some("микро"),
                    "nano" => Some("нано"),
                    "pico" => Some("пико"),
                    "femto" => Some("фемто"),
                    "atto" => Some("атто"),
                    "centi" => Some("санти"),
                    "deci" => Some("деци"),
                    "hecto" => Some("гекто"),
                    "deca" => Some("дека"),
                    _ => None,
                }
            };
            let ru_prefix_sym = |ps: &str| -> Option<&'static str> {
                match ps {
                    "k" => Some("к"),
                    "M" => Some("М"),
                    "G" => Some("Г"),
                    "T" => Some("Т"),
                    "m" => Some("м"),
                    "µ" => Some("мк"),
                    "n" => Some("н"),
                    "p" => Some("п"),
                    "f" => Some("ф"),
                    "a" => Some("а"),
                    "c" => Some("с"),
                    "d" => Some("д"),
                    "h" => Some("г"),
                    "da" => Some("да"),
                    _ => None,
                }
            };
            type RuPrefixedEntry = (String, Vec<String>, Vec<String>, Vec<String>);
            let ru_prefixed: Vec<RuPrefixedEntry> = merged
                .iter()
                .filter_map(|(name, m)| {
                    for &(prefix_sym, prefix_word) in METRIC_PREFIXES {
                        if let Some(base_name) = name.strip_prefix(prefix_word) {
                            if let Some(base) = merged.get(base_name) {
                                if base.entity.is_some() && base.entity == m.entity {
                                    let mut additions = Vec::new();
                                    let mut sym_adds = Vec::new();
                                    let mut extra_syms = Vec::new();
                                    if let Some(ru_pw) = ru_prefix_word(prefix_word) {
                                        for s in &base.surfaces {
                                            if !s.contains(' ') {
                                                let cand = format!("{ru_pw}{s}");
                                                if !m.surfaces.contains(&cand)
                                                    && !additions.contains(&cand)
                                                {
                                                    additions.push(cand);
                                                }
                                            }
                                        }
                                    }
                                    if let Some(ru_ps) = ru_prefix_sym(prefix_sym) {
                                        for sym in &base.symbols {
                                            // Only attach Cyrillic prefix symbols to Cyrillic base symbols
                                            if sym
                                                .chars()
                                                .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
                                            {
                                                let p_sym = format!("{ru_ps}{sym}");
                                                if !m.symbols.contains(&p_sym)
                                                    && !sym_adds.contains(&p_sym)
                                                {
                                                    sym_adds.push(p_sym);
                                                }
                                            }
                                        }
                                    }
                                    for s in &base.surfaces {
                                        if !s.contains(' ') {
                                            let sg = format!("{prefix_sym}{s}");
                                            if !m.extra_symbols.contains(&sg)
                                                && !extra_syms.contains(&sg)
                                            {
                                                extra_syms.push(sg);
                                            }
                                        }
                                    }
                                    if !additions.is_empty()
                                        || !sym_adds.is_empty()
                                        || !extra_syms.is_empty()
                                    {
                                        return Some((
                                            name.clone(),
                                            additions,
                                            sym_adds,
                                            extra_syms,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    None
                })
                .collect();
            for (name, additions, sym_adds, extra_syms) in ru_prefixed {
                if let Some(m) = merged.get_mut(&name) {
                    m.surfaces.extend(additions);
                    m.symbols.extend(sym_adds);
                    m.extra_symbols.extend(extra_syms);
                }
            }
        }

        // Validate dimensions & build Unit objects
        let unit_names_set: BTreeSet<String> = merged.keys().cloned().collect();
        let mut names: IndexMap<String, Arc<Unit>> = IndexMap::with_capacity(merged.len());
        let mut symbols_map: HashMap<String, BTreeMap<String, Arc<Unit>>> = HashMap::new();
        let mut symbols_lower_map: HashMap<String, BTreeMap<String, Arc<Unit>>> = HashMap::new();
        let mut surfaces_map: HashMap<String, BTreeMap<String, Arc<Unit>>> = HashMap::new();
        let mut surfaces_lower_map: HashMap<String, BTreeMap<String, Arc<Unit>>> = HashMap::new();
        let mut prefix_symbols_map: HashMap<String, BTreeMap<String, Arc<Unit>>> = HashMap::new();
        let mut derived: HashMap<DimensionKey, Arc<Unit>> = HashMap::new();

        let is_english = matches!(lang, "en_US" | "en-US");
        for (name, m) in merged {
            let entity_name = m
                .entity
                .ok_or_else(|| QuantulumError::MissingRequiredField {
                    kind: "unit",
                    name: name.clone(),
                    field: "entity",
                })?;
            let entity_arc =
                entities
                    .get(&entity_name)
                    .ok_or_else(|| QuantulumError::UnknownEntity {
                        unit: name.clone(),
                        entity: entity_name.clone(),
                    })?;

            // Validate dimension bases exist in unit_names_set
            for d in &m.dimensions {
                if !unit_names_set.contains(&d.base) {
                    return Err(QuantulumError::UnknownDimensionBase {
                        context: format!("unit '{name}'"),
                        base: d.base.clone(),
                    });
                }
            }

            // Upstream get_derived_units (load.py:414-425) sets empty dimensions to [{base: name, power: 1}]
            let final_dimensions = if m.dimensions.is_empty() {
                vec![Dimension::new(name.clone(), 1)]
            } else {
                m.dimensions.clone()
            };

            let unit_arc = Arc::new(Unit {
                name: name.clone(),
                entity: Arc::clone(entity_arc).as_ref().clone(),
                surfaces: m.surfaces.clone(),
                uri: m.uri,
                symbols: m.symbols.clone(),
                dimensions: final_dimensions.clone(),
                currency_code: m.currency_code,
                original_dimensions: None,
                lang: lang.to_string(),
            });

            // Derived unit indexing (preserve upstream insertion-order overwrite semantics)
            if !m.dimensions.is_empty() {
                derived.insert(key_from_dimensions(&m.dimensions), Arc::clone(&unit_arc));
            } else {
                derived.insert(Vec::new(), Arc::clone(&unit_arc));
            }
            derived.insert(
                vec![(name.clone(), RationalPower::ONE)],
                Arc::clone(&unit_arc),
            );

            for sym in &m.symbols {
                symbols_map
                    .entry(sym.clone())
                    .or_default()
                    .insert(name.clone(), Arc::clone(&unit_arc));
                let skip_lower = unit_arc.currency_code.as_deref() == Some(sym.as_str());
                if !skip_lower {
                    symbols_lower_map
                        .entry(sym.to_lowercase())
                        .or_default()
                        .insert(name.clone(), Arc::clone(&unit_arc));
                }
                if entity_name == "currency" {
                    prefix_symbols_map
                        .entry(sym.clone())
                        .or_default()
                        .insert(name.clone(), Arc::clone(&unit_arc));
                }
            }
            for sym in &m.extra_symbols {
                symbols_map
                    .entry(sym.clone())
                    .or_default()
                    .insert(name.clone(), Arc::clone(&unit_arc));
            }

            let is_spanish = matches!(lang, "es_ES" | "es-ES");
            for surf in &m.surfaces {
                surfaces_map
                    .entry(surf.clone())
                    .or_default()
                    .insert(name.clone(), Arc::clone(&unit_arc));
                surfaces_lower_map
                    .entry(surf.to_lowercase())
                    .or_default()
                    .insert(name.clone(), Arc::clone(&unit_arc));

                if is_english {
                    let plural = pluralize_en_us(surf);
                    surfaces_map
                        .entry(plural.clone())
                        .or_default()
                        .insert(name.clone(), Arc::clone(&unit_arc));
                    surfaces_lower_map
                        .entry(plural.to_lowercase())
                        .or_default()
                        .insert(name.clone(), Arc::clone(&unit_arc));
                } else if is_spanish {
                    let plural = pluralize_es_es(surf);
                    surfaces_map
                        .entry(plural.clone())
                        .or_default()
                        .insert(name.clone(), Arc::clone(&unit_arc));
                    surfaces_lower_map
                        .entry(plural.to_lowercase())
                        .or_default()
                        .insert(name.clone(), Arc::clone(&unit_arc));
                }
            }

            names.insert(name, unit_arc);
        }

        let to_vecs =
            |m: HashMap<String, BTreeMap<String, Arc<Unit>>>| -> HashMap<String, Vec<Arc<Unit>>> {
                m.into_iter()
                    .map(|(k, btree)| (k, btree.into_values().collect()))
                    .collect()
            };

        Ok(Self {
            lang: lang.to_string(),
            names,
            symbols: to_vecs(symbols_map),
            symbols_lower: to_vecs(symbols_lower_map),
            surfaces: to_vecs(surfaces_map),
            surfaces_lower: to_vecs(surfaces_lower_map),
            prefix_symbols: to_vecs(prefix_symbols_map),
            derived,
        })
    }
}

/// Combined immutable, thread-safe (`Send + Sync`) registry of entities and units.
#[derive(Debug, Clone)]
pub struct Registry {
    /// Language code (e.g., `"en_US"`).
    pub lang: String,
    /// Entity registry.
    pub entities: EntityRegistry,
    /// Unit registry.
    pub units: UnitRegistry,
}

static SHARED_EN_US_REGISTRY: LazyLock<Result<Arc<Registry>, String>> = LazyLock::new(|| {
    RegistryBuilder::new("en_US")
        .build()
        .map(Arc::new)
        .map_err(|e| e.to_string())
});

static SHARED_ES_ES_REGISTRY: LazyLock<Result<Arc<Registry>, String>> = LazyLock::new(|| {
    RegistryBuilder::new("es_ES")
        .build()
        .map(Arc::new)
        .map_err(|e| e.to_string())
});

static SHARED_RU_RU_REGISTRY: LazyLock<Result<Arc<Registry>, String>> = LazyLock::new(|| {
    RegistryBuilder::new("ru_RU")
        .build()
        .map(Arc::new)
        .map_err(|e| e.to_string())
});

impl Registry {
    /// Returns the shared, one-time-initialized default `en_US` registry.
    ///
    /// Thread-safe and lock-free after first initialization via [`LazyLock`].
    pub fn shared_en_us() -> Result<Arc<Self>, QuantulumError> {
        SHARED_EN_US_REGISTRY
            .as_ref()
            .map(Arc::clone)
            .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))
    }

    /// Returns the shared, one-time-initialized default `es_ES` registry.
    ///
    /// Thread-safe and lock-free after first initialization via [`LazyLock`].
    pub fn shared_es_es() -> Result<Arc<Self>, QuantulumError> {
        SHARED_ES_ES_REGISTRY
            .as_ref()
            .map(Arc::clone)
            .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))
    }

    /// Returns the shared, one-time-initialized default `ru_RU` registry.
    ///
    /// Thread-safe and lock-free after first initialization via [`LazyLock`].
    pub fn shared_ru_ru() -> Result<Arc<Self>, QuantulumError> {
        SHARED_RU_RU_REGISTRY
            .as_ref()
            .map(Arc::clone)
            .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))
    }

    /// Returns a cloned default `en_US` registry (backed by [`Registry::shared_en_us`]).
    pub fn default_en_us() -> Result<Self, QuantulumError> {
        Self::shared_en_us().map(|arc| (*arc).clone())
    }
}

/// Builder for isolated, immutable [`Registry`] instances (supporting custom units & entities).
#[derive(Debug, Clone)]
pub struct RegistryBuilder {
    lang: String,
    use_general_entities: bool,
    use_language_entities: bool,
    use_general_units: bool,
    use_language_units: bool,
    custom_entity_layers: Vec<String>,
    custom_unit_layers: Vec<String>,
    limits: RegistryLimits,
}

impl RegistryBuilder {
    /// Creates a new [`RegistryBuilder`] for the given language (currently `"en_US"` or `"en"`).
    #[must_use]
    pub fn new(lang: impl Into<String>) -> Self {
        Self {
            lang: lang.into(),
            use_general_entities: true,
            use_language_entities: true,
            use_general_units: true,
            use_language_units: true,
            custom_entity_layers: Vec::new(),
            custom_unit_layers: Vec::new(),
            limits: RegistryLimits::default(),
        }
    }

    /// Sets custom [`RegistryLimits`] for external layers and dimension graph validation.
    #[must_use]
    pub fn with_limits(mut self, limits: RegistryLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Configures whether to load the general `entities.json` layer (default `true`).
    #[must_use]
    pub fn use_general_entities(mut self, enabled: bool) -> Self {
        self.use_general_entities = enabled;
        self
    }

    /// Configures whether to load the language-specific `entities.json` layer (default `true`).
    #[must_use]
    pub fn use_language_entities(mut self, enabled: bool) -> Self {
        self.use_language_entities = enabled;
        self
    }

    /// Configures whether to load the general `units.json` layer (default `true`).
    #[must_use]
    pub fn use_general_units(mut self, enabled: bool) -> Self {
        self.use_general_units = enabled;
        self
    }

    /// Configures whether to load the language-specific `units.json` layer (default `true`).
    #[must_use]
    pub fn use_language_units(mut self, enabled: bool) -> Self {
        self.use_language_units = enabled;
        self
    }

    /// Appends a custom entity JSON layer.
    #[must_use]
    pub fn with_custom_entities_json(mut self, json: impl Into<String>) -> Self {
        self.custom_entity_layers.push(json.into());
        self
    }

    /// Appends a custom unit JSON layer.
    #[must_use]
    pub fn with_custom_units_json(mut self, json: impl Into<String>) -> Self {
        self.custom_unit_layers.push(json.into());
        self
    }

    /// Builds an immutable, thread-safe [`Registry`].
    pub fn build(self) -> Result<Registry, QuantulumError> {
        let normalized_lang = self.lang.replace([' ', '-'], "_").to_lowercase();
        let canonical_lang: String = match normalized_lang.as_str() {
            "en_us" | "en" => "en_US".to_string(),
            "es_es" | "es" => "es_ES".to_string(),
            "ru_ru" | "ru" => "ru_RU".to_string(),
            _ if !self.use_language_entities
                && !self.use_language_units
                && !self.lang.trim().is_empty() =>
            {
                self.lang.clone()
            }
            _ => return Err(QuantulumError::UnsupportedLanguage(self.lang)),
        };

        let has_custom_entities = !self.custom_entity_layers.is_empty();
        let mut entity_layers: Vec<(&str, bool)> = Vec::new();
        if self.use_general_entities {
            entity_layers.push((GENERAL_ENTITIES_JSON, false));
        }
        if self.use_language_entities && canonical_lang == "en_US" {
            entity_layers.push((EN_US_ENTITIES_JSON, false));
        }
        for custom in &self.custom_entity_layers {
            entity_layers.push((custom.as_str(), true));
        }
        let entities =
            EntityRegistry::from_layers(&entity_layers, self.limits, has_custom_entities)?;

        let has_custom_units = !self.custom_unit_layers.is_empty();
        let mut unit_layers: Vec<(&str, bool)> = Vec::new();
        if self.use_general_units {
            unit_layers.push((GENERAL_UNITS_JSON, false));
        }
        if self.use_language_units {
            match canonical_lang.as_str() {
                "en_US" => unit_layers.push((EN_US_UNITS_JSON, false)),
                "es_ES" => unit_layers.push((ES_ES_UNITS_JSON, false)),
                "ru_RU" => unit_layers.push((RU_RU_UNITS_JSON, false)),
                _ => {}
            }
        }
        for custom in &self.custom_unit_layers {
            unit_layers.push((custom.as_str(), true));
        }
        let units = UnitRegistry::from_layers(
            &unit_layers,
            &entities,
            &canonical_lang,
            self.limits,
            has_custom_units,
        )?;

        Ok(Registry {
            lang: canonical_lang,
            entities,
            units,
        })
    }
}
