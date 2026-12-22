"""Plasmate SOM extractor for Browser Use.

Provides SOM-based content extraction that can replace or complement
Browser Use's default DOM serialization. Output size, tokenization, and cost
depend on the page and workflow; measure the target workload before estimating.
"""

import asyncio
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any, Optional

from som_parser import (
    from_plasmate,
    find_action_target,
    find_action_targets_by_action,
    find_action_targets_by_role,
    parse_som,
    get_action_plan,
    get_action_plan_index,
    get_links,
    get_text,
    to_markdown,
)


_CLI_ERROR_DETAIL_LIMIT = 200
_SYSTEM_BIN = Path("/usr/local/bin")


def _default_binary() -> str:
    """Prefer an exported installer directory, then PATH and standard installs."""
    if os.name != "posix":
        return "plasmate"

    install_dir = Path(os.environ.get("PLASMATE_INSTALL_DIR", ""))
    if install_dir.is_absolute():
        candidate = install_dir / "plasmate"
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)

    if shutil.which("plasmate"):
        return "plasmate"

    home = Path(os.environ.get("HOME", ""))
    cargo_home = Path(os.environ.get("CARGO_HOME", ""))
    if not cargo_home.is_absolute():
        cargo_home = home / ".cargo"

    for directory in (home / ".local/bin", cargo_home / "bin", _SYSTEM_BIN):
        candidate = directory / "plasmate"
        if candidate.is_absolute() and candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return "plasmate"


def _bounded_cli_detail(stderr: str) -> str:
    """Return a compact diagnostic detail for a failed Plasmate CLI call."""
    detail = " ".join(stderr.split())[:_CLI_ERROR_DETAIL_LIMIT]
    return detail or "Unknown error"


def _format_cli_failure(stderr: str) -> str:
    """Return a useful, bounded error for a failed Plasmate CLI read."""
    return f"plasmate fetch failed: {_bounded_cli_detail(stderr)}"


def _parse_som_output(text: str) -> Optional[dict[str, Any]]:
    """Parse the last valid SOM from potentially mixed CLI output."""
    try:
        return from_plasmate(text).model_dump(mode="json")
    except (TypeError, ValueError):
        return None


def _fetch_command(
    binary: str,
    url: str,
    *,
    selector: Optional[str] = None,
    javascript: bool = True,
) -> list[str]:
    """Build the bounded CLI command shared by sync and async reads."""
    command = [binary, "fetch", url]
    if not javascript:
        command.append("--no-js")
    if selector is not None:
        command.extend(["--selector", selector])
    return command


def _read_options(
    *, selector: Optional[str] = None, javascript: bool = True
) -> dict[str, object]:
    """Keep default helper calls backward-compatible while forwarding options."""
    options: dict[str, object] = {}
    if selector is not None:
        options["selector"] = selector
    if not javascript:
        options["javascript"] = False
    return options


def _format_action_plan_item(item: dict[str, object]) -> str:
    """Render one compact action target for LLM page context."""
    actions = ", ".join(str(action) for action in item.get("actions", []))
    role = str(item.get("role", ""))
    element_id = str(item.get("id", ""))
    label = str(
        item.get("label")
        or item.get("placeholder")
        or item.get("name")
        or item.get("href")
        or ""
    )

    parts = [f'  [{element_id}] {role} "{label}"']
    if actions:
        parts.append(f"({actions})")

    flags: list[str] = []
    if item.get("enabled") is False:
        reason = item.get("blocked_reason")
        flags.append(str(reason or "blocked"))
        if reason:
            flags.append(f"blocked_reason={reason}")
    elif item.get("enabled") is True:
        flags.append("enabled")
    if item.get("cache_key"):
        flags.append(f"cache_key={item['cache_key']}")
    if item.get("html_id"):
        flags.append(f"html_id={item['html_id']}")
    if item.get("required") is True:
        flags.append("required")
    if item.get("readonly") is True:
        flags.append("readonly")
    if item.get("inert") is True:
        flags.append("inert")
    if item.get("group"):
        flags.append(f"group={item['group']}")
    if item.get("target"):
        flags.append(f"target={item['target']}")
    if item.get("rel"):
        flags.append(f"rel={item['rel']}")
    if item.get("hreflang"):
        flags.append(f"hreflang={item['hreflang']}")
    if item.get("type"):
        flags.append(f"type={item['type']}")
    if item.get("referrerpolicy"):
        flags.append(f"referrerpolicy={item['referrerpolicy']}")
    if "download" in item:
        flags.append(f"download={item['download']}")
    if item.get("input_type"):
        flags.append(f"type={item['input_type']}")
    if item.get("name"):
        flags.append(f"name={item['name']}")
    if item.get("accept"):
        flags.append(f"accept={item['accept']}")
    if "capture" in item:
        flags.append(f"capture={item['capture']}")
    if "multiple" in item:
        flags.append(f"multiple={item['multiple']}")
    if item.get("selected_values"):
        flags.append(f"selected_values={','.join(item['selected_values'])}")
    if "size" in item:
        flags.append(f"size={item['size']}")
    if item.get("autocomplete"):
        flags.append(f"autocomplete={item['autocomplete']}")
    if item.get("inputmode"):
        flags.append(f"inputmode={item['inputmode']}")
    if item.get("enterkeyhint"):
        flags.append(f"enterkeyhint={item['enterkeyhint']}")
    if item.get("autocapitalize"):
        flags.append(f"autocapitalize={item['autocapitalize']}")
    if item.get("dirname"):
        flags.append(f"dirname={item['dirname']}")
    if item.get("form"):
        flags.append(f"form={item['form']}")
    for form_key in (
        "form_action",
        "form_method",
        "form_target",
        "form_enctype",
        "form_accept_charset",
        "form_autocomplete",
    ):
        if item.get(form_key):
            flags.append(f"{form_key}={item[form_key]}")
    if "form_novalidate" in item:
        flags.append(f"form_novalidate={item['form_novalidate']}")
    if item.get("list"):
        flags.append(f"list={item['list']}")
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
        if item.get(command_key):
            flags.append(f"{command_key}={item[command_key]}")
    if "formnovalidate" in item:
        flags.append(f"formnovalidate={item['formnovalidate']}")
    if item.get("accesskey"):
        flags.append(f"accesskey={item['accesskey']}")
    if item.get("title"):
        flags.append(f"title={item['title']}")
    if item.get("source_role"):
        flags.append(f"source_role={item['source_role']}")
    if item.get("test_id"):
        flags.append(f"test_id={item['test_id']}")
    if "spellcheck" in item:
        flags.append(f"spellcheck={item['spellcheck']}")
    if "draggable" in item:
        flags.append(f"draggable={item['draggable']}")
    if item.get("value"):
        flags.append(f"value={item['value']}")
    for constraint_key in ("minlength", "maxlength", "min", "max", "step", "pattern"):
        if constraint_key in item:
            flags.append(f"{constraint_key}={item[constraint_key]}")
    if "checked" in item:
        flags.append(f"checked={item['checked']}")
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
    ):
        if state_key in item:
            flags.append(f"{state_key}={item[state_key]}")

    if flags:
        parts.append(" ".join(f"[{flag}]" for flag in flags))
    if item.get("description"):
        parts.append(f'- {item["description"]}')

    return " ".join(parts)


class PlasmateExtractor:
    """Extract web page content using Plasmate's SOM format.

    Use this alongside Browser Use to get structured, page-dependent
    page representations instead of raw DOM serialization.
    """

    def __init__(self, plasmate_bin: Optional[str] = None):
        self.plasmate_bin = _default_binary() if plasmate_bin is None else plasmate_bin
        self._verify_binary()

    def _verify_binary(self):
        """Check that plasmate binary is available."""
        try:
            result = subprocess.run(
                [self.plasmate_bin, "--version"],
                capture_output=True, text=True, timeout=5
            )
            if result.returncode != 0:
                raise RuntimeError(
                    f"plasmate binary not working: {_bounded_cli_detail(result.stderr)}"
                )
        except FileNotFoundError:
            raise RuntimeError(
                "plasmate binary not found. Install with: cargo install plasmate\n"
                "Or: curl -fsSL https://plasmate.app/install.sh | sh"
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError("plasmate --version timed out after 5 seconds") from error

    def extract(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> dict:
        """Fetch a URL and return parsed SOM output.

        ``selector`` may scope the result to a SOM region, role, action, or
        element id. Set ``javascript=False`` to pass ``--no-js`` to the CLI.
        Without either option, returns the full SOM dict with default fetch
        behavior.
        """
        command = _fetch_command(
            self.plasmate_bin,
            url,
            selector=selector,
            javascript=javascript,
        )
        try:
            result = subprocess.run(
                command,
                capture_output=True, text=True, timeout=30
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError("plasmate fetch timed out after 30 seconds") from error
        if result.returncode != 0:
            raise RuntimeError(_format_cli_failure(result.stderr))
        som = _parse_som_output(result.stdout)
        if som is None:
            raise RuntimeError(
                f"plasmate returned no valid JSON: {_bounded_cli_detail(result.stdout)}"
            )
        return som

    async def extract_async(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> dict:
        """Async version of extract with optional SOM scoping and JS control."""
        command = _fetch_command(
            self.plasmate_bin,
            url,
            selector=selector,
            javascript=javascript,
        )
        proc = await asyncio.create_subprocess_exec(
            *command,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE
        )
        try:
            stdout, stderr = await asyncio.wait_for(proc.communicate(), timeout=30)
        except asyncio.TimeoutError as error:
            proc.kill()
            await proc.communicate()
            raise RuntimeError("plasmate fetch timed out after 30 seconds") from error
        if proc.returncode != 0:
            raise RuntimeError(_format_cli_failure(stderr.decode(errors="replace")))
        stdout_text = stdout.decode()
        som = _parse_som_output(stdout_text)
        if som is None:
            raise RuntimeError(
                f"plasmate returned no valid JSON: {_bounded_cli_detail(stdout_text)}"
            )
        return som

    def extract_markdown(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> str:
        """Fetch a URL and return SOM content as markdown.

        This is the simplest integration -- just get readable text
        with structure preserved. ``selector`` may scope the SOM before
        markdown conversion. Set ``javascript=False`` to skip JavaScript.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return to_markdown(som)

    async def extract_markdown_async(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> str:
        """Async version of extract_markdown with optional SOM and JS controls."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return to_markdown(som)

    def extract_action_plan(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> list[dict[str, object]]:
        """Fetch a URL and return compact action targets.

        Each target includes the SOM id, role, actions, label/context fields,
        and availability fields such as ``enabled`` and ``blocked_reason``.
        ``selector`` may scope the action plan to a SOM region, role, action,
        or element id. Set ``javascript=False`` to skip JavaScript during the
        fetch.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return get_action_plan(som)

    def extract_action_plan_index(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> dict[str, dict[str, dict[str, object]]]:
        """Fetch a URL and return action targets indexed for replay lookups.

        The returned buckets are ``by_id``, ``by_cache_key``, ``by_html_id``,
        and ``by_test_id`` so Browser Use agents can resolve cached action
        targets without scanning the whole plan. ``selector`` may scope the
        replay index before it is built. Set ``javascript=False`` to skip
        JavaScript during the fetch.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return get_action_plan_index(som, enabled_only=enabled_only)

    def find_action_target(
        self,
        url: str,
        value: str,
        *,
        by: str = "auto",
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> dict[str, object] | None:
        """Fetch a URL and resolve one replay target by SOM id, cache key, HTML id, or test id.

        ``selector`` may scope the lookup to a SOM region, role, action, or
        element id. Set ``javascript=False`` to skip JavaScript during the fetch.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return find_action_target(som, value, by=by, enabled_only=enabled_only)

    def find_action_targets_by_role(
        self,
        url: str,
        role: str,
        *,
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> list[dict[str, object]]:
        """Fetch a URL and return compact action targets with the requested SOM role.

        ``selector`` may scope the lookup before filtering by role. Set
        ``javascript=False`` to skip JavaScript during the fetch.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return find_action_targets_by_role(som, role, enabled_only=enabled_only)

    def find_action_targets_by_action(
        self,
        url: str,
        action: str,
        *,
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> list[dict[str, object]]:
        """Fetch a URL and return compact action targets exposing the requested action.

        ``selector`` may scope the lookup before filtering by action. Set
        ``javascript=False`` to skip JavaScript during the fetch.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return find_action_targets_by_action(som, action, enabled_only=enabled_only)

    async def extract_action_plan_async(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> list[dict[str, object]]:
        """Async version of extract_action_plan with optional SOM scoping."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return get_action_plan(som)

    async def extract_action_plan_index_async(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> dict[str, dict[str, dict[str, object]]]:
        """Async version with optional selector and JS control."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return get_action_plan_index(som, enabled_only=enabled_only)

    async def find_action_target_async(
        self,
        url: str,
        value: str,
        *,
        by: str = "auto",
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> dict[str, object] | None:
        """Async version with optional selector and JS control."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return find_action_target(som, value, by=by, enabled_only=enabled_only)

    async def find_action_targets_by_role_async(
        self,
        url: str,
        role: str,
        *,
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> list[dict[str, object]]:
        """Async version with optional selector and JS control."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return find_action_targets_by_role(som, role, enabled_only=enabled_only)

    async def find_action_targets_by_action_async(
        self,
        url: str,
        action: str,
        *,
        selector: Optional[str] = None,
        enabled_only: bool = False,
        javascript: bool = True,
    ) -> list[dict[str, object]]:
        """Async version with optional selector and JS control."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        som = parse_som(som_data)
        return find_action_targets_by_action(som, action, enabled_only=enabled_only)

    def get_page_context(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> str:
        """Get a structured page context string for LLM consumption.

        Returns a formatted string with:
        - Page title and URL
        - Interactive elements (what the agent can do)
        - Content summary
        - Compression stats

        ``selector`` may scope the context to a SOM region, role, action, or
        element id before it is formatted. Set ``javascript=False`` to skip
        JavaScript during the fetch.
        """
        som_data = self.extract(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        return self._build_context(som_data)

    def extract_from_html(
        self,
        html: str,
        *,
        url: str = "https://localhost",
        selector: Optional[str] = None,
    ) -> dict[str, Any]:
        """Return a SOM dict from saved HTML without fetching or running scripts.

        Supply the original URL to generate stable IDs.
        """
        command = [self.plasmate_bin, "compile", "--url", url]
        if selector is not None:
            command.extend(["--selector", selector])
        try:
            result = subprocess.run(
                command, input=html, capture_output=True, encoding="utf-8", timeout=30
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError("plasmate compile timed out after 30 seconds") from error
        if result.returncode != 0:
            detail = _bounded_cli_detail(result.stderr)
            raise RuntimeError(f"plasmate compile failed: {detail}")
        som = _parse_som_output(result.stdout)
        if som is None:
            raise RuntimeError("plasmate compile returned no valid SOM")
        return som

    async def extract_from_html_async(
        self,
        html: str,
        *,
        url: str = "https://localhost",
        selector: Optional[str] = None,
    ) -> dict[str, Any]:
        """Return structured SOM from a snapshot without blocking the event loop."""
        return await asyncio.to_thread(
            self.extract_from_html, html, url=url, selector=selector
        )

    def get_page_context_from_html(
        self,
        html: str,
        *,
        url: str = "https://localhost",
        selector: Optional[str] = None,
    ) -> str:
        """Format saved HTML as agent context without fetching or running scripts."""
        som = self.extract_from_html(html, url=url, selector=selector)
        return self._build_context(som)

    async def get_page_context_from_html_async(
        self,
        html: str,
        *,
        url: str = "https://localhost",
        selector: Optional[str] = None,
    ) -> str:
        """Compile a browser snapshot without blocking the event loop."""
        return await asyncio.to_thread(
            self.get_page_context_from_html, html, url=url, selector=selector
        )

    async def get_page_context_async(
        self,
        url: str,
        *,
        selector: Optional[str] = None,
        javascript: bool = True,
    ) -> str:
        """Async version of get_page_context with optional JS control."""
        som_data = await self.extract_async(
            url, **_read_options(selector=selector, javascript=javascript)
        )
        return self._build_context(som_data)

    def _build_context(self, som_data: dict) -> str:
        """Build the LLM context string from raw SOM data."""
        som = parse_som(som_data)

        lines = []
        lines.append(f"# {som.title}")
        lines.append(f"URL: {som.url}")
        lines.append(f"Language: {som.lang}")
        lines.append("")

        # Interactive elements
        action_plan = get_action_plan(som)
        if action_plan:
            lines.append(f"## Interactive Elements ({len(action_plan)})")
            for item in action_plan:
                lines.append(_format_action_plan_item(item))
            lines.append("")

        # Links
        links = get_links(som)
        if links:
            lines.append(f"## Links ({len(links)})")
            for link in links[:20]:  # Cap at 20
                lines.append(f"  [{link['id']}] {link['text']} -> {link['href']}")
            if len(links) > 20:
                lines.append(f"  ... and {len(links) - 20} more")
            lines.append("")

        # Content
        text = get_text(som)
        if text:
            lines.append("## Content")
            lines.append(text[:2000])  # Cap content
            if len(text) > 2000:
                lines.append(f"... ({len(text) - 2000} more characters)")

        # Stats
        meta = som.meta
        ratio = meta.html_bytes / max(meta.som_bytes, 1)
        lines.append("")
        lines.append("---")
        lines.append(f"Compression: {ratio:.1f}x ({meta.html_bytes} HTML bytes -> {meta.som_bytes} SOM bytes)")
        lines.append(f"Elements: {meta.element_count} ({meta.interactive_count} interactive)")

        return "\n".join(lines)
