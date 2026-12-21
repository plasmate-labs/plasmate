"""
Plasmate MCP client - communicates with `plasmate mcp` over stdio.

Provides both synchronous (Plasmate) and asynchronous (AsyncPlasmate) clients.
"""

from __future__ import annotations

import asyncio
import json
import subprocess
import threading
from typing import Any, Literal, Optional, TypedDict

from ._engine import resolve_binary

SDK_VERSION = "0.4.1"

VisualMode = Literal["never", "auto", "always"]


class SessionSummary(TypedDict):
    """Compact state for one persistent browser session."""

    session_id: str
    url: Optional[str]
    title: Optional[str]
    age_ms: int
    idle_ms: int
    has_page: bool
    has_structured_data: bool
    has_effective_html: bool
    node_count: int
    html_bytes: Optional[int]
    effective_html_bytes: Optional[int]
    som_bytes: Optional[int]
    element_count: Optional[int]
    interactive_count: Optional[int]
    disabled_count: Optional[int]
    readonly_count: Optional[int]


class SessionStatus(TypedDict):
    """Capacity and page-state inventory for persistent browser sessions."""

    active_sessions: int
    max_sessions: int
    available_sessions: int
    oldest_session_age_ms: int
    longest_idle_ms: int
    sessions: list[SessionSummary]


class TraceStatus(TypedDict):
    """Bounded, privacy-safe tracing status for one browser session."""

    schema: str
    enabled: bool
    trace_id: str
    retained_events: int
    retained_bytes: int
    max_events: int
    max_bytes: int
    next_sequence: int
    evicted_events: int
    oversized_events: int
    cleared_events: int
    retention: str


def _session_int(value: Any, default: int = 0) -> int:
    """Keep integer status fields typed when a tool payload is malformed."""
    return value if isinstance(value, int) and not isinstance(value, bool) else default


def _session_optional_int(value: Any) -> Optional[int]:
    """Keep nullable integer status fields typed when present."""
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def _session_text(value: Any) -> Optional[str]:
    """Keep nullable session text fields typed when present."""
    return value if isinstance(value, str) or value is None else None


def _session_bool(value: Any) -> bool:
    """Keep session flags boolean instead of accepting truthy payloads."""
    return value if isinstance(value, bool) else False


def _session_status_from_payload(payload: Any) -> SessionStatus:
    """Normalize a session-status response to the public Python shape."""
    if not isinstance(payload, dict):
        payload = {}

    sessions: list[SessionSummary] = []
    raw_sessions = payload.get("sessions")
    if isinstance(raw_sessions, list):
        for raw_session in raw_sessions:
            session = raw_session if isinstance(raw_session, dict) else {}
            sessions.append({
                "session_id": _session_text(session.get("session_id")) or "",
                "url": _session_text(session.get("url")),
                "title": _session_text(session.get("title")),
                "age_ms": _session_int(session.get("age_ms")),
                "idle_ms": _session_int(session.get("idle_ms")),
                "has_page": _session_bool(session.get("has_page")),
                "has_structured_data": _session_bool(session.get("has_structured_data")),
                "has_effective_html": _session_bool(session.get("has_effective_html")),
                "node_count": _session_int(session.get("node_count")),
                "html_bytes": _session_optional_int(session.get("html_bytes")),
                "effective_html_bytes": _session_optional_int(session.get("effective_html_bytes")),
                "som_bytes": _session_optional_int(session.get("som_bytes")),
                "element_count": _session_optional_int(session.get("element_count")),
                "interactive_count": _session_optional_int(session.get("interactive_count")),
                "disabled_count": _session_optional_int(session.get("disabled_count")),
                "readonly_count": _session_optional_int(session.get("readonly_count")),
            })

    return {
        "active_sessions": _session_int(payload.get("active_sessions")),
        "max_sessions": _session_int(payload.get("max_sessions")),
        "available_sessions": _session_int(payload.get("available_sessions")),
        "oldest_session_age_ms": _session_int(payload.get("oldest_session_age_ms")),
        "longest_idle_ms": _session_int(payload.get("longest_idle_ms")),
        "sessions": sessions,
    }


def _trace_status_from_payload(payload: Any) -> TraceStatus:
    """Normalize a trace-status response to the public Python shape."""
    if not isinstance(payload, dict):
        payload = {}

    return {
        "schema": payload.get("schema") if isinstance(payload.get("schema"), str) else "",
        "enabled": _session_bool(payload.get("enabled")),
        "trace_id": payload.get("trace_id") if isinstance(payload.get("trace_id"), str) else "",
        "retained_events": _session_int(payload.get("retained_events")),
        "retained_bytes": _session_int(payload.get("retained_bytes")),
        "max_events": _session_int(payload.get("max_events")),
        "max_bytes": _session_int(payload.get("max_bytes")),
        "next_sequence": _session_int(payload.get("next_sequence")),
        "evicted_events": _session_int(payload.get("evicted_events")),
        "oversized_events": _session_int(payload.get("oversized_events")),
        "cleared_events": _session_int(payload.get("cleared_events")),
        "retention": payload.get("retention") if isinstance(payload.get("retention"), str) else "",
    }


def _extract_last_json(text: str) -> Any:
    """Extract the last complete JSON object from text that may contain mixed output.

    Three-phase approach — each phase is progressively more expensive but handles
    messier input:

    1. **Fast path** — ``json.loads`` on the stripped text directly.  Handles
       clean output from the MCP stdio transport (the common case).
    2. **Line scan** — try each non-empty line from the end.  Handles output
       where a progress/info line precedes the JSON on a separate line, including
       valid scalar JSON results such as ``true`` or ``"ok"``.
    3. **Brace walk** — scan every object or array start and keep the complete
       candidate that ends furthest right. Handles nested JSON embedded within
       a longer string (e.g. a log message containing the serialized response).

    Returns the parsed value (usually a ``dict``), or ``None`` if no valid JSON
    object is found.  Malformed or absent JSON silently returns ``None`` rather
    than raising, so callers can decide whether to fall back or surface an error.
    """
    if not text:
        return None

    # Some subprocess/stdio wrappers preserve a UTF-8 BOM at the beginning of
    # their decoded output. Treat it like transport whitespace so a valid MCP
    # response is not rejected before the fallback scans run.
    stripped = text.strip().lstrip("\ufeff").strip()

    # Phase 1: clean output — try the whole string first
    try:
        return json.loads(stripped)
    except (json.JSONDecodeError, ValueError):
        pass

    # Phase 2: JSON on its own line (common when Plasmate emits a status line
    # such as "Fetching …" before outputting the SOM)
    for line in reversed(stripped.splitlines()):
        line = line.strip().lstrip("\ufeff").strip()
        if not line:
            continue
        try:
            return json.loads(line)
        except (json.JSONDecodeError, ValueError):
            pass

    # Phase 3: JSON embedded inside a longer string — try raw_decode from each
    # object or array position and keep the candidate that ends furthest to the
    # right. Scanning right-to-left would return a nested object before its
    # enclosing response when logs wrap a serialized payload.
    decoder = json.JSONDecoder()
    last_value = None
    last_end = -1
    for pos, ch in enumerate(stripped):
        if ch not in ("{", "["):
            continue
        try:
            value, end = decoder.raw_decode(stripped, pos)
        except (json.JSONDecodeError, ValueError):
            continue
        if end >= last_end:
            last_value = value
            last_end = end

    if last_end >= 0:
        return last_value

    return None


def _tool_text(result: Any) -> str:
    """Return MCP text blocks in order, or an empty string when absent.

    MCP tool results may include non-text content before the structured payload
    (for example, an image preview), and a payload may span multiple text
    blocks, so do not assume the first content block is the whole response.
    """
    content = result.get("content") if isinstance(result, dict) else None
    if not isinstance(content, list) or not content:
        return ""
    texts: list[str] = []
    for block in content:
        if not isinstance(block, dict) or block.get("type") != "text":
            continue
        text = block.get("text", "")
        if isinstance(text, str):
            texts.append(text)
    return "\n".join(texts)


def _structured_tool_result(result: Any) -> tuple[bool, Any]:
    """Return a structured MCP result when the server omits text content."""
    structured = result.get("structuredContent") if isinstance(result, dict) else None
    if not isinstance(structured, dict) or "result" not in structured:
        return False, None
    return True, structured["result"]


def _structured_tool_error(result: Any) -> str:
    """Return a useful diagnostic when an MCP error has no text block."""
    structured = result.get("structuredContent") if isinstance(result, dict) else None
    if not isinstance(structured, dict):
        return ""
    error = structured.get("error")
    if isinstance(error, str) and error:
        return error
    if isinstance(error, dict):
        message = error.get("message")
        if isinstance(message, str) and message:
            return message
    message = structured.get("message")
    return message if isinstance(message, str) and message else ""


MAX_TOOL_ERROR_CHARS = 200


def _bounded_tool_error(text: str) -> str:
    """Keep agent-visible MCP tool diagnostics within a small Unicode limit."""
    if not text:
        return "Unknown error"
    if len(text) <= MAX_TOOL_ERROR_CHARS:
        return text
    return f"{text[: MAX_TOOL_ERROR_CHARS - 1]}…"


def _parse_structured_tool_text(text: str) -> Any:
    """Parse structured MCP tool text, failing closed when no JSON is present."""
    if not text:
        return None
    parsed = _extract_last_json(text)
    if parsed is not None:
        return parsed
    if text.strip() == "null":
        return None
    raise RuntimeError(_bounded_tool_error("Tool returned unparseable output"))


class Plasmate:
    """
    Synchronous Plasmate client.

    Spawns a `plasmate mcp` child process and communicates via JSON-RPC 2.0.

    Args:
        binary: Path to the plasmate binary. Defaults to automatic discovery.
        timeout: Response timeout in seconds. Default: 30

    Example::

        browser = Plasmate()
        som = browser.fetch_page("https://example.com")
        print(som["title"])
        browser.close()
    """

    def __init__(self, binary: Optional[str] = None, timeout: float = 30):
        self._binary = resolve_binary(binary)
        self._timeout = timeout
        self._process: Optional[subprocess.Popen] = None
        self._next_id = 1
        self._lock = threading.Lock()
        self._start_lock = threading.Lock()
        self._initialized = False

    def _ensure_started(self) -> None:
        if self._initialized and (
            self._process is None or self._process.poll() is None
        ):
            return
        if self._initialized:
            self._initialized = False
        with self._start_lock:
            if not self._initialized:
                self._start()

    def _start(self) -> None:
        self._process = subprocess.Popen(
            [self._binary, "mcp"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            # The SDK never reads stderr.  A pipe can fill under verbose
            # logging and block the MCP child, so keep diagnostics from
            # becoming a transport backpressure channel.
            stderr=subprocess.DEVNULL,
        )

        try:
            # Initialize MCP session
            self._rpc("initialize", {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "plasmate-python-sdk", "version": SDK_VERSION},
            })

            # Send initialized notification
            self._send({
                "jsonrpc": "2.0",
                "method": "notifications/initialized",
            })
        except BaseException:
            self.close()
            raise
        self._initialized = True

    def close(self) -> None:
        """Shut down the plasmate process."""
        process = self._process
        self._process = None
        self._initialized = False
        if process:
            try:
                process.terminate()
            except ProcessLookupError:
                return
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                try:
                    process.kill()
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=5)
                except (ProcessLookupError, subprocess.TimeoutExpired):
                    pass

    def start(self) -> None:
        """Start the plasmate process eagerly.

        Clients start lazily on the first tool call by default. Use this method
        when startup errors should be reported before doing browser work.
        """
        self._ensure_started()

    @property
    def is_started(self) -> bool:
        """Whether the MCP transport has completed initialization."""
        return self._initialized

    def __enter__(self) -> "Plasmate":
        return self

    def __exit__(self, *args: Any) -> None:
        self.close()

    def __del__(self) -> None:
        self.close()

    # ---- Transport ----

    def _send(self, request: dict) -> None:
        if not self._process or not self._process.stdin:
            raise RuntimeError("Plasmate process is not running")
        line = json.dumps(request) + "\n"
        self._process.stdin.write(line.encode())
        self._process.stdin.flush()

    def _read_response(self, expected_id: int) -> dict:
        if not self._process or not self._process.stdout:
            raise RuntimeError("Plasmate process is not running")
        stdout = self._process.stdout
        while True:
            line_result: list[bytes] = []
            read_error: list[Exception] = []
            finished = threading.Event()

            def read_line() -> None:
                try:
                    line_result.append(stdout.readline())
                except Exception as exc:
                    read_error.append(exc)
                finally:
                    finished.set()

            threading.Thread(target=read_line, daemon=True).start()
            if not finished.wait(self._timeout):
                self.close()
                raise RuntimeError("Timed out waiting for response")
            if read_error:
                raise read_error[0]

            line = line_result[0]
            if not line:
                raise RuntimeError("Plasmate process closed unexpectedly")
            line = line.decode().strip()
            if not line:
                continue
            try:
                response = json.loads(line)
            except json.JSONDecodeError:
                continue  # Skip non-JSON lines (tracing output)
            if (
                not isinstance(response, dict)
                or "id" not in response
                or type(response.get("id")) is not type(expected_id)
                or response.get("id") != expected_id
            ):
                # JSON-RPC notifications have no id; late responses for another
                # request must not be allowed to satisfy the current RPC call.
                # Keep JSON scalar types strict: Python considers true equal to 1,
                # but JSON-RPC request IDs must be matched as serialized values.
                continue
            return response

    def _rpc(self, method: str, params: Any = None) -> Any:
        with self._lock:
            request_id = self._next_id
            self._next_id += 1
            request = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                request["params"] = params
            self._send(request)
            response = self._read_response(request_id)

        error = response.get("error")
        if error:
            message = error.get("message") if isinstance(error, dict) else None
            raise RuntimeError(_bounded_tool_error(message if isinstance(message, str) else ""))
        return response.get("result")

    def _call_tool(self, name: str, arguments: dict) -> Any:
        self._ensure_started()
        result = self._rpc("tools/call", {"name": name, "arguments": arguments})

        text = _tool_text(result)
        if result and result.get("isError"):
            raise RuntimeError(_bounded_tool_error(text or _structured_tool_error(result)))

        has_structured, structured = _structured_tool_result(result)
        if name in ("extract_text", "extract_links"):
            return text if text else structured if has_structured else text
        if not text and has_structured:
            return structured
        return _parse_structured_tool_text(text)

    # ---- Stateless Tools ----

    def fetch_page(
        self,
        url: str,
        *,
        budget: Optional[int] = None,
        javascript: bool = True,
        selector: Optional[str] = None,
    ) -> dict:
        """
        Fetch a page and return its Semantic Object Model.

        Args:
            url: URL to fetch
            budget: Maximum output tokens (SOM will be truncated)
            javascript: Enable JS execution (default: True)
            selector: Optional SOM filter; examples: ``"main"``,
                ``"interactive"``, ``"testid=save"``, ``"aria-label=Save"``,
                ``"#content"``, or ``".card"``

        Returns:
            SOM dict with title, url, regions, and meta
        """
        args: dict[str, Any] = {"url": url}
        if budget is not None:
            args["budget"] = budget
        if not javascript:
            args["javascript"] = False
        if selector is not None:
            args["selector"] = selector
        return self._call_tool("fetch_page", args)

    def extract_text(
        self,
        url: str,
        *,
        javascript: bool = True,
        max_chars: Optional[int] = None,
        selector: Optional[str] = None,
    ) -> str:
        """
        Fetch a page and return clean, readable text only.

        Args:
            url: URL to fetch
            javascript: Execute JavaScript before extracting text (default: true)
            max_chars: Maximum characters to return
            selector: Optional SOM filter; examples: ``"main"``,
                ``"content"``, ``"text:<phrase>"``, ``"testid=save"``,
                ``"aria-label=Save"``, or ``"#content"``

        Returns:
            Clean text content
        """
        args: dict[str, Any] = {"url": url}
        if not javascript:
            args["javascript"] = False
        if max_chars is not None:
            args["max_chars"] = max_chars
        if selector is not None:
            args["selector"] = selector
        return self._call_tool("extract_text", args)

    def extract_links(
        self,
        url: str,
        *,
        javascript: bool = True,
        max_links: Optional[int] = None,
        selector: Optional[str] = None,
    ) -> str:
        """
        Fetch a page and return deduplicated outbound URLs, one per line.

        Args:
            url: URL to fetch
            javascript: Execute JavaScript before extracting links (default: true)
            max_links: Maximum number of URLs to return
            selector: Optional SOM filter; examples: ``"nav"``, ``"link"``,
                ``"main"``, ``"testid=save"``, or ``"#footer"``

        Returns:
            Newline-separated URLs (plain text, not JSON)
        """
        args: dict[str, Any] = {"url": url}
        if not javascript:
            args["javascript"] = False
        if max_links is not None:
            args["max_links"] = max_links
        if selector is not None:
            args["selector"] = selector
        return self._call_tool("extract_links", args)

    def inspect_page(
        self,
        url: str,
        *,
        javascript: bool = False,
        selector: Optional[str] = None,
        visual_mode: VisualMode = "auto",
        width: Optional[int] = None,
        height: Optional[int] = None,
        screenshot_timeout_ms: Optional[int] = None,
    ) -> dict:
        """Inspect a page as a bounded SOM report with optional screenshot data."""
        args: dict[str, Any] = {"url": url}
        if javascript:
            args["javascript"] = True
        if selector is not None:
            args["selector"] = selector
        if visual_mode != "auto":
            args["visual_mode"] = visual_mode
        if width is not None:
            args["width"] = width
        if height is not None:
            args["height"] = height
        if screenshot_timeout_ms is not None:
            args["screenshot_timeout_ms"] = screenshot_timeout_ms
        return self._call_tool("inspect_page", args)

    # ---- Stateful Tools ----

    def open_page(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        trace: bool = False,
    ) -> dict:
        """
        Open a page in a persistent browser session.

        Args:
            url: URL to open
            selector: Optional SOM filter; examples: ``"main"``,
                ``"interactive"``, ``"testid=save"``, ``"aria-label=Save"``,
                ``"#content"``, or ``".card"``
            trace: Opt in to bounded, privacy-safe in-memory action tracing

        Returns:
            Dict with session_id and som
        """
        args: dict[str, Any] = {"url": url}
        if selector is not None:
            args["selector"] = selector
        if trace:
            args["trace"] = True
        return self._call_tool("open_page", args)

    def navigate_to(
        self,
        session_id: str,
        url: str,
        *,
        selector: Optional[str] = None,
        trace: bool = False,
    ) -> dict:
        """
        Navigate to a new URL within an existing browser session.

        Args:
            session_id: Session ID from open_page
            url: URL to navigate to
            selector: Optional SOM filter for the navigation response. The full
                SOM remains available to subsequent session interactions.
            trace: Opt in to bounded, privacy-safe in-memory action tracing

        Returns:
            Updated page SOM for the same session
        """
        args: dict[str, Any] = {
            "session_id": session_id,
            "url": url,
        }
        if selector is not None:
            args["selector"] = selector
        if trace:
            args["trace"] = True
        return self._call_tool("navigate_to", args)

    def evaluate(self, session_id: str, expression: str) -> Any:
        """
        Execute JavaScript in the page context.

        Args:
            session_id: Session ID from open_page
            expression: JavaScript expression to evaluate

        Returns:
            The evaluation result
        """
        return self._call_tool("evaluate", {
            "session_id": session_id,
            "expression": expression,
        })

    def click(self, session_id: str, element_id: str) -> dict:
        """
        Click an element by its SOM element ID.

        Args:
            session_id: Session ID from open_page
            element_id: Element ID from SOM (e.g. 'e5')

        Returns:
            Updated SOM after the click
        """
        return self._call_tool("click", {
            "session_id": session_id,
            "element_id": element_id,
        })

    def type_text(
        self,
        session_id: str,
        element_id: str,
        text: str,
        *,
        append: bool = False,
    ) -> dict:
        """
        Type text into a form input or textarea by its SOM element ID.

        Args:
            session_id: Session ID from open_page
            element_id: Element ID from SOM (e.g. 'e5')
            text: Text to type into the element
            append: If true, append instead of replacing. Default: false

        Returns:
            Updated SOM after typing
        """
        args: dict[str, Any] = {
            "session_id": session_id,
            "element_id": element_id,
            "text": text,
        }
        if append:
            args["append"] = True
        return self._call_tool("type_text", args)

    def close_page(self, session_id: str) -> None:
        """
        Close a browser session and free resources.

        Args:
            session_id: Session ID to close
        """
        self._call_tool("close_page", {"session_id": session_id})

    def session_status(self) -> SessionStatus:
        """Return capacity and page-state details for active sessions."""
        return _session_status_from_payload(self._call_tool("session_status", {}))

    def trace_status(self, session_id: str) -> TraceStatus:
        """Return bounded, privacy-safe action-tracing status for a session."""
        return _trace_status_from_payload(
            self._call_tool("trace_status", {"session_id": session_id})
        )


class AsyncPlasmate:
    """
    Async Plasmate client.

    Same API as Plasmate but with async/await support.

    Example::

        async with AsyncPlasmate() as browser:
            som = await browser.fetch_page("https://example.com")
            print(som["title"])
    """

    def __init__(self, binary: Optional[str] = None, timeout: float = 30):
        self._binary = resolve_binary(binary)
        self._timeout = timeout
        self._process: Optional[asyncio.subprocess.Process] = None
        self._next_id = 1
        self._lock = asyncio.Lock()
        self._start_lock = asyncio.Lock()
        self._initialized = False

    async def _ensure_started(self) -> None:
        if self._initialized and (
            self._process is None or self._process.returncode is None
        ):
            return
        if self._initialized:
            self._initialized = False
        async with self._start_lock:
            if not self._initialized:
                await self._start()

    async def _start(self) -> None:
        self._process = await asyncio.create_subprocess_exec(
            self._binary, "mcp",
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            # The SDK never reads stderr.  A pipe can fill under verbose
            # logging and block the MCP child, so keep diagnostics from
            # becoming a transport backpressure channel.
            stderr=asyncio.subprocess.DEVNULL,
        )

        try:
            await self._rpc("initialize", {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "plasmate-python-sdk", "version": SDK_VERSION},
            })

            await self._send({
                "jsonrpc": "2.0",
                "method": "notifications/initialized",
            })
        except BaseException:
            await self.close()
            raise
        self._initialized = True

    async def close(self) -> None:
        """Shut down the plasmate process."""
        process = self._process
        self._process = None
        self._initialized = False
        if process:
            try:
                process.terminate()
            except ProcessLookupError:
                return
            try:
                await asyncio.wait_for(process.wait(), timeout=5)
            except asyncio.TimeoutError:
                try:
                    process.kill()
                except ProcessLookupError:
                    pass
                try:
                    await asyncio.wait_for(process.wait(), timeout=5)
                except (ProcessLookupError, asyncio.TimeoutError):
                    pass

    async def start(self) -> None:
        """Start the plasmate process eagerly.

        Clients start lazily on the first tool call by default. Use this method
        when startup errors should be reported before doing browser work.
        """
        await self._ensure_started()

    @property
    def is_started(self) -> bool:
        """Whether the MCP transport has completed initialization."""
        return self._initialized

    async def __aenter__(self) -> "AsyncPlasmate":
        return self

    async def __aexit__(self, *args: Any) -> None:
        await self.close()

    async def _send(self, request: dict) -> None:
        if not self._process or not self._process.stdin:
            raise RuntimeError("Plasmate process is not running")
        line = json.dumps(request) + "\n"
        self._process.stdin.write(line.encode())
        await self._process.stdin.drain()

    async def _read_response(self, expected_id: int) -> dict:
        if not self._process or not self._process.stdout:
            raise RuntimeError("Plasmate process is not running")
        stdout = self._process.stdout
        while True:
            try:
                line = await asyncio.wait_for(stdout.readline(), timeout=self._timeout)
            except asyncio.TimeoutError as exc:
                await self.close()
                raise RuntimeError("Timed out waiting for response") from exc
            if not line:
                raise RuntimeError("Plasmate process closed unexpectedly")
            text = line.decode().strip()
            if not text:
                continue
            try:
                response = json.loads(text)
            except json.JSONDecodeError:
                continue
            if (
                not isinstance(response, dict)
                or "id" not in response
                or type(response.get("id")) is not type(expected_id)
                or response.get("id") != expected_id
            ):
                # JSON-RPC notifications have no id; late responses for another
                # request must not be allowed to satisfy the current RPC call.
                # Keep JSON scalar types strict: Python considers true equal to 1,
                # but JSON-RPC request IDs must be matched as serialized values.
                continue
            return response

    async def _rpc(self, method: str, params: Any = None) -> Any:
        async with self._lock:
            request_id = self._next_id
            self._next_id += 1
            request = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                request["params"] = params
            await self._send(request)
            response = await self._read_response(request_id)

        error = response.get("error")
        if error:
            message = error.get("message") if isinstance(error, dict) else None
            raise RuntimeError(_bounded_tool_error(message if isinstance(message, str) else ""))
        return response.get("result")

    async def _call_tool(self, name: str, arguments: dict) -> Any:
        await self._ensure_started()
        result = await self._rpc("tools/call", {"name": name, "arguments": arguments})

        text = _tool_text(result)
        if result and result.get("isError"):
            raise RuntimeError(_bounded_tool_error(text or _structured_tool_error(result)))

        has_structured, structured = _structured_tool_result(result)
        if name in ("extract_text", "extract_links"):
            return text if text else structured if has_structured else text
        if not text and has_structured:
            return structured
        return _parse_structured_tool_text(text)

    async def fetch_page(
        self,
        url: str,
        *,
        budget: Optional[int] = None,
        javascript: bool = True,
        selector: Optional[str] = None,
    ) -> dict:
        """Fetch a page and return its Semantic Object Model.

        ``selector`` accepts SOM regions, roles, actions, IDs, classes, and
        stable hooks such as ``"main"``, ``"interactive"``,
        ``"testid=save"``, ``"aria-label=Save"``, ``"#content"``, and
        ``".card"``.
        """
        args: dict[str, Any] = {"url": url}
        if budget is not None:
            args["budget"] = budget
        if not javascript:
            args["javascript"] = False
        if selector is not None:
            args["selector"] = selector
        return await self._call_tool("fetch_page", args)

    async def extract_text(
        self,
        url: str,
        *,
        javascript: bool = True,
        max_chars: Optional[int] = None,
        selector: Optional[str] = None,
    ) -> str:
        """Fetch a page and return clean, readable text only.

        Use selectors such as ``"main"``, ``"content"``,
        ``"text:<phrase>"``, or ``"testid=article-body"`` to narrow output.
        """
        args: dict[str, Any] = {"url": url}
        if not javascript:
            args["javascript"] = False
        if max_chars is not None:
            args["max_chars"] = max_chars
        if selector is not None:
            args["selector"] = selector
        return await self._call_tool("extract_text", args)

    async def extract_links(
        self,
        url: str,
        *,
        javascript: bool = True,
        max_links: Optional[int] = None,
        selector: Optional[str] = None,
    ) -> str:
        """Fetch deduplicated outbound URLs, optionally from a selector.

        Common examples are ``"nav"``, ``"link"``, ``"main"``, and
        ``"testid=related-links"``.
        """
        args: dict[str, Any] = {"url": url}
        if not javascript:
            args["javascript"] = False
        if max_links is not None:
            args["max_links"] = max_links
        if selector is not None:
            args["selector"] = selector
        return await self._call_tool("extract_links", args)

    async def inspect_page(
        self,
        url: str,
        *,
        javascript: bool = False,
        selector: Optional[str] = None,
        visual_mode: VisualMode = "auto",
        width: Optional[int] = None,
        height: Optional[int] = None,
        screenshot_timeout_ms: Optional[int] = None,
    ) -> dict:
        """Inspect a page as a bounded SOM report with optional screenshot data."""
        args: dict[str, Any] = {"url": url}
        if javascript:
            args["javascript"] = True
        if selector is not None:
            args["selector"] = selector
        if visual_mode != "auto":
            args["visual_mode"] = visual_mode
        if width is not None:
            args["width"] = width
        if height is not None:
            args["height"] = height
        if screenshot_timeout_ms is not None:
            args["screenshot_timeout_ms"] = screenshot_timeout_ms
        return await self._call_tool("inspect_page", args)

    async def open_page(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        trace: bool = False,
    ) -> dict:
        """Open a page in a persistent browser session.

        ``selector`` can be ``"main"``, ``"interactive"``,
        ``"testid=save"``, ``"aria-label=Save"``, ``"#content"``, or
        ``".card"``.
        """
        args: dict[str, Any] = {"url": url}
        if selector is not None:
            args["selector"] = selector
        if trace:
            args["trace"] = True
        return await self._call_tool("open_page", args)

    async def navigate_to(
        self,
        session_id: str,
        url: str,
        *,
        selector: Optional[str] = None,
        trace: bool = False,
    ) -> dict:
        """Navigate within a session, optionally filtering SOM or tracing actions.

        Args:
            session_id: Existing browser session ID.
            url: Absolute URL or a path resolved against the session's page.
            selector: Optional SOM filter for the navigation response. The full
                SOM remains available to subsequent session interactions.
            trace: Opt in to bounded, privacy-safe in-memory action tracing.
        """
        args: dict[str, Any] = {
            "session_id": session_id,
            "url": url,
        }
        if selector is not None:
            args["selector"] = selector
        if trace:
            args["trace"] = True
        return await self._call_tool("navigate_to", args)

    async def evaluate(self, session_id: str, expression: str) -> Any:
        """Execute JavaScript in the page context."""
        return await self._call_tool("evaluate", {
            "session_id": session_id,
            "expression": expression,
        })

    async def click(self, session_id: str, element_id: str) -> dict:
        """Click an element by its SOM element ID. Returns updated SOM."""
        return await self._call_tool("click", {
            "session_id": session_id,
            "element_id": element_id,
        })

    async def type_text(
        self,
        session_id: str,
        element_id: str,
        text: str,
        *,
        append: bool = False,
    ) -> dict:
        """Type text into a form input or textarea by its SOM element ID."""
        args: dict[str, Any] = {
            "session_id": session_id,
            "element_id": element_id,
            "text": text,
        }
        if append:
            args["append"] = True
        return await self._call_tool("type_text", args)

    async def close_page(self, session_id: str) -> None:
        """Close a browser session and free resources."""
        await self._call_tool("close_page", {"session_id": session_id})

    async def session_status(self) -> SessionStatus:
        """Return capacity and page-state details for active sessions."""
        return _session_status_from_payload(
            await self._call_tool("session_status", {})
        )

    async def trace_status(self, session_id: str) -> TraceStatus:
        """Return bounded, privacy-safe action-tracing status for a session."""
        return _trace_status_from_payload(
            await self._call_tool("trace_status", {"session_id": session_id})
        )
