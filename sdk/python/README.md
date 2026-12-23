<!-- mcp-name: io.github.plasmate-labs/plasmate -->
# plasmate

Agent-native headless browser for Python. HTML in, Semantic Object Model out.

## Install

[Install the native engine](https://docs.plasmate.app/install) first. On
macOS and Linux, the pinned SDK checks an exported absolute
`PLASMATE_INSTALL_DIR`, then PATH, then `$HOME/.local/bin`. If you used
`cargo install plasmate` with the default settings, Python also checks
`$HOME/.cargo/bin` even when that directory is missing from PATH. Pass
`binary="/path/to/plasmate"` to select an engine explicitly.

In a new project directory on macOS or Linux, use Python 3.9 or later to
install the SDK in a virtual environment.

You'll need Git for this install. The pinned SDK fixes a problem in the
PyPI release that can make the first `fetch_page()` return `None`. Both
builds report version 0.4.1, so start with a fresh virtual environment.

```bash
python3 -m venv .venv
. .venv/bin/activate
python -m pip install 'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

### Reuse an existing virtual environment

If the quick start raises `ImportError` for `compile_html` or
`FileNotFoundError` after a Cargo install, pip may have kept an older
0.4.1 build. Activate the environment where you installed Plasmate and
replace just the SDK, keeping its dependencies.

```bash
python -m pip install --force-reinstall --no-deps 'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
python -m pip check
```

## Quick Start

Check the engine and SDK together with a local page. This prints `Books`
without making a network request.

```bash
python - <<'PYTHON'
from plasmate import compile_html, find_by_role

html = '<main><a href="/books">Books</a></main>'
som = compile_html(html)
for region in find_by_role(som, "main"):
    for element in region.elements:
        print(element.text)
PYTHON
```

### Convert HTML in memory to Markdown

If your parser or crawler already gives you an HTML string, pass it directly
to the native engine without creating a temporary file. This example requires
an engine with `plasmate compile --format markdown` and prints a Markdown link.

```python
from plasmate import compile_html_markdown

html = '<main><a href="/books">Bücher</a></main>'
print(compile_html_markdown(html))
```

### Compile a saved page

To try your own UTF-8 HTML file, replace `catalog.html` with its path and
supply the original URL for stable element IDs. The engine reads the file
directly and never fetches the URL.

```python
from plasmate import compile_file

som = compile_file("catalog.html", url="https://example.org/catalog")
print(som.title)
```

For a Markdown string you can pass to a model, use the same saved page
with a native engine that supports `plasmate compile --format markdown`.

```python
from plasmate import compile_file_markdown

print(compile_file_markdown("catalog.html"))
```

`compile_html` and `compile_file` return a validated `Som`. All three helpers
accept `binary=` for a custom executable path and `timeout=` to change the
30-second limit. They require the pinned SDK above and are absent from PyPI 0.4.1.

### Fetch a live page

Run this script in the same environment. In a new terminal, return to the
project directory and run `. .venv/bin/activate` first.

```python
from plasmate import Plasmate, Som, find_by_role

with Plasmate() as browser:
    page = browser.fetch_page("https://example.com")

som = Som.model_validate(page)
print(som.title)
for region in find_by_role(som, "content"):
    for element in region.elements:
        if element.text:
            print(element.text)
```

You should see `Example Domain` followed by the documentation paragraph.
The context manager closes the engine after the fetch. You can keep querying
the saved response without another request.

### Async

```python
import asyncio
from plasmate import AsyncPlasmate


async def main():
    async with AsyncPlasmate() as browser:
        page = await browser.fetch_page("https://example.com")
        print(page["title"])


asyncio.run(main())
```

## API

This reference covers the repository source. The PyPI 0.4.1 release supports
both quick starts above, but omits newer APIs such as `inspect_page`,
`navigate_to` and session tracing.

### `Plasmate(binary="plasmate", timeout=30)`

| Param | Type | Default | Description |
|-------|------|---------|-------------|
| `binary` | `str` | `"plasmate"` | Path to the plasmate binary |
| `timeout` | `float` | `30` | Response timeout in seconds |

### Stateless (one-shot)

- **`fetch_page(url, *, budget=None, javascript=True, selector=None)`** - Returns SOM dict; optionally scopes the result to a region, role, action, or element ID
- **`extract_text(url, *, javascript=True, max_chars=None, selector=None)`** - Returns clean text string; optionally disables JavaScript or scopes extraction before text collection
- **`extract_links(url, *, javascript=True, max_links=None, selector=None)`** - Returns deduplicated outbound URLs; optionally disables JavaScript, caps results, or scopes link discovery
- **`inspect_page(url, *, javascript=False, selector=None, visual_mode="auto", width=None, height=None, screenshot_timeout_ms=None)`** - Returns a bounded structured report; `visual_mode` is typed as `Literal["never", "auto", "always"]` and optionally requests a screenshot

### Stateful (interactive sessions)

- **`open_page(url, selector=None, trace=False)`** - Returns dict with `session_id` and an initial `som`; use `selector` to reduce the initial response while keeping the full page available to the session, and set `trace=True` to opt into bounded, privacy-safe in-memory action tracing
- **`navigate_to(session_id, url, *, selector=None, trace=False)`** - Load a new URL in the same session, optionally narrow the returned SOM with selectors such as `main` or `interactive`, or opt into bounded, privacy-safe in-memory action tracing; the full SOM remains available for interactions
- **`evaluate(session_id, expression)`** - Run JS, get result
- **`click(session_id, element_id)`** - Click element, get updated SOM
- **`type_text(session_id, element_id, text, *, append=False)`** - Type into an input or textarea, get updated SOM
- **`session_status()`** - Inspect session capacity and compact page-state details for active sessions; returns a typed `SessionStatus` mapping
- **`trace_status(session_id)`** - Inspect bounded, privacy-safe in-memory trace retention for a traced session; returns a typed `TraceStatus` mapping
- **`close_page(session_id)`** - Close session

### Lifecycle

The package exports `SDK_VERSION` (the version sent during MCP initialization)
and `__version__` (the installed Python package version) for runtime metadata.

- **`close()`** - Shut down the plasmate process
- **`start()`** - Eagerly start the process; otherwise startup happens on the first tool call
- **`is_started`** - Read-only boolean showing whether the MCP transport is initialized

### Session tracing (source checkout)

```python
from plasmate import Plasmate

with Plasmate() as browser:
    # Inspect structured content with an optional bounded visual fallback
    report = browser.inspect_page("https://example.com", selector="main")
    print(report["som"]["title"])

    # Interactive browsing
    session = browser.open_page("https://example.com", trace=True)
    print(session["session_id"], session["som"]["title"])

    # Keep tracing enabled when navigating within the same session
    session = browser.navigate_to(session["session_id"], "/about", trace=True)

    # Inspect bounded trace retention without exporting page-derived events
    trace = browser.trace_status(session["session_id"])
    print(trace["enabled"], trace["retained_events"])

    title = browser.evaluate(session["session_id"], "document.title")
    print(title)

    browser.close_page(session["session_id"])
```

### Pydantic Models

Parse SOM responses into typed Pydantic v2 models:

```python
from plasmate import Plasmate, Som, find_interactive, find_by_text, flat_elements

browser = Plasmate()
data = browser.fetch_page("https://example.com")
som = Som(**data)

print(som.title)               # "Example Domain"
print(som.meta.element_count)  # 12

for region in som.regions:
    print(f"{region.role}: {len(region.elements)} elements")
```

### Query Helpers

Search and traverse SOM documents:

```python
from plasmate import Som, find_by_role, find_by_id, find_by_tag
from plasmate import find_interactive, find_by_label, find_by_placeholder, find_by_text, flat_elements
from plasmate import (
    find_action_target,
    find_action_target_by_access_key,
    find_action_target_by_href,
    find_action_targets_by_action,
    find_action_targets_by_access_key,
    find_action_targets_by_href,
    find_action_targets_by_label,
)
from plasmate import (
    find_action_targets_by_role,
    get_action_plan,
    get_compression_ratio,
    get_token_estimate,
)

# Find all navigation regions. Common selector aliases are accepted too:
# "nav", "main-content", "article", and "role=navigation".
navs = find_by_role(som, "role=navigation")

# Find a specific element
el = find_by_id(som, "e5")
if el:
    print(el.role, el.text)

# Find an element by its stable test locator
save_button = find_by_test_id(som, "save-button")

# Find all links
links = find_by_tag(som, "link")

# Find controls that are not marked current (`current=false` is equivalent)
not_current = find_by_tag(som, "not-current")

# Match one exact aria-current token, including action targets
current_page = find_by_tag(som, "current:page")
current_page_actions = find_action_targets_by_role(som, "current=page")

# Get all interactive elements (buttons, inputs, etc.)
for el in find_interactive(som):
    print(f"{el.id}: {el.role} - {el.text}")

# Get compact action targets for cached agent workflows
for target in get_action_plan(som):
    if target["enabled"]:
        print(target["id"], target["cache_key"], target["actions"], target.get("target"), target.get("download"))

# Resolve a stored replay id from SOM id, cache key, HTML id, test id, or explicit label
save = find_action_target(som, "plasmate-action:v1:...", enabled_only=True)
save_by_label = find_action_target(som, "Save", by="label", enabled_only=True)
settings_link = find_action_target_by_href(som, "/settings", enabled_only=True)
buttons = find_action_targets_by_label(som, "save")
settings_links = find_action_targets_by_href(som, "/settings")
enabled_buttons = find_action_targets_by_role(som, "button", enabled_only=True)
enabled_clicks = find_action_targets_by_action(som, "click", enabled_only=True)
shortcut_actions = find_action_targets_by_access_key(som, "s", enabled_only=True)
shortcut_action = find_action_target_by_access_key(som, "s", enabled_only=True)

# Search by access-key token, visible text, or accessible label (case-insensitive)
shortcut_matches = find_by_access_key(som, "s")
results = find_by_text(som, "sign up")
# Use exact=True for a case-sensitive, whitespace-normalized match.
exact_results = find_by_text(som, "Sign up", exact=True)
labeled = find_by_label(som, "email")
# Placeholder searches are case-insensitive substring matches by default;
# use exact=True for a case-sensitive, whitespace-normalized match.
placeholders = find_by_placeholder(som, "example.com")
exact_placeholders = find_by_placeholder(som, "you@example.com", exact=True)

# Flatten all elements for iteration
all_elements = flat_elements(som)
print(f"{len(all_elements)} total elements")

# Estimate token usage
tokens = get_token_estimate(som)
print(f"~{tokens} tokens")

ratio = get_compression_ratio(som)
print(f"{ratio}x source-to-SOM ratio")
```

## How It Works

The SDK spawns `plasmate mcp` as a child process and communicates via JSON-RPC 2.0 over stdio. The plasmate binary handles HTML parsing, JavaScript execution (V8), and SOM compilation in Rust.

## License

Apache-2.0
