import json
from pathlib import Path

from plasmate import Som

from langchain_plasmate.som_output import (
    action_target_index,
    find_action_target,
    find_action_targets_by_action,
    find_action_targets_by_role,
    som_to_text,
)


FIXTURE_PATH = (
    Path(__file__).resolve().parents[2]
    / "fixtures"
    / "action-availability.som.json"
)
EXPECTATIONS_PATH = (
    Path(__file__).resolve().parents[2]
    / "fixtures"
    / "action-availability.expected.json"
)


def load_action_availability_fixture():
    return json.loads(FIXTURE_PATH.read_text())


def load_action_availability_expectations():
    return json.loads(EXPECTATIONS_PATH.read_text())["action_targets"]


def test_som_to_text_includes_nested_and_shadow_interactive_elements():
    som = {
        "title": "Nested fixture",
        "url": "fixture",
        "regions": [
            {
                "role": "main",
                "elements": [
                    {
                        "id": "container",
                        "role": "section",
                        "attrs": {"section_label": "Nested controls"},
                        "children": [
                            {
                                "id": "child-button",
                                "role": "button",
                                "text": "Child",
                                "actions": ["click"],
                            }
                        ],
                        "shadow": {
                            "mode": "open",
                            "elements": [
                                {
                                    "id": "shadow-link",
                                    "role": "link",
                                    "label": "Shadow",
                                    "actions": ["click"],
                                    "attrs": {"href": "/shadow"},
                                }
                            ],
                        },
                    }
                ],
            }
        ],
        "meta": {
            "html_bytes": 1,
            "som_bytes": 1,
            "element_count": 3,
            "interactive_count": 2,
        },
    }

    text = som_to_text(som)

    assert '[child-button] button "Child"' in text
    assert '[shadow-link] link "Shadow" -> /shadow' in text


def test_som_to_text_surfaces_interactive_state():
    som = load_action_availability_fixture()
    expected_targets = load_action_availability_expectations()

    text = som_to_text(som)

    assert '[e_email] input(email) "Work email"' in text

    for target in expected_targets:
        line = next(line for line in text.splitlines() if f'[{target["id"]}]' in line)

        assert f'[cache_key={target["cache_key"]}]' in line
        if target.get("html_id"):
            assert f'[html_id="{target["html_id"]}"]' in line
        if target["enabled"]:
            assert "[enabled]" in line
        else:
            assert f'[{target.get("blocked_reason", "blocked")}]' in line
        if target.get("blocked_reason"):
            assert f'[blocked_reason={target["blocked_reason"]}]' in line
        if target.get("required"):
            assert "[required]" in line
        if target.get("readonly"):
            assert "[readonly]" in line
        if target.get("inert"):
            assert "[inert]" in line
        if target.get("value"):
            assert f'[value="{target["value"]}"]' in line
        if target.get("name"):
            assert f'[name="{target["name"]}"]' in line
        if target.get("accept"):
            assert f'[accept="{target["accept"]}"]' in line
        if "capture" in target:
            assert f'[capture="{target["capture"]}"]' in line
        if "multiple" in target:
            assert f'[multiple="{target["multiple"]}"]' in line
        if target.get("autocomplete"):
            assert f'[autocomplete="{target["autocomplete"]}"]' in line
        if target.get("inputmode"):
            assert f'[inputmode="{target["inputmode"]}"]' in line
        if target.get("enterkeyhint"):
            assert f'[enterkeyhint="{target["enterkeyhint"]}"]' in line
        if target.get("autocapitalize"):
            assert f'[autocapitalize="{target["autocapitalize"]}"]' in line
        if target.get("dirname"):
            assert f'[dirname="{target["dirname"]}"]' in line
        if target.get("form"):
            assert f'[form="{target["form"]}"]' in line
        if target.get("list"):
            assert f'[list="{target["list"]}"]' in line
        for link_key in ("target", "rel", "download"):
            if link_key in target:
                assert f'[{link_key}="{target[link_key]}"]' in line
        for command_key in (
            "popovertarget",
            "popovertargetaction",
            "commandfor",
            "command",
            "popover",
            "button_type",
            "formaction",
            "formmethod",
            "formenctype",
            "formtarget",
        ):
            if target.get(command_key):
                assert f'[{command_key}="{target[command_key]}"]' in line
        if "formnovalidate" in target:
            assert f'[formnovalidate="{target["formnovalidate"]}"]' in line
        if target.get("accesskey"):
            assert f'[accesskey="{target["accesskey"]}"]' in line
        if "spellcheck" in target:
            assert f'[spellcheck="{target["spellcheck"]}"]' in line
        if "draggable" in target:
            assert f'[draggable="{target["draggable"]}"]' in line
        for constraint_key in ("minlength", "maxlength", "min", "max", "step", "pattern"):
            if constraint_key in target:
                assert f'[{constraint_key}="{target[constraint_key]}"]' in line
        if "checked" in target:
            assert f'[checked="{target["checked"]}"]' in line
        for state_key in (
            "expanded",
            "pressed",
            "selected",
            "current",
            "controls",
            "haspopup",
            "invalid",
            "aria_label",
            "labelledby",
            "describedby",
            "aria_placeholder",
            "aria_autocomplete",
            "active_descendant",
            "errormessage",
            "keyshortcuts",
            "roledescription",
            "grabbed",
            "dropeffect",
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
            "valuemin",
            "valuemax",
            "valuenow",
            "valuetext",
        ):
            if state_key in target:
                assert f'[{state_key}="{target[state_key]}"]' in line
        if target.get("group"):
            assert f'[group="{target["group"]}"]' in line
        if target.get("description"):
            assert f'[description="{target["description"]}"]' in line

    cache_keys = [target["cache_key"] for target in expected_targets]
    assert len(cache_keys) == len(set(cache_keys))


def test_compiled_page_action_lookups_match_json():
    raw = load_action_availability_fixture()
    page = Som.model_validate(raw)
    assert som_to_text(page) == som_to_text(raw)
    expected = action_target_index(raw)
    assert action_target_index(page) == expected
    target = expected["by_action"]["click"][0]
    assert find_action_target(page, target["id"]) == target
    assert target in find_action_targets_by_role(page, target["role"])
    assert find_action_targets_by_action(page, "click", enabled_only=True) == (
        find_action_targets_by_action(raw, "click", enabled_only=True)
    )


def test_action_target_index_resolves_replay_targets():
    som = load_action_availability_fixture()
    expected_targets = load_action_availability_expectations()
    save = next(target for target in expected_targets if target["id"] == "e_save")

    index = action_target_index(som)

    assert index["by_id"]["e_save"]["id"] == "e_save"
    assert index["by_cache_key"][save["cache_key"]]["id"] == "e_save"
    assert index["by_html_id"]["save-button"]["id"] == "e_save"
    assert index["by_test_id"]["settings-save"]["id"] == "e_save"
    assert [target["id"] for target in index["by_role"]["button"]] == [
        "e_save",
        "e_preview",
    ]
    assert [target["id"] for target in index["by_action"]["click"]] == [
        "e_save",
        "e_preview",
        "e_billing",
    ]
    assert index["by_id"]["e_save"]["blocked_reason"] == "disabled"
    assert find_action_target(som, "e_save")["id"] == "e_save"
    assert find_action_target(som, save["cache_key"])["id"] == "e_save"
    assert find_action_target(som, "save-button")["id"] == "e_save"
    assert find_action_target(som, "settings-save")["id"] == "e_save"
    assert find_action_target(som, save["cache_key"], by="cache_key")["id"] == "e_save"
    assert [target["id"] for target in find_action_targets_by_role(som, "button")] == [
        "e_save",
        "e_preview",
    ]
    assert [
        target["id"]
        for target in find_action_targets_by_action(som, "click", enabled_only=True)
    ] == ["e_billing"]

    enabled_index = action_target_index(som, enabled_only=True)
    assert "e_save" not in enabled_index["by_id"]
    assert "button" not in enabled_index["by_role"]
    assert [target["id"] for target in enabled_index["by_action"]["click"]] == [
        "e_billing"
    ]
    assert "e_plan" in enabled_index["by_id"]
    assert find_action_target(som, "settings-save", enabled_only=True) is None
