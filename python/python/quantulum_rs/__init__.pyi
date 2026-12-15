from fractions import Fraction
from os import PathLike
from typing import Any, Iterable, Optional, Sequence, Tuple, Union

__version__: str
POTION_AVAILABLE: bool

def is_potion_available() -> bool: ...

class PotionBackend:
    def __init__(
        self,
        model_dir: Optional[Union[str, PathLike[str]]] = None,
        *,
        model_path: Optional[Union[str, PathLike[str]]] = None,
        tokenizer_path: Optional[Union[str, PathLike[str]]] = None,
        labels_path: Optional[Union[str, PathLike[str]]] = None,
        config_path: Optional[Union[str, PathLike[str]]] = None,
        ort_dylib_path: Optional[Union[str, PathLike[str]]] = None,
        intra_threads: int = 4,
        fallback_policy: str = "heuristic",
    ) -> None: ...
    @property
    def labels(self) -> list[str]: ...
    @property
    def text_mode(self) -> str: ...
    @property
    def use_case(self) -> bool: ...
    @property
    def quantized(self) -> bool: ...

class Dimension:
    base: str
    power: Union[int, float]
    numerator: int
    denominator: int
    is_integer: bool
    surface: Optional[str]
    def __init__(
        self,
        base: str,
        power: Union[int, float, str, Fraction] = 1,
        surface: Optional[str] = None,
    ) -> None: ...
    def to_fraction(self) -> Fraction: ...
    def to_dict(self) -> dict[str, Any]: ...
    @classmethod
    def from_dict(cls, ddict: dict[str, Any]) -> Dimension: ...

class Entity:
    name: str
    dimensions: list[Dimension]
    uri: Optional[str]
    def __init__(
        self,
        name: str,
        dimensions: Optional[Sequence[Dimension]] = None,
        uri: Optional[str] = None,
    ) -> None: ...
    def to_dict(self) -> dict[str, Any]: ...
    @classmethod
    def from_dict(cls, ddict: dict[str, Any]) -> Entity: ...
    def to_json(self) -> str: ...
    @classmethod
    def from_json(cls, json_str: str) -> Entity: ...
    def __hash__(self) -> int: ...

class Unit:
    name: str
    entity: Entity
    surfaces: list[str]
    uri: Optional[str]
    symbols: list[str]
    dimensions: list[Dimension]
    currency_code: Optional[str]
    original_dimensions: Optional[list[Dimension]]
    lang: str
    def __init__(
        self,
        name: str,
        entity: Entity,
        surfaces: Optional[Sequence[str]] = None,
        uri: Optional[str] = None,
        symbols: Optional[Sequence[str]] = None,
        dimensions: Optional[Sequence[Dimension]] = None,
        currency_code: Optional[str] = None,
        original_dimensions: Optional[Sequence[Dimension]] = None,
        lang: str = "en_US",
    ) -> None: ...
    def to_spoken(self, count: float = 1.0, lang: Optional[str] = None) -> str: ...
    def to_dict(self, include_entity_dict: bool = False) -> dict[str, Any]: ...
    @classmethod
    def from_dict(cls, ddict: dict[str, Any]) -> Unit: ...
    def to_json(self, include_entity_dict: bool = False) -> str: ...
    @classmethod
    def from_json(cls, json_str: str) -> Unit: ...
    def __hash__(self) -> int: ...

class SourceMetadata:
    raw_unit: Optional[str]
    numeric_surface: Optional[str]
    numeric_span: Optional[Tuple[int, int]]
    unit_span: Optional[Tuple[int, int]]
    numeric_spans: list[Tuple[int, int]]
    numeric_surfaces: list[str]
    unit_spans: list[Tuple[int, int]]
    raw_units: list[str]
    unit_inherited: bool
    unit_synthetic: bool
    def __init__(
        self,
        raw_unit: Optional[str] = None,
        numeric_surface: Optional[str] = None,
        numeric_span: Optional[Tuple[int, int]] = None,
        unit_span: Optional[Tuple[int, int]] = None,
        numeric_spans: list[Tuple[int, int]] = ...,
        numeric_surfaces: list[str] = ...,
        unit_spans: list[Tuple[int, int]] = ...,
        raw_units: list[str] = ...,
        unit_inherited: bool = False,
        unit_synthetic: bool = False,
    ) -> None: ...
    def significant_digits(self) -> Optional[int]: ...

class Quantity:
    value: float
    unit: Unit
    surface: Optional[str]
    span: Optional[Tuple[int, int]]
    uncertainty: Optional[float]
    lang: str
    raw_unit: Optional[str]
    numeric_surface: Optional[str]
    numeric_span: Optional[Tuple[int, int]]
    unit_span: Optional[Tuple[int, int]]
    source_metadata: Optional[SourceMetadata]
    def __init__(
        self,
        value: float,
        unit: Unit,
        surface: Optional[str] = None,
        span: Optional[Tuple[int, int]] = None,
        uncertainty: Optional[float] = None,
        lang: str = "en_US",
        raw_unit: Optional[str] = None,
        numeric_surface: Optional[str] = None,
        numeric_span: Optional[Tuple[int, int]] = None,
        unit_span: Optional[Tuple[int, int]] = None,
        source_metadata: Optional[SourceMetadata] = None,
    ) -> None: ...
    def with_vals(
        self,
        value: Optional[float] = None,
        unit: Optional[Unit] = None,
        surface: Optional[str] = None,
        span: Optional[Tuple[int, int]] = None,
        uncertainty: Optional[float] = None,
        lang: Optional[str] = None,
        raw_unit: Optional[str] = None,
        numeric_surface: Optional[str] = None,
        numeric_span: Optional[Tuple[int, int]] = None,
        unit_span: Optional[Tuple[int, int]] = None,
        source_metadata: Optional[SourceMetadata] = None,
    ) -> Quantity: ...
    def significant_digits(self) -> Optional[int]: ...
    def to_spoken(self, lang: Optional[str] = None) -> str: ...
    def convert_to(self, to_unit: str) -> Quantity: ...
    def to_dict(
        self,
        include_unit_dict: bool = False,
        include_entity_dict: bool = False,
        include_source_metadata: bool = False,
    ) -> dict[str, Any]: ...
    @classmethod
    def from_dict(cls, ddict: dict[str, Any]) -> Quantity: ...
    def to_json(
        self,
        include_unit_dict: bool = False,
        include_entity_dict: bool = False,
        include_source_metadata: bool = False,
    ) -> str: ...
    @classmethod
    def from_json(cls, json_str: str) -> Quantity: ...

class RegistryLimits:
    max_json_bytes: int
    max_entities: int
    max_units: int
    max_dimensions_per_item: int
    max_prefixes_per_unit: int
    max_graph_depth: int
    def __init__(
        self,
        max_json_bytes: int = ...,
        max_entities: int = ...,
        max_units: int = ...,
        max_dimensions_per_item: int = ...,
        max_prefixes_per_unit: int = ...,
        max_graph_depth: int = ...,
    ) -> None: ...

class CommonWordsLimits:
    max_bytes: int
    max_words: int
    def __init__(
        self,
        max_bytes: int = ...,
        max_words: int = ...,
    ) -> None: ...

class ContextDatasetLimits:
    max_json_bytes: int
    max_entries: int
    max_tokens_per_entry: int
    def __init__(
        self,
        max_json_bytes: int = ...,
        max_entries: int = ...,
        max_tokens_per_entry: int = ...,
    ) -> None: ...

class UnitPreferenceLimits:
    max_entries: int
    max_units_per_entry: int
    max_name_bytes: int
    def __init__(
        self,
        max_entries: int = ...,
        max_units_per_entry: int = ...,
        max_name_bytes: int = ...,
    ) -> None: ...

class RangeEndpoint:
    primary: Quantity
    equivalent: Optional[Quantity]

class EquivalentRange:
    low: RangeEndpoint
    high: RangeEndpoint
    surface: str
    span: Tuple[int, int]

class VagueQuantity:
    lexical_expression: str
    approximate_value: Optional[float]
    bounds: Optional[Tuple[float, float]]
    precision: str
    unit: Unit
    surface: str
    span: Tuple[int, int]

class DimensionAxis:
    value: float
    unit: Unit
    surface: str
    span: Tuple[int, int]

class GeometricDimension:
    axes: list[DimensionAxis]
    surface: str
    span: Tuple[int, int]

class BareUnit:
    unit: Unit
    surface: str
    span: Tuple[int, int]

class PrecedingUnit:
    unit: Unit
    index: float
    kind: str
    unit_surface: str
    number_surface: str
    surface: str
    span: Tuple[int, int]

class CountedEntity:
    value: float
    noun: str
    surface: str
    span: Tuple[int, int]

class StructuredExtraction:
    quantities: list[Quantity]
    equivalent_ranges: list[EquivalentRange]
    vague_quantities: list[VagueQuantity]
    geometric_dimensions: list[GeometricDimension]
    bare_units: list[BareUnit]
    preceding_units: list[PrecedingUnit]
    counted_entities: list[CountedEntity]

class DisambiguationCandidateScore:
    name: str
    entity: str
    relative_score: float
    dataset_overlap_count: int

class DisambiguationDiagnostic:
    surface: str
    span: Tuple[int, int]
    selected_unit: str
    selected_entity: str
    backend: str
    used_fallback: bool
    evidence_tokens: list[str]
    unit_candidates: list[DisambiguationCandidateScore]
    entity_candidates: list[DisambiguationCandidateScore]

class QuantulumParser:
    def __init__(
        self,
        *,
        lang: str = "en_US",
        entities_json: Optional[str] = None,
        units_json: Optional[str] = None,
        use_general_units: bool = True,
        registry_limits: Optional[RegistryLimits] = None,
        common_words: Optional[Sequence[str]] = None,
        common_words_limits: Optional[CommonWordsLimits] = None,
        context_dataset_json: Optional[str] = None,
        context_limits: Optional[ContextDatasetLimits] = None,
        strict_compound_delimiters: bool = False,
        aggregate_compounds: bool = False,
        unit_preferences: Optional[dict[str, Sequence[str]] | Sequence[str]] = None,
        unit_preference_limits: Optional[UnitPreferenceLimits] = None,
        potion_backend: Optional[PotionBackend] = None,
        decimal_separator: Optional[str] = None,
        grouping_separator: Optional[str] = None,
    ) -> None: ...
    @property
    def strict_compound_delimiters(self) -> bool: ...
    @property
    def aggregate_compounds(self) -> bool: ...
    @property
    def language(self) -> str: ...
    @property
    def decimal_separator(self) -> str: ...
    @property
    def grouping_separator(self) -> str: ...
    def parse(self, text: str) -> list[Quantity]: ...
    def parse_many(self, texts: Iterable[str]) -> list[list[Quantity]]: ...
    def parse_with_metadata(self, text: str) -> list[Quantity]: ...
    def parse_many_with_metadata(self, texts: Iterable[str]) -> list[list[Quantity]]: ...
    def parse_structured(self, text: str) -> StructuredExtraction: ...
    def parse_with_diagnostics(
        self, text: str
    ) -> Tuple[list[Quantity], list[DisambiguationDiagnostic]]: ...
    def convert_value(self, value: float, from_unit: str, to_unit: str) -> float: ...
    def convert_temperature_difference(
        self, delta: float, from_unit: str, to_unit: str
    ) -> float: ...
    def can_convert(self, from_unit: str, to_unit: str) -> bool: ...
    def convert_quantity(self, quantity: Quantity, to_unit: str) -> Quantity: ...
    def inline_parse(self, text: str) -> str: ...
    def inline_parse_and_replace(self, text: str) -> str: ...
    def inline_parse_and_expand(self, text: str) -> str: ...

def supported_languages() -> list[str]: ...
def parse(text: str, lang: str = "en_US") -> list[Quantity]: ...
def parse_many(texts: Iterable[str], lang: str = "en_US") -> list[list[Quantity]]: ...
def parse_with_metadata(text: str, lang: str = "en_US") -> list[Quantity]: ...
def parse_many_with_metadata(texts: Iterable[str], lang: str = "en_US") -> list[list[Quantity]]: ...
def parse_structured(text: str, lang: str = "en_US") -> StructuredExtraction: ...
def parse_with_diagnostics(
    text: str, lang: str = "en_US"
) -> Tuple[list[Quantity], list[DisambiguationDiagnostic]]: ...
def convert_value(value: float, from_unit: str, to_unit: str) -> float: ...
def convert_temperature_difference(delta: float, from_unit: str, to_unit: str) -> float: ...
def can_convert(from_unit: str, to_unit: str) -> bool: ...
def convert_quantity(quantity: Quantity, to_unit: str) -> Quantity: ...
def inline_parse(text: str, lang: str = "en_US") -> str: ...
def inline_parse_and_replace(text: str, lang: str = "en_US") -> str: ...
def inline_parse_and_expand(text: str, lang: str = "en_US") -> str: ...
