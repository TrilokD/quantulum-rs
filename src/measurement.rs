//! Dimensional reconciliation, numeric-unit integration, and disambiguation boundary.

use std::collections::BTreeMap;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::dimension::{Dimension, RationalPower, key_from_dimensions};
use crate::entity::Entity;
use crate::error::QuantulumError;
use crate::normalize::{OffsetMap, clean_text};
use crate::numbers::{
    extract_numeric_candidates_with_offsets, extract_numeric_candidates_with_offsets_for_lang,
    extract_spellout_values_for_lang, substitute_values,
};
use crate::quantity::SourceMetadata;
use crate::registry::Registry;
use crate::unit::Unit;
use crate::unit_scanner::{ScannedUnitExpr, UnitScanner};

/// Boundary trait for contextual disambiguation (Stage 5).
pub trait Disambiguator: Send + Sync {
    /// Selects the index of the winning unit from `candidates` (`candidates.len() >= 2`).
    fn choose_unit(
        &self,
        surface: &str,
        text: &str,
        candidates: &[Arc<Unit>],
        span: Option<(usize, usize)>,
    ) -> usize;

    /// Selects the index of the winning entity from `candidates` (`candidates.len() >= 2`).
    fn choose_entity(
        &self,
        text: &str,
        candidates: &[Arc<Entity>],
        span: Option<(usize, usize)>,
    ) -> usize;

    /// Optional fast-path using pre-tokenized document words (`(char_pos, lower_word)`).
    fn choose_unit_windowed(
        &self,
        surface: &str,
        text: &str,
        candidates: &[Arc<Unit>],
        span: Option<(usize, usize)>,
        _window_words: &[&str],
    ) -> usize {
        self.choose_unit(surface, text, candidates, span)
    }

    /// Optional fast-path using pre-tokenized document words (`(char_pos, lower_word)`).
    fn choose_entity_windowed(
        &self,
        text: &str,
        candidates: &[Arc<Entity>],
        span: Option<(usize, usize)>,
        _window_words: &[&str],
    ) -> usize {
        self.choose_entity(text, candidates, span)
    }

    /// Returns the short backend identifier (e.g. `"heuristic"`, `"potion"`, `"custom"`).
    fn backend_name(&self) -> &'static str {
        "custom"
    }

    /// Optional hook returning `&HeuristicDisambiguator` for detailed opt-in diagnostics.
    fn as_heuristic(&self) -> Option<&crate::disambiguate::HeuristicDisambiguator> {
        None
    }
}

/// Structured measurement candidate produced by Stage 3 (before contextual disambiguation).
#[derive(Debug, Clone)]
pub struct MeasurementCandidate {
    /// Parsed numeric value (or range midpoint).
    pub value: f64,
    /// Optional uncertainty.
    pub uncertainty: Option<f64>,
    /// Half-open Unicode scalar (`char`) span of the numeric part in original text.
    pub numeric_span: (usize, usize),
    /// Half-open Unicode scalar (`char`) span of the unit part in original text, if any.
    pub unit_span: Option<(usize, usize)>,
    /// Complete half-open Unicode scalar (`char`) span in original text.
    pub span: (usize, usize),
    /// Original matched surface slice in original text.
    pub surface: String,
    /// Reconciled or candidate unit interpretations (preserving ambiguity).
    pub unit_candidates: Vec<Arc<Unit>>,
    /// Potential entity interpretations (preserving ambiguity).
    pub entity_candidates: Vec<Arc<Entity>>,
    /// Canonicalized dimensions (combined repeated bases, cancelled zero-powers removed).
    pub dimensions: Vec<Dimension>,
    /// Untampered compound dimensions from the scanned expression, if any.
    pub original_dimensions: Option<Vec<Dimension>>,
    /// Granular numeric and unit source metadata in original input coordinates.
    pub source_metadata: Option<SourceMetadata>,
}

fn unit_expr_start_byte(sub_text: &str, num_end_b: usize, first_part_start: usize) -> usize {
    sub_text
        .get(num_end_b..first_part_start)
        .and_then(|gap| gap.find('('))
        .map_or(first_part_start, |rel| num_end_b + rel)
}

fn compute_unit_span_only(
    sub_text: &str,
    num_end_b: usize,
    offset_map: &OffsetMap,
    scanned: &ScannedUnitExpr,
) -> Result<Option<(usize, usize)>, QuantulumError> {
    match (&scanned.prefix, scanned.parts.is_empty()) {
        (Some(p), true) => Ok(Some(
            offset_map.norm_byte_span_to_orig_char_span(p.byte_span)?,
        )),
        (None, false) => {
            let first_part_start = scanned.parts.first().unwrap().byte_span.0;
            let u_start = unit_expr_start_byte(sub_text, num_end_b, first_part_start);
            let u_end = scanned
                .end_byte
                .max(scanned.parts.last().unwrap().byte_span.1);
            Ok(Some(
                offset_map.norm_byte_span_to_orig_char_span((u_start, u_end))?,
            ))
        }
        (Some(_), false) | (None, true) => Ok(None),
    }
}

fn build_unit_source_metadata(
    text: &str,
    sub_text: &str,
    num_end_b: usize,
    offset_map: &OffsetMap,
    hit_span: (usize, usize),
    num_surface: String,
    scanned: &ScannedUnitExpr,
) -> Result<(Option<(usize, usize)>, SourceMetadata), QuantulumError> {
    let (unit_span, raw_unit, unit_spans, raw_units) =
        match (&scanned.prefix, scanned.parts.is_empty()) {
            (Some(p), true) => {
                let span = offset_map.norm_byte_span_to_orig_char_span(p.byte_span)?;
                let surf = offset_map.slice_orig(text, span)?.to_string();
                (Some(span), Some(surf), Vec::new(), Vec::new())
            }
            (None, false) => {
                let first_part_start = scanned.parts.first().unwrap().byte_span.0;
                let u_start = unit_expr_start_byte(sub_text, num_end_b, first_part_start);
                let u_end = scanned
                    .end_byte
                    .max(scanned.parts.last().unwrap().byte_span.1);
                let span = offset_map.norm_byte_span_to_orig_char_span((u_start, u_end))?;
                let surf = offset_map.slice_orig(text, span)?.to_string();
                (Some(span), Some(surf), Vec::new(), Vec::new())
            }
            (Some(p), false) => {
                let p_span = offset_map.norm_byte_span_to_orig_char_span(p.byte_span)?;
                let p_surf = offset_map.slice_orig(text, p_span)?.to_string();
                let s_start = scanned.parts.first().unwrap().byte_span.0;
                let s_end = scanned
                    .end_byte
                    .max(scanned.parts.last().unwrap().byte_span.1);
                let s_span = offset_map.norm_byte_span_to_orig_char_span((s_start, s_end))?;
                let s_surf = offset_map.slice_orig(text, s_span)?.to_string();
                // Prefix and suffix sit on opposite sides of the number -> non-contiguous.
                (None, None, vec![p_span, s_span], vec![p_surf, s_surf])
            }
            (None, true) => (None, None, Vec::new(), Vec::new()),
        };

    let meta = SourceMetadata {
        raw_unit,
        numeric_surface: Some(num_surface),
        numeric_span: Some(hit_span),
        unit_span,
        numeric_spans: Vec::new(),
        numeric_surfaces: Vec::new(),
        unit_spans,
        raw_units,
        unit_inherited: false,
        unit_synthetic: false,
    };
    Ok((unit_span, meta))
}

/// Builds a human-readable English unit name from dimensions (`name_from_dimensions`).
#[must_use]
pub fn build_unit_name(dimensions: &[Dimension]) -> String {
    let mut name = String::new();
    for dim in dimensions {
        if dim.power.is_negative() {
            name.push_str("per ");
        }
        if let Some(abs_pow) = dim.power.checked_abs() {
            match abs_pow.as_i64() {
                Some(1) => name.push_str(&dim.base),
                Some(2) => {
                    name.push_str("square ");
                    name.push_str(&dim.base);
                }
                Some(3) => {
                    name.push_str("cubic ");
                    name.push_str(&dim.base);
                }
                _ => {
                    name.push_str(&dim.base);
                    name.push_str(&format!(" to the {abs_pow}"));
                }
            }
        } else {
            name.push_str(&dim.base);
        }
        name.push(' ');
    }
    name.trim().to_string()
}

/// Combines repeated base units using checked rational addition and drops cancelled (power == 0) bases.
pub fn canonicalize_dimensions(dims: &[Dimension]) -> Result<Vec<Dimension>, QuantulumError> {
    let mut acc: IndexMap<String, RationalPower> = IndexMap::new();
    for d in dims {
        let entry = acc.entry(d.base.clone()).or_insert(RationalPower::ZERO);
        *entry = entry
            .checked_add(d.power)
            .ok_or(QuantulumError::InvalidDimensionPower {
                context: format!("dimension base '{}'", d.base),
                power: f64::INFINITY,
            })?;
    }
    Ok(acc
        .into_iter()
        .filter(|(_, p)| !p.is_zero())
        .map(|(base, power)| Dimension::new(base, power))
        .collect())
}

/// Reconciles entity candidates from unit dimensions (`get_entity_from_dimensions`).
#[must_use]
pub fn get_entity_candidates_from_dimensions(
    dimensions: &[Dimension],
    registry: &Registry,
) -> Vec<Arc<Entity>> {
    let mut by_entity: BTreeMap<String, RationalPower> = BTreeMap::new();
    for d in dimensions {
        if let Some(u) = registry.units.get(&d.base) {
            let ent_name = u.entity.name.clone();
            let entry = by_entity.entry(ent_name).or_insert(RationalPower::ZERO);
            if let Some(sum) = entry.checked_add(d.power) {
                *entry = sum;
            }
        }
    }

    let key: Vec<(String, RationalPower)> = by_entity
        .into_iter()
        .filter(|(_, p)| !p.is_zero())
        .collect();
    if key.is_empty() {
        if let Some(dimless) = registry.entities.get("dimensionless") {
            return vec![Arc::clone(dimless)];
        }
    }

    let candidates = registry.entities.get_derived(&key);
    if candidates.len() > 1 {
        // Upstream parser.py:296-305: prefer declared entity matching key directly
        let declared: Vec<Arc<Entity>> = candidates
            .iter()
            .filter(|e| {
                let mut e_dims = e.dimensions.clone();
                e_dims.sort_by(|a, b| a.base.cmp(&b.base));
                key_from_dimensions(&e_dims) == key
            })
            .cloned()
            .collect();
        if declared.len() == 1 {
            return declared;
        }
    }

    if candidates.len() == 1 && candidates[0].name == "radiation absorbed dose" {
        let unknown_dims: Vec<Dimension> = key
            .iter()
            .map(|(base, power)| Dimension::new(base.clone(), *power))
            .collect();
        return vec![
            Arc::new(Entity::new("unknown", unknown_dims, None)),
            Arc::clone(&candidates[0]),
        ];
    }

    if !candidates.is_empty() {
        return candidates.to_vec();
    }

    // A3: One-step entity dimension expansion & cancellation (e.g. power * time = (energy * time^-1) * time -> energy)
    let mut expanded: BTreeMap<String, RationalPower> = BTreeMap::new();
    let mut did_expand = false;
    for (ent_name, pow) in &key {
        if let Some(ent) = registry.entities.get(ent_name) {
            if !ent.dimensions.is_empty() {
                did_expand = true;
                for sub in &ent.dimensions {
                    let e = expanded
                        .entry(sub.base.clone())
                        .or_insert(RationalPower::ZERO);
                    if let Some(prod) = sub.power.checked_mul(*pow) {
                        if let Some(sum) = e.checked_add(prod) {
                            *e = sum;
                        }
                    }
                }
                continue;
            }
        }
        let e = expanded
            .entry(ent_name.clone())
            .or_insert(RationalPower::ZERO);
        if let Some(sum) = e.checked_add(*pow) {
            *e = sum;
        }
    }

    if did_expand {
        let exp_key: Vec<(String, RationalPower)> =
            expanded.into_iter().filter(|(_, p)| !p.is_zero()).collect();
        if exp_key.len() == 1 && exp_key[0].1 == 1 {
            if let Some(single) = registry.entities.get(&exp_key[0].0) {
                return vec![Arc::clone(single)];
            }
        }
        let exp_cands = registry.entities.get_derived(&exp_key);
        if !exp_cands.is_empty() {
            return exp_cands.to_vec();
        }
    }

    let unknown_dims: Vec<Dimension> = key
        .into_iter()
        .map(|(base, power)| Dimension::new(base, power))
        .collect();
    vec![Arc::new(Entity::new("unknown", unknown_dims, None))]
}

/// Result of reconciling compound dimensions against a [`Registry`].
#[derive(Debug, Clone)]
pub struct ReconciledUnit {
    /// Reconciled unit candidates.
    pub units: Vec<Arc<Unit>>,
    /// Reconciled entity candidates.
    pub entities: Vec<Arc<Entity>>,
    /// Canonicalized dimensions.
    pub dimensions: Vec<Dimension>,
}

/// Reconciles a compound [`Dimension`] list against the [`Registry`] (`get_unit_from_dimensions`).
pub fn reconcile_unit_from_dimensions(
    original_dimensions: &[Dimension],
    registry: &Registry,
) -> Result<ReconciledUnit, QuantulumError> {
    let canonical = canonicalize_dimensions(original_dimensions)?;
    if canonical.is_empty() {
        let dimless = registry
            .units
            .get("dimensionless")
            .cloned()
            .unwrap_or_else(|| {
                Arc::new(Unit::new(
                    "dimensionless",
                    Entity::new("dimensionless", vec![], None),
                ))
            });
        let ent = vec![Arc::new(dimless.entity.clone())];
        return Ok(ReconciledUnit {
            units: vec![dimless],
            entities: ent,
            dimensions: canonical,
        });
    }

    // Check derived unit registry first with original key, then canonical key
    let orig_key = key_from_dimensions(original_dimensions);
    let canon_key = key_from_dimensions(&canonical);
    if let Some(existing) = registry
        .units
        .lookup_derived(&orig_key)
        .or_else(|| registry.units.lookup_derived(&canon_key))
        .filter(|u| !(u.entity.name == "volumetric flow" && u.name.starts_with("standard ")))
    {
        let mut u = (**existing).clone();
        u.original_dimensions = Some(original_dimensions.to_vec());
        let ent = Arc::new(u.entity.clone());
        return Ok(ReconciledUnit {
            units: vec![Arc::new(u)],
            entities: vec![ent],
            dimensions: canonical,
        });
    }

    // Construct derived unit preserving surface dimensions
    let entity_candidates = get_entity_candidates_from_dimensions(&canonical, registry);
    let primary_entity = (*entity_candidates[0]).clone();
    let name = build_unit_name(original_dimensions);
    let mut unit = Unit::new(name, primary_entity);
    unit.dimensions = original_dimensions.to_vec();
    unit.original_dimensions = Some(original_dimensions.to_vec());
    unit.lang = registry.lang.clone();

    Ok(ReconciledUnit {
        units: vec![Arc::new(unit)],
        entities: entity_candidates,
        dimensions: canonical,
    })
}

/// Extracts [`MeasurementCandidate`]s from `text` using `registry` without contextual
/// disambiguation (preserving all ambiguous unit and entity candidates).
pub fn extract_measurements(
    text: &str,
    registry: &Registry,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    let scanner = UnitScanner::from_registry(&registry.units);
    extract_measurements_with_scanner(text, registry, &scanner)
}

/// Extracts [`MeasurementCandidate`]s using a prebuilt [`UnitScanner`].
pub fn extract_measurements_with_scanner(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    extract_measurements_with_scanner_and_options(text, registry, scanner, false, false)
}

/// Extracts [`MeasurementCandidate`]s using a prebuilt [`UnitScanner`], optionally populating
/// granular [`SourceMetadata`] and/or enforcing `strict_compound_delimiters`.
pub(crate) fn extract_measurements_with_scanner_and_options(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    collect_metadata: bool,
    strict_compound_delimiters: bool,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    extract_measurements_with_scanner_and_full_options(
        text,
        registry,
        scanner,
        collect_metadata,
        strict_compound_delimiters,
        false,
    )
}

/// Extracts [`MeasurementCandidate`]s using a prebuilt [`UnitScanner`] with full options.
pub(crate) fn extract_measurements_with_scanner_and_full_options(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    collect_metadata: bool,
    strict_compound_delimiters: bool,
    aggregate_compounds: bool,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    extract_measurements_with_scanner_and_lang(
        text,
        registry,
        scanner,
        collect_metadata,
        strict_compound_delimiters,
        aggregate_compounds,
        "en_US",
    )
}

pub(crate) fn extract_measurements_with_scanner_and_lang(
    text: &str,
    registry: &Registry,
    scanner: &UnitScanner,
    collect_metadata: bool,
    strict_compound_delimiters: bool,
    aggregate_compounds: bool,
    lang: &str,
) -> Result<Vec<MeasurementCandidate>, QuantulumError> {
    let (cleaned, clean_map) = clean_text(text);
    let spellouts = extract_spellout_values_for_lang(&cleaned, lang);
    let (sub_text, offset_map) = substitute_values(&cleaned, &clean_map, &spellouts);
    let mut numeric_hits =
        extract_numeric_candidates_with_offsets_for_lang(&sub_text, text, &offset_map, lang);

    let mut results = Vec::new();
    let mut consumed_until_char = 0usize;
    let mut hit_idx = 0usize;

    while hit_idx < numeric_hits.len() {
        let hit = numeric_hits[hit_idx].clone();
        hit_idx += 1;
        // Prevent unit exponents (e.g. `2` in `5 m^2`) from emitting separate quantities
        if hit.candidate.span.0 < consumed_until_char {
            continue;
        }

        let mut scanned = scanner.scan_after_number_with_full_options(
            &sub_text,
            hit.sub_byte_span.0,
            hit.sub_byte_span.1,
            &registry.units,
            strict_compound_delimiters,
            aggregate_compounds,
        );
        if let Some(p) = &scanned.prefix {
            let prefix_orig = offset_map.norm_byte_span_to_orig_char_span(p.byte_span)?;
            if prefix_orig.0 < consumed_until_char {
                scanned.prefix = None;
                scanned.start_byte = hit.sub_byte_span.0;
            }
        }

        if scanned.prefix.is_none() && scanned.parts.is_empty() {
            let dimless = registry
                .units
                .get("dimensionless")
                .cloned()
                .unwrap_or_else(|| {
                    Arc::new(Unit::new(
                        "dimensionless",
                        Entity::new("dimensionless", vec![], None),
                    ))
                });
            let ent = Arc::new(dimless.entity.clone());
            let dims = dimless.dimensions.clone();
            let num_surface = hit.candidate.surface;
            let meta = if collect_metadata {
                Some(SourceMetadata {
                    raw_unit: None,
                    numeric_surface: Some(num_surface.clone()),
                    numeric_span: Some(hit.candidate.span),
                    unit_span: None,
                    numeric_spans: Vec::new(),
                    numeric_surfaces: Vec::new(),
                    unit_spans: Vec::new(),
                    raw_units: Vec::new(),
                    unit_inherited: false,
                    unit_synthetic: false,
                })
            } else {
                None
            };
            results.push(MeasurementCandidate {
                value: hit.candidate.value,
                uncertainty: hit.candidate.uncertainty,
                numeric_span: hit.candidate.span,
                unit_span: None,
                span: hit.candidate.span,
                surface: num_surface,
                unit_candidates: vec![dimless],
                entity_candidates: vec![ent],
                dimensions: dims,
                original_dimensions: None,
                source_metadata: meta,
            });
            consumed_until_char = hit.candidate.span.1;
            continue;
        }

        // Extend over trailing spaces in normalized text to recover genitives (e.g. "six weeks'")
        // that clean_text replaced with "  ", then trim trailing ' ' / '-' from original surface.
        let mut ext_end_byte = scanned.end_byte;
        while ext_end_byte < sub_text.len() && sub_text.as_bytes()[ext_end_byte] == b' ' {
            ext_end_byte += 1;
        }
        let mut full_orig_span =
            offset_map.norm_byte_span_to_orig_char_span((scanned.start_byte, ext_end_byte))?;
        let mut surface = offset_map.slice_orig(text, full_orig_span)?.to_string();
        while surface.ends_with([' ', '-']) {
            surface.pop();
            full_orig_span.1 = full_orig_span.1.saturating_sub(1);
        }
        while surface.starts_with(' ') {
            surface.remove(0);
            full_orig_span.0 += 1;
        }

        // Collect all unit parts (prefix + trailing parts)
        let mut all_parts = Vec::new();
        if let Some(p) = &scanned.prefix {
            all_parts.push(p);
        }
        for p in &scanned.parts {
            all_parts.push(p);
        }

        let (unit_span_opt, source_meta) = if collect_metadata {
            let (us, sm) = build_unit_source_metadata(
                text,
                &sub_text,
                hit.sub_byte_span.1,
                &offset_map,
                hit.candidate.span,
                hit.candidate.surface,
                &scanned,
            )?;
            (us, Some(sm))
        } else {
            (
                compute_unit_span_only(&sub_text, hit.sub_byte_span.1, &offset_map, &scanned)?,
                None,
            )
        };

        // If every part is unambiguous (len == 1), reconcile directly.
        // If any part is ambiguous (len > 1), preserve all candidate Units!
        let has_ambiguous_part = all_parts.iter().any(|p| p.candidates.len() > 1);
        if !has_ambiguous_part && all_parts.len() == 1 {
            let part = all_parts[0];
            let base_unit = &part.candidates[0];
            let orig_dims = vec![Dimension::with_surface(
                base_unit.name.clone(),
                part.power,
                part.unit_surface.clone(),
            )];
            let rec = reconcile_unit_from_dimensions(&orig_dims, registry)?;
            results.push(MeasurementCandidate {
                value: hit.candidate.value,
                uncertainty: hit.candidate.uncertainty,
                numeric_span: hit.candidate.span,
                unit_span: unit_span_opt,
                span: full_orig_span,
                surface,
                unit_candidates: rec.units,
                entity_candidates: rec.entities,
                dimensions: rec.dimensions,
                original_dimensions: Some(orig_dims),
                source_metadata: source_meta.clone(),
            });
        } else if !has_ambiguous_part {
            let orig_dims: Vec<Dimension> = all_parts
                .iter()
                .map(|p| {
                    Dimension::with_surface(
                        p.candidates[0].name.clone(),
                        p.power,
                        p.unit_surface.clone(),
                    )
                })
                .collect();
            let rec = reconcile_unit_from_dimensions(&orig_dims, registry)?;
            results.push(MeasurementCandidate {
                value: hit.candidate.value,
                uncertainty: hit.candidate.uncertainty,
                numeric_span: hit.candidate.span,
                unit_span: unit_span_opt,
                span: full_orig_span,
                surface,
                unit_candidates: rec.units,
                entity_candidates: rec.entities,
                dimensions: rec.dimensions,
                original_dimensions: Some(orig_dims),
                source_metadata: source_meta.clone(),
            });
        } else if all_parts.len() == 1 {
            // Single ambiguous unit token: preserve all candidate Units & Entities
            let part = all_parts[0];
            let entities: Vec<Arc<Entity>> = part
                .candidates
                .iter()
                .map(|u| Arc::new(u.entity.clone()))
                .collect();
            let orig_dims = vec![Dimension::with_surface(
                part.unit_surface.clone(),
                part.power,
                part.unit_surface.clone(),
            )];
            results.push(MeasurementCandidate {
                value: hit.candidate.value,
                uncertainty: hit.candidate.uncertainty,
                numeric_span: hit.candidate.span,
                unit_span: unit_span_opt,
                span: full_orig_span,
                surface,
                unit_candidates: part.candidates.clone(),
                entity_candidates: entities,
                dimensions: orig_dims.clone(),
                original_dimensions: Some(orig_dims),
                source_metadata: source_meta.clone(),
            });
        } else {
            // Compound expression with >= 1 ambiguous part: preserve cartesian/candidate units
            // using the first-order deterministic combinations (capped for safety)
            let mut combos: Vec<Vec<Dimension>> = vec![Vec::new()];
            for p in &all_parts {
                let mut next = Vec::new();
                for prefix_dims in &combos {
                    for cand in &p.candidates {
                        if next.len() >= 32 {
                            break;
                        }
                        let mut d = prefix_dims.clone();
                        d.push(Dimension::with_surface(
                            cand.name.clone(),
                            p.power,
                            p.unit_surface.clone(),
                        ));
                        next.push(d);
                    }
                }
                combos = next;
            }

            let mut all_units = Vec::new();
            let mut all_entities = Vec::new();
            for combo in &combos {
                let rec = reconcile_unit_from_dimensions(combo, registry)?;
                all_units.extend(rec.units);
                all_entities.extend(rec.entities);
            }
            let first_orig = combos.into_iter().next().unwrap_or_default();
            let canonical = canonicalize_dimensions(&first_orig)?;

            results.push(MeasurementCandidate {
                value: hit.candidate.value,
                uncertainty: hit.candidate.uncertainty,
                numeric_span: hit.candidate.span,
                unit_span: unit_span_opt,
                span: full_orig_span,
                surface,
                unit_candidates: all_units,
                entity_candidates: all_entities,
                dimensions: canonical,
                original_dimensions: Some(first_orig),
                source_metadata: source_meta.clone(),
            });
        }

        consumed_until_char = full_orig_span.1;

        // Issue #126: if a measurement with a unit is immediately followed by '-' + digits (e.g. "2in-100in"),
        // `extract_numeric_candidates_with_offsets` skipped "-100" due to alphanumeric lookbehind ('n').
        // Extract the right-hand numeric candidate starting right after '-' so range reconciliation can merge them.
        if sub_text.as_bytes().get(ext_end_byte) == Some(&b'-') {
            let after_dash_b = ext_end_byte + 1;
            if after_dash_b < sub_text.len() && sub_text.as_bytes()[after_dash_b].is_ascii_digit() {
                let sub_hits = extract_numeric_candidates_with_offsets(
                    &sub_text[after_dash_b..],
                    &sub_text[after_dash_b..],
                    &crate::normalize::OffsetMap::identity(&sub_text[after_dash_b..]),
                );
                if let Some(mut rhs) = sub_hits.into_iter().next() {
                    if rhs.sub_byte_span.0 == 0 {
                        let abs_sub_span = (
                            after_dash_b + rhs.sub_byte_span.0,
                            after_dash_b + rhs.sub_byte_span.1,
                        );
                        let orig_span =
                            offset_map.norm_byte_span_to_orig_char_span(abs_sub_span)?;
                        rhs.sub_byte_span = abs_sub_span;
                        rhs.candidate.span = orig_span;
                        rhs.candidate.surface = offset_map.slice_orig(text, orig_span)?.to_string();
                        if numeric_hits
                            .get(hit_idx)
                            .is_none_or(|n| n.sub_byte_span.0 > abs_sub_span.1)
                        {
                            numeric_hits.splice(hit_idx..hit_idx, [rhs]);
                        }
                    }
                }
            }
        }

        // Stage 26.1 (GH #134 / PR #280): In compact compound syntax (e.g. "6ft2in", "6'2\""),
        // extract the immediately following numeric candidate when `aggregate_compounds` is enabled.
        if aggregate_compounds
            && !scanned.parts.is_empty()
            && scanned.end_byte < sub_text.len()
            && sub_text.as_bytes()[scanned.end_byte].is_ascii_digit()
        {
            let tail = &sub_text[scanned.end_byte..];
            let sub_hits = extract_numeric_candidates_with_offsets(
                tail,
                tail,
                &crate::normalize::OffsetMap::identity(tail),
            );
            if let Some(mut rhs) = sub_hits.into_iter().next() {
                if rhs.sub_byte_span.0 == 0 {
                    let abs_sub_span = (
                        scanned.end_byte + rhs.sub_byte_span.0,
                        scanned.end_byte + rhs.sub_byte_span.1,
                    );
                    let orig_span = offset_map.norm_byte_span_to_orig_char_span(abs_sub_span)?;
                    rhs.sub_byte_span = abs_sub_span;
                    rhs.candidate.span = orig_span;
                    rhs.candidate.surface = offset_map.slice_orig(text, orig_span)?.to_string();
                    if numeric_hits
                        .get(hit_idx)
                        .is_none_or(|n| n.sub_byte_span.0 > abs_sub_span.0)
                    {
                        numeric_hits.splice(hit_idx..hit_idx, [rhs]);
                    }
                }
            }
        }
    }

    Ok(results)
}
