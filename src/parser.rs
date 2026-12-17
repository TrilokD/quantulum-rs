//! End-to-end native Rust parser (`QuantulumParser` and `parse()`).

use std::sync::{Arc, LazyLock};

use crate::convert::{ConversionError, UnitConverter};
use crate::disambiguate::{
    ContextDataset, DisambiguationCandidateScore, DisambiguationDiagnostic, DocumentTokens,
    HeuristicDisambiguator, UnitPreferences,
};
use crate::error::QuantulumError;
use crate::lang::{LanguagePack, LocaleFormat, normalize_locale_numbers, validate_language_id};
use crate::measurement::{Disambiguator, reconcile_unit_from_dimensions};
use crate::normalize::OffsetMap;
use crate::postprocess::{CommonWords, parse_candidates_with_full_options_and_lang};
use crate::quantity::{AnnotatedQuantity, Quantity};
use crate::registry::Registry;
use crate::structured::{
    StructuredExtraction, extract_bare_units_for_lang, extract_counted_entities_for_lang,
    extract_equivalent_ranges_for_lang, extract_geometric_dimensions_for_lang,
    extract_preceding_units_for_lang, extract_vague_quantities_for_lang,
};
use crate::unit::Unit;
use crate::unit_scanner::UnitScanner;

static DEFAULT_PARSER: LazyLock<Result<QuantulumParser, String>> =
    LazyLock::new(|| QuantulumParser::new().map_err(|e| e.to_string()));

static DEFAULT_ES_PARSER: LazyLock<Result<QuantulumParser, String>> =
    LazyLock::new(|| QuantulumParser::with_language("es_ES").map_err(|e| e.to_string()));

static DEFAULT_RU_PARSER: LazyLock<Result<QuantulumParser, String>> =
    LazyLock::new(|| QuantulumParser::with_language("ru_RU").map_err(|e| e.to_string()));

fn default_parser_for_language(lang: &str) -> Result<&'static QuantulumParser, QuantulumError> {
    match validate_language_id(lang)? {
        "en_US" => DEFAULT_PARSER
            .as_ref()
            .map_err(|msg| QuantulumError::RegistryInit(msg.clone())),
        "es_ES" => DEFAULT_ES_PARSER
            .as_ref()
            .map_err(|msg| QuantulumError::RegistryInit(msg.clone())),
        "ru_RU" => DEFAULT_RU_PARSER
            .as_ref()
            .map_err(|msg| QuantulumError::RegistryInit(msg.clone())),
        other => Err(QuantulumError::UnsupportedLanguage(other.to_string())),
    }
}

/// Extracts [`Quantity`] objects from text using an explicit production-supported language
/// (`"en_US"` or `"es_ES"`) and the shared default parser for that language.
pub fn parse_with_language(text: &str, lang: &str) -> Result<Vec<Quantity>, QuantulumError> {
    default_parser_for_language(lang)?.parse(text)
}

/// Extracts [`AnnotatedQuantity`] objects from text using an explicit production-supported
/// language (`"en_US"` or `"es_ES"`).
pub fn parse_with_metadata_for_language(
    text: &str,
    lang: &str,
) -> Result<Vec<AnnotatedQuantity>, QuantulumError> {
    default_parser_for_language(lang)?.parse_with_metadata(text)
}

/// Extracts [`StructuredExtraction`] from text using an explicit production-supported
/// language (`"en_US"` or `"es_ES"`).
pub fn parse_structured_for_language(
    text: &str,
    lang: &str,
) -> Result<StructuredExtraction, QuantulumError> {
    default_parser_for_language(lang)?.parse_structured(text)
}

/// Extracts [`Quantity`] objects with [`DisambiguationDiagnostic`]s for a supported language.
pub fn parse_with_diagnostics_for_language(
    text: &str,
    lang: &str,
) -> Result<(Vec<Quantity>, Vec<DisambiguationDiagnostic>), QuantulumError> {
    default_parser_for_language(lang)?.parse_with_diagnostics(text)
}

/// Extracts [`Quantity`] objects from English (`en_US`) text using the shared
/// default registry and deterministic [`HeuristicDisambiguator`].
///
/// # Example
/// ```
/// let quantities = quantulum_rs::parse("The cable is 12.5 km long.").unwrap();
/// assert_eq!(quantities.len(), 1);
/// assert_eq!(quantities[0].value, 12.5);
/// assert_eq!(quantities[0].unit.name, "kilometre");
/// assert_eq!(quantities[0].span, Some((13, 20)));
/// ```
pub fn parse(text: &str) -> Result<Vec<Quantity>, QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))?;
    parser.parse(text)
}

/// Extracts [`AnnotatedQuantity`] objects (including granular [`crate::SourceMetadata`])
/// from English (`en_US`) text in a single pass using the shared default registry.
pub fn parse_with_metadata(text: &str) -> Result<Vec<AnnotatedQuantity>, QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|e| QuantulumError::RegistryInit(e.clone()))?;
    parser.parse_with_metadata(text)
}

/// Extracts structured measurements (ordinary quantities plus interleaved
/// equivalent-unit ranges, vague lexical expressions, and multi-axis geometric
/// dimensions) from English (`en_US`) text using the shared default registry.
pub fn parse_structured(text: &str) -> Result<StructuredExtraction, QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|e| QuantulumError::RegistryInit(e.clone()))?;
    parser.parse_structured(text)
}

/// Parses `text` and returns both resolved [`Quantity`] values and opt-in
/// [`DisambiguationDiagnostic`] traces using the shared default registry.
pub fn parse_with_diagnostics(
    text: &str,
) -> Result<(Vec<Quantity>, Vec<DisambiguationDiagnostic>), QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|e| QuantulumError::RegistryInit(e.clone()))?;
    parser.parse_with_diagnostics(text)
}

/// Parses `text` and inserts `{<spoken>}` annotations after each quantity span,
/// matching `quantulum3.parser.inline_parse`.
pub fn inline_parse(text: &str) -> Result<String, QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))?;
    parser.inline_parse(text)
}

/// Parses `text` and replaces each quantity span with its spoken representation,
/// matching `quantulum3.parser.inline_parse_and_replace`.
pub fn inline_parse_and_replace(text: &str) -> Result<String, QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))?;
    parser.inline_parse_and_replace(text)
}

/// Parses `text` and replaces each quantity span with its spoken representation,
/// matching `quantulum3.parser.inline_parse_and_expand`.
pub fn inline_parse_and_expand(text: &str) -> Result<String, QuantulumError> {
    let parser = DEFAULT_PARSER
        .as_ref()
        .map_err(|msg| QuantulumError::RegistryInit(msg.clone()))?;
    parser.inline_parse_and_expand(text)
}

/// Configurable, immutable, thread-safe (`Send + Sync`) end-to-end quantity parser.
pub struct QuantulumParser {
    registry: Arc<Registry>,
    scanner: Arc<UnitScanner>,
    language: Arc<LanguagePack>,
    locale: LocaleFormat,
    common_words: CommonWords,
    disambiguator: Arc<dyn Disambiguator>,
    strict_compound_delimiters: bool,
    aggregate_compounds: bool,
    unit_preferences: Option<Arc<UnitPreferences>>,
}

impl std::fmt::Debug for QuantulumParser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuantulumParser")
            .field("lang", &self.language.id)
            .field("locale", &self.locale)
            .field("units", &self.registry.units.names.len())
            .finish()
    }
}

impl QuantulumParser {
    /// Creates a [`QuantulumParser`] using the shared default `en_US` registry
    /// and default [`HeuristicDisambiguator`].
    pub fn new() -> Result<Self, QuantulumError> {
        let registry = Registry::shared_en_us()?;
        Ok(Self::from_registry(registry))
    }

    /// Creates a [`QuantulumParser`] for an explicit production-supported language
    /// identifier (`"en_US"`, `"es_ES"`, or `"ru_RU"`). Returns `Err(QuantulumError::UnsupportedLanguage)`
    /// for unsupported languages rather than silently falling back to English.
    pub fn with_language(lang: &str) -> Result<Self, QuantulumError> {
        let language = LanguagePack::for_language(lang)?;
        let registry = if language.id == "es_ES" {
            Registry::shared_es_es()?
        } else if language.id == "ru_RU" {
            Registry::shared_ru_ru()?
        } else {
            Registry::shared_en_us()?
        };
        let scanner = Arc::new(UnitScanner::from_registry_with_language(
            &registry.units,
            &language.id,
        ));
        let locale = language.default_locale;
        Ok(Self {
            registry,
            scanner,
            language: Arc::clone(&language),
            locale,
            common_words: CommonWords::empty(),
            disambiguator: Arc::new(HeuristicDisambiguator::for_language(&language.id)),
            strict_compound_delimiters: false,
            aggregate_compounds: false,
            unit_preferences: None,
        })
    }

    /// Creates a [`QuantulumParser`] from an isolated custom [`Registry`].
    #[must_use]
    pub fn from_registry(registry: Arc<Registry>) -> Self {
        let scanner = Arc::new(UnitScanner::from_registry(&registry.units));
        let language = LanguagePack::en_us();
        let locale = language.default_locale;
        Self {
            registry,
            scanner,
            language,
            locale,
            common_words: CommonWords::empty(),
            disambiguator: Arc::new(HeuristicDisambiguator::new()),
            strict_compound_delimiters: false,
            aggregate_compounds: false,
            unit_preferences: None,
        }
    }

    /// Returns the active canonical language identifier (e.g. `"en_US"`).
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language.id
    }

    /// Returns the active [`LanguagePack`].
    #[must_use]
    pub fn language_pack(&self) -> &Arc<LanguagePack> {
        &self.language
    }

    /// Returns the active [`LocaleFormat`].
    #[must_use]
    pub fn locale_format(&self) -> LocaleFormat {
        self.locale
    }

    /// Returns whether strict compound-unit delimiter mode is enabled (`GH #175`).
    #[must_use]
    pub fn strict_compound_delimiters(&self) -> bool {
        self.strict_compound_delimiters
    }

    /// Returns whether opt-in compound measurement aggregation is enabled (`GH #134`, `PR #280`).
    #[must_use]
    pub fn aggregate_compounds(&self) -> bool {
        self.aggregate_compounds
    }

    /// Returns the configured [`UnitPreferences`], if any (`GH #151`).
    #[must_use]
    pub fn unit_preferences(&self) -> Option<&UnitPreferences> {
        self.unit_preferences.as_deref()
    }

    /// Returns a [`QuantulumParserBuilder`] for configuring registry, word list,
    /// context dataset, or custom disambiguator.
    #[must_use]
    pub fn builder() -> QuantulumParserBuilder {
        QuantulumParserBuilder::default()
    }

    /// Returns a reference to the parser's [`Registry`].
    #[must_use]
    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// Returns a reusable [`UnitConverter`] bound to this parser's active [`Registry`]
    /// and pre-built [`UnitScanner`].
    #[must_use]
    pub fn converter(&self) -> UnitConverter {
        UnitConverter::with_scanner(Arc::clone(&self.registry), Arc::clone(&self.scanner))
    }

    /// Converts `value` from `from_unit` to `to_unit` using this parser's active [`Registry`].
    pub fn convert_value(
        &self,
        value: f64,
        from_unit: &str,
        to_unit: &str,
    ) -> Result<f64, ConversionError> {
        self.converter().convert_value(value, from_unit, to_unit)
    }

    /// Converts a temperature difference `delta` between temperature units using this parser's [`Registry`].
    pub fn convert_temperature_difference(
        &self,
        delta: f64,
        from_unit: &str,
        to_unit: &str,
    ) -> Result<f64, ConversionError> {
        self.converter()
            .convert_temperature_difference(delta, from_unit, to_unit)
    }

    /// Returns `true` if `from_unit` and `to_unit` are convertible within this parser's [`Registry`].
    #[must_use]
    pub fn can_convert(&self, from_unit: &str, to_unit: &str) -> bool {
        self.converter().can_convert(from_unit, to_unit)
    }

    /// Converts a parsed [`Quantity`] to `to_unit` using this parser's [`Registry`].
    pub fn convert_quantity(
        &self,
        quantity: &Quantity,
        to_unit: &str,
    ) -> Result<Quantity, ConversionError> {
        self.converter().convert_quantity(quantity, to_unit)
    }

    /// Parses `text` into resolved [`Quantity`] values using the deterministic pipeline:
    /// normalization -> numeric extraction -> unit scanning -> dimensional reconciliation ->
    /// post-processing -> consecutive range/coordination -> contextual disambiguation.
    pub fn parse(&self, text: &str) -> Result<Vec<Quantity>, QuantulumError> {
        let mut out = Vec::new();
        self.parse_internal(text, false, None, |quantity, _| out.push(quantity))?;
        Ok(out)
    }

    /// Parses `text` in a single pass and returns [`AnnotatedQuantity`] values with
    /// granular [`crate::SourceMetadata`].
    pub fn parse_with_metadata(
        &self,
        text: &str,
    ) -> Result<Vec<AnnotatedQuantity>, QuantulumError> {
        let mut out = Vec::new();
        self.parse_internal(text, true, None, |quantity, meta| {
            out.push(AnnotatedQuantity::new(
                quantity,
                meta.expect("metadata collected"),
            ));
        })?;
        Ok(out)
    }

    /// Parses `text` and returns resolved [`Quantity`] values alongside opt-in
    /// [`DisambiguationDiagnostic`] traces (candidate rankings, matched contextual
    /// evidence tokens, backend identifier, and fallback status).
    pub fn parse_with_diagnostics(
        &self,
        text: &str,
    ) -> Result<(Vec<Quantity>, Vec<DisambiguationDiagnostic>), QuantulumError> {
        let mut quantities = Vec::new();
        let mut diagnostics = Vec::new();
        self.parse_internal(text, false, Some(&mut diagnostics), |quantity, _| {
            quantities.push(quantity);
        })?;
        Ok((quantities, diagnostics))
    }

    /// Parses `text` and returns a [`StructuredExtraction`] containing the
    /// standard annotated quantities alongside opt-in structured forms:
    /// interleaved equivalent-unit ranges (`GH #207`), vague lexical expressions
    /// (`GH #205`), and multi-axis geometric dimensions (`GH #158`).
    pub fn parse_structured(&self, text: &str) -> Result<StructuredExtraction, QuantulumError> {
        let lang = &self.language.id;
        let quantities = self.parse_with_metadata(text)?;
        let equivalent_ranges = extract_equivalent_ranges_for_lang(text, &quantities, lang);
        let vague_quantities = extract_vague_quantities_for_lang(text, &self.registry, lang);
        let geometric_dimensions =
            extract_geometric_dimensions_for_lang(text, &quantities, &self.registry, lang)?;
        let bare_units = extract_bare_units_for_lang(
            text,
            &quantities,
            &self.scanner,
            &self.registry,
            self.disambiguator.as_ref(),
            self.strict_compound_delimiters,
            lang,
        )?;
        let preceding_units = extract_preceding_units_for_lang(
            text,
            &quantities,
            &self.scanner,
            &self.registry,
            self.strict_compound_delimiters,
            lang,
        );
        let counted_entities = extract_counted_entities_for_lang(
            text,
            &quantities,
            &self.registry,
            &preceding_units,
            &bare_units,
            &equivalent_ranges,
            &geometric_dimensions,
            lang,
        );
        Ok(StructuredExtraction {
            quantities,
            equivalent_ranges,
            vague_quantities,
            geometric_dimensions,
            bare_units,
            preceding_units,
            counted_entities,
        })
    }

    /// Parses a slice of texts in order without metadata allocation overhead.
    pub fn parse_many<S: AsRef<str>>(
        &self,
        texts: &[S],
    ) -> Result<Vec<Vec<Quantity>>, QuantulumError> {
        texts.iter().map(|t| self.parse(t.as_ref())).collect()
    }

    /// Parses a slice of texts in order with granular [`crate::SourceMetadata`].
    pub fn parse_many_with_metadata<S: AsRef<str>>(
        &self,
        texts: &[S],
    ) -> Result<Vec<Vec<AnnotatedQuantity>>, QuantulumError> {
        texts
            .iter()
            .map(|t| self.parse_with_metadata(t.as_ref()))
            .collect()
    }

    fn parse_internal<F>(
        &self,
        text: &str,
        collect_metadata: bool,
        mut diag_out: Option<&mut Vec<DisambiguationDiagnostic>>,
        mut sink: F,
    ) -> Result<(), QuantulumError>
    where
        F: FnMut(Quantity, Option<crate::quantity::SourceMetadata>),
    {
        let locale_norm = if self.locale != LocaleFormat::en_us() {
            Some(normalize_locale_numbers(text, self.locale)?)
        } else {
            None
        };
        let effective_text: &str = match &locale_norm {
            Some((norm_str, _)) => norm_str.as_str(),
            None => text,
        };

        let candidates = parse_candidates_with_full_options_and_lang(
            effective_text,
            &self.registry,
            &self.scanner,
            Some(&self.common_words),
            collect_metadata,
            self.strict_compound_delimiters,
            self.aggregate_compounds,
            &self.language.id,
        )?;
        if candidates.is_empty() {
            return Ok(());
        }

        // Tokenize document once only if any candidate actually requires disambiguation
        let needs_disambig = candidates
            .iter()
            .any(|c| c.unit_candidates.len() > 1 || c.entity_candidates.len() > 1);
        let doc_tokens = needs_disambig.then(|| DocumentTokens::new(effective_text));
        let heur = self.disambiguator.as_heuristic();
        let backend = self.disambiguator.backend_name().to_string();

        for cand in candidates {
            let mut diag_used_fallback = false;
            let mut diag_evidence: Vec<String> = Vec::new();
            let mut diag_unit_scores: Vec<DisambiguationCandidateScore> = Vec::new();
            let mut diag_entity_scores: Vec<DisambiguationCandidateScore> = Vec::new();

            let mut unit: Unit = if cand.unit_candidates.len() == 1 {
                if diag_out.is_some() {
                    let u = &cand.unit_candidates[0];
                    diag_unit_scores.push(DisambiguationCandidateScore {
                        name: u.name.clone(),
                        entity: u.entity.name.clone(),
                        relative_score: 0.0,
                        dataset_overlap_count: 0,
                    });
                }
                (*cand.unit_candidates[0]).clone()
            } else {
                let unit_surf = cand
                    .original_dimensions
                    .as_ref()
                    .and_then(|d| d.first())
                    .and_then(|d| d.surface.as_deref())
                    .unwrap_or("");
                let idx = if let Some(h) = heur {
                    let weighted_win = doc_tokens
                        .as_ref()
                        .map(|dt| dt.window_words_with_distances(Some(cand.span)))
                        .unwrap_or_default();
                    if diag_out.is_some() {
                        let (i, fb, ev, scores) = h.diagnose_unit_weighted(
                            unit_surf,
                            &cand.unit_candidates,
                            &weighted_win,
                        );
                        diag_used_fallback = fb;
                        diag_evidence.extend(ev);
                        diag_unit_scores = scores;
                        i
                    } else {
                        h.choose_unit_weighted(unit_surf, &cand.unit_candidates, &weighted_win)
                    }
                } else {
                    let window: Vec<&str> = doc_tokens
                        .as_ref()
                        .map(|dt| dt.window_words(Some(cand.span)))
                        .unwrap_or_default();
                    let i = self.disambiguator.choose_unit_windowed(
                        unit_surf,
                        text,
                        &cand.unit_candidates,
                        Some(cand.span),
                        &window,
                    );
                    if diag_out.is_some() {
                        for (ci, u) in cand.unit_candidates.iter().enumerate() {
                            diag_unit_scores.push(DisambiguationCandidateScore {
                                name: u.name.clone(),
                                entity: u.entity.name.clone(),
                                relative_score: if ci == i { 1.0 } else { 0.0 },
                                dataset_overlap_count: 0,
                            });
                        }
                    }
                    i
                };
                let chosen = &cand.unit_candidates[idx.min(cand.unit_candidates.len() - 1)];
                // Preserve power / original_dimensions if a single unit had non-1 power
                if let Some(orig_dims) = &cand.original_dimensions {
                    if orig_dims.len() == 1 && orig_dims[0].power != 1 {
                        let single_dim = vec![crate::dimension::Dimension::with_surface(
                            chosen.name.clone(),
                            orig_dims[0].power,
                            orig_dims[0].surface.clone().unwrap_or_default(),
                        )];
                        (*reconcile_unit_from_dimensions(&single_dim, &self.registry)?.units[0])
                            .clone()
                    } else {
                        let mut u = (**chosen).clone();
                        u.original_dimensions = cand.original_dimensions.clone();
                        u
                    }
                } else {
                    (**chosen).clone()
                }
            };

            if cand.entity_candidates.len() > 1 && cand.unit_candidates.len() == 1 {
                let idx = if let Some(h) = heur {
                    let weighted_win = doc_tokens
                        .as_ref()
                        .map(|dt| dt.window_words_with_distances(Some(cand.span)))
                        .unwrap_or_default();
                    if diag_out.is_some() {
                        let (i, ev, scores) =
                            h.diagnose_entity_weighted(&cand.entity_candidates, &weighted_win);
                        for tok in ev {
                            if !diag_evidence.iter().any(|x| x == &tok) {
                                diag_evidence.push(tok);
                            }
                        }
                        diag_entity_scores = scores;
                        i
                    } else {
                        h.choose_entity_weighted(&cand.entity_candidates, &weighted_win)
                    }
                } else {
                    let window: Vec<&str> = doc_tokens
                        .as_ref()
                        .map(|dt| dt.window_words(Some(cand.span)))
                        .unwrap_or_default();
                    let i = self.disambiguator.choose_entity_windowed(
                        text,
                        &cand.entity_candidates,
                        Some(cand.span),
                        &window,
                    );
                    if diag_out.is_some() {
                        for (ci, e) in cand.entity_candidates.iter().enumerate() {
                            diag_entity_scores.push(DisambiguationCandidateScore {
                                name: e.name.clone(),
                                entity: e.name.clone(),
                                relative_score: if ci == i { 1.0 } else { 0.0 },
                                dataset_overlap_count: 0,
                            });
                        }
                    }
                    i
                };
                let chosen_ent = &cand.entity_candidates[idx.min(cand.entity_candidates.len() - 1)];
                unit.entity = (**chosen_ent).clone();
            }

            let mut final_surface = cand.surface;
            let mut final_span = cand.span;
            let mut final_meta = cand.source_metadata;

            // DEF-05: If UnitScanner absorbed a sentence-ending '.' (e.g. via "C." centavo)
            // but disambiguation selected a unit without a trailing '.' (e.g. degree Celsius, coulomb),
            // trim the trailing period consistently across surface, span, and metadata.
            if final_surface.ends_with('.')
                && final_span.1 > final_span.0
                && !unit
                    .symbols
                    .iter()
                    .chain(unit.surfaces.iter())
                    .any(|s| s.ends_with('.'))
            {
                let old_end = final_span.1;
                final_surface.pop();
                final_span.1 -= 1;
                if let Some(sm) = final_meta.as_mut() {
                    if let Some(us) = sm.unit_span.as_mut() {
                        if us.1 == old_end && us.1 > us.0 {
                            us.1 -= 1;
                        }
                    }
                    if let Some(raw) = sm.raw_unit.as_mut() {
                        if raw.ends_with('.') {
                            raw.pop();
                        }
                    }
                    for (sp, raw) in sm.unit_spans.iter_mut().zip(sm.raw_units.iter_mut()) {
                        if sp.1 == old_end && sp.1 > sp.0 && raw.ends_with('.') {
                            sp.1 -= 1;
                            raw.pop();
                        }
                    }
                }
            }

            if let Some((_, map)) = &locale_norm {
                if let Ok(orig_sp) = map.norm_char_span_to_orig_char_span(final_span) {
                    if let Ok(orig_surf) = map.slice_orig(text, orig_sp) {
                        final_span = orig_sp;
                        final_surface = orig_surf.to_string();
                    }
                }
                if let Some(sm) = final_meta.as_mut() {
                    if let Some(ns) = sm.numeric_span {
                        if let Ok(orig_ns) = map.norm_char_span_to_orig_char_span(ns) {
                            sm.numeric_span = Some(orig_ns);
                            if let Ok(orig_num_surf) = map.slice_orig(text, orig_ns) {
                                sm.numeric_surface = Some(orig_num_surf.to_string());
                            }
                        }
                    }
                    if let Some(us) = sm.unit_span {
                        if let Ok(orig_us) = map.norm_char_span_to_orig_char_span(us) {
                            sm.unit_span = Some(orig_us);
                        }
                    }
                    let mut mapped_num_spans = Vec::with_capacity(sm.numeric_spans.len());
                    let mut mapped_num_surfs = Vec::with_capacity(sm.numeric_surfaces.len());
                    for (idx, sp) in sm.numeric_spans.iter().enumerate() {
                        if let Ok(orig_sp) = map.norm_char_span_to_orig_char_span(*sp) {
                            mapped_num_spans.push(orig_sp);
                            if let Ok(s) = map.slice_orig(text, orig_sp) {
                                mapped_num_surfs.push(s.to_string());
                            } else if let Some(prev) = sm.numeric_surfaces.get(idx) {
                                mapped_num_surfs.push(prev.clone());
                            }
                        } else {
                            mapped_num_spans.push(*sp);
                            if let Some(prev) = sm.numeric_surfaces.get(idx) {
                                mapped_num_surfs.push(prev.clone());
                            }
                        }
                    }
                    if !mapped_num_spans.is_empty() {
                        sm.numeric_spans = mapped_num_spans;
                    }
                    if !mapped_num_surfs.is_empty() {
                        sm.numeric_surfaces = mapped_num_surfs;
                    }
                    for sp in &mut sm.unit_spans {
                        if let Ok(orig_sp) = map.norm_char_span_to_orig_char_span(*sp) {
                            *sp = orig_sp;
                        }
                    }
                }
            }

            if let Some(diags) = diag_out.as_deref_mut() {
                diags.push(DisambiguationDiagnostic {
                    surface: final_surface.clone(),
                    span: final_span,
                    selected_unit: unit.name.clone(),
                    selected_entity: unit.entity.name.clone(),
                    backend: backend.clone(),
                    used_fallback: diag_used_fallback,
                    evidence_tokens: diag_evidence,
                    unit_candidates: diag_unit_scores,
                    entity_candidates: diag_entity_scores,
                });
            }

            let quantity = Quantity {
                value: cand.value,
                unit,
                surface: Some(final_surface),
                span: Some(final_span),
                uncertainty: cand.uncertainty,
                lang: self.language.id.clone(),
            };
            sink(quantity, final_meta);
        }

        Ok(())
    }

    /// Parses `text` and inserts `{<spoken>}` annotations after each quantity span.
    pub fn inline_parse(&self, text: &str) -> Result<String, QuantulumError> {
        let parsed = self.parse(text)?;
        if parsed.is_empty() {
            return Ok(text.to_string());
        }
        let map = OffsetMap::identity(text);
        let total_chars = map.orig_char_len();
        let mut out = String::with_capacity(text.len() + parsed.len() * 16);
        let mut cursor = 0usize;

        for q in parsed {
            let Some((start, end)) = q.span else { continue };
            if end < cursor || end > total_chars || start > end {
                continue;
            }
            out.push_str(map.slice_orig(text, (cursor, end))?);
            out.push_str(" {");
            out.push_str(&q.to_spoken());
            out.push('}');
            cursor = end;
        }
        out.push_str(map.slice_orig(text, (cursor, total_chars))?);
        Ok(out)
    }

    /// Parses `text` and replaces each quantity span with its spoken representation.
    pub fn inline_parse_and_replace(&self, text: &str) -> Result<String, QuantulumError> {
        self.inline_parse_and_expand(text)
    }

    /// Parses `text` and replaces each quantity span with its spoken representation.
    pub fn inline_parse_and_expand(&self, text: &str) -> Result<String, QuantulumError> {
        let parsed = self.parse(text)?;
        if parsed.is_empty() {
            return Ok(text.to_string());
        }
        let map = OffsetMap::identity(text);
        let total_chars = map.orig_char_len();
        let mut out = String::with_capacity(text.len() + parsed.len() * 16);
        let mut cursor = 0usize;

        for q in parsed {
            let Some((start, end)) = q.span else { continue };
            if start < cursor || end > total_chars || start > end {
                continue;
            }
            out.push_str(map.slice_orig(text, (cursor, start))?);
            out.push_str(&q.to_spoken());
            cursor = end;
        }
        out.push_str(map.slice_orig(text, (cursor, total_chars))?);
        Ok(out)
    }
}

/// Builder for [`QuantulumParser`].
#[derive(Default)]
pub struct QuantulumParserBuilder {
    registry: Option<Arc<Registry>>,
    language: Option<String>,
    language_pack: Option<Arc<LanguagePack>>,
    locale_format: Option<LocaleFormat>,
    common_words: Option<CommonWords>,
    context_dataset: Option<Arc<ContextDataset>>,
    unit_preferences: Option<UnitPreferences>,
    disambiguator: Option<Arc<dyn Disambiguator>>,
    strict_compound_delimiters: bool,
    aggregate_compounds: bool,
}

impl QuantulumParserBuilder {
    /// Configures the requested production language identifier (defaults to `"en_US"`).
    /// Unsupported languages fail on [`QuantulumParserBuilder::build`] with
    /// [`QuantulumError::UnsupportedLanguage`].
    #[must_use]
    pub fn language(mut self, lang: impl Into<String>) -> Self {
        self.language = Some(lang.into());
        self
    }

    /// Attaches an explicit [`LanguagePack`] (e.g. a custom or synthetic test pack).
    #[must_use]
    pub fn language_pack(mut self, pack: Arc<LanguagePack>) -> Self {
        self.language_pack = Some(pack);
        self
    }

    /// Configures an explicit regional [`LocaleFormat`] for numeric formatting.
    #[must_use]
    pub fn locale_format(mut self, locale: LocaleFormat) -> Self {
        self.locale_format = Some(locale);
        self
    }

    /// Uses a custom [`Registry`] (defaults to [`Registry::shared_en_us`]).
    #[must_use]
    pub fn registry(mut self, registry: Arc<Registry>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// Attaches an external [`CommonWords`] list for multi-unit word pruning.
    #[must_use]
    pub fn common_words(mut self, common_words: CommonWords) -> Self {
        self.common_words = Some(common_words);
        self
    }

    /// Configures a [`HeuristicDisambiguator`] backed by an external [`ContextDataset`].
    #[must_use]
    pub fn context_dataset(mut self, dataset: Arc<ContextDataset>) -> Self {
        self.context_dataset = Some(dataset);
        self
    }

    /// Configures ordered [`UnitPreferences`] for tie-breaking and fallback disambiguation (`GH #151`).
    #[must_use]
    pub fn unit_preferences(mut self, preferences: UnitPreferences) -> Self {
        self.unit_preferences = Some(preferences);
        self
    }

    /// Configures a custom [`Disambiguator`] backend.
    #[must_use]
    pub fn disambiguator(mut self, disambiguator: Arc<dyn Disambiguator>) -> Self {
        self.disambiguator = Some(disambiguator);
        self
    }

    /// Configures whether compound units require explicit delimiters (`*`, `/`, `per`,
    /// whitespace, etc.) instead of implicit adjacency between unit tokens (`GH #175`).
    #[must_use]
    pub fn strict_compound_delimiters(mut self, enabled: bool) -> Self {
        self.strict_compound_delimiters = enabled;
        self
    }

    /// Configures whether compatible consecutive/compact measurements (e.g. `6ft2in`, `6'2"`,
    /// `1 hour 30 minutes`, `4 years and 6 months`, `2 kg 500 g`) are aggregated (`GH #134`, `PR #280`).
    #[must_use]
    pub fn aggregate_compounds(mut self, enabled: bool) -> Self {
        self.aggregate_compounds = enabled;
        self
    }

    /// Builds an immutable, thread-safe [`QuantulumParser`].
    pub fn build(self) -> Result<QuantulumParser, QuantulumError> {
        let language = if let Some(pack) = self.language_pack {
            pack
        } else if let Some(lang) = &self.language {
            LanguagePack::for_language(lang)?
        } else {
            LanguagePack::en_us()
        };
        let locale = match self.locale_format {
            Some(loc) => {
                loc.validate()?;
                loc
            }
            None => language.default_locale,
        };
        let registry = match self.registry {
            Some(r) => r,
            None => {
                if language.id == "es_ES" {
                    Registry::shared_es_es()?
                } else if language.id == "ru_RU" {
                    Registry::shared_ru_ru()?
                } else {
                    Registry::shared_en_us()?
                }
            }
        };
        let unit_preferences = match self.unit_preferences {
            Some(prefs) => {
                prefs.validate_against(&registry)?;
                Some(Arc::new(prefs))
            }
            None => None,
        };
        let disambiguator: Arc<dyn Disambiguator> = match self.disambiguator {
            Some(d) => {
                if d.backend_name() == "potion" && language.id != "en_US" {
                    return Err(QuantulumError::UnsupportedLanguage(format!(
                        "{} (neural Potion backend only supports en_US)",
                        language.id
                    )));
                }
                d
            }
            None => {
                let mut h = match self.context_dataset {
                    Some(ds) => HeuristicDisambiguator::with_context_dataset(ds),
                    None => HeuristicDisambiguator::new(),
                }
                .with_language(&language.id);
                if let Some(prefs) = &unit_preferences {
                    h = h.with_unit_preferences(Arc::clone(prefs));
                }
                Arc::new(h)
            }
        };
        let scanner = Arc::new(UnitScanner::from_registry_with_language(
            &registry.units,
            &language.id,
        ));
        Ok(QuantulumParser {
            registry,
            scanner,
            language,
            locale,
            common_words: self.common_words.unwrap_or_default(),
            disambiguator,
            strict_compound_delimiters: self.strict_compound_delimiters,
            aggregate_compounds: self.aggregate_compounds,
            unit_preferences,
        })
    }
}
