# langchain-plasmate

LangChain integration for [Plasmate](https://github.com/plasmate-labs/plasmate)
— an agent-native headless browser that returns **SOM (Semantic Object Model)**
output instead of raw HTML.

SOM compiles web pages into compact, structured representations that preserve
supported interactive elements, content hierarchy, and navigation landmarks
while stripping scripts, styles, and layout noise. Output size and tokenization
depend on the page, configuration, serializer, and model tokenizer. Plasmate's
retained v0.5.1 public-web evidence measures serialized bytes, not LangChain
token use; see the [benchmark policy](../../docs/BENCHMARKING.md).

## Installation

[Install the native engine](https://docs.plasmate.app/install) first. Use Python 3.10+ in a virtual
environment. Install the SDK and adapter together from the same checkout.
The published `plasmate` 0.4.1 client can read the initialization reply as
the first page, and `langchain-plasmate` 0.5.0 lacks the action helpers below.

```sh
plasmate --version
git clone --depth 1 https://github.com/plasmate-labs/plasmate.git
cd plasmate
python -m pip install ./sdk/python ./integrations/langchain
```

## Quick Start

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

## Find interactive elements

Interactive form controls include action-state cues such as `[enabled]`,
`[disabled]`, `[readonly]`, `[inert]`, `[blocked_reason=disabled]`,
`[blocked_reason=readonly]`, `[blocked_reason=inert]`, `[cache_key=plasmate-action:v1:...]`, `[required]`, `[group="Billing"]`,
`[checked="true"]`, `[expanded="false"]`, `[pressed="false"]`,
`[selected="true"]`, `[current="page"]`, `[controls="menu-id"]`,
`[haspopup="menu"]`, `[autocomplete="email"]`, `[inputmode="email"]`,
`[name="evidence"]`, `[accept="image/png,.pdf"]`,
`[capture="environment"]`, `[multiple="true"]`, `[enterkeyhint="next"]`, `[autocapitalize="none"]`,
`[dirname="field.dir"]`, `[spellcheck="false"]`, `[form="settings-form"]`,
`[list="email-suggestions"]`, `[target="_blank"]`, `[rel="noopener"]`,
`[download="report.csv"]`, `[popovertarget="panel-id"]`,
`[popovertargetaction="show"]`, `[commandfor="panel-id"]`,
`[button_type="submit"]`, `[formaction="/save"]`, `[formmethod="post"]`,
`[formenctype="application/x-www-form-urlencoded"]`, `[formtarget="_top"]`,
`[formnovalidate="true"]`,
`[command="toggle-popover"]`, `[accesskey="s"]`, `[maxlength="64"]`,
`[pattern="..."]`, `[invalid="grammar"]`, `[aria_autocomplete="list"]`,
`[aria_placeholder="Prompt text"]`, `[active_descendant="suggestion-1"]`,
`[errormessage="email-error"]`,
`[keyshortcuts="Meta+S"]`,
`[roledescription="primary action"]`, `[busy="true"]`, `[live="polite"]`,
`[atomic="false"]`, `[relevant="additions text"]`, `[owns="menu-id"]`,
`[flowto="next-step"]`, `[details="details-id"]`, `[multiline="true"]`,
`[multiselectable="true"]`, `[orientation="horizontal"]`, `[level="2"]`,
`[posinset="1"]`, `[setsize="3"]`, `[valuenow="40"]`,
`[min="1"]`, `[max="100"]`, `[step="5"]`, and
`[description="..."]`. Agents should use those cues before calling
`plasmate_click` or `plasmate_type`, and can use cache keys to dedupe repeated
local action menus.

For replay lookups in app code, `action_target_index(som)`,
`find_action_target(som, value)`, `find_action_targets_by_role(som, role)`,
and `find_action_targets_by_action(som, action)` resolve compact targets by
SOM id, deterministic cache key, original `html_id`, `test_id`, role, or
action without a custom tree scan:

```python
from langchain_plasmate import (
    action_target_index,
    find_action_target,
    find_action_targets_by_action,
    find_action_targets_by_role,
)

from plasmate import Plasmate

with Plasmate() as client:
    som = client.fetch_page("https://docs.plasmate.app/integration-langchain")

index = action_target_index(som)
links = find_action_targets_by_role(som, "link", enabled_only=True)
enabled_clicks = find_action_targets_by_action(som, "click", enabled_only=True)
print(len(links), len(enabled_clicks))
if links:
    print(find_action_target(som, links[0]["id"]))
```

## Agent with browsing tools

This optional example uses the legacy LangChain 0.3 agent API,
`langchain-openai` and an OpenAI API key.

```python
from langchain.agents import AgentExecutor, create_tool_calling_agent
from langchain_core.prompts import ChatPromptTemplate
from langchain_openai import ChatOpenAI
from langchain_plasmate import get_plasmate_tools

tools = get_plasmate_tools()
llm = ChatOpenAI(model="gpt-4o")

prompt = ChatPromptTemplate.from_messages([
    ("system", "You can browse the web using Plasmate tools."),
    ("human", "{input}"),
    ("placeholder", "{agent_scratchpad}"),
])

agent = create_tool_calling_agent(llm, tools, prompt)
executor = AgentExecutor(agent=agent, tools=tools)

result = executor.invoke({
    "input": "Go to Hacker News and tell me the top 3 stories"
})
print(result["output"])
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
    print(f"{doc.metadata['title']} — {doc.metadata['element_count']} elements")
    print(doc.page_content[:200])
    print()
```

## Token usage

Token counts depend on the page, selected SOM scope, serializer, and target
model tokenizer. This integration does not retain a LangChain token benchmark,
so it does not publish fixed token or savings values as measured results.

The loader exposes `html_bytes` and `som_bytes` in document metadata. Those are
serialized byte counts, not token counts, and do not imply a fixed savings ratio.
For a task-specific comparison, run the raw and SOM outputs through the target
model tokenizer and retain the page set, configuration, tokenizer version, and
complete input denominator.

SOM preserves supported interactive elements, headings, and content structure
while stripping scripts, styles, hidden elements, and layout-only markup.

## Tools Reference

### `PlasmateFetchTool`

Stateless page fetch — returns SOM text for a single URL.

| Field | Value |
|-------|-------|
| Name | `plasmate_fetch` |
| Input | `url` (string), optional `budget` (integer), `javascript` (boolean), and `selector` (string) |
| Output | SOM text with element IDs |

### `PlasmateNavigateTool`

Opens a URL in a persistent browser session. Subsequent click/type calls target this page.

| Field | Value |
|-------|-------|
| Name | `plasmate_navigate` |
| Input | `url` (string) and optional `selector` (string) |
| Output | SOM text with element IDs |

Use `selector` when the agent only needs a focused response, such as
`main` for page content or `interactive` for actionable controls. The
persistent session still keeps the full page available for subsequent
click/type operations.

### `PlasmateClickTool`

Clicks an interactive element by its SOM element ID (e.g., `e_a1b2c3d4e5f6`).

| Field | Value |
|-------|-------|
| Name | `plasmate_click` |
| Input | `element_id` (string) |
| Output | Updated SOM text |

### `PlasmateTypeTool`

Types text into a form input or textarea by its SOM element ID.

| Field | Value |
|-------|-------|
| Name | `plasmate_type` |
| Input | `element_id` (string), `text` (string) |
| Output | Updated SOM text |

### `get_plasmate_tools()`

Returns all four tools with a shared Plasmate client and browser session.

```python
from langchain_plasmate import get_plasmate_tools
from plasmate import Plasmate

# Default client
tools = get_plasmate_tools()

# Custom client
client = Plasmate(binary="/path/to/plasmate", timeout=60)
tools = get_plasmate_tools(client=client)
```

## Loader Reference

### `PlasmateSOMLoader`

Loads web pages as LangChain `Document` objects with SOM text as content.

```python
PlasmateSOMLoader(
    urls=["https://example.com"],
    budget=2000,          # optional token budget per page
    javascript=True,      # enable JS execution (default)
    selector="main",     # optional SOM scope for each page
    client=None,          # optional Plasmate instance
)
```

**Document metadata** includes: `url`, `title`, `lang`, `html_bytes`, `som_bytes`, `element_count`, `interactive_count`, and optionally `description`, `open_graph`, `json_ld`.

## Configuration

All tools accept an optional `Plasmate` client instance for custom configuration:

```python
from plasmate import Plasmate
from langchain_plasmate import PlasmateFetchTool

client = Plasmate(binary="/opt/plasmate/bin/plasmate", timeout=60)
fetch = PlasmateFetchTool(client=client)
```

## License

MIT
