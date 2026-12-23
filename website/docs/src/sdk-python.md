# Python SDK

The official Python SDK for Plasmate, with Pydantic models and SOM query helpers.

## Installation

[Install the native engine](install) first. On macOS or Linux, start in an
empty directory with Git and Python 3.9 or later.

Use a fresh virtual environment for the pinned SDK below. The PyPI release
of plasmate 0.4.1 can return `None` on the first `fetch_page()` call because
it reads the MCP initialization reply as the page. The pinned revision fixes
that handshake and includes `compile_html()` for the offline example below.
Both builds report version 0.4.1.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install 'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

In a new terminal, run `. .venv/bin/activate` again. The pinned SDK checks
an exported absolute `PLASMATE_INSTALL_DIR`, then `PATH`, then
`$HOME/.local/bin`. If you used `cargo install plasmate` with the default
settings, Python also checks `$HOME/.cargo/bin` even when that directory
is missing from `PATH`.

### Upgrade an existing 0.4.1 environment

If you already installed 0.4.1 from PyPI or an earlier Git revision, pip can
keep the old package because the version number is unchanged. If the example
raises `ImportError` for `compile_html` or `FileNotFoundError` for a
home-installed engine, activate that environment and replace just the SDK
while keeping its dependencies.

```sh
python -m pip install --force-reinstall --no-deps 'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

## Quick Start

### Query local HTML

Run this in the same shell to check that Python can find the engine and read
its output without making a network request.

```sh
python - <<'PYTHON'
from plasmate import compile_html, find_by_role

html = '<main><a href="/books">Books</a></main>'
som = compile_html(html)
for region in find_by_role(som, "main"):
    for element in region.elements:
        print(element.text)
PYTHON
```

You should see `Books`. Replace `html` with your own markup to try another page.

### Fetch a live page

The SDK starts the native engine over MCP for live requests.
`fetch_page()` returns a dictionary. Pass it to `Som.model_validate()` once
so the query helpers can read the model's regions and elements.

```python
from plasmate import Plasmate, Som
from plasmate.query import find_by_role

with Plasmate() as client:
    page = client.fetch_page("https://example.com")

som = Som.model_validate(page)
print(som.title)
content = find_by_role(som, "content")
for region in content:
    for element in region.elements:
        if element.text:
            print(element.text)
```

For Example Domain, look for the page title followed by the paragraph
about using the domain in documentation. Reuse `som` in the query examples below.

## Pydantic Models

All SOM types are fully typed Pydantic models, making them easy to validate and serialize.

### `Som`

```python
class Som(BaseModel):
    som_version: str
    url: str
    title: str
    lang: str
    regions: List[SomRegion]
    meta: SomMeta
    structured_data: Optional[StructuredData] = None
```

### `SomRegion`

```python
class SomRegion(BaseModel):
    id: str
    role: RegionRole   # navigation, main, aside, header, footer, form, dialog, content
    label: Optional[str] = None
    action: Optional[str] = None
    method: Optional[str] = None
    elements: List[SomElement]
```

### `SomElement`

```python
class SomElement(BaseModel):
    id: str
    role: ElementRole  # link, button, text_input, textarea, select, checkbox, radio, heading, image, list, table, paragraph, section, separator
    text: Optional[str] = None
    label: Optional[str] = None
    actions: Optional[List[str]] = None
    attrs: Optional[ElementAttrs] = None
    children: Optional[List[SomElement]] = None
    hints: Optional[List[SemanticHint]] = None
```

### `SomMeta`

```python
class SomMeta(BaseModel):
    html_bytes: int
    som_bytes: int
    element_count: int
    interactive_count: int
```

## Query Helpers

### `find_by_role(som, role)`

Find all regions matching a given role.

```python
from plasmate.query import find_by_role

nav_regions = find_by_role(som, "navigation")
```

### `find_by_id(som, element_id)`

Find a single element by its stable ID.

```python
from plasmate.query import find_by_id

el = find_by_id(som, "login-btn")
if el:
    print(el.text)
```

### `find_by_tag(som, tag)`

Find elements matching a tag/role string.

```python
from plasmate.query import find_by_tag

links = find_by_tag(som, "link")
```

### `find_interactive(som)`

Return all interactive elements.

```python
from plasmate.query import find_interactive

interactive = find_interactive(som)
print(f"{len(interactive)} interactive elements")
```

### `get_action_plan(som)`

The five action plan and target helpers below are available in the
[SDK source](https://github.com/plasmate-labs/plasmate/tree/master/sdk/python).
If you installed `plasmate==0.4.1` from PyPI, skip to [find_by_text](#findbytextsom-text).

Return compact action targets with stable ids, deterministic `cache_key` values, labels, action lists, and availability state.

```python
from plasmate.query import get_action_plan

for target in get_action_plan(som):
    if target["enabled"]:
        print(target["id"], target["cache_key"], target["actions"], target.get("label"))
```

### `get_action_plan_cache_key(item)`

Return the same deterministic cache key used by `get_action_plan()` for a compact target.

```python
from plasmate.query import get_action_plan_cache_key

cache_key = get_action_plan_cache_key(target)
```

### `get_action_plan_index(som, enabled_only=False)`

Return compact action targets indexed by replay ids and grouped by role/action.
Use this when an agent needs a small action menu instead of the full SOM.

```python
from plasmate.query import get_action_plan_index

index = get_action_plan_index(som, enabled_only=True)
buttons = index["by_role"].get("button", [])
click_targets = index["by_action"].get("click", [])
```

### `find_action_targets_by_role(som, role, enabled_only=False)`

Return compact action targets for one SOM role without scanning the full plan.

```python
from plasmate.query import find_action_targets_by_role

buttons = find_action_targets_by_role(som, "button", enabled_only=True)
```

### `find_action_targets_by_action(som, action, enabled_only=False)`

Return compact action targets exposing one action.

```python
from plasmate.query import find_action_targets_by_action

clicks = find_action_targets_by_action(som, "click", enabled_only=True)
```

### `find_by_text(som, text)`

Find elements whose text content contains the given string (case-insensitive).

```python
from plasmate.query import find_by_text

matches = find_by_text(som, "Sign in")
```

### `flat_elements(som)`

Flatten all elements across all regions into a single list.

```python
from plasmate.query import flat_elements

all_elements = flat_elements(som)
```

### `get_token_estimate(som)`

Estimate the LLM token count for the SOM (heuristic: ~4 characters per token).

```python
from plasmate.query import get_token_estimate

tokens = get_token_estimate(som)
print(f"~{tokens} tokens")
```

## Client API

### Synchronous Client

Use `open_page()` when you need to run JavaScript on the page you just
loaded. Both scripts below print `Example Domain`. The `finally` block
releases the session even if evaluation fails, and the context manager
shuts down the engine.

```python
from plasmate import Plasmate

with Plasmate(binary="plasmate", timeout=30) as client:
    session = client.open_page("https://example.com")
    session_id = session["session_id"]
    try:
        result = client.evaluate(session_id, "document.title")
        print(result["result"])
    finally:
        client.close_page(session_id)
```

For plain text without a persistent session, use
`client.extract_text("https://example.com")` inside the context manager.

## Async Support

Save this example as a Python script. In a notebook with a running event
loop, replace `asyncio.run(main())` with `await main()`.

```python
import asyncio
from plasmate import AsyncPlasmate


async def main():
    async with AsyncPlasmate() as client:
        session = await client.open_page("https://example.com")
        session_id = session["session_id"]
        try:
            result = await client.evaluate(session_id, "document.title")
            print(result["result"])
        finally:
            await client.close_page(session_id)


asyncio.run(main())
```

Both clients communicate with the `plasmate mcp` subprocess over JSON-RPC 2.0 on stdio.
