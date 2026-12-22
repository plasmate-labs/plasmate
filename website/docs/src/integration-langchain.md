# LangChain Integration

LangChain tools and a document loader for Plasmate, returning structured SOM instead of raw HTML. Output size and token use depend on the source page and model tokenizer.

Plasmate's SOM output compiles web pages into compact, structured representations that preserve interactive elements and content hierarchy. This integration provides LangChain-native tools for stateless fetching, persistent browsing, and batch document loading.

## Installation

[Install the native engine](install) first. Use Python 3.10+ in a virtual
environment. Install the SDK and adapter together from the same checkout.
The published `plasmate` 0.4.1 client can read the initialization reply as
the first page, and `langchain-plasmate` 0.5.0 lacks the action helpers below.

```sh
git clone --depth 1 https://github.com/plasmate-labs/plasmate.git
cd plasmate
python -m pip install ./sdk/python ./integrations/langchain
```

## Quick Start

### Create your first LangChain document offline

From the checkout, run this in the same virtual environment. The native
compiler reads HTML from stdin. The URL identifies the source in the
document metadata and is never fetched.

```sh
printf '%s\n' '<title>Catalog</title><main><p>Desk lamp</p></main>' |
  python integrations/langchain/example.py --html - --url https://example.org/catalog
```

Look for `https://example.org/catalog`, `Page: Catalog` and `Desk lamp`.
To read a saved file, replace `--html -` with `--html page.html` and omit
the `printf` pipeline. On macOS and Linux, the SDK also checks
`~/.local/bin` when the engine is missing from PATH.

### Fetch a page without a model or API key

```python
from langchain_plasmate import PlasmateFetchTool
from plasmate import Plasmate

with Plasmate() as client:
    fetch = PlasmateFetchTool(client=client)
    url = "https://docs.plasmate.app/integration-langchain"
    result = fetch.invoke(url)
    print(result[:500])
```

Look for a `Page:` line containing “LangChain” and a `URL:` line.
The tool returns text. For a structured SOM dictionary, call
`client.fetch_page(url)` inside the same block.

## Agent with browsing tools

From the repository root, run the companion example in the same virtual
environment to check the fetch tool and document loader without a model.

```sh
python integrations/langchain/example.py
```

To have a LangChain 1.x agent summarize the installation steps, configure
`OPENAI_API_KEY` in your environment and run the following commands. This
sends page content to OpenAI and may incur API charges. The agent has access
to the read-only `plasmate_fetch` tool.

```sh
python -m pip install "langchain>=1,<2" langchain-openai
python integrations/langchain/example.py --agent
```

### Document loader

```python
from langchain_plasmate import PlasmateSOMLoader

loader = PlasmateSOMLoader([
    "https://example.com",
    "https://news.ycombinator.com",
])
docs = loader.load()

for doc in docs:
    print(f"{doc.metadata['title']} -  {doc.metadata['element_count']} elements")
    print(doc.page_content[:200])
    print()
```

## Available Tools

### `PlasmateFetchTool`

Stateless page fetch. Each call creates a fresh connection, fetches the URL, and returns SOM text. Best for one-off page reads.

```python
from langchain_plasmate import PlasmateFetchTool

fetch = PlasmateFetchTool()
result = fetch.invoke("https://example.com")
```

### `PlasmateNavigateTool`

Opens a URL in a persistent browser session. Use with `PlasmateClickTool` and `PlasmateTypeTool` for multi-step browsing workflows.

```python
from langchain_plasmate import get_plasmate_tools

tools = get_plasmate_tools()
fetch, navigate, click, type_tool = tools
```

### `PlasmateClickTool`

Clicks an interactive element by its SOM element ID (e.g., `e_a1b2c3d4e5f6`). Requires an active session from `PlasmateNavigateTool`.

### `PlasmateTypeTool`

Types text into a form input or textarea by SOM element ID. Takes `element_id` and `text` as input.

### `get_plasmate_tools()`

Returns all four tools with a shared Plasmate client and browser session:

```python
from langchain_plasmate import get_plasmate_tools
from plasmate import Plasmate

# Default client
tools = get_plasmate_tools()

# Custom client
client = Plasmate(binary="/path/to/plasmate", timeout=60)
tools = get_plasmate_tools(client=client)
```

## PlasmateSOMLoader

Loads web pages as LangChain `Document` objects with SOM text as `page_content`.

```python
PlasmateSOMLoader(
    urls=["https://example.com"],
    budget=2000,          # optional token budget per page
    javascript=True,      # enable JS execution (default)
    client=None,          # optional Plasmate instance
)
```

Document metadata includes: `url`, `title`, `lang`, `html_bytes`, `som_bytes`, `element_count`, `interactive_count`, and optionally `description`, `open_graph`, `json_ld`.

## Find interactive elements

Interactive form controls include action-state cues such as `[disabled]`,
`[enabled]`, `[required]`, `[group="Billing"]`, `[current="page"]`,
`[controls="panel-id"]`, `[haspopup="menu"]`, and `[description="..."]`
when Plasmate emits those SOM attrs. Agents should use those cues before
calling `plasmate_click` or `plasmate_type`.

For agent prompts that need a compact action menu, use the shared action-plan
helpers before constructing messages:

```python
from langchain_plasmate import (
    action_target_index,
    find_action_targets_by_action,
    find_action_targets_by_role,
)

from plasmate import Plasmate

with Plasmate() as client:
    som = client.fetch_page("https://docs.plasmate.app/integration-langchain")

index = action_target_index(som, enabled_only=True)
buttons = find_action_targets_by_role(som, "button", enabled_only=True)
clicks = find_action_targets_by_action(som, "click", enabled_only=True)
```

## Output size

SOM is designed to retain semantic regions and supported interactive elements
while removing scripts, styles, hidden elements, and layout-only markup. The
result is page-dependent. In the v0.5.1 observational snapshots, the median
serialized-byte ratio was 9.98x across 83 successful non-JavaScript inputs out
of 98 attempted and 9.32x across 82 successful JavaScript inputs out of 98
attempted. Those byte ratios are not universal token, cost, latency, or
task-success guarantees. Measure `PlasmateSOMLoader` and the alternative loader
on your own corpus and tokenizer.
