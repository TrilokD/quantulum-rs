from typing import Any, Iterable, Optional, Sequence, Tuple

__version__: str

class Dimension:
    base: str
    power: int
    surface: Optional[str]
    def __init__(
        self,
        base: str,
        power: int = 1,
        surface: Optional[str] = None,
    ) -> None: ...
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

class Quantity:
    value: float
    unit: Unit
    surface: Optional[str]
    span: Optional[Tuple[int, int]]
    uncertainty: Optional[float]
    lang: str
    def __init__(
        self,
        value: float,
        unit: Unit,
        surface: Optional[str] = None,
        span: Optional[Tuple[int, int]] = None,
        uncertainty: Optional[float] = None,
        lang: str = "en_US",
    ) -> None: ...
    def with_vals(
        self,
        value: Optional[float] = None,
        unit: Optional[Unit] = None,
        surface: Optional[str] = None,
        span: Optional[Tuple[int, int]] = None,
        uncertainty: Optional[float] = None,
        lang: Optional[str] = None,
    ) -> Quantity: ...
    def to_spoken(self, lang: Optional[str] = None) -> str: ...
    def to_dict(
        self,
        include_unit_dict: bool = False,
        include_entity_dict: bool = False,
    ) -> dict[str, Any]: ...
    @classmethod
    def from_dict(cls, ddict: dict[str, Any]) -> Quantity: ...
    def to_json(
        self,
        include_unit_dict: bool = False,
        include_entity_dict: bool = False,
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
    ) -> None: ...
    def parse(self, text: str) -> list[Quantity]: ...
    def parse_many(self, texts: Iterable[str]) -> list[list[Quantity]]: ...
    def inline_parse(self, text: str) -> str: ...
    def inline_parse_and_replace(self, text: str) -> str: ...
    def inline_parse_and_expand(self, text: str) -> str: ...

def parse(text: str, lang: str = "en_US") -> list[Quantity]: ...
def parse_many(texts: Iterable[str], lang: str = "en_US") -> list[list[Quantity]]: ...
def inline_parse(text: str, lang: str = "en_US") -> str: ...
def inline_parse_and_replace(text: str, lang: str = "en_US") -> str: ...
def inline_parse_and_expand(text: str, lang: str = "en_US") -> str: ...
