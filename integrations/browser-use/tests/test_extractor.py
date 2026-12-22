import asyncio
import json
import os
import subprocess
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import pytest

from plasmate_browser_use import extractor
from plasmate_browser_use.extractor import PlasmateExtractor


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


def test_saved_html_returns_structured_som():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    fixture = load_action_availability_fixture()
    completed = SimpleNamespace(returncode=0, stdout=json.dumps(fixture), stderr="")
    with patch("subprocess.run", return_value=completed) as run:
        som = extractor.extract_from_html("<form></form>", url=fixture["url"])

    assert som["url"] == fixture["url"]
    assert som["regions"][0]["elements"][0]["id"] == fixture["regions"][0]["elements"][0]["id"]
    assert run.call_args.args[0] == ["plasmate", "compile", "--url", fixture["url"]]


def test_saved_html_context_compiles_stdin_without_fetching():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    html = "<main>Café</main>"
    completed = SimpleNamespace(
        returncode=0, stdout=json.dumps(load_action_availability_fixture()), stderr=""
    )
    with patch("subprocess.run", return_value=completed) as run:
        context = extractor.get_page_context_from_html(
            html, url="https://store.example/products", selector="main"
        )

    assert "## Interactive Elements" in context
    run.assert_called_once_with(
        ["plasmate", "compile", "--url", "https://store.example/products", "--selector", "main"],
        input=html,
        capture_output=True,
        encoding="utf-8",
        timeout=30,
    )


@pytest.mark.parametrize(
    "method, expected",
    [
        ("get_page_context_from_html", "Café"),
        ("extract_from_html", load_action_availability_fixture()),
    ],
)
def test_saved_html_async_runs_off_event_loop(method, expected):
    import threading

    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    loop_thread = threading.get_ident()

    def compile_html(html, *, url, selector):
        assert threading.get_ident() != loop_thread
        assert html == "<main>Café</main>"
        assert url == "https://store.example/products"
        assert selector == "main"
        return expected

    with patch.object(extractor, method, side_effect=compile_html):
        extract_async = getattr(extractor, f"{method}_async")
        result = asyncio.run(extract_async(
            "<main>Café</main>", url="https://store.example/products", selector="main"
        ))
    assert result == expected


def test_page_context_forwards_selector_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    completed = SimpleNamespace(
        returncode=0,
        stdout=json.dumps(som),
        stderr="",
    )

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ) as run:
        context = extractor.get_page_context("fixture", selector="interactive")

    assert "## Interactive Elements" in context
    run.assert_called_once_with(
        ["plasmate", "fetch", "fixture", "--selector", "interactive"],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_extract_forwards_no_javascript_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    completed = SimpleNamespace(
        returncode=0,
        stdout=json.dumps(som),
        stderr="",
    )

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ) as run:
        extractor.extract("fixture", javascript=False)

    run.assert_called_once_with(
        ["plasmate", "fetch", "fixture", "--no-js"],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_action_plan_forwards_selector_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    completed = SimpleNamespace(
        returncode=0,
        stdout=json.dumps(som),
        stderr="",
    )

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ) as run:
        extractor.extract_action_plan("fixture", selector="interactive")

    run.assert_called_once_with(
        ["plasmate", "fetch", "fixture", "--selector", "interactive"],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_async_action_plan_forwards_selector_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    calls = []

    class FakeProcess:
        returncode = 0

        async def communicate(self):
            return json.dumps(som).encode(), b""

    async def fake_create_subprocess_exec(*args, **kwargs):
        calls.append((args, kwargs))
        return FakeProcess()

    with patch(
        "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
        new=fake_create_subprocess_exec,
    ):
        asyncio.run(
            extractor.extract_action_plan_async(
                "fixture", selector="interactive"
            )
        )

    assert calls[0][0] == (
        "plasmate",
        "fetch",
        "fixture",
        "--selector",
        "interactive",
    )


def test_async_page_context_forwards_selector_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    calls = []

    class FakeProcess:
        returncode = 0

        async def communicate(self):
            return json.dumps(som).encode(), b""

    async def fake_create_subprocess_exec(*args, **kwargs):
        calls.append((args, kwargs))
        return FakeProcess()

    with patch(
        "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
        new=fake_create_subprocess_exec,
    ):
        context = asyncio.run(
            extractor.get_page_context_async("fixture", selector="interactive")
        )

    assert "## Interactive Elements" in context
    assert calls[0][0] == (
        "plasmate",
        "fetch",
        "fixture",
        "--selector",
        "interactive",
    )


def test_async_extract_forwards_no_javascript_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    calls = []

    class FakeProcess:
        returncode = 0

        async def communicate(self):
            return json.dumps(som).encode(), b""

    async def fake_create_subprocess_exec(*args, **kwargs):
        calls.append((args, kwargs))
        return FakeProcess()

    with patch(
        "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
        new=fake_create_subprocess_exec,
    ):
        asyncio.run(extractor.extract_async("fixture", javascript=False))

    assert calls[0][0] == (
        "plasmate",
        "fetch",
        "fixture",
        "--no-js",
    )


def test_extract_cli_error_uses_bounded_fallback_for_empty_stderr():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    completed = SimpleNamespace(returncode=1, stdout="", stderr="")

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ):
        with pytest.raises(RuntimeError, match="plasmate fetch failed: Unknown error"):
            extractor.extract("fixture")


def test_extract_timeout_has_stable_error():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        side_effect=subprocess.TimeoutExpired(["plasmate", "fetch"], 30),
    ):
        with pytest.raises(RuntimeError, match="plasmate fetch timed out after 30 seconds"):
            extractor.extract("fixture")


def test_async_extract_cli_error_is_bounded():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"

    class FakeProcess:
        returncode = 1

        async def communicate(self):
            return b"", b"E" * 600

    async def fake_create_subprocess_exec(*args, **kwargs):
        return FakeProcess()

    async def exercise():
        with patch(
            "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
            new=fake_create_subprocess_exec,
        ):
            with pytest.raises(RuntimeError) as error:
                await extractor.extract_async("fixture")
        assert str(error.value).startswith("plasmate fetch failed: ")
        assert len(str(error.value)) <= 256

    asyncio.run(exercise())


def test_async_extract_timeout_kills_process_and_has_stable_error():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"

    class FakeProcess:
        returncode = None
        killed = False
        communicate_calls = 0

        async def communicate(self):
            self.communicate_calls += 1
            if self.communicate_calls == 1:
                raise asyncio.TimeoutError
            return b"", b""

        def kill(self):
            self.killed = True

    process = FakeProcess()

    async def fake_create_subprocess_exec(*args, **kwargs):
        return process

    async def exercise():
        with patch(
            "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
            new=fake_create_subprocess_exec,
        ):
            with pytest.raises(RuntimeError, match="plasmate fetch timed out after 30 seconds"):
                await extractor.extract_async("fixture")
        assert process.killed
        assert process.communicate_calls == 2

    asyncio.run(exercise())


def test_extract_uses_last_valid_som_when_progress_records_follow_it():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    output = "\n".join(
        [
            json.dumps({"progress": "starting"}),
            json.dumps(som),
            json.dumps({"progress": "done"}),
        ]
    )
    completed = SimpleNamespace(returncode=0, stdout=output, stderr="")

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ):
        result = extractor.extract("fixture")

    assert result["title"] == som["title"]


def test_async_extract_uses_last_valid_som_when_progress_records_follow_it():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    output = "\n".join(
        [
            json.dumps({"progress": "starting"}),
            json.dumps(som),
            json.dumps({"progress": "done"}),
        ]
    )

    class FakeProcess:
        returncode = 0

        async def communicate(self):
            return output.encode(), b""

    async def fake_create_subprocess_exec(*args, **kwargs):
        return FakeProcess()

    async def exercise():
        with patch(
            "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
            new=fake_create_subprocess_exec,
        ):
            result = await extractor.extract_async("fixture")
        assert result["title"] == som["title"]

    asyncio.run(exercise())


def test_invalid_json_error_is_bounded_and_omits_unbounded_url():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    url = "U" * 5000
    completed = SimpleNamespace(
        returncode=0,
        stdout="not-json-" + "x" * 5000,
        stderr="",
    )

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ):
        with pytest.raises(RuntimeError) as error:
            extractor.extract(url)

    message = str(error.value)
    assert message.startswith("plasmate returned no valid JSON: ")
    assert "not-json-" in message
    assert len(message) <= 256
    assert url not in message


def test_async_invalid_json_error_is_bounded_and_omits_unbounded_url():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    url = "U" * 5000

    class FakeProcess:
        returncode = 0

        async def communicate(self):
            return b"not-json-" + b"x" * 5000, b""

    async def fake_create_subprocess_exec(*args, **kwargs):
        return FakeProcess()

    async def exercise():
        with patch(
            "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
            new=fake_create_subprocess_exec,
        ):
            with pytest.raises(RuntimeError) as error:
                await extractor.extract_async(url)
        message = str(error.value)
        assert message.startswith("plasmate returned no valid JSON: ")
        assert "not-json-" in message
        assert len(message) <= 256
        assert url not in message

    asyncio.run(exercise())


def test_binary_verification_error_is_bounded():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    completed = SimpleNamespace(returncode=1, stderr="E" * 5000)

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ):
        with pytest.raises(RuntimeError) as error:
            extractor._verify_binary()

    assert str(error.value) == "plasmate binary not working: " + "E" * 200


def test_binary_verification_timeout_has_stable_error():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        side_effect=subprocess.TimeoutExpired(["plasmate", "--version"], 5),
    ):
        with pytest.raises(
            RuntimeError, match="plasmate --version timed out after 5 seconds"
        ):
            extractor._verify_binary()


def test_markdown_forwards_selector_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    completed = SimpleNamespace(
        returncode=0,
        stdout=json.dumps(som),
        stderr="",
    )

    with patch(
        "plasmate_browser_use.extractor.subprocess.run",
        return_value=completed,
    ) as run:
        extractor.extract_markdown("fixture", selector="main")

    run.assert_called_once_with(
        ["plasmate", "fetch", "fixture", "--selector", "main"],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_async_markdown_forwards_selector_to_cli():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    extractor.plasmate_bin = "plasmate"
    som = load_action_availability_fixture()
    calls = []

    class FakeProcess:
        returncode = 0

        async def communicate(self):
            return json.dumps(som).encode(), b""

    async def fake_create_subprocess_exec(*args, **kwargs):
        calls.append((args, kwargs))
        return FakeProcess()

    with patch(
        "plasmate_browser_use.extractor.asyncio.create_subprocess_exec",
        new=fake_create_subprocess_exec,
    ):
        asyncio.run(
            extractor.extract_markdown_async("fixture", selector="main")
        )

    assert calls[0][0] == (
        "plasmate",
        "fetch",
        "fixture",
        "--selector",
        "main",
    )


def test_build_context_surfaces_action_availability():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    som = load_action_availability_fixture()
    expected_targets = load_action_availability_expectations()

    context = extractor._build_context(som)
    context_lines = context.splitlines()

    for target in expected_targets:
        line = next(line for line in context_lines if f'[{target["id"]}]' in line)

        assert f'{target["role"]} "{target["label"]}"' in line
        assert f'[cache_key={target["cache_key"]}]' in line
        if target.get("html_id"):
            assert f'[html_id={target["html_id"]}]' in line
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
        if target.get("group"):
            assert f'[group={target["group"]}]' in line
        if target.get("input_type"):
            assert f'[type={target["input_type"]}]' in line
        if target.get("name"):
            assert f'[name={target["name"]}]' in line
        if target.get("accept"):
            assert f'[accept={target["accept"]}]' in line
        if "capture" in target:
            assert f'[capture={target["capture"]}]' in line
        if "multiple" in target:
            assert f'[multiple={target["multiple"]}]' in line
        if target.get("autocomplete"):
            assert f'[autocomplete={target["autocomplete"]}]' in line
        if target.get("inputmode"):
            assert f'[inputmode={target["inputmode"]}]' in line
        if target.get("enterkeyhint"):
            assert f'[enterkeyhint={target["enterkeyhint"]}]' in line
        if target.get("autocapitalize"):
            assert f'[autocapitalize={target["autocapitalize"]}]' in line
        if target.get("dirname"):
            assert f'[dirname={target["dirname"]}]' in line
        if target.get("form"):
            assert f'[form={target["form"]}]' in line
        if target.get("list"):
            assert f'[list={target["list"]}]' in line
        for link_key in ("target", "rel", "download"):
            if link_key in target:
                assert f'[{link_key}={target[link_key]}]' in line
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
                assert f'[{command_key}={target[command_key]}]' in line
        if "formnovalidate" in target:
            assert f'[formnovalidate={target["formnovalidate"]}]' in line
        if target.get("accesskey"):
            assert f'[accesskey={target["accesskey"]}]' in line
        if "spellcheck" in target:
            assert f'[spellcheck={target["spellcheck"]}]' in line
        if "draggable" in target:
            assert f'[draggable={target["draggable"]}]' in line
        if target.get("value"):
            assert f'[value={target["value"]}]' in line
        for constraint_key in ("minlength", "maxlength", "min", "max", "step", "pattern"):
            if constraint_key in target:
                assert f'[{constraint_key}={target[constraint_key]}]' in line
        if "checked" in target:
            assert f'[checked={target["checked"]}]' in line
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
                assert f'[{state_key}={target[state_key]}]' in line
        if target.get("description"):
            assert target["description"] in line

    cache_keys = [target["cache_key"] for target in expected_targets]
    assert len(cache_keys) == len(set(cache_keys))


def test_extract_action_plan_index_exposes_replay_lookup_buckets():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    som = load_action_availability_fixture()
    expected_targets = load_action_availability_expectations()
    extractor.extract = lambda url: som

    index = extractor.extract_action_plan_index("https://example.com/settings")
    save = next(target for target in expected_targets if target["id"] == "e_save")

    assert index["by_id"]["e_save"] == save
    assert index["by_cache_key"][save["cache_key"]] == save
    assert index["by_html_id"]["save-button"] == save
    assert index["by_test_id"]["settings-save"] == save

    enabled_index = extractor.extract_action_plan_index(
        "https://example.com/settings", enabled_only=True
    )
    assert "e_save" not in enabled_index["by_id"]
    assert "e_plan" in enabled_index["by_id"]


def test_extract_action_plan_index_groups_targets_by_role_and_action():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    som = load_action_availability_fixture()
    extractor.extract = lambda url: som

    index = extractor.extract_action_plan_index("https://example.com/settings")

    assert [target["id"] for target in index["by_role"]["button"]] == [
        "e_save",
        "e_preview",
    ]
    assert [target["id"] for target in index["by_action"]["click"]] == [
        "e_save",
        "e_preview",
        "e_billing",
    ]
    assert [
        target["id"]
        for target in extractor.find_action_targets_by_role(
            "https://example.com/settings", "button"
        )
    ] == ["e_save", "e_preview"]
    assert [
        target["id"]
        for target in extractor.find_action_targets_by_action(
            "https://example.com/settings", "click", enabled_only=True
        )
    ] == ["e_billing"]


def test_replay_lookups_forward_selector_and_javascript_options():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    som = load_action_availability_fixture()
    calls = []

    def fake_extract(url, **options):
        calls.append((url, options))
        return som

    extractor.extract = fake_extract

    extractor.extract_action_plan_index(
        "https://example.com/settings", selector="form", javascript=False
    )
    extractor.find_action_target(
        "https://example.com/settings",
        "save-button",
        selector="form",
        javascript=False,
    )

    assert calls == [
        (
            "https://example.com/settings",
            {"selector": "form", "javascript": False},
        ),
        (
            "https://example.com/settings",
            {"selector": "form", "javascript": False},
        ),
    ]


def test_async_replay_lookup_forwards_selector():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    som = load_action_availability_fixture()
    calls = []

    async def fake_extract_async(url, **options):
        calls.append((url, options))
        return som

    extractor.extract_async = fake_extract_async

    asyncio.run(
        extractor.find_action_target_async(
            "https://example.com/settings", "save-button", selector="form"
        )
    )

    assert calls == [
        ("https://example.com/settings", {"selector": "form"}),
    ]


def test_find_action_target_resolves_replay_identifiers():
    extractor = PlasmateExtractor.__new__(PlasmateExtractor)
    som = load_action_availability_fixture()
    expected_targets = load_action_availability_expectations()
    extractor.extract = lambda url: som
    save = next(target for target in expected_targets if target["id"] == "e_save")

    assert extractor.find_action_target("https://example.com/settings", "e_save") == save
    assert extractor.find_action_target("https://example.com/settings", save["cache_key"]) == save
    assert extractor.find_action_target("https://example.com/settings", "save-button") == save
    assert extractor.find_action_target("https://example.com/settings", "settings-save") == save
    assert (
        extractor.find_action_target(
            "https://example.com/settings", "settings-save", enabled_only=True
        )
        is None
    )


@pytest.mark.skipif(os.name != "posix", reason="POSIX installer")
def test_home_engine_fallback_respects_path_and_explicit_binary(tmp_path, monkeypatch):
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)
    engine = tmp_path / ".local" / "bin" / "plasmate"
    engine.parent.mkdir(parents=True)
    engine.touch(mode=0o755)
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path))

    with patch.object(PlasmateExtractor, "_verify_binary"):
        assert PlasmateExtractor().plasmate_bin == str(engine)
        assert PlasmateExtractor("custom").plasmate_bin == "custom"
        (tmp_path / "plasmate").touch(mode=0o755)
        assert PlasmateExtractor().plasmate_bin == "plasmate"


@pytest.mark.skipif(os.name != "posix", reason="POSIX executable discovery")
@pytest.mark.parametrize("cargo_home", [None, "cargo home"])
def test_cargo_engine_without_shell_path(tmp_path, monkeypatch, cargo_home):
    monkeypatch.setattr(extractor, "_SYSTEM_BIN", tmp_path / "empty")
    monkeypatch.delenv("CARGO_HOME", raising=False)
    if cargo_home:
        monkeypatch.setenv("CARGO_HOME", str(tmp_path / cargo_home))
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path))
    cargo = tmp_path / (cargo_home or ".cargo") / "bin" / "plasmate"
    cargo.parent.mkdir(parents=True)
    cargo.touch(mode=0o755)
    local = tmp_path / ".local" / "bin" / "plasmate"
    local.parent.mkdir(parents=True)
    local.touch(mode=0o644)

    with patch.object(PlasmateExtractor, "_verify_binary"):
        assert PlasmateExtractor().plasmate_bin == str(cargo)
        if cargo_home:
            monkeypatch.chdir(tmp_path)
            monkeypatch.setenv("CARGO_HOME", cargo_home)
            assert PlasmateExtractor().plasmate_bin == "plasmate"
        local.chmod(0o755)
        assert PlasmateExtractor().plasmate_bin == str(local)


@pytest.mark.skipif(os.name != "posix", reason="POSIX installer")
def test_exported_install_dir_without_shell_path(tmp_path, monkeypatch):
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path))
    engine = tmp_path / "custom bin" / "plasmate"
    engine.parent.mkdir()
    engine.touch(mode=0o755)
    monkeypatch.setenv("PLASMATE_INSTALL_DIR", str(engine.parent))

    with patch.object(PlasmateExtractor, "_verify_binary"):
        assert PlasmateExtractor().plasmate_bin == str(engine)
        assert PlasmateExtractor("custom").plasmate_bin == "custom"
        (tmp_path / "plasmate").touch(mode=0o755)
        assert PlasmateExtractor().plasmate_bin == str(engine)
        monkeypatch.chdir(tmp_path)
        monkeypatch.setenv("PLASMATE_INSTALL_DIR", "custom bin")
        assert PlasmateExtractor().plasmate_bin == "plasmate"


@pytest.mark.skipif(os.name != "posix", reason="POSIX installer")
def test_system_install_without_shell_path(tmp_path, monkeypatch):
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)
    monkeypatch.delenv("CARGO_HOME", raising=False)
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path))
    assert extractor._SYSTEM_BIN == Path("/usr/local/bin")
    system_bin = tmp_path / "usr/local/bin"
    system_bin.mkdir(parents=True)
    monkeypatch.setattr(extractor, "_SYSTEM_BIN", system_bin)
    engine = system_bin / "plasmate"
    engine.touch(mode=0o644)

    with patch.object(PlasmateExtractor, "_verify_binary"):
        assert PlasmateExtractor().plasmate_bin == "plasmate"
        engine.chmod(0o755)
        assert PlasmateExtractor().plasmate_bin == str(engine)
