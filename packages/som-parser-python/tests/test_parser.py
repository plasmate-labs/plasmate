"""Tests for som-parser package."""

import json
from pathlib import Path

import pytest

from som_parser import (
    ElementAction,
    ElementRole,
    RegionRole,
    SemanticHint,
    Som,
    SomElement,
    SomElementAttrs,
    SomRegion,
    SomShadowRoot,
    filter_elements,
    find_action_target,
    find_action_target_by_cache_key,
    find_action_target_by_href,
    find_action_target_by_html_id,
    find_action_target_by_id,
    find_action_target_by_label,
    find_action_target_by_test_id,
    find_action_targets_by_action,
    find_action_targets_by_href,
    find_action_targets_by_label,
    find_action_targets_by_role,
    find_by_action,
    find_by_hint,
    find_by_html_id,
    find_by_id,
    find_by_label,
    find_by_role,
    find_by_test_id,
    find_by_text,
    from_plasmate,
    get_action_plan,
    get_action_plan_cache_key,
    get_action_plan_index,
    get_enabled_action_plan,
    get_all_elements,
    get_compression_ratio,
    get_token_estimate,
    get_forms,
    get_headings,
    get_inputs,
    get_interactive_elements,
    get_links,
    get_text,
    get_text_by_region,
    is_valid_som,
    parse_som,
    to_markdown,
)

FIXTURE_SOM = {
    "som_version": "0.1",
    "url": "https://example.com/",
    "title": "Example Domain",
    "lang": "en",
    "regions": [
        {
            "id": "r_nav",
            "role": "navigation",
            "elements": [
                {
                    "id": "e_1",
                    "role": "link",
                    "html_id": "home-link",
                    "text": "Home",
                    "actions": ["click"],
                    "attrs": {"href": "/"},
                },
                {
                    "id": "e_2",
                    "role": "link",
                    "text": "About",
                    "actions": ["click"],
                    "attrs": {"href": "/about"},
                },
            ],
        },
        {
            "id": "r_content",
            "role": "content",
            "elements": [
                {
                    "id": "e_3",
                    "role": "heading",
                    "text": "Welcome",
                    "attrs": {"level": 1},
                },
                {
                    "id": "e_4",
                    "role": "paragraph",
                    "text": "This is a test page.",
                },
                {
                    "id": "e_5",
                    "role": "link",
                    "text": "Learn more",
                    "actions": ["click"],
                    "attrs": {"href": "https://example.org"},
                },
                {
                    "id": "e_6",
                    "role": "image",
                    "attrs": {"src": "/logo.png", "alt": "Logo"},
                },
            ],
        },
        {
            "id": "r_form",
            "role": "form",
            "action": "/search",
            "method": "GET",
            "elements": [
                {
                    "id": "e_7",
                    "role": "text_input",
                    "label": "Search",
                    "actions": ["type", "clear"],
                    "attrs": {"input_type": "text", "name": "q", "placeholder": "Search..."},
                    "hints": ["required"],
                },
                {
                    "id": "e_8",
                    "role": "button",
                    "text": "Go",
                    "actions": ["click"],
                },
            ],
        },
    ],
    "meta": {
        "html_bytes": 5000,
        "som_bytes": 800,
        "element_count": 8,
        "interactive_count": 5,
    },
}

REPO_ROOT = Path(__file__).resolve().parents[3]


def _load_action_availability_fixture():
    fixture_dir = REPO_ROOT / "integrations" / "fixtures"
    som_payload = json.loads((fixture_dir / "action-availability.som.json").read_text())
    expected = json.loads((fixture_dir / "action-availability.expected.json").read_text())
    return parse_som(som_payload), expected["action_targets"]


@pytest.fixture
def som() -> Som:
    return parse_som(FIXTURE_SOM)


@pytest.fixture
def som_json() -> str:
    return json.dumps(FIXTURE_SOM)


# --- Parser tests ---


class TestParseSom:
    def test_saved_json_bytes(self):
        data = json.dumps(FIXTURE_SOM).encode("utf-8")
        assert is_valid_som(data)
        assert parse_som(data).title == "Example Domain"

    def test_parse_dict(self, som: Som):
        assert isinstance(som, Som)
        assert som.title == "Example Domain"
        assert som.url == "https://example.com/"
        assert som.som_version == "0.1"
        assert som.lang == "en"
        assert len(som.regions) == 3

    def test_parse_json_string(self, som_json: str):
        result = parse_som(som_json)
        assert isinstance(result, Som)
        assert result.title == "Example Domain"

    def test_parse_numeric_range_constraints(self):
        payload = {**FIXTURE_SOM}
        payload["regions"] = [
            {
                **FIXTURE_SOM["regions"][2],
                "elements": [
                    {
                        "id": "e_range",
                        "role": "text_input",
                        "attrs": {
                            "input_type": "range",
                            "min": 0.5,
                            "max": 100.5,
                            "step": 2.5,
                        },
                    }
                ],
            }
        ]
        result = parse_som(payload)
        attrs = result.regions[0].elements[0].attrs
        assert attrs.min == 0.5
        assert attrs.max == 100.5
        assert attrs.step == 2.5

    def test_parse_image_srcset(self):
        payload = {**FIXTURE_SOM}
        payload["regions"] = [
            {
                "id": "r_content",
                "role": "content",
                "elements": [
                    {
                        "id": "e_image",
                        "role": "image",
                        "attrs": {
                            "src": "/hero.png",
                            "srcset": "/hero.png 1x, /hero@2x.png 2x",
                            "sizes": "(max-width: 600px) 100vw, 50vw",
                        },
                    }
                ],
            }
        ]

        result = parse_som(payload)
        attrs = result.regions[0].elements[0].attrs
        assert attrs is not None
        assert attrs.srcset == "/hero.png 1x, /hero@2x.png 2x"
        assert attrs.sizes == "(max-width: 600px) 100vw, 50vw"

    def test_parse_invalid_json_string(self):
        with pytest.raises(ValueError, match="Invalid JSON"):
            parse_som("not valid json {{{")

    def test_parse_invalid_schema(self):
        with pytest.raises(Exception):
            parse_som({"not": "a som"})

    def test_parse_wrong_type(self):
        with pytest.raises(TypeError):
            parse_som(42)  # type: ignore

    def test_regions_parsed(self, som: Som):
        assert som.regions[0].role == RegionRole.NAVIGATION
        assert som.regions[1].role == RegionRole.CONTENT
        assert som.regions[2].role == RegionRole.FORM

    def test_elements_parsed(self, som: Som):
        nav_elements = som.regions[0].elements
        assert len(nav_elements) == 2
        assert nav_elements[0].role == ElementRole.LINK
        assert nav_elements[0].html_id == "home-link"
        assert nav_elements[0].text == "Home"

    def test_case_insensitive_enum_values(self):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][0]["role"] = "NAVIGATION"
        payload["regions"][0]["elements"][0]["role"] = "LINK"
        payload["regions"][0]["elements"][0]["actions"] = ["CLICK"]
        payload["regions"][0]["elements"][0]["hints"] = ["PRIMARY"]

        result = parse_som(payload)

        element = result.regions[0].elements[0]
        assert result.regions[0].role == RegionRole.NAVIGATION
        assert element.role == ElementRole.LINK
        assert element.actions == [ElementAction.CLICK]
        assert element.hints == [SemanticHint.PRIMARY]

    def test_group_role_and_legend_attr_parse(self):
        payload = {
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_form",
                    "role": "form",
                    "elements": [
                        {
                            "id": "e_group",
                            "role": "group",
                            "label": "Contact preference",
                            "attrs": {"legend": "Contact preference", "disabled": True},
                        }
                    ],
                }
            ],
        }
        som = parse_som(payload)
        group = som.regions[0].elements[0]
        assert group.role == ElementRole.GROUP
        assert group.attrs is not None
        assert group.attrs.legend == "Contact preference"
        assert group.attrs.disabled is True

    def test_meta_parsed(self, som: Som):
        assert som.meta.html_bytes == 5000
        assert som.meta.som_bytes == 800
        assert som.meta.element_count == 8
        assert som.meta.interactive_count == 5

    def test_form_region_attrs(self, som: Som):
        form = som.regions[2]
        assert form.action == "/search"
        assert form.method == "GET"


class TestIsValidSom:
    def test_valid(self):
        assert is_valid_som(FIXTURE_SOM) is True

    def test_valid_string(self):
        assert is_valid_som(json.dumps(FIXTURE_SOM)) is True

    def test_invalid_dict(self):
        assert is_valid_som({"bad": "data"}) is False

    def test_invalid_string(self):
        assert is_valid_som("nope") is False

    def test_invalid_type(self):
        assert is_valid_som(123) is False


class TestFromPlasmate:
    @pytest.mark.parametrize("envelope", [False, True])
    def test_saved_fetch_page_response(self, envelope):
        result = {"content": [{"type": "text", "text": json.dumps(FIXTURE_SOM)}]}
        response = {"jsonrpc": "2.0", "id": 1, "result": result} if envelope else result
        som = from_plasmate(json.dumps(response).encode())
        assert find_action_target(som, "home-link", by="html_id")["id"] == "e_1"

    def test_rejects_failed_fetch_page(self):
        result = {"isError": True, "content": [{"type": "text", "text": json.dumps(FIXTURE_SOM)}]}
        with pytest.raises(ValueError):
            from_plasmate(json.dumps(result))

    def test_non_json_tool_text_does_not_hide_a_valid_page(self):
        log = {"content": [{"type": "text", "text": "Done."}]}
        output = json.dumps(FIXTURE_SOM) + "\n" + json.dumps(log)
        assert from_plasmate(output).title == "Example Domain"

    def test_subprocess_bytes(self):
        page = {**FIXTURE_SOM, "title": "Café"}
        payload = json.dumps({"som": page}, ensure_ascii=False)
        output = f"Starting...\n{payload}\nDone.".encode("utf-8")
        assert from_plasmate(output).title == "Café"

    def test_direct_som(self):
        result = from_plasmate(json.dumps(FIXTURE_SOM))
        assert result.title == "Example Domain"

    def test_wrapped_som(self):
        wrapped = json.dumps({"som": FIXTURE_SOM})
        result = from_plasmate(wrapped)
        assert result.title == "Example Domain"

    def test_mixed_output(self):
        output = f"Fetching https://example.com/...\n{json.dumps(FIXTURE_SOM)}\nDone."
        result = from_plasmate(output)
        assert result.title == "Example Domain"

    def test_wrapped_mixed_output(self):
        output = f"Fetching...\n{json.dumps({'som': FIXTURE_SOM})}\nDone."
        result = from_plasmate(output)
        assert result.title == "Example Domain"

    def test_uses_last_valid_som_when_progress_records_are_json(self):
        output = "\n".join(
            [
                json.dumps({"progress": "starting"}),
                json.dumps(FIXTURE_SOM),
                json.dumps({"progress": "done"}),
            ]
        )

        result = from_plasmate(output)

        assert result.title == "Example Domain"

    def test_invalid_json(self):
        with pytest.raises(ValueError, match="No JSON object"):
            from_plasmate("not json")


# --- Query tests ---


class TestGetAllElements:
    def test_count(self, som: Som):
        elements = get_all_elements(som)
        assert len(elements) == 8

    def test_all_have_ids(self, som: Som):
        elements = get_all_elements(som)
        ids = [el.id for el in elements]
        assert ids == ["e_1", "e_2", "e_3", "e_4", "e_5", "e_6", "e_7", "e_8"]

    def test_includes_shadow_root_elements(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_content",
                        "role": "content",
                        "elements": [
                            {
                                "id": "host",
                                "role": "section",
                                "shadow": {
                                    "mode": "open",
                                    "elements": [
                                        {
                                            "id": "shadow_action",
                                            "role": "button",
                                            "text": "Shadow Save",
                                            "actions": ["click"],
                                        }
                                    ],
                                },
                            }
                        ],
                    }
                ],
            }
        )
        assert isinstance(som.regions[0].elements[0].shadow, SomShadowRoot)
        assert [el.id for el in get_all_elements(som)] == ["host", "shadow_action"]


class TestFindByRole:
    def test_links(self, som: Som):
        links = find_by_role(som, ElementRole.LINK)
        assert len(links) == 3

    def test_string_role(self, som: Som):
        links = find_by_role(som, "link")
        assert len(links) == 3

    def test_headings(self, som: Som):
        headings = find_by_role(som, ElementRole.HEADING)
        assert len(headings) == 1
        assert headings[0].text == "Welcome"

    def test_buttons(self, som: Som):
        buttons = find_by_role(som, ElementRole.BUTTON)
        assert len(buttons) == 1
        assert buttons[0].text == "Go"

    def test_no_results(self, som: Som):
        tables = find_by_role(som, ElementRole.TABLE)
        assert tables == []

    def test_matches_serialized_role_case_insensitively(self, som: Som):
        uppercase_button = SomElement.model_construct(
            id="e_upper_button", role="BUTTON", text="Uppercase"
        )
        uppercase_region = SomRegion.model_construct(
            id="r_upper_button", role="MAIN", elements=[uppercase_button]
        )
        som = som.model_copy(update={"regions": [*som.regions, uppercase_region]})

        assert [el.id for el in find_by_role(som, "BUTTON")] == [
            "e_8",
            "e_upper_button",
        ]

    def test_accepts_common_role_aliases(self, som: Som):
        assert [el.id for el in find_by_role(som, "anchor")] == ["e_1", "e_2", "e_5"]
        assert [el.id for el in find_by_role(som, "buttons")] == ["e_8"]
        assert [el.id for el in find_by_role(som, "role = text input")] == ["e_7"]
        assert [el.id for el in find_by_role(som, "links")] == ["e_1", "e_2", "e_5"]
        assert [el.id for el in find_by_role(som, "text inputs")] == ["e_7"]

    def test_accepts_plural_aliases_for_non_interactive_roles(self, som: Som):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][1]["elements"].extend(
            {"id": f"e_{role}", "role": role}
            for role in ("paragraph", "section", "group", "list", "table", "separator", "iframe")
        )
        som = parse_som(payload)

        for alias, role in (
            ("paragraphs", "paragraph"),
            ("sections", "section"),
            ("groups", "group"),
            ("lists", "list"),
            ("tables", "table"),
            ("separators", "separator"),
            ("iframes", "iframe"),
        ):
            matches = find_by_role(som, alias)
            assert f"e_{role}" in [el.id for el in matches], alias
            assert all(el.role.value == role for el in matches), alias

        assert [el.id for el in find_by_role(som, "textbox")] == ["e_7"]

    def test_accepts_select_control_aliases(self, som: Som):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][2]["elements"].append(
            {
                "id": "e_select",
                "role": "select",
                "actions": ["select"],
                "attrs": {"options": [{"text": "One", "value": "one"}]},
            }
        )
        som = parse_som(payload)

        for alias in ("selectbox", "select boxes", "dropdowns"):
            assert [el.id for el in find_by_role(som, alias)] == ["e_select"], alias

    def test_accepts_heading_level_aliases(self, som: Som):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][1]["elements"].append(
            {"id": "e_heading_2", "role": "heading", "attrs": {"level": 2}}
        )
        som = parse_som(payload)

        for alias in (
            "h2",
            "heading-2",
            "heading 2",
            "heading level 2",
            "heading level: 2",
            "role:heading-2",
            "role:heading level 2",
            "role=heading level=2",
        ):
            assert [el.id for el in find_by_role(som, alias)] == ["e_heading_2"], alias


class TestFindById:
    def test_found(self, som: Som):
        el = find_by_id(som, "e_3")
        assert el is not None
        assert el.text == "Welcome"
        assert el.role == ElementRole.HEADING

    def test_not_found(self, som: Som):
        assert find_by_id(som, "nonexistent") is None

    def test_finds_shadow_root_element(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_content",
                        "role": "content",
                        "elements": [
                            {
                                "id": "host",
                                "role": "section",
                                "shadow": {
                                    "mode": "open",
                                    "elements": [
                                        {
                                            "id": "shadow_link",
                                            "role": "link",
                                            "text": "Shadow Docs",
                                            "actions": ["click"],
                                            "attrs": {"href": "/shadow-docs"},
                                        }
                                    ],
                                },
                            }
                        ],
                    }
                ],
            }
        )
        assert find_by_id(som, "shadow_link").text == "Shadow Docs"


class TestFindByHtmlId:
    def test_found(self, som: Som):
        el = find_by_html_id(som, "home-link")
        assert el is not None
        assert el.id == "e_1"

    def test_not_found(self, som: Som):
        assert find_by_html_id(som, "missing-id") is None


class TestFindByLabel:
    def test_finds_label_only_controls(self, som: Som):
        results = find_by_label(som, "search")
        assert [el.id for el in results] == ["e_7"]

    def test_exact_label_match_is_case_sensitive(self, som: Som):
        assert [el.id for el in find_by_label(som, "Search", exact=True)] == ["e_7"]
        assert find_by_label(som, "search", exact=True) == []

    def test_matches_compiled_label_fallbacks_and_normalizes_whitespace(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_11",
                role=ElementRole.BUTTON,
                attrs=SomElementAttrs(title="Account settings"),
            )
        )
        som.regions[1].elements.append(
            SomElement(
                id="e_12",
                role=ElementRole.BUTTON,
                label="Billing\n settings",
            )
        )

        assert [el.id for el in find_by_label(som, "settings")] == ["e_11", "e_12"]
        assert [el.id for el in find_by_label(som, "Billing settings", exact=True)] == ["e_12"]

    def test_matches_compiled_description_fallback(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_description",
                role=ElementRole.TEXT_INPUT,
                attrs={"description": "Password requirements"},
            )
        )

        assert [el.id for el in find_by_label(som, "requirements")] == [
            "e_description"
        ]

    def test_empty_labels_do_not_match_every_labeled_element(self, som: Som):
        assert find_by_label(som, "") == []
        assert find_by_label(som, " \n\t ") == []

    def test_ignores_invisible_zero_width_separators(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_zero_width",
                role=ElementRole.BUTTON,
                label="Save\u200bchanges",
            )
        )

        assert [el.id for el in find_by_label(som, "save changes")] == ["e_zero_width"]
        assert [el.id for el in find_by_label(som, "Save changes", exact=True)] == [
            "e_zero_width"
        ]

    def test_ignores_word_joiners_in_labels_and_text(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_word_joiner",
                role=ElementRole.BUTTON,
                label="Save\u2060changes",
            )
        )

        assert [el.id for el in find_by_label(som, "Save changes", exact=True)] == [
            "e_word_joiner"
        ]
        assert [el.id for el in find_by_text(som, "Save changes", exact=True)] == [
            "e_word_joiner"
        ]


class TestFindByText:
    def test_substring(self, som: Som):
        results = find_by_text(som, "home")
        assert len(results) == 1
        assert results[0].id == "e_1"

    def test_case_insensitive(self, som: Som):
        results = find_by_text(som, "WELCOME")
        assert len(results) == 1

    def test_exact_match(self, som: Som):
        results = find_by_text(som, "Home", exact=True)
        assert len(results) == 1

    def test_exact_match_in_compiled_metadata(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_metadata",
                role=ElementRole.BUTTON,
                attrs={"description": "Confirm purchase"},
            )
        )
        assert [el.id for el in find_by_text(som, "Confirm purchase", exact=True)] == [
            "e_metadata"
        ]

    def test_matches_aria_label_metadata(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_aria_label",
                role=ElementRole.BUTTON,
                attrs={"aria": {"label": "Open settings"}},
            )
        )
        assert [el.id for el in find_by_text(som, "settings")] == ["e_aria_label"]

    def test_matches_aria_description_metadata(self, som: Som):
        som.regions[1].elements.append(
            SomElement(
                id="e_aria_description",
                role=ElementRole.TEXT_INPUT,
                attrs={"aria": {"description": "Password requirements"}},
            )
        )
        assert [el.id for el in find_by_text(som, "password requirements")] == [
            "e_aria_description"
        ]

    def test_exact_no_match(self, som: Som):
        results = find_by_text(som, "home", exact=True)
        assert len(results) == 0

    def test_label_match(self, som: Som):
        results = find_by_text(som, "search")
        assert len(results) == 1
        assert results[0].id == "e_7"

    def test_normalizes_whitespace_and_zero_width_separators(self, som: Som):
        som.regions[1].elements.append(
            SomElement(id="e_11", role=ElementRole.PARAGRAPH, text="hello\u200b   world")
        )

        assert [el.id for el in find_by_text(som, "hello world")] == ["e_11"]
        assert [el.id for el in find_by_text(som, "hello world", exact=True)] == ["e_11"]

    def test_no_match(self, som: Som):
        results = find_by_text(som, "xyznonexistent")
        assert len(results) == 0

    def test_empty_query_does_not_match_every_element(self, som: Som):
        assert find_by_text(som, "") == []
        assert find_by_text(som, " \n\t ") == []

    def test_finds_shadow_root_text(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_content",
                        "role": "content",
                        "elements": [
                            {
                                "id": "host",
                                "role": "section",
                                "shadow": {
                                    "mode": "open",
                                    "elements": [
                                        {
                                            "id": "shadow_text",
                                            "role": "paragraph",
                                            "text": "Inside shadow root",
                                        }
                                    ],
                                },
                            }
                        ],
                    }
                ],
            }
        )
        assert find_by_text(som, "inside shadow")[0].id == "shadow_text"

    def test_finds_compiled_list_items(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_list",
                            "role": "list",
                            "attrs": {
                                "ordered": False,
                                "items": [
                                    {"text": "Install"},
                                    {"text": "Configure"},
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        results = find_by_text(som, "install")
        assert [el.id for el in results] == ["e_list"]
        assert [el.id for el in find_by_text(som, "Configure", exact=True)] == ["e_list"]
        assert find_by_text(som, "configure", exact=True) == []

    def test_finds_compiled_table_rows(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_main",
                        "role": "main",
                        "elements": [
                            {
                                "id": "e_table",
                                "role": "table",
                                "attrs": {
                                    "headers": ["Plan", "Price"],
                                    "rows": [
                                        ["Starter", "$9"],
                                        ["Pro", "$29"],
                                    ],
                                },
                            }
                        ],
                    }
                ],
                "meta": {
                    "html_bytes": 100,
                    "som_bytes": 50,
                    "element_count": 1,
                    "interactive_count": 0,
                },
            }
        )

        assert [el.id for el in find_by_text(som, "starter")] == ["e_table"]
        assert [el.id for el in find_by_text(som, "Pro", exact=True)] == ["e_table"]
        assert find_by_text(som, "pro", exact=True) == []

    def test_finds_compiled_table_captions(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_main",
                        "role": "main",
                        "elements": [
                            {
                                "id": "e_table",
                                "role": "table",
                                "attrs": {
                                    "caption": "Plans",
                                    "headers": ["Plan", "Price"],
                                    "rows": [
                                        ["Starter", "$9"],
                                        ["Pro", "$29"],
                                    ],
                                },
                            }
                        ],
                    }
                ],
                "meta": {
                    "html_bytes": 100,
                    "som_bytes": 50,
                    "element_count": 1,
                    "interactive_count": 0,
                },
            }
        )

        assert [el.id for el in find_by_text(som, "plans")] == ["e_table"]
        assert [el.id for el in find_by_text(som, "Plans", exact=True)] == ["e_table"]
        assert find_by_text(som, "plans", exact=True) == []

    def test_finds_compiled_select_options(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_main",
                        "role": "main",
                        "elements": [
                            {
                                "id": "e_select",
                                "role": "select",
                                "attrs": {
                                    "options": [
                                        {"value": "us", "text": "United States"},
                                        {"value": "ca", "text": "Canada"},
                                    ],
                                },
                            }
                        ],
                    }
                ],
                "meta": {
                    "html_bytes": 100,
                    "som_bytes": 50,
                    "element_count": 1,
                    "interactive_count": 0,
                },
            }
        )

        assert [el.id for el in find_by_text(som, "united states")] == ["e_select"]
        assert [el.id for el in find_by_text(som, "Canada", exact=True)] == ["e_select"]
        assert find_by_text(som, "canada", exact=True) == []
        assert find_by_text(som, "nonexistent") == []


class TestGetInteractiveElements:
    def test_count(self, som: Som):
        interactive = get_interactive_elements(som)
        assert len(interactive) == 5

    def test_all_have_actions(self, som: Som):
        interactive = get_interactive_elements(som)
        for el in interactive:
            assert el.actions is not None
            assert len(el.actions) > 0

    def test_includes_shadow_root_actions(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_content",
                        "role": "content",
                        "elements": [
                            {
                                "id": "host",
                                "role": "section",
                                "shadow": {
                                    "mode": "open",
                                    "elements": [
                                        {
                                            "id": "shadow_button",
                                            "role": "button",
                                            "text": "Confirm",
                                            "actions": ["click"],
                                        }
                                    ],
                                },
                            }
                        ],
                    }
                ],
            }
        )
        assert [el.id for el in get_interactive_elements(som)] == ["shadow_button"]


class TestFindByAction:
    def test_finds_clickable_elements(self, som: Som):
        clickable = find_by_action(som, "click")
        assert [el.id for el in clickable] == ["e_1", "e_2", "e_5", "e_8"]

    def test_finds_typed_elements(self, som: Som):
        typed = find_by_action(som, ElementAction.TYPE)
        assert [el.id for el in typed] == ["e_7"]

    def test_matches_serialized_action_case_insensitively(self, som: Som):
        uppercase_button = SomElement.model_construct(
            id="e_upper_action", role="BUTTON", actions=["CLICK"]
        )
        uppercase_region = SomRegion.model_construct(
            id="r_upper_action", role="MAIN", elements=[uppercase_button]
        )
        som = som.model_copy(update={"regions": [*som.regions, uppercase_region]})

        assert [el.id for el in find_by_action(som, "CLICK")] == [
            "e_1",
            "e_2",
            "e_5",
            "e_8",
            "e_upper_action",
        ]


class TestFindByHint:
    def test_finds_required_elements(self, som: Som):
        required = find_by_hint(som, "required")
        assert [el.id for el in required] == ["e_7"]

    def test_returns_empty_for_missing_hint(self, som: Som):
        assert find_by_hint(som, SemanticHint.DANGER) == []

    def test_matches_serialized_hint_case_insensitively(self, som: Som):
        uppercase_required = SomElement.model_construct(
            id="e_upper_hint", role="TEXT_INPUT", hints=["REQUIRED"]
        )
        uppercase_region = SomRegion.model_construct(
            id="r_upper_hint", role="MAIN", elements=[uppercase_required]
        )
        som = som.model_copy(update={"regions": [*som.regions, uppercase_region]})

        assert [el.id for el in find_by_hint(som, "REQUIRED")] == [
            "e_7",
            "e_upper_hint",
        ]


class TestGetActionPlan:
    def test_preserves_zero_valued_numeric_range_step(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_range",
                        "role": "main",
                        "elements": [
                            {
                                "id": "e_zero_step",
                                "role": "text_input",
                                "actions": ["type"],
                                "attrs": {"input_type": "range", "min": 0, "max": 1, "step": 0},
                            }
                        ],
                    }
                ],
            }
        )

        [target] = get_action_plan(som)
        assert target["min"] == 0
        assert target["max"] == 1
        assert target["step"] == 0

    def test_skips_blank_labels_before_using_compiled_fallbacks(self):
        som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_blank_label_action",
                        "role": "main",
                        "elements": [
                            {
                                "id": "blank-label-action",
                                "role": "button",
                                "label": "  \n\t",
                                "text": "Fallback text",
                                "actions": ["click"],
                                "attrs": {"title": "Fallback title"},
                            }
                        ],
                    }
                ],
            }
        )

        [target] = get_action_plan(som)
        assert target["label"] == "Fallback text"
        assert find_action_target_by_label(som, "Fallback text")["id"] == "blank-label-action"

    def test_uses_compiled_label_fallback_for_action_targets(self):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][1]["elements"].append(
            {
                "id": "e_11",
                "role": "button",
                "actions": ["click"],
                "attrs": {"title": "Account settings"},
            }
        )

        som = parse_som(payload)

        matches = find_action_targets_by_label(som, "settings")

        assert [target["id"] for target in matches] == ["e_11"]
        assert matches[0]["label"] == "Account settings"

    def test_uses_aria_description_for_action_targets(self):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][1]["elements"].append(
            {
                "id": "e_12",
                "role": "button",
                "actions": ["click"],
                "attrs": {"aria": {"description": "Save changes"}},
            }
        )

        som = parse_som(payload)

        matches = find_action_targets_by_label(som, "save changes")

        assert [target["id"] for target in matches] == ["e_12"]

    def test_returns_compact_action_targets(self, som: Som):
        plan = get_action_plan(som)
        assert plan[0] == {
            "id": "e_1",
            "role": "link",
            "actions": ["click"],
            "enabled": True,
            "label": "Home",
            "html_id": "home-link",
            "href": "/",
            "cache_key": "plasmate-action:v1:4f5af432",
        }
        assert plan[-2] == {
            "id": "e_7",
            "role": "text_input",
            "actions": ["type", "clear"],
            "enabled": True,
            "label": "Search",
            "name": "q",
            "input_type": "text",
            "placeholder": "Search...",
            "form_action": "/search",
            "form_method": "GET",
            "cache_key": "plasmate-action:v1:0b6b537f",
        }

    def test_marks_disabled_targets_unavailable(self):
        disabled_som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_form",
                        "role": "form",
                        "elements": [
                            {
                                "id": "locked",
                                "role": "button",
                                "text": "Archive",
                                "actions": ["click"],
                                "attrs": {"disabled": True},
                            }
                        ],
                    }
                ],
                "meta": {
                    "html_bytes": 100,
                    "som_bytes": 50,
                    "element_count": 1,
                    "interactive_count": 1,
                },
            }
        )

        assert get_action_plan(disabled_som) == [
            {
                "id": "locked",
                "role": "button",
                "actions": ["click"],
                "enabled": False,
                "label": "Archive",
                "disabled": True,
                "blocked_reason": "disabled",
                "cache_key": "plasmate-action:v1:2de92b9a",
            }
        ]

    def test_marks_aria_disabled_targets_unavailable(self):
        aria_disabled_som = parse_som(
            {
                **FIXTURE_SOM,
                "regions": [
                    {
                        "id": "r_form",
                        "role": "form",
                        "elements": [
                            {
                                "id": "locked",
                                "role": "button",
                                "text": "Archive",
                                "actions": ["click"],
                                "attrs": {"aria_disabled": True},
                            }
                        ],
                    }
                ],
            }
        )

        plan = get_action_plan(aria_disabled_som)

        assert plan[0]["aria_disabled"] is True
        assert plan[0]["enabled"] is False
        assert plan[0]["blocked_reason"] == "aria-disabled"

    def test_returns_deterministic_cache_keys(self):
        assert (
            get_action_plan_cache_key(
                {
                    "id": "e_7",
                    "role": "text_input",
                    "actions": ["type", "clear"],
                    "enabled": True,
                    "label": "Search",
                    "name": "q",
                    "input_type": "text",
                    "placeholder": "Search...",
                }
            )
            == "plasmate-action:v1:0b6b537f"
        )

    def test_cache_keys_ignore_serialized_enum_case(self):
        item = {
            "id": "e_7",
            "role": "text_input",
            "actions": ["type", "clear"],
            "label": "Search",
            "name": "q",
            "input_type": "text",
            "placeholder": "Search...",
        }
        legacy_item = {
            **item,
            "role": "TEXT_INPUT",
            "actions": ["CLEAR", "TYPE"],
        }

        assert get_action_plan_cache_key(item) == get_action_plan_cache_key(legacy_item)

    def test_matches_shared_action_availability_manifest(self):
        som, expected_targets = _load_action_availability_fixture()

        assert get_action_plan(som) == expected_targets

    def test_indexes_and_resolves_exact_href(self):
        som, expected_targets = _load_action_availability_fixture()
        billing = next(target for target in expected_targets if target["id"] == "e_billing")

        index = get_action_plan_index(som)

        assert index["by_href"]["/billing"]["id"] == "e_billing"
        assert find_action_target_by_href(som, " /billing ")["id"] == "e_billing"
        assert [target["id"] for target in find_action_targets_by_href(som, " /billing ")] == [
            "e_billing"
        ]
        assert find_action_targets_by_href(som, " ") == []
        assert find_action_target(som, " /billing ")["id"] == "e_billing"
        assert index["by_href"]["/billing"]["cache_key"] == billing["cache_key"]

    def test_href_whitespace_does_not_change_action_cache_key(self):
        trimmed_payload = json.loads(json.dumps(FIXTURE_SOM))
        padded_payload = json.loads(json.dumps(FIXTURE_SOM))
        trimmed_payload["regions"][0]["elements"][0]["attrs"]["href"] = "/"
        padded_payload["regions"][0]["elements"][0]["attrs"]["href"] = "  /  "

        trimmed = find_action_target(parse_som(trimmed_payload), "e_1", by="id")
        padded = find_action_target(parse_som(padded_payload), "e_1", by="id")

        assert trimmed is not None
        assert padded is not None
        assert trimmed["cache_key"] == padded["cache_key"]

    def test_plural_href_lookup_preserves_duplicates_and_filters_disabled(self):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][0]["elements"].extend(
            [
                {
                    "id": "e_duplicate_home",
                    "role": "link",
                    "text": "Home duplicate",
                    "actions": ["click"],
                    "attrs": {"href": "/"},
                },
                {
                    "id": "e_disabled_home",
                    "role": "link",
                    "text": "Disabled home",
                    "actions": ["click"],
                    "attrs": {"href": "/", "disabled": True},
                },
            ]
        )
        duplicate_som = parse_som(payload)

        assert [target["id"] for target in find_action_targets_by_href(duplicate_som, "/")] == [
            "e_1",
            "e_duplicate_home",
            "e_disabled_home",
        ]
        assert [
            target["id"]
            for target in find_action_targets_by_href(duplicate_som, " / ", enabled_only=True)
        ] == ["e_1", "e_duplicate_home"]

    def test_indexes_action_targets_for_replay(self):
        som, expected_targets = _load_action_availability_fixture()
        save = next(target for target in expected_targets if target["id"] == "e_save")

        index = get_action_plan_index(som)

        assert index["by_id"]["e_save"] == save
        assert index["by_cache_key"][save["cache_key"]] == save
        assert index["by_html_id"]["save-button"] == save
        assert index["by_test_id"]["settings-save"] == save
        billing = next(target for target in expected_targets if target["id"] == "e_billing")
        assert index["by_href"]["/billing"] == billing
        assert index["by_label"]["Save"] == save
        assert [target["id"] for target in index["by_role"]["button"]] == [
            "e_save",
            "e_preview",
        ]
        assert [target["id"] for target in index["by_action"]["click"]] == [
            "e_save",
            "e_preview",
            "e_billing",
        ]

        assert find_action_target(som, "e_save") == save
        assert find_action_target(som, save["cache_key"]) == save
        assert find_action_target(som, "save-button") == save
        assert find_action_target(som, "settings-save") == save
        assert find_action_target(som, "save") == save
        assert find_action_target(som, "  SAVE  ") == save
        assert find_action_target(som, "Save", by="label") == save
        assert find_action_target(som, "  Save  ", by="label") == save
        assert find_action_target(som, "settings-save", by="test_id") == save
        assert find_action_target_by_id(som, "e_save") == save
        assert find_action_target_by_cache_key(som, save["cache_key"]) == save
        assert find_action_target_by_html_id(som, "save-button") == save
        assert find_action_target_by_test_id(som, "settings-save") == save
        assert find_action_target_by_href(som, " /billing ") == billing
        assert find_action_target(som, " /billing ") == billing
        assert find_action_target_by_label(som, "Save") == save
        assert find_action_targets_by_label(som, "save") == [save]
        assert find_action_targets_by_label(som, "") == []
        assert find_action_targets_by_label(som, " \n\t ", exact=True) == []
        assert find_action_targets_by_role(som, ElementRole.BUTTON) == [
            expected_targets[2],
            expected_targets[3],
        ]
        assert find_action_targets_by_action(som, ElementAction.CLICK) == [
            expected_targets[2],
            expected_targets[3],
            expected_targets[-1],
        ]
        assert find_action_target(som, "settings-save", enabled_only=True) is None
        assert find_action_target(som, "Save", by="label", enabled_only=True) is None
        assert find_action_targets_by_role(som, "button", enabled_only=True) == []
        assert find_action_targets_by_action(som, "click", enabled_only=True) == [
            expected_targets[-1]
        ]

    def test_finds_first_element_by_test_id_case_insensitively(self):
        som = Som.model_validate(FIXTURE_SOM | {
            "regions": [
                {
                    **FIXTURE_SOM["regions"][0],
                    "elements": [
                        {
                            **FIXTURE_SOM["regions"][0]["elements"][0],
                            "attrs": {"test_id": "settings-save"},
                        }
                    ],
                }
            ]
        })

        assert find_by_test_id(som, "SETTINGS-SAVE").id == "e_1"
        assert find_by_test_id(som, "missing") is None

    def test_accepts_heading_level_aliases_for_action_targets(self, som: Som):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][1]["elements"].append(
            {
                "id": "action-heading",
                "role": "heading",
                "text": "Expandable section",
                "actions": ["click"],
                "attrs": {"level": 2},
            }
        )
        som = parse_som(payload)

        for alias in (
            "h2",
            "heading2",
            "h-2",
            "heading-2",
            "h 2",
            "heading 2",
            "role=h2",
            "role:heading-2",
            "role = h 2",
            "role : heading 2",
            "'h2'",
            '"role=h2"',
            "`role:heading-2`",
        ):
            targets = find_action_targets_by_role(som, alias)
            assert [target["id"] for target in targets] == ["action-heading"], alias
            assert targets[0]["level"] == "2"
        assert find_action_targets_by_role(som, "heading7") == []

    def test_accepts_common_role_aliases_for_action_targets(self, som: Som):
        assert [item["id"] for item in find_action_targets_by_role(som, "anchors")] == [
            "e_1",
            "e_2",
            "e_5",
        ]
        assert [item["id"] for item in find_action_targets_by_role(som, "buttons")] == ["e_8"]
        assert [item["id"] for item in find_action_targets_by_role(som, "links")] == [
            "e_1",
            "e_2",
            "e_5",
        ]
        assert [item["id"] for item in find_action_targets_by_role(som, "text inputs")] == [
            "e_7"
        ]

    def test_accepts_select_control_aliases_for_action_targets(self, som: Som):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][2]["elements"].append(
            {
                "id": "e_select",
                "role": "select",
                "actions": ["select"],
                "attrs": {"options": [{"text": "One", "value": "one"}]},
            }
        )
        som = parse_som(payload)

        for alias in ("selectbox", "select boxes", "dropdowns"):
            assert [item["id"] for item in find_action_targets_by_role(som, alias)] == [
                "e_select"
            ], alias

    def test_accepts_textbox_alias_for_action_targets(self, som: Som):
        assert [item["id"] for item in find_action_targets_by_role(som, "textboxes")] == ["e_7"]

    def test_enabled_action_plan_index_filters_blocked_targets(self):
        som, _ = _load_action_availability_fixture()

        enabled = get_enabled_action_plan(som)
        index = get_action_plan_index(som, enabled_only=True)

        assert all(target["enabled"] for target in enabled)
        assert "e_save" not in index["by_id"]
        assert "settings-save" not in index["by_test_id"]
        assert "Save" not in index["by_label"]
        assert "button" not in index["by_role"]
        assert [target["id"] for target in index["by_action"]["click"]] == ["e_billing"]
        assert "e_plan" in index["by_id"]


class TestGetLinks:
    def test_links(self, som: Som):
        links = get_links(som)
        assert len(links) == 3
        assert links[0] == {"text": "Home", "href": "/", "id": "e_1"}
        assert links[1] == {"text": "About", "href": "/about", "id": "e_2"}
        assert links[2] == {
            "text": "Learn more",
            "href": "https://example.org",
            "id": "e_5",
        }

    def test_uses_labels_for_accessible_only_links(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_nav",
                    "role": "navigation",
                    "elements": [
                        {
                            "id": "icon_docs",
                            "role": "link",
                            "label": "Docs",
                            "actions": ["click"],
                            "attrs": {"href": "/docs"},
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 1,
            },
        })

        assert get_links(som) == [{"text": "Docs", "href": "/docs", "id": "icon_docs"}]


class TestGetForms:
    def test_forms(self, som: Som):
        forms = get_forms(som)
        assert len(forms) == 1
        assert forms[0].id == "r_form"
        assert forms[0].action == "/search"


class TestGetInputs:
    def test_inputs(self, som: Som):
        inputs = get_inputs(som)
        assert len(inputs) == 1
        assert inputs[0].id == "e_7"
        assert inputs[0].role == ElementRole.TEXT_INPUT


class TestGetHeadings:
    def test_headings(self, som: Som):
        headings = get_headings(som)
        assert len(headings) == 1
        assert headings[0] == {"level": 1, "text": "Welcome", "id": "e_3"}

    def test_headings_preserve_missing_level(self, som: Som):
        payload = json.loads(json.dumps(FIXTURE_SOM))
        payload["regions"][1]["elements"].append(
            {"id": "e_heading_missing_level", "role": "heading", "text": "Untitled"}
        )

        headings = get_headings(parse_som(payload))

        assert headings[-1] == {
            "level": None,
            "text": "Untitled",
            "id": "e_heading_missing_level",
        }


class TestGetText:
    def test_text(self, som: Som):
        text = get_text(som)
        assert "Home" in text
        assert "About" in text
        assert "Welcome" in text
        assert "This is a test page." in text
        assert "Learn more" in text
        assert "Search" in text
        assert "Go" in text

    def test_includes_compiled_list_items(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_list",
                            "role": "list",
                            "attrs": {
                                "ordered": False,
                                "items": [
                                    {"text": "Install"},
                                    {"text": "Configure"},
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        text = get_text(som)
        assert "Install" in text
        assert "Configure" in text

        regions = get_text_by_region(som)
        assert regions[0]["role"] == "main"
        assert "Install" in regions[0]["text"]
        assert "Configure" in regions[0]["text"]

    def test_includes_compiled_table_rows(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_table",
                            "role": "table",
                            "attrs": {
                                "headers": ["Plan", "Price"],
                                "rows": [
                                    ["Starter", "$9"],
                                    ["Pro", "$29"],
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        text = get_text(som)
        assert "Plan | Price" in text
        assert "Starter | $9" in text
        assert "Pro | $29" in text

        regions = get_text_by_region(som)
        assert regions[0]["role"] == "main"
        assert "Plan | Price" in regions[0]["text"]
        assert "Starter | $9" in regions[0]["text"]
        assert "Pro | $29" in regions[0]["text"]

    def test_includes_compiled_select_options(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_select",
                            "role": "select",
                            "attrs": {
                                "options": [
                                    {"value": "us", "text": "United States"},
                                    {"value": "ca", "text": "Canada"},
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        text = get_text(som)
        assert "United States" in text
        assert "Canada" in text

        regions = get_text_by_region(som)
        assert regions[0]["role"] == "main"
        assert "United States" in regions[0]["text"]
        assert "Canada" in regions[0]["text"]

    def test_includes_compiled_table_captions(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_table",
                            "role": "table",
                            "attrs": {
                                "caption": "Plans",
                                "headers": ["Plan", "Price"],
                                "rows": [
                                    ["Starter", "$9"],
                                    ["Pro", "$29"],
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        text = get_text(som)
        assert "Plans" in text
        assert text.index("Plans") < text.index("Plan | Price")
        assert "Plan | Price" in text
        assert "Starter | $9" in text

        regions = get_text_by_region(som)
        assert regions[0]["role"] == "main"
        assert "Plans" in regions[0]["text"]
        assert regions[0]["text"].index("Plans") < regions[0]["text"].index("Plan | Price")
        assert "Plan | Price" in regions[0]["text"]
        assert "Starter | $9" in regions[0]["text"]


class TestGetTextByRegion:
    def test_regions(self, som: Som):
        regions = get_text_by_region(som)
        assert len(regions) == 3
        assert regions[0]["region_id"] == "r_nav"
        assert regions[0]["role"] == "navigation"
        assert "Home" in regions[0]["text"]

    def test_content_region(self, som: Som):
        regions = get_text_by_region(som)
        content = regions[1]
        assert content["role"] == "content"
        assert "Welcome" in content["text"]
        assert "This is a test page." in content["text"]


class TestGetCompressionRatio:
    def test_ratio(self, som: Som):
        ratio = get_compression_ratio(som)
        assert ratio == 5000 / 800
        assert ratio == 6.25


class TestGetTokenEstimate:
    def test_estimates_tokens_and_rounds_partial_tokens_up(self, som: Som):
        assert get_token_estimate(som) == 200
        updated_meta = som.meta.model_copy(update={"som_bytes": 801})
        updated_som = som.model_copy(update={"meta": updated_meta})
        assert get_token_estimate(updated_som) == 201


class TestToMarkdown:
    def test_contains_title(self, som: Som):
        md = to_markdown(som)
        assert "# Example Domain" in md

    def test_contains_url(self, som: Som):
        md = to_markdown(som)
        assert "URL: https://example.com/" in md

    def test_contains_regions(self, som: Som):
        md = to_markdown(som)
        assert "## Navigation" in md
        assert "## Content" in md
        assert "## Form" in md

    def test_contains_links(self, som: Som):
        md = to_markdown(som)
        assert "[Home](/)" in md
        assert "[About](/about)" in md

    def test_uses_labels_for_markdown_links_without_text(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_nav",
                    "role": "navigation",
                    "elements": [
                        {
                            "id": "icon_docs",
                            "role": "link",
                            "label": "Docs",
                            "actions": ["click"],
                            "attrs": {"href": "/docs"},
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 1,
            },
        })

        assert "[Docs](/docs)" in to_markdown(som)

    def test_contains_heading(self, som: Som):
        md = to_markdown(som)
        assert "### Welcome" in md

    def test_contains_paragraph(self, som: Som):
        md = to_markdown(som)
        assert "This is a test page." in md

    def test_contains_image(self, som: Som):
        md = to_markdown(som)
        assert "![Logo](/logo.png)" in md

    def test_contains_button(self, som: Som):
        md = to_markdown(som)
        assert "[Button: Go]" in md

    def test_contains_input(self, som: Som):
        md = to_markdown(som)
        assert "Input: Search" in md

    def test_includes_compiled_table_rows(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_table",
                            "role": "table",
                            "attrs": {
                                "headers": ["Plan", "Price"],
                                "rows": [
                                    ["Starter", "$9"],
                                    ["Pro", "$29"],
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        md = to_markdown(som)
        assert "| Plan | Price |" in md
        assert "| Starter | $9 |" in md
        assert "| Pro | $29 |" in md

    def test_includes_compiled_table_captions(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_table",
                            "role": "table",
                            "attrs": {
                                "caption": "Plans",
                                "headers": ["Plan", "Price"],
                                "rows": [
                                    ["Starter", "$9"],
                                    ["Pro", "$29"],
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        md = to_markdown(som)
        assert "Plans" in md
        assert md.index("Plans") < md.index("| Plan | Price |")
        assert "| Plan | Price |" in md
        assert "| Starter | $9 |" in md

    def test_includes_compiled_select_options(self):
        som = parse_som({
            **FIXTURE_SOM,
            "regions": [
                {
                    "id": "r_main",
                    "role": "main",
                    "elements": [
                        {
                            "id": "e_select",
                            "role": "select",
                            "attrs": {
                                "options": [
                                    {"value": "us", "text": "United States"},
                                    {"value": "ca", "text": "Canada"},
                                ],
                            },
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 100,
                "som_bytes": 50,
                "element_count": 1,
                "interactive_count": 0,
            },
        })

        md = to_markdown(som)
        assert "[Select: ]" in md
        assert "- United States" in md
        assert "- Canada" in md
        assert md.index("[Select: ]") < md.index("- United States")
        assert md.index("- United States") < md.index("- Canada")


class TestFilterElements:
    def test_filter_by_actions(self, som: Som):
        clickable = filter_elements(
            som, lambda el: el.actions is not None and "click" in [a.value for a in el.actions]
        )
        assert len(clickable) == 4  # 3 links + 1 button

    def test_filter_by_text(self, som: Som):
        with_text = filter_elements(som, lambda el: el.text is not None)
        assert len(with_text) == 6  # all except image and text_input


def test_accepts_textarea_dimensions_without_treating_rows_as_table() -> None:
    som = parse_som(
        {
            "som_version": "0.1",
            "url": "https://example.com/",
            "title": "",
            "lang": "en",
            "regions": [
                {
                    "id": "r_content",
                    "role": "content",
                    "elements": [
                        {
                            "id": "e_notes",
                            "role": "textarea",
                            "text": "Draft",
                            "attrs": {"rows": 8, "cols": 40},
                        }
                    ],
                }
            ],
            "meta": {
                "html_bytes": 0,
                "som_bytes": 0,
                "element_count": 1,
                "interactive_count": 1,
            },
        }
    )

    attrs = som.regions[0].elements[0].attrs
    assert attrs is not None
    assert attrs.rows == 8
    assert attrs.cols == 40
    assert get_text(som) == "Draft"
    assert [element.id for element in find_by_text(som, "Draft")] == ["e_notes"]
