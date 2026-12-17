# MULTILINGUAL_IMPLEMENTATION_SPEC.md — Stage 28.1 Multilingual Architecture & Stage 28.2+ Roadmap

## 1. Language Architecture

`quantulum-rs` separates language-independent physical semantics from language-specific lexical resources and regional numeric formatting (`src/lang.rs`):

1. **Shared Physical Layer (`src/registry.rs`, `src/dimension.rs`, `src/convert.rs`)**:
   - Canonical unit names, `RationalPower` dimensional algebra, `Entity` definitions, and conversion factors (`UnitConverter`) are language-independent and are **never** duplicated per language.
   - `RegistryBuilder` supports `use_general_entities`, `use_general_units`, `use_language_entities`, `use_language_units`, and custom JSON layers.
   - English pluralization (`pluralize_en_us`) is strictly gated on `lang == "en_US"` and is **never** applied to non-English registries.

2. **Language Resource Layer (`LanguagePack`, `src/lang.rs`)**:
   - Immutable, thread-safe (`Send + Sync`), `Arc`-shared resource bundle containing:
     - `id`: canonical language identifier (`"en_US"`, `"es_ES"`, `"ru_RU"`, or custom/synthetic `"xx_TEST"`)
     - `default_locale`: `LocaleFormat`
     - `inflection_mode`: `InflectionMode::{English, Spanish, Russian, Identity, Custom}`
     - `genitive_suffixes`, `number_words`, `magnitude_words`, `fraction_words`
     - `range_connectors`, `aggregation_connectors`, `compound_delimiters_mul`, `compound_delimiters_div`
     - `ordinal_suffixes`, `vague_prefixes`, `bare_unit_anchors`, `contextual_cues`
   - `LanguagePack::en_us()` is initialized once per process via `LazyLock<Arc<LanguagePack>>` (zero per-parser duplication).

3. **Regional Numeric Formatting Layer (`LocaleFormat`, `src/lang.rs`)**:
   - `DecimalSeparator::{Dot, Comma}` and `GroupingSeparator::{Comma, Dot, Space, Nbsp, None}` with `allow_space_grouping` and `allow_nbsp_grouping`.
   - `LocaleFormat::validate()` rejects conflicting separators (e.g. `Dot` decimal + `Dot` grouping).
   - `LocaleFormat::parse_number_str()` validates 3-digit grouping widths and rejects mixed/ambiguous separator conventions (e.g. `1,234.56` under comma-decimal).
   - `normalize_locale_numbers()` maps locale-formatted numeric tokens into canonical dot-decimal form via `OffsetMap`, preserving exact Unicode scalar spans (`Quantity.span`).

4. **Neural Backend Policy (`crates/quantulum-potion`)**:
   - `PotionDisambiguator` reports `backend_name() == "potion"` and is English-only (`en_US`).
   - `QuantulumParserBuilder::build()` rejects attaching a `"potion"` disambiguator to any non-`en_US` `LanguagePack` with `QuantulumError::UnsupportedLanguage`.
   - Optional neural training, dataset preparation, and ONNX export remain scheduled as a separate future stage (**Stage 28 / Training**).

## 2. Concrete English Dependency Classification

| Component | Classification | Current Behavior (`en_US`) | Target Multilingual Path |
| :--- | :--- | :--- | :--- |
| `OffsetMap` & Unicode scalar spans (`normalize.rs`, `span.rs`) | Language-independent | Exact O(n) char-index mapping | Reused unchanged across all languages |
| `Dimension` / `RationalPower` / `UnitConverter` (`dimension.rs`, `convert.rs`) | Language-independent | Exact rational algebra + 289 convertible base units | Reused unchanged; conversions never duplicated per language |
| `UnitScanner` trie & operators (`unit_scanner.rs`) | Mostly language-independent; `"per"` is language-dependent | Trie over active `Registry`; `/` `*` `·` `per` | `LanguagePack.compound_delimiters_div` supplies localized division words (`por`, `в`/`на`) |
| Numeric formatting (`numbers.rs`, `lang.rs`) | Locale-dependent | `.` decimal, `,`/` ` grouping | `LocaleFormat` (`en_us`, `es_es`, `ru_ru`, custom) via `normalize_locale_numbers` |
| Genitives (`normalize.rs`), spellout numbers/fractions/magnitudes (`numbers.rs`) | Language-dependent | English `clean_text`, `number_words`, `scale_words`, `a`/`an` | Dispatched per `LanguagePack` in Stage 28.2+ |
| `pluralize_en_us` (`registry.rs`) & `speak.rs` | Language-dependent | Gated to `en_US` in `registry.rs`; `speak.rs` is `en_US` | `InflectionMode` + per-language inflection/renderers |
| Range/aggregation connectors & ordinals (`postprocess.rs`) | Language-dependent | `to`/`or`/`and`/`between`, `1st`/`2nd`/`3rd`/`4th` | Parameterized via `LanguagePack` in Stage 28.2+ |
| `HeuristicDisambiguator` (`disambiguate.rs`) | Language-dependent | `en_US` lexical cues + optional external `ContextDataset` | `LanguagePack.contextual_cues` + language-specific `ContextDataset` |
| `bare_units`, `preceding_units`, `vague_quantities` (`structured.rs`) | Language-dependent | English regex anchors | Per-language anchor tables in Stage 28.2+ |
| `counted_entities` (`structured.rs`) | Requires additional linguistic infrastructure | Bounded English 1–2 lowercase modifiers + `-s`/irregular plurals | Requires morphology/POS agreement for Spanish gender and Russian cases |
| `PotionDisambiguator` (`crates/quantulum-potion`) | Language-dependent (`en_US` model) | English ONNX Potion model | Explicitly gated to `en_US`; separate multilingual/per-language models in future training stage |

## 3. Language Extension Procedure

To add a new production language (e.g. `es_ES` in Stage 28.2 or `ru_RU` in Stage 28.3):
1. Author clean-room / MIT-compatible `src/data/<lang>_entities.json` (only if localized entity names differ) and `src/data/<lang>_units.json` (localized unit surfaces & regional aliases; reuse `general_units.json` & `general_entities.json`).
2. Add `<lang>` inflection rules (`InflectionMode::Custom`) and localized `LanguagePack` (`number_words`, `magnitude_words`, `fraction_words`, `range_connectors`, `compound_delimiters_div`, `ordinal_suffixes`, `contextual_cues`, `bare_unit_anchors`).
3. Wire localized spellout & ordinal parsing without altering `en_US` fast paths.
4. Add `<lang>` to `SUPPORTED_LANGUAGES` and `validate_language_id` **only after** meeting evaluation thresholds (`P/R/F1`, unit accuracy, entity accuracy, span accuracy, fuzzing).

## 4. Stage 28.2 (Spanish — `GH #156`) & Stage 28.3 (Russian — `GH #94`) Requirements

### Spanish (`es_ES` — Stage 28.2)
- **Locale**: `LocaleFormat::es_es()` (comma decimal `12,5`, dot grouping `1.234,56`, space/NBSP grouping).
- **Lexical**: Spanish cardinals (`cero`..`noventa`, `ciento`, `mil`, `millón`/`millones`, `mil millones`, `billón` — note long-scale `billón = 10^12`!), fractions (`medio`, `tercio`, `cuarto`), connectors (`a`, `entre`, `y`, `o`, `por`), ordinals (`1.º`, `1.ª`, `1ro`, `2do`).
- **Grammar & Morphology**: Grammatical gender agreement (`un`/`una`, `uno`/`unos`/`unas`, `medio`/`media`, `ciento`/`doscientos`/`doscientas`) and Spanish pluralization (`-s` after vowels, `-es` after consonants, `-z -> -ces`).
- **Evaluation & Licensing**: Independently authored Spanish evaluation corpus (>= 100 cases) + clean-room/MIT-compatible lexical data (no unverified GPL/CC-BY-SA scraping).

### Russian (`ru_RU` — Stage 28.3)
- **Locale**: `LocaleFormat::ru_ru()` (comma decimal `12,5`, NBSP/space grouping `10 000,25`).
- **Lexical**: Cyrillic cardinals (`ноль`, `один`/`одна`/`одно`, `два`/`две`..`девяносто`, `сто`..`тысяча`, `миллион`, `миллиард`), fractions (`половина`, `треть`, `четверть`), connectors (`от`, `до`, `и`, `или`, `в`, `на`, `за`), Cyrillic unit symbols (`м`, `км`, `кг`, `г`, `л`, `с`, `ч`, `°С`, `₽`).
- **Grammar & Morphology**: Russian case/number inflection across nominative/genitive/dative/accusative/instrumental/prepositional and paucal vs plural forms (`1 метр`, `2–4 метра`, `5–20 метров`; `1 час`, `2 часа`, `5 часов`), requiring morphological surface tables or suffix rules rather than simple `-s` pluralization.
- **Evaluation & Licensing**: Independently authored Russian Cyrillic evaluation corpus (>= 100 cases) + clean-room lexical resources.
