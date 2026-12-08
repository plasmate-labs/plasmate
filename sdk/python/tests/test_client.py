"""Tests for public SDK read-option forwarding."""

import asyncio
import subprocess
from unittest.mock import AsyncMock, Mock, call
from unittest.mock import patch

from plasmate import SDK_VERSION, SessionStatus, SessionSummary, TraceStatus, __version__
from plasmate.client import AsyncPlasmate, Plasmate


def test_sdk_version_is_public_and_matches_client_handshake() -> None:
    assert SDK_VERSION == "0.4.1"


def test_package_version_is_public_for_wildcard_imports() -> None:
    assert __version__ == SDK_VERSION


def test_sync_start_does_not_pipe_unread_stderr() -> None:
    browser = Plasmate(binary="fixture")
    process = Mock()
    with patch("plasmate.client.subprocess.Popen", return_value=process) as popen:
        browser._rpc = Mock(return_value={})  # type: ignore[method-assign]
        browser._start()

    popen.assert_called_once_with(
        ["fixture", "mcp"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )


def test_sync_ensure_started_is_idempotent() -> None:
    browser = Plasmate(binary="fixture")
    starts = Mock(side_effect=lambda: setattr(browser, "_initialized", True))
    browser._start = starts  # type: ignore[method-assign]

    browser._ensure_started()
    browser._ensure_started()

    starts.assert_called_once_with()


def test_sync_ensure_started_restarts_after_process_exit() -> None:
    browser = Plasmate(binary="fixture")
    process = Mock()
    process.poll.return_value = 1
    browser._process = process
    browser._initialized = True
    starts = Mock(side_effect=lambda: setattr(browser, "_initialized", True))
    browser._start = starts  # type: ignore[method-assign]

    browser._ensure_started()

    starts.assert_called_once_with()


def test_sync_start_exposes_eager_startup() -> None:
    browser = Plasmate(binary="fixture")
    starts = Mock(side_effect=lambda: setattr(browser, "_initialized", True))
    browser._start = starts  # type: ignore[method-assign]

    browser.start()

    starts.assert_called_once_with()


def test_sync_is_started_reports_transport_state() -> None:
    browser = Plasmate(binary="fixture")
    assert browser.is_started is False
    browser._initialized = True
    assert browser.is_started is True


def test_async_ensure_started_is_idempotent() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate(binary="fixture")

        async def start_once() -> None:
            browser._initialized = True

        browser._start = AsyncMock(side_effect=start_once)  # type: ignore[method-assign]
        await browser._ensure_started()
        await browser._ensure_started()

        browser._start.assert_awaited_once_with()  # type: ignore[attr-defined]

    asyncio.run(exercise())


def test_async_ensure_started_restarts_after_process_exit() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate(binary="fixture")
        process = Mock()
        process.returncode = 1
        browser._process = process
        browser._initialized = True

        async def start_once() -> None:
            browser._initialized = True

        browser._start = AsyncMock(side_effect=start_once)  # type: ignore[method-assign]
        await browser._ensure_started()

        browser._start.assert_awaited_once_with()  # type: ignore[attr-defined]

    asyncio.run(exercise())


def test_async_start_exposes_eager_startup() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate(binary="fixture")

        async def start_once() -> None:
            browser._initialized = True

        browser._start = AsyncMock(side_effect=start_once)  # type: ignore[method-assign]
        await browser.start()

        browser._start.assert_awaited_once_with()  # type: ignore[attr-defined]

    asyncio.run(exercise())


def test_async_is_started_reports_transport_state() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate(binary="fixture")
        assert browser.is_started is False
        browser._initialized = True
        assert browser.is_started is True

    asyncio.run(exercise())


def test_async_start_does_not_pipe_unread_stderr() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate(binary="fixture")
        process = Mock()
        with patch(
            "plasmate.client.asyncio.create_subprocess_exec",
            new=AsyncMock(return_value=process),
        ) as create:
            browser._rpc = AsyncMock(return_value={})  # type: ignore[method-assign]
            browser._send = AsyncMock()  # type: ignore[method-assign]
            await browser._start()

        create.assert_awaited_once_with(
            "fixture",
            "mcp",
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.DEVNULL,
        )

    asyncio.run(exercise())


def test_sync_read_methods_forward_selector() -> None:
    browser = Plasmate()
    calls = Mock(side_effect=[{}, "text", "https://example.test/a"])
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.fetch_page("fixture", selector="main") == {}
    assert browser.extract_text("fixture", selector="content") == "text"
    assert browser.extract_links("fixture", selector="nav") == "https://example.test/a"

    assert calls.call_args_list == [
        call("fetch_page", {"url": "fixture", "selector": "main"}),
        call("extract_text", {"url": "fixture", "selector": "content"}),
        call("extract_links", {"url": "fixture", "selector": "nav"}),
    ]


def test_async_read_methods_forward_selector() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(side_effect=[{}, "text", "https://example.test/a"])
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.fetch_page("fixture", selector="main") == {}
        assert await browser.extract_text("fixture", selector="content") == "text"
        assert await browser.extract_links("fixture", selector="nav") == "https://example.test/a"

        assert calls.call_args_list == [
            call("fetch_page", {"url": "fixture", "selector": "main"}),
            call("extract_text", {"url": "fixture", "selector": "content"}),
            call("extract_links", {"url": "fixture", "selector": "nav"}),
        ]

    asyncio.run(exercise())


def test_sync_inspect_page_forwards_bounded_visual_options() -> None:
    browser = Plasmate()
    calls = Mock(return_value={"som": {}})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.inspect_page(
        "fixture", javascript=True, selector="main", visual_mode="never",
        width=800, height=600, screenshot_timeout_ms=1000,
    ) == {"som": {}}

    calls.assert_called_once_with(
        "inspect_page",
        {"url": "fixture", "javascript": True, "selector": "main",
         "visual_mode": "never", "width": 800, "height": 600,
         "screenshot_timeout_ms": 1000},
    )


def test_async_inspect_page_omits_defaults() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={"som": {}})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.inspect_page("fixture") == {"som": {}}
        calls.assert_awaited_once_with("inspect_page", {"url": "fixture"})

    asyncio.run(exercise())


def test_sync_extract_text_forwards_javascript_opt_out() -> None:
    browser = Plasmate()
    calls = Mock(return_value="text")
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.extract_text("fixture", javascript=False) == "text"

    assert calls.call_args == call("extract_text", {"url": "fixture", "javascript": False})


def test_async_extract_text_forwards_javascript_opt_out() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value="text")
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.extract_text("fixture", javascript=False) == "text"

        calls.assert_awaited_once_with(
            "extract_text", {"url": "fixture", "javascript": False}
        )

    asyncio.run(exercise())


def test_sync_extract_links_forwards_javascript_opt_out() -> None:
    browser = Plasmate()
    calls = Mock(return_value="https://example.test/a")
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.extract_links("fixture", javascript=False) == "https://example.test/a"

    assert calls.call_args == call("extract_links", {"url": "fixture", "javascript": False})


def test_sync_extract_links_forwards_max_links() -> None:
    browser = Plasmate()
    calls = Mock(return_value="https://example.test/a")
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.extract_links("fixture", max_links=3) == "https://example.test/a"
    assert calls.call_args == call("extract_links", {"url": "fixture", "max_links": 3})


def test_async_extract_links_forwards_javascript_opt_out() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value="https://example.test/a")
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.extract_links("fixture", javascript=False) == "https://example.test/a"

        calls.assert_awaited_once_with(
            "extract_links", {"url": "fixture", "javascript": False}
        )

    asyncio.run(exercise())


def test_async_extract_links_forwards_max_links() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value="https://example.test/a")
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.extract_links("fixture", max_links=3) == "https://example.test/a"
        calls.assert_awaited_once_with("extract_links", {"url": "fixture", "max_links": 3})

    asyncio.run(exercise())


def test_sync_open_page_forwards_selector() -> None:
    browser = Plasmate()
    calls = Mock(return_value={})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.open_page("fixture", selector="main") == {}

    calls.assert_called_once_with("open_page", {"url": "fixture", "selector": "main"})


def test_async_open_page_forwards_selector() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.open_page("fixture", selector="main") == {}

        calls.assert_awaited_once_with(
            "open_page", {"url": "fixture", "selector": "main"}
        )

    asyncio.run(exercise())


def test_sync_open_page_forwards_opt_in_trace() -> None:
    browser = Plasmate()
    calls = Mock(return_value={})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.open_page("fixture", trace=True) == {}

    calls.assert_called_once_with("open_page", {"url": "fixture", "trace": True})


def test_async_open_page_forwards_opt_in_trace() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.open_page("fixture", trace=True) == {}

        calls.assert_awaited_once_with("open_page", {"url": "fixture", "trace": True})

    asyncio.run(exercise())


def test_sync_navigate_to_forwards_session_and_url() -> None:
    browser = Plasmate()
    calls = Mock(side_effect=[{}])
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.navigate_to("s1", "https://example.test/next") == {}

    assert calls.call_args_list == [
        call(
            "navigate_to",
            {"session_id": "s1", "url": "https://example.test/next"},
        ),
    ]


def test_sync_navigate_to_forwards_selector() -> None:
    browser = Plasmate()
    calls = Mock(return_value={})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.navigate_to("s1", "https://example.test/next", selector="main") == {}

    calls.assert_called_once_with(
        "navigate_to",
        {"session_id": "s1", "url": "https://example.test/next", "selector": "main"},
    )


def test_sync_navigate_to_forwards_opt_in_trace() -> None:
    browser = Plasmate()
    calls = Mock(return_value={})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.navigate_to("s1", "https://example.test/next", trace=True) == {}

    calls.assert_called_once_with(
        "navigate_to",
        {"session_id": "s1", "url": "https://example.test/next", "trace": True},
    )


def test_async_navigate_to_forwards_session_and_url() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(side_effect=[{}])
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.navigate_to("s1", "https://example.test/next") == {}

        assert calls.call_args_list == [
            call(
                "navigate_to",
                {"session_id": "s1", "url": "https://example.test/next"},
            ),
        ]

    asyncio.run(exercise())


def test_async_navigate_to_forwards_opt_in_trace() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.navigate_to(
            "s1", "https://example.test/next", trace=True
        ) == {}

        calls.assert_awaited_once_with(
            "navigate_to",
            {"session_id": "s1", "url": "https://example.test/next", "trace": True},
        )

    asyncio.run(exercise())


def test_async_navigate_to_forwards_selector() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.navigate_to(
            "s1", "https://example.test/next", selector="interactive"
        ) == {}

        calls.assert_awaited_once_with(
            "navigate_to",
            {
                "session_id": "s1",
                "url": "https://example.test/next",
                "selector": "interactive",
            },
        )

    asyncio.run(exercise())


def test_sync_session_status_forwards_empty_arguments() -> None:
    browser = Plasmate()
    calls = Mock(return_value={"active_sessions": 0})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.session_status() == {
        "active_sessions": 0,
        "max_sessions": 0,
        "available_sessions": 0,
        "oldest_session_age_ms": 0,
        "longest_idle_ms": 0,
        "sessions": [],
    }
    calls.assert_called_once_with("session_status", {})


def test_async_session_status_forwards_empty_arguments() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={"active_sessions": 0})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.session_status() == {
            "active_sessions": 0,
            "max_sessions": 0,
            "available_sessions": 0,
            "oldest_session_age_ms": 0,
            "longest_idle_ms": 0,
            "sessions": [],
        }
        calls.assert_awaited_once_with("session_status", {})

    asyncio.run(exercise())


def test_sync_trace_status_normalizes_trace_inventory() -> None:
    browser = Plasmate()
    calls = Mock(return_value={
        "schema": "plasmate.trace.v1",
        "enabled": True,
        "trace_id": "trace-1",
        "retained_events": 2,
        "retained_bytes": 128,
        "max_events": 128,
        "max_bytes": 49152,
        "next_sequence": 3,
        "evicted_events": 1,
        "oversized_events": 0,
        "cleared_events": 0,
        "retention": "memory-only",
    })
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.trace_status("s1") == {
        "schema": "plasmate.trace.v1",
        "enabled": True,
        "trace_id": "trace-1",
        "retained_events": 2,
        "retained_bytes": 128,
        "max_events": 128,
        "max_bytes": 49152,
        "next_sequence": 3,
        "evicted_events": 1,
        "oversized_events": 0,
        "cleared_events": 0,
        "retention": "memory-only",
    }
    calls.assert_called_once_with("trace_status", {"session_id": "s1"})


def test_async_trace_status_forwards_session() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(return_value={"enabled": False})
        browser._call_tool = calls  # type: ignore[method-assign]

        assert (await browser.trace_status("s1"))["enabled"] is False
        calls.assert_awaited_once_with("trace_status", {"session_id": "s1"})

    asyncio.run(exercise())


def test_session_status_types_are_public() -> None:
    assert SessionStatus.__required_keys__ >= {
        "active_sessions",
        "available_sessions",
        "sessions",
    }
    assert SessionSummary.__required_keys__ >= {"session_id", "has_page"}
    assert TraceStatus.__required_keys__ >= {"enabled", "trace_id", "retained_events"}


def test_session_status_normalizes_sparse_session_entries() -> None:
    browser = Plasmate()
    calls = Mock(return_value={"sessions": [{"session_id": "s1", "url": None}]})
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.session_status()["sessions"] == [{
        "session_id": "s1",
        "url": None,
        "title": None,
        "age_ms": 0,
        "idle_ms": 0,
        "has_page": False,
        "has_structured_data": False,
        "has_effective_html": False,
        "node_count": 0,
        "html_bytes": None,
        "effective_html_bytes": None,
        "som_bytes": None,
        "element_count": None,
        "interactive_count": None,
        "disabled_count": None,
        "readonly_count": None,
    }]


def test_session_status_rejects_malformed_field_types() -> None:
    browser = Plasmate()
    calls = Mock(return_value={
        "active_sessions": "1",
        "sessions": [{
            "session_id": 42,
            "url": 42,
            "age_ms": "9",
            "has_page": "true",
            "html_bytes": "120",
            "disabled_count": False,
        }],
    })
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.session_status() == {
        "active_sessions": 0,
        "max_sessions": 0,
        "available_sessions": 0,
        "oldest_session_age_ms": 0,
        "longest_idle_ms": 0,
        "sessions": [{
            "session_id": "",
            "url": None,
            "title": None,
            "age_ms": 0,
            "idle_ms": 0,
            "has_page": False,
            "has_structured_data": False,
            "has_effective_html": False,
            "node_count": 0,
            "html_bytes": None,
            "effective_html_bytes": None,
            "som_bytes": None,
            "element_count": None,
            "interactive_count": None,
            "disabled_count": None,
            "readonly_count": None,
        }],
    }


def test_sync_type_text_forwards_session_target_and_append() -> None:
    browser = Plasmate()
    calls = Mock(side_effect=[{}, {}])
    browser._call_tool = calls  # type: ignore[method-assign]

    assert browser.type_text("s1", "e5", "hello") == {}
    assert browser.type_text("s1", "e5", "!", append=True) == {}

    assert calls.call_args_list == [
        call("type_text", {"session_id": "s1", "element_id": "e5", "text": "hello"}),
        call(
            "type_text",
            {"session_id": "s1", "element_id": "e5", "text": "!", "append": True},
        ),
    ]


def test_async_type_text_forwards_session_target_and_append() -> None:
    async def exercise() -> None:
        browser = AsyncPlasmate()
        calls = AsyncMock(side_effect=[{}, {}])
        browser._call_tool = calls  # type: ignore[method-assign]

        assert await browser.type_text("s1", "e5", "hello") == {}
        assert await browser.type_text("s1", "e5", "!", append=True) == {}

        assert calls.call_args_list == [
            call("type_text", {"session_id": "s1", "element_id": "e5", "text": "hello"}),
            call(
                "type_text",
                {"session_id": "s1", "element_id": "e5", "text": "!", "append": True},
            ),
        ]

    asyncio.run(exercise())
