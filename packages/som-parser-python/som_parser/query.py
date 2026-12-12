"""Query, filter, and search utilities for SOM objects."""

from __future__ import annotations

import json
from enum import Enum
from typing import Callable, Dict, List, Literal, Optional, Union

from .types import (
    ElementAction,
    ElementRole,
    RegionRole,
    SemanticHint,
    Som,
    SomElement,
    SomRegion,
)


def _collect_elements(elements: List[SomElement]) -> List[SomElement]:
    """Recursively collect all elements including nested children."""
    result: List[SomElement] = []
    for el in elements:
        result.append(el)
        if el.children:
            result.extend(_collect_elements(el.children))
        if el.shadow:
            result.extend(_collect_elements(el.shadow.elements))
    return result


def get_all_elements(som: Som) -> List[SomElement]:
    """Flatten all elements from all regions, including nested children."""
    result: List[SomElement] = []
    for region in som.regions:
        result.extend(_collect_elements(region.elements))
    return result


def find_by_role(som: Som, role: Union[ElementRole, str]) -> List[SomElement]:
    """Find all elements with a specific role.

    Args:
        som: The parsed SOM object.
        role: An ElementRole enum value or string (e.g. "link").
    """
    if isinstance(role, str):
        normalized_role = _normalize_element_role_alias(_normalize_role_alias(role))
        heading_level = _parse_heading_level_selector(normalized_role)
        if heading_level is not None:
            return [
                el
                for el in get_all_elements(som)
                if el.role == ElementRole.HEADING
                and el.attrs is not None
                and el.attrs.level == heading_level
            ]
        role = ElementRole(normalized_role)
    return [
        el
        for el in get_all_elements(som)
        if _enum_value(el.role).casefold() == _enum_value(role).casefold()
    ]


def find_by_id(som: Som, id: str) -> Optional[SomElement]:
    """Find an element by its SOM id. Returns None if not found."""
    for el in get_all_elements(som):
        if el.id == id:
            return el
    return None


def find_by_html_id(som: Som, html_id: str) -> Optional[SomElement]:
    """Find an element by its original HTML id. Returns None if not found."""
    for el in get_all_elements(som):
        if el.html_id == html_id:
            return el
    return None


def find_by_test_id(som: Som, test_id: str) -> Optional[SomElement]:
    """Find the first element by its stable test locator, case-insensitively."""
    normalized_test_id = test_id.casefold()
    for el in get_all_elements(som):
        if el.attrs and el.attrs.test_id and el.attrs.test_id.casefold() == normalized_test_id:
            return el
    return None


def _searchable_text_parts(el: SomElement) -> List[str]:
    parts: List[str] = []
    if el.text:
        parts.append(el.text)
    if el.label:
        parts.append(el.label)
    if el.attrs:
        parts.extend(
            value
            for value in (
                el.attrs.description,
                el.attrs.alt,
                el.attrs.placeholder,
                el.attrs.title,
                el.attrs.value,
                el.attrs.summary,
                el.attrs.legend,
                el.attrs.section_label,
                (el.attrs.aria or {}).get("label"),
                (el.attrs.aria or {}).get("description"),
                (el.attrs.aria or {}).get("valuetext"),
                (el.attrs.aria or {}).get("roledescription"),
            )
            if value
        )
        if el.attrs.items:
            parts.extend(item.text for item in el.attrs.items if item.text)
        if el.attrs.options:
            parts.extend(option.text for option in el.attrs.options if option.text)
        if el.attrs.caption:
            parts.append(el.attrs.caption)
        if el.attrs.headers:
            for header in el.attrs.headers:
                if header:
                    parts.append(header)
        if isinstance(el.attrs.rows, list):
            for row in el.attrs.rows:
                for cell in row:
                    if cell:
                        parts.append(cell)
    return parts


def find_by_text(
    som: Som, text: str, *, exact: bool = False
) -> List[SomElement]:
    """Find elements containing text.

    Args:
        som: The parsed SOM object.
        text: The text to search for.
        exact: If True, match the full text exactly (case-sensitive).
               If False (default), case-insensitive substring match.
    """
    results: List[SomElement] = []
    normalized_text = _normalize_search_text(text)
    if not normalized_text:
        return results
    for el in get_all_elements(som):
        parts = _searchable_text_parts(el)
        if exact:
            if any(_normalize_search_text(part) == normalized_text for part in parts):
                results.append(el)
        else:
            text_lower = normalized_text.lower()
            if any(
                text_lower in _normalize_search_text(part).lower() for part in parts
            ):
                results.append(el)
    return results


def find_by_label(
    som: Som, label: str, *, exact: bool = False
) -> List[SomElement]:
    """Find elements by their accessible label or compiled fallbacks.

    Args:
        som: The parsed SOM object.
        label: The label text to search for.
        exact: If True, match the full label exactly (case-sensitive).
               If False (default), case-insensitive substring match.
    """
    results: List[SomElement] = []
    normalized_label = _normalize_label_text(label)
    if not normalized_label:
        return results
    folded_label = normalized_label.lower()
    for el in get_all_elements(som):
        labels = _label_candidates(el)
        if (exact and any(normalized_label == _normalize_label_text(value) for value in labels)) or (
            not exact
            and any(
                folded_label in _normalize_label_text(value).lower() for value in labels
            )
        ):
            results.append(el)
    return results


def find_by_action(
    som: Som, action: Union[ElementAction, str]
) -> List[SomElement]:
    """Find all elements that expose a specific action."""
    if isinstance(action, str):
        action = ElementAction(action.casefold())
    action_value = _enum_value(action).casefold()
    return [
        el
        for el in get_all_elements(som)
        if el.actions
        and any(
            _enum_value(candidate).casefold() == action_value for candidate in el.actions
        )
    ]


def find_by_hint(
    som: Som, hint: Union[SemanticHint, str]
) -> List[SomElement]:
    """Find all elements tagged with a specific semantic hint."""
    if isinstance(hint, str):
        hint = SemanticHint(hint.casefold())
    hint_value = _enum_value(hint).casefold()
    return [
        el
        for el in get_all_elements(som)
        if el.hints
        and any(
            _enum_value(candidate).casefold() == hint_value for candidate in el.hints
        )
    ]


def get_interactive_elements(som: Som) -> List[SomElement]:
    """Get all elements that have actions."""
    return [el for el in get_all_elements(som) if el.actions]


def _fnv1a32(value: str) -> str:
    hash_value = 0x811C9DC5
    for char in value:
        hash_value ^= ord(char)
        hash_value = (hash_value * 0x01000193) & 0xFFFFFFFF
    return f"{hash_value:08x}"


def _compact_string(value: object) -> Optional[str]:
    return value if isinstance(value, str) and value else None


def _enum_value(value: object) -> str:
    """Return enum values and model-constructed serialized strings uniformly."""
    return value.value if isinstance(value, Enum) else str(value)


def _normalize_label_text(value: str) -> str:
    """Collapse label whitespace while preserving case for exact matches."""
    return " ".join(
        value.replace("\u200b", " ").replace("\u2060", " ").replace("\ufeff", " ").split()
    )


def _normalize_href(value: object) -> Optional[str]:
    """Normalize an action target href for exact replay lookup."""
    if not isinstance(value, str):
        return None
    normalized = value.strip()
    return normalized or None


def _normalize_role_alias(value: str) -> str:
    """Normalize role aliases so hyphenated and spaced forms behave alike."""
    normalized = " ".join(value.strip().lower().split())
    if len(normalized) >= 2 and normalized[0] == normalized[-1] and normalized[0] in "\"'`":
        normalized = normalized[1:-1].strip()
    if normalized.startswith("role"):
        remainder = normalized[4:].lstrip()
        if remainder.startswith((":", "=")):
            normalized = remainder[1:].strip()
    if len(normalized) >= 2 and normalized[0] == normalized[-1] and normalized[0] in "\"'`":
        normalized = normalized[1:-1].strip()
    return "_".join(normalized.replace("-", " ").split())


def _normalize_element_role_alias(value: str) -> str:
    """Map common HTML/ARIA role aliases to canonical SOM element roles."""
    aliases = {
        "a": "link",
        "anchor": "link",
        "anchors": "link",
        "links": "link",
        "button": "button",
        "buttons": "button",
        "checkboxes": "checkbox",
        "check_box": "checkbox",
        "check_boxes": "checkbox",
        "combobox": "select",
        "comboboxes": "select",
        "combo_box": "select",
        "combo_boxes": "select",
        "selectbox": "select",
        "selectboxes": "select",
        "select_box": "select",
        "select_boxes": "select",
        "dropdown": "select",
        "dropdowns": "select",
        "headings": "heading",
        "img": "image",
        "images": "image",
        "iframes": "iframe",
        "input": "text_input",
        "inputs": "text_input",
        "text": "text_input",
        "textbox": "text_input",
        "textboxes": "text_input",
        "text_input": "text_input",
        "text_inputs": "text_input",
        "paragraphs": "paragraph",
        "sections": "section",
        "groups": "group",
        "lists": "list",
        "tables": "table",
        "separators": "separator",
        "textarea": "textarea",
        "textareas": "textarea",
        "text_area": "textarea",
        "text_areas": "textarea",
        "selects": "select",
        "radios": "radio",
        "radio_button": "radio",
        "radio_buttons": "radio",
    }
    return aliases.get(value, value)


def _parse_heading_level_selector(value: str) -> Optional[int]:
    """Return the heading level for common heading selector spellings."""
    if value.startswith("heading_level"):
        suffix = value.removeprefix("heading_level").lstrip("-_:=")
    elif value.startswith("heading"):
        suffix = value.removeprefix("heading").lstrip("-_:=")
    elif value.startswith("h"):
        suffix = value[1:].lstrip("-_:=")
    else:
        return None
    return int(suffix) if suffix in "123456" else None


def _normalize_search_text(value: str) -> str:
    """Collapse whitespace, including invisible separators, for text queries."""
    return " ".join(
        value.replace("\u200b", " ").replace("\u2060", " ").replace("\ufeff", " ").split()
    )


def _label_candidates(element: SomElement) -> List[str]:
    """Return accessible labels and compiled attribute fallbacks."""
    labels = [element.label, element.text]
    if element.attrs:
        aria_label = (element.attrs.aria or {}).get("label")
        labels.extend(
            value
            for value in (
                aria_label,
                (element.attrs.aria or {}).get("description"),
                element.attrs.description,
                element.attrs.title,
                element.attrs.placeholder,
                element.attrs.alt,
            )
            if isinstance(value, str) and value.strip()
        )
    return [_normalize_label_text(value) for value in labels if isinstance(value, str) and value.strip()]


def get_action_plan_cache_key(item: Dict[str, object]) -> str:
    """Return a deterministic key for caching or comparing an action target."""
    actions = item.get("actions")
    action_values = (
        sorted(_enum_value(action).casefold() for action in actions)
        if isinstance(actions, list)
        else []
    )
    parts = [
        _compact_string(item.get("id")),
        _enum_value(item.get("role")).casefold() if item.get("role") is not None else None,
        _compact_string(item.get("label")),
        ",".join(str(action) for action in action_values) or None,
        _compact_string(item.get("name")),
        _normalize_href(item.get("href")),
        _compact_string(item.get("input_type")),
        _compact_string(item.get("group")),
        _compact_string(item.get("placeholder")),
    ]
    encoded = json.dumps(parts, separators=(",", ":"))
    return f"plasmate-action:v1:{_fnv1a32(encoded)}"


def _copy_form_context(item: Dict[str, object], region: SomRegion) -> None:
    if region.action:
        item["form_action"] = region.action
    if region.method:
        item["form_method"] = region.method
    if region.target:
        item["form_target"] = region.target
    if region.enctype:
        item["form_enctype"] = region.enctype
    if region.novalidate is not None:
        item["form_novalidate"] = region.novalidate
    if region.accept_charset:
        item["form_accept_charset"] = region.accept_charset
    if region.autocomplete:
        item["form_autocomplete"] = region.autocomplete


def get_action_plan(som: Som) -> List[Dict[str, object]]:
    """Return compact action targets for agent planning."""
    plan: List[Dict[str, object]] = []
    form_context_by_id: Dict[str, SomRegion] = {}
    for region in som.regions:
        for el in _collect_elements(region.elements):
            if el.actions:
                form_context_by_id[el.id] = region
    for el in get_interactive_elements(som):
        attrs = el.attrs
        item: Dict[str, object] = {
            "id": el.id,
            "role": el.role.value,
            "actions": [action.value for action in el.actions or []],
            "enabled": True,
        }
        candidates = _label_candidates(el)
        label = candidates[0] if candidates else None
        if label:
            item["label"] = label
        if el.html_id:
            item["html_id"] = el.html_id
        if attrs:
            if attrs.href:
                item["href"] = attrs.href
            if attrs.target:
                item["target"] = attrs.target
            if attrs.rel:
                item["rel"] = attrs.rel
            if attrs.hreflang:
                item["hreflang"] = attrs.hreflang
            if attrs.type:
                item["type"] = attrs.type
            if attrs.referrerpolicy:
                item["referrerpolicy"] = attrs.referrerpolicy
            if attrs.download is not None:
                item["download"] = attrs.download
            if attrs.name:
                item["name"] = attrs.name
            if attrs.accept:
                item["accept"] = attrs.accept
            if attrs.capture is not None:
                item["capture"] = attrs.capture
            if attrs.multiple is not None:
                item["multiple"] = attrs.multiple
            if attrs.selected_values:
                item["selected_values"] = attrs.selected_values
            if attrs.size is not None:
                item["size"] = attrs.size
            if attrs.autocomplete:
                item["autocomplete"] = attrs.autocomplete
            if attrs.inputmode:
                item["inputmode"] = attrs.inputmode
            if attrs.enterkeyhint:
                item["enterkeyhint"] = attrs.enterkeyhint
            if attrs.autocapitalize:
                item["autocapitalize"] = attrs.autocapitalize
            if attrs.dirname:
                item["dirname"] = attrs.dirname
            if attrs.form:
                item["form"] = attrs.form
            if attrs.list:
                item["list"] = attrs.list
            if attrs.popovertarget:
                item["popovertarget"] = attrs.popovertarget
            if attrs.popovertargetaction:
                item["popovertargetaction"] = attrs.popovertargetaction
            if attrs.commandfor:
                item["commandfor"] = attrs.commandfor
            if attrs.command:
                item["command"] = attrs.command
            if attrs.popover:
                item["popover"] = attrs.popover
            if attrs.button_type:
                item["button_type"] = attrs.button_type
            if attrs.formaction:
                item["formaction"] = attrs.formaction
            if attrs.formmethod:
                item["formmethod"] = attrs.formmethod
            if attrs.formenctype:
                item["formenctype"] = attrs.formenctype
            if attrs.formtarget:
                item["formtarget"] = attrs.formtarget
            if attrs.formnovalidate is not None:
                item["formnovalidate"] = attrs.formnovalidate
            if attrs.accesskey:
                item["accesskey"] = attrs.accesskey
            if attrs.title:
                item["title"] = attrs.title
            if attrs.source_role:
                item["source_role"] = attrs.source_role
            if attrs.test_id:
                item["test_id"] = attrs.test_id
            if attrs.spellcheck is not None:
                item["spellcheck"] = attrs.spellcheck
            if attrs.draggable is not None:
                item["draggable"] = attrs.draggable
            if attrs.input_type:
                item["input_type"] = attrs.input_type
            if attrs.value:
                item["value"] = attrs.value
            if attrs.placeholder:
                item["placeholder"] = attrs.placeholder
            if attrs.minlength is not None:
                item["minlength"] = attrs.minlength
            if attrs.maxlength is not None:
                item["maxlength"] = attrs.maxlength
            if attrs.min is not None:
                item["min"] = attrs.min
            if attrs.max is not None:
                item["max"] = attrs.max
            if attrs.step is not None:
                item["step"] = attrs.step
            if attrs.pattern:
                item["pattern"] = attrs.pattern
            if attrs.description:
                item["description"] = attrs.description
            if attrs.level is not None:
                item["level"] = str(attrs.level)
            if attrs.checked is not None:
                item["checked"] = attrs.checked
            elif attrs.aria and "checked" in attrs.aria:
                item["checked"] = attrs.aria["checked"]
            if attrs.aria:
                for aria_key in (
                    "expanded",
                    "readonly",
                    "pressed",
                    "selected",
                    "current",
                    "controls",
                    "haspopup",
                    "invalid",
                    "placeholder",
                    "autocomplete",
                    "active_descendant",
                    "errormessage",
                    "keyshortcuts",
                    "roledescription",
                    "busy",
                    "live",
                    "atomic",
                    "relevant",
                    "owns",
                    "flowto",
                    "details",
                    "multiline",
                    "multiselectable",
                    "orientation",
                    "sort",
                    "level",
                    "posinset",
                    "setsize",
                    "grabbed",
                    "dropeffect",
                    "valuemin",
                    "valuemax",
                    "valuenow",
                    "valuetext",
                    "label",
                    "labelledby",
                    "describedby",
                ):
                    if aria_key in attrs.aria:
                        item_key = (
                            "aria_autocomplete"
                            if aria_key == "autocomplete"
                            else "aria_placeholder"
                            if aria_key == "placeholder"
                            else "aria_label"
                            if aria_key == "label"
                            else aria_key
                        )
                        item[item_key] = attrs.aria[aria_key]
            if attrs.required is not None:
                item["required"] = attrs.required
            if attrs.readonly is not None:
                item["readonly"] = attrs.readonly
            elif attrs.aria and attrs.aria.get("readonly") is not None:
                item["readonly"] = attrs.aria["readonly"]
            if attrs.disabled is not None:
                item["disabled"] = attrs.disabled
                if attrs.disabled:
                    item["enabled"] = False
                    item["blocked_reason"] = "disabled"
            if attrs.aria_disabled is not None:
                item["aria_disabled"] = attrs.aria_disabled
                if attrs.aria_disabled and item.get("enabled") is not False:
                    item["enabled"] = False
                    item["blocked_reason"] = "aria-disabled"
            if attrs.inert is not None:
                item["inert"] = attrs.inert
                if attrs.inert:
                    item["enabled"] = False
                    item["blocked_reason"] = "inert"
            elif item.get("readonly") is True and item.get("enabled") is not False:
                item["enabled"] = False
                item["blocked_reason"] = "readonly"
            if attrs.group:
                item["group"] = attrs.group
        if el.id in form_context_by_id:
            _copy_form_context(item, form_context_by_id[el.id])
        item["cache_key"] = get_action_plan_cache_key(item)
        plan.append(item)
    return plan


def get_enabled_action_plan(som: Som) -> List[Dict[str, object]]:
    """Return compact action targets that are currently safe to offer."""
    return [item for item in get_action_plan(som) if item.get("enabled") is not False]


def get_action_plan_index(
    som: Som, *, enabled_only: bool = False
) -> Dict[str, Dict[str, object]]:
    """Return action targets indexed for replay and grouped by role/action."""
    plan = get_enabled_action_plan(som) if enabled_only else get_action_plan(som)
    index: Dict[str, Dict[str, object]] = {
        "by_id": {},
        "by_cache_key": {},
        "by_html_id": {},
        "by_test_id": {},
        "by_href": {},
        "by_href_all": {},
        "by_label": {},
        "by_role": {},
        "by_action": {},
    }
    for item in plan:
        for source_key, bucket_key in (
            ("id", "by_id"),
            ("cache_key", "by_cache_key"),
            ("html_id", "by_html_id"),
            ("test_id", "by_test_id"),
            ("label", "by_label"),
        ):
            value = item.get(source_key)
            if isinstance(value, str) and value not in index[bucket_key]:
                index[bucket_key][value] = item
        href = _normalize_href(item.get("href"))
        if href is not None:
            if href not in index["by_href"]:
                index["by_href"][href] = item
            index["by_href_all"].setdefault(href, []).append(item)
        role = item.get("role")
        if isinstance(role, str):
            index["by_role"].setdefault(role, []).append(item)
        actions = item.get("actions")
        if isinstance(actions, list):
            for action in actions:
                if isinstance(action, str):
                    index["by_action"].setdefault(action, []).append(item)
    return index


ActionTargetLookupKey = Literal[
    "auto", "id", "cache_key", "html_id", "test_id", "href", "label"
]


def find_action_target(
    som: Som,
    value: str,
    *,
    by: ActionTargetLookupKey = "auto",
    enabled_only: bool = False,
) -> Optional[Dict[str, object]]:
    """Return the compact action target matching a replay id.

    ``by="auto"`` checks SOM id, deterministic cache key, HTML id, test id,
    href, then a normalized accessible label.
    Use ``by="label"`` only when the label is unique enough for the page.
    """
    index = get_action_plan_index(som, enabled_only=enabled_only)
    plan = get_enabled_action_plan(som) if enabled_only else get_action_plan(som)
    buckets = {
        "id": "by_id",
        "cache_key": "by_cache_key",
        "html_id": "by_html_id",
        "test_id": "by_test_id",
        "href": "by_href",
        "label": "by_label",
    }
    if by == "auto":
        for bucket in ("by_id", "by_cache_key", "by_html_id", "by_test_id", "by_href"):
            lookup_value = _normalize_href(value) if bucket == "by_href" else value
            found = index[bucket].get(lookup_value)
            if found is not None:
                return found
        normalized_value = _normalize_label_text(value)
        if not normalized_value:
            return None
        found = index["by_label"].get(normalized_value)
        if found is not None:
            return found
        folded_value = normalized_value.lower()
        return next(
            (
                item
                for item in plan
                if isinstance(item.get("label"), str)
                and _normalize_label_text(item["label"]).lower() == folded_value
            ),
            None,
        )
    if by not in buckets:
        raise ValueError("by must be one of: auto, id, cache_key, html_id, test_id, href, label")
    if by != "label":
        return index[buckets[by]].get(_normalize_href(value) if by == "href" else value)
    normalized_value = _normalize_label_text(value)
    if not normalized_value:
        return None
    return next(
        (
            item
            for item in plan
            if isinstance(item.get("label"), str)
            and _normalize_label_text(item["label"]) == normalized_value
        ),
        None,
    )


def find_action_targets_by_label(
    som: Som,
    label: str,
    *,
    exact: bool = False,
    enabled_only: bool = False,
) -> List[Dict[str, object]]:
    """Return compact action targets whose accessible label matches text."""
    normalized_label = _normalize_label_text(label)
    if not normalized_label:
        return []
    plan = get_enabled_action_plan(som) if enabled_only else get_action_plan(som)
    results: List[Dict[str, object]] = []
    for item in plan:
        item_label = item.get("label")
        if not isinstance(item_label, str):
            continue
        if exact:
            if normalized_label == _normalize_label_text(item_label):
                results.append(item)
        elif normalized_label.lower() in _normalize_label_text(item_label).lower():
            results.append(item)
    return results


def find_action_targets_by_role(
    som: Som,
    role: Union[ElementRole, str],
    *,
    enabled_only: bool = False,
) -> List[Dict[str, object]]:
    """Return compact action targets matching a role or heading-level alias."""
    role_value = role.value if isinstance(role, ElementRole) else role
    normalized_role = _normalize_element_role_alias(_normalize_role_alias(role_value))
    heading_level = _parse_heading_level_selector(normalized_role)
    plan = get_enabled_action_plan(som) if enabled_only else get_action_plan(som)
    if heading_level is not None:
        return [
            item
            for item in plan
            if item.get("role") == ElementRole.HEADING.value
            and str(item.get("level")) == str(heading_level)
        ]
    index = get_action_plan_index(som, enabled_only=enabled_only)
    results = index["by_role"].get(normalized_role, [])
    return list(results) if isinstance(results, list) else []


def find_action_targets_by_action(
    som: Som,
    action: Union[ElementAction, str],
    *,
    enabled_only: bool = False,
) -> List[Dict[str, object]]:
    """Return compact action targets that expose the requested action."""
    action_value = action.value if isinstance(action, ElementAction) else action
    index = get_action_plan_index(som, enabled_only=enabled_only)
    results = index["by_action"].get(action_value, [])
    return list(results) if isinstance(results, list) else []


def find_action_target_by_id(
    som: Som, target_id: str, *, enabled_only: bool = False
) -> Optional[Dict[str, object]]:
    """Return the compact action target matching a SOM element id."""
    return find_action_target(som, target_id, by="id", enabled_only=enabled_only)


def find_action_target_by_cache_key(
    som: Som, cache_key: str, *, enabled_only: bool = False
) -> Optional[Dict[str, object]]:
    """Return the compact action target matching a deterministic cache key."""
    return find_action_target(som, cache_key, by="cache_key", enabled_only=enabled_only)


def find_action_target_by_html_id(
    som: Som, html_id: str, *, enabled_only: bool = False
) -> Optional[Dict[str, object]]:
    """Return the compact action target matching an original HTML id."""
    return find_action_target(som, html_id, by="html_id", enabled_only=enabled_only)


def find_action_target_by_test_id(
    som: Som, test_id: str, *, enabled_only: bool = False
) -> Optional[Dict[str, object]]:
    """Return the compact action target matching a test locator attribute."""
    return find_action_target(som, test_id, by="test_id", enabled_only=enabled_only)


def find_action_target_by_href(
    som: Som, href: str, *, enabled_only: bool = False
) -> Optional[Dict[str, object]]:
    """Return the first compact action target with an exact href match."""
    return find_action_target(som, href, by="href", enabled_only=enabled_only)


def find_action_targets_by_href(
    som: Som, href: str, *, enabled_only: bool = False
) -> List[Dict[str, object]]:
    """Return compact action targets whose href matches exactly."""
    normalized_href = _normalize_href(href)
    if normalized_href is None:
        return []
    index = get_action_plan_index(som, enabled_only=enabled_only)
    matches = index["by_href_all"].get(normalized_href, [])
    return list(matches) if isinstance(matches, list) else []


def find_action_target_by_label(
    som: Som, label: str, *, enabled_only: bool = False
) -> Optional[Dict[str, object]]:
    """Return the first compact action target matching an exact accessible label."""
    return find_action_target(som, label, by="label", enabled_only=enabled_only)


def get_links(som: Som) -> List[Dict[str, Optional[str]]]:
    """Extract all links as dicts with text, href, and id."""
    links: List[Dict[str, Optional[str]]] = []
    for el in find_by_role(som, ElementRole.LINK):
        href = el.attrs.href if el.attrs else None
        links.append({"text": el.text or el.label, "href": href, "id": el.id})
    return links


def get_forms(som: Som) -> List[SomRegion]:
    """Get all form regions."""
    return [r for r in som.regions if r.role == RegionRole.FORM]


def get_inputs(som: Som) -> List[SomElement]:
    """Get all input elements (text_input, textarea, select, checkbox, radio)."""
    input_roles = {
        ElementRole.TEXT_INPUT,
        ElementRole.TEXTAREA,
        ElementRole.SELECT,
        ElementRole.CHECKBOX,
        ElementRole.RADIO,
    }
    return [el for el in get_all_elements(som) if el.role in input_roles]


def get_headings(som: Som) -> List[Dict[str, object]]:
    """Extract heading hierarchy as a list of dicts with level, text, and id."""
    headings: List[Dict[str, object]] = []
    for el in find_by_role(som, ElementRole.HEADING):
        level = el.attrs.level if el.attrs else None
        headings.append({"level": level, "text": el.text, "id": el.id})
    return headings


def _visible_text_parts(el: SomElement) -> List[str]:
    """Return element text plus compiled list items, select options, table captions, and table headers/rows."""
    parts: List[str] = []
    if el.text:
        parts.append(el.text)
    elif el.label:
        parts.append(el.label)
    if el.attrs:
        if el.attrs.items:
            for item in el.attrs.items:
                if item.text:
                    parts.append(item.text)
        if el.attrs.options:
            for option in el.attrs.options:
                if option.text:
                    parts.append(option.text)
        if el.attrs.caption:
            parts.append(el.attrs.caption)
        if el.attrs.headers:
            parts.append(" | ".join(el.attrs.headers))
        if isinstance(el.attrs.rows, list):
            for row in el.attrs.rows:
                if row:
                    parts.append(" | ".join(row))
    return parts


def get_text(som: Som) -> str:
    """Extract all visible text content from the SOM."""
    parts: List[str] = []
    for el in get_all_elements(som):
        parts.extend(_visible_text_parts(el))
    return "\n".join(parts)


def get_text_by_region(som: Som) -> List[Dict[str, object]]:
    """Extract text grouped by region."""
    results: List[Dict[str, object]] = []
    for region in som.regions:
        texts: List[str] = []
        for el in _collect_elements(region.elements):
            texts.extend(_visible_text_parts(el))
        results.append({
            "region_id": region.id,
            "role": region.role.value,
            "label": region.label,
            "text": "\n".join(texts),
        })
    return results


def get_compression_ratio(som: Som) -> float:
    """Return html_bytes / som_bytes compression ratio."""
    if som.meta.som_bytes == 0:
        return float("inf")
    return som.meta.html_bytes / som.meta.som_bytes


def get_token_estimate(som: Som) -> int:
    """Estimate token count from SOM bytes using a ~4-bytes/token heuristic."""
    return (som.meta.som_bytes + 3) // 4


def to_markdown(som: Som) -> str:
    """Convert a SOM object to readable markdown."""
    lines: List[str] = []
    lines.append(f"# {som.title}")
    lines.append(f"URL: {som.url}")
    lines.append("")

    for region in som.regions:
        role_label = region.role.value.title()
        if region.label:
            lines.append(f"## {role_label}: {region.label}")
        else:
            lines.append(f"## {role_label}")
        lines.append("")

        for el in _collect_elements(region.elements):
            _element_to_markdown(el, lines)

        lines.append("")

    return "\n".join(lines)


def _element_to_markdown(el: SomElement, lines: List[str]) -> None:
    """Append markdown for a single element."""
    role = el.role

    if role == ElementRole.HEADING:
        level = el.attrs.level if el.attrs and el.attrs.level else 1
        prefix = "#" * (level + 2)  # offset by 2 since region is ##
        lines.append(f"{prefix} {el.text or ''}")
    elif role == ElementRole.PARAGRAPH:
        lines.append(el.text or "")
        lines.append("")
    elif role == ElementRole.LINK:
        href = el.attrs.href if el.attrs else "#"
        lines.append(f"[{el.text or el.label or ''}]({href})")
    elif role == ElementRole.BUTTON:
        lines.append(f"[Button: {el.text or ''}]")
    elif role == ElementRole.IMAGE:
        alt = el.attrs.alt if el.attrs else ""
        src = el.attrs.src if el.attrs else ""
        lines.append(f"![{alt}]({src})")
    elif role in (ElementRole.TEXT_INPUT, ElementRole.TEXTAREA):
        label = el.label or ""
        placeholder = ""
        if el.attrs and el.attrs.placeholder:
            placeholder = f' placeholder="{el.attrs.placeholder}"'
        lines.append(f"[Input: {label}{placeholder}]")
    elif role == ElementRole.SELECT:
        lines.append(f"[Select: {el.label or el.text or ''}]")
        if el.attrs and el.attrs.options:
            for option in el.attrs.options:
                if option.text:
                    lines.append(f"- {option.text}")
    elif role in (ElementRole.CHECKBOX, ElementRole.RADIO):
        checked = ""
        if el.attrs and el.attrs.checked:
            checked = "x"
        lines.append(f"[{checked}] {el.text or el.label or ''}")
    elif role == ElementRole.LIST:
        if el.attrs and el.attrs.items:
            for item in el.attrs.items:
                lines.append(f"- {item.text}")
    elif role == ElementRole.TABLE:
        emitted = False
        if el.attrs:
            if el.attrs.caption:
                lines.append(el.attrs.caption)
                lines.append("")
                emitted = True
            headers = el.attrs.headers or []
            if headers:
                lines.append("| " + " | ".join(headers) + " |")
                lines.append("| " + " | ".join("---" for _ in headers) + " |")
                emitted = True
            for row in el.attrs.rows if isinstance(el.attrs.rows, list) else []:
                if row:
                    lines.append("| " + " | ".join(row) + " |")
                    emitted = True
        elif el.text:
            lines.append(el.text)
            emitted = True
        if emitted:
            lines.append("")
    elif role == ElementRole.SEPARATOR:
        lines.append("---")
    else:
        if el.text:
            lines.append(el.text)


def filter_elements(
    som: Som, predicate: Callable[[SomElement], bool]
) -> List[SomElement]:
    """Filter all elements using a predicate function."""
    return [el for el in get_all_elements(som) if predicate(el)]
