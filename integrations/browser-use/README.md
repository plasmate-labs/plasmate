# plasmate-browser-use

SOM-based content extraction for [Browser Use](https://github.com/browser-use/browser-use).
It uses Plasmate's Semantic Object Model (SOM) to provide structured page
context as an alternative to Browser Use's configured page representation.

Instead of sending raw markup, Plasmate emits a compact semantic
representation. Output size, tokenization, retained information, cost, latency,
and task quality depend on the page and workflow. Retained v0.5.1 Plasmate
snapshots measured serialized bytes, not Browser Use token usage; see the
[benchmark policy](../../docs/BENCHMARKING.md) before citing a result.

## Install

[Install the native engine](https://docs.plasmate.app/install) first. Use
Python 3.11 or newer in a virtual environment. Install the parser and
extractor together from the same checkout. The PyPI release of
`plasmate-browser-use` 0.5.0 rejects `selector`, and the PyPI release of
`som-parser` 0.3.0 lacks `find_action_target`, which the source extractor imports.

```bash
git clone --depth 1 https://github.com/plasmate-labs/plasmate.git
cd plasmate
python -m pip install ./packages/som-parser-python ./integrations/browser-use
```

On macOS and Linux, if you installed the engine in a custom directory,
export its absolute path before running the example, for instance
`export PLASMATE_INSTALL_DIR="$HOME/tools/bin"`. The extractor looks for
an executable there first, then checks `PATH`, `$HOME/.local/bin`,
`$HOME/.cargo/bin` and finally `/usr/local/bin`. If you export an absolute
`CARGO_HOME`, the Cargo lookup uses `$CARGO_HOME/bin` in place of
`$HOME/.cargo/bin`. Passing `plasmate_bin` to `PlasmateExtractor`
overrides discovery.

## Quick Start

### Try the bundled store offline

From the repository root, run the example with the native engine and the
two Python packages installed above.

```bash
python integrations/browser-use/examples/offline_context.py
```

If you use uv, you can skip the pip install and run this from the checkout
root after installing the native engine. uv uses the parser in this checkout
and creates the project environment automatically.

```bash
uv run --project integrations/browser-use python integrations/browser-use/examples/offline_context.py
```

Look for `Widget Pro` in the page context. The `main` selector excludes
the navigation link `Cart (3)`.

### Try your own saved page

Save a page as UTF-8 HTML and pass its path and original URL from the
repository root. For example, try a local order page:

```bash
printf '%s\n' '<title>Orders</title><main><a href="/orders/42">Track order</a></main>' > orders.html
python integrations/browser-use/examples/offline_context.py orders.html --url https://shop.example/orders
```

Look for `Track order` in the interactive elements. For your own file, the
example includes the whole page so you can inspect links outside `main`.
The engine uses the URL for stable element IDs without fetching the page
or running scripts. If omitted, the URL defaults to `https://localhost`
for saved files. Relative links stay relative.

If another program already produces HTML, pass `-` to read its UTF-8
output directly. Try this from the repository root without creating a file:

```bash
printf '%s\n' '<main><a href="/orders/42">Track order</a></main>' |
  python integrations/browser-use/examples/offline_context.py - --url https://shop.example/orders
```

### Read a link from saved HTML in Python

Use `extract_from_html()` to inspect the same SOM dictionary shape as
`extract()` without a network request. This example reads the first link
from a one-link fixture and prints `Track order /orders/42`.

```python
from plasmate_browser_use import PlasmateExtractor

som = PlasmateExtractor().extract_from_html(
    '<main><a href="/orders/42">Track order</a></main>',
    url="https://shop.example/orders",
)
link = som["regions"][0]["elements"][0]
print(link["text"], link["attrs"]["href"])
```

### Read a snapshot inside an async agent

Create the extractor once before starting the event loop. Inside an agent
callback, pass the HTML you already captured to `extract_from_html_async()`.
This runs the compiler on a worker thread and returns the same SOM dictionary
as `extract_from_html()`. The example prints `/orders/42` without opening
a browser.

```python
import asyncio
from plasmate_browser_use import PlasmateExtractor

extractor = PlasmateExtractor()


async def order_link(html):
    som = await extractor.extract_from_html_async(
        html, url="https://shop.example/orders", selector="main"
    )
    return som["regions"][0]["elements"][0]["attrs"]["href"]


snapshot = '<nav><a href="/">Home</a></nav><main><a href="/orders/42">Track order</a></main>'
print(asyncio.run(order_link(snapshot)))
```

In an existing event loop, use `await order_link(snapshot)` directly.

### Basic extraction

```python
from plasmate_browser_use import PlasmateExtractor

extractor = PlasmateExtractor()

# Get raw SOM data as a dict
som = extractor.extract("https://news.ycombinator.com")
print(f"Elements: {som['meta']['element_count']}")
print(f"Compression: {som['meta']['html_bytes'] / som['meta']['som_bytes']:.1f}x")
```

### Get page context for an LLM

The `get_page_context()` method returns a formatted string optimized for LLM consumption, with interactive elements, links, content, and compression stats:

```python
context = extractor.get_page_context("https://example.com")
print(context)

# Ask Plasmate for only the semantic region needed by the agent.
interactive_context = extractor.get_page_context(
    "https://example.com/settings",
    selector="interactive",
)

# Skip JavaScript when the page does not need dynamic rendering.
static_context = extractor.get_page_context(
    "https://example.com/help",
    javascript=False,
)
```

The page-read helpers accept `javascript=False` and pass the existing
Plasmate CLI `--no-js` flag through for static reads. The default remains
JavaScript-enabled.

Output:

```
# Example Domain
URL: https://example.com
Language: en

## Interactive Elements (1)
  [e1] link "More information..." (click) [enabled]

## Content
This domain is for use in illustrative examples in documents...

---
Compression: 15.2x (1256 HTML bytes -> 83 SOM bytes)
Elements: 5 (1 interactive)
```

### Get an action plan

Use `extract_action_plan()` when an agent needs reusable targets without the rest of the page text. Targets include `cache_key` for local action memory. Pass `javascript=False` when the action plan does not need dynamic rendering. Disabled, inert, and read-only controls include `enabled: false` plus `blocked_reason` so Browser Use agents can skip unavailable actions before spending a tool call:

```python
actions = extractor.extract_action_plan(
    "https://example.com/settings",
    selector="interactive",
)
for action in actions:
    if action["enabled"]:
        print(action["id"], action["cache_key"], action["role"], action["actions"])
```

Use `extract_action_plan_index()` when a Browser Use workflow needs to resolve
a cached action back to a current SOM target without scanning the menu:

```python
index = extractor.extract_action_plan_index(
    "https://example.com/settings",
    selector="interactive",
)
target = index["by_cache_key"]["plasmate-action:v1:..."]
print(target["id"], target.get("html_id"), target.get("test_id"))

# Or scope a Browser Use plan before replaying a cached target.
buttons = extractor.find_action_targets_by_role(
    "https://example.com/settings",
    "button",
)
enabled_clicks = extractor.find_action_targets_by_action(
    "https://example.com/settings",
    "click",
    enabled_only=True,
)

# Or let Plasmate resolve SOM id, cache key, HTML id, or test id automatically.
target = extractor.find_action_target(
    "https://example.com/settings",
    "plasmate-action:v1:...",
    selector="interactive",
    enabled_only=True,
)
```

Browser Use page contexts are tested against the shared
`integrations/fixtures/action-availability.som.json` fixture so availability,
cache-key, required, readonly, inert, group, type, value, checked, expanded, pressed,
selected, current, controls, haspopup, name, accept, capture, multiple,
autocomplete, inputmode, enterkeyhint, autocapitalize, dirname, spellcheck,
link target/rel/download cues, form plus form submission context,
submitter override cues, list, popover/command relationships, accesskey, ARIA
placeholder/autocomplete/active-descendant/error-message state, keyshortcuts,
roledescription, live-region state, ARIA owns/flowto/details relationships,
ARIA readonly/multiline/multiselectable widget state, orientation/sort/value
state, ARIA set-position cues, validation constraints, range constraints, invalid state, and
description cues
stay aligned with other adapters.

### Markdown extraction

```python
md = extractor.extract_markdown(
    "https://example.com",
    selector="main",
)
print(md)
```

Pass any supported SOM selector to keep only the page region or action surface
needed by the agent before Markdown conversion. Set `javascript=False` to skip
JavaScript during the fetch.

### Async support

For an async browser session, pass the HTML you already captured to
`get_page_context_from_html_async`. This keeps the compile step off the
event loop and avoids fetching the URL again.

```python
from plasmate_browser_use import PlasmateExtractor

async def snapshot_context(extractor: PlasmateExtractor, html: str, page_url: str):
    return await extractor.get_page_context_from_html_async(
        html, url=page_url, selector="main"
    )
```

To fetch a fresh page instead:

```python
import asyncio

async def main():
    extractor = PlasmateExtractor()
    context = await extractor.get_page_context_async(
        "https://example.com",
        javascript=False,
    )
    som = await extractor.extract_async("https://example.com")
    md = await extractor.extract_markdown_async("https://example.com")

asyncio.run(main())
```

### Using with a Browser Use agent

```python
from browser_use import Agent
from plasmate_browser_use import PlasmateExtractor

extractor = PlasmateExtractor()

# Get compact page context instead of full DOM
context = extractor.get_page_context("https://example.com/products")

# Feed structured SOM context to your Browser Use agent
agent = Agent(task="Find the cheapest product", page_context=context)
result = await agent.run()
```

### Input-specific size estimate

```python
from plasmate_browser_use import PlasmateExtractor, token_count_comparison

extractor = PlasmateExtractor()
som = extractor.extract("https://news.ycombinator.com")
stats = token_count_comparison(som)

print(f"HTML tokens: ~{stats['html_tokens_est']:,}")
print(f"SOM tokens:  ~{stats['som_tokens_est']:,}")
print(f"Est. change: {stats['token_savings_pct']}%")
print(f"Estimated token ratio for this input: {stats['token_ratio']}x")
```

## Measure your workload

The helper uses an approximate byte-to-token conversion; it is not a named
model tokenizer or a benchmark result. For publishable token evidence, use the
target model's tokenizer and retain every attempted input.

| Input | HTML tokens | SOM tokens | Ratio |
|------|------------|------------|-----------|
| Your measured page | Measure | Measure | Compute for the selected tokenizer |

Results vary by page, configuration, serialization, selector, and tokenizer.

## How it works

1. Plasmate fetches the page and parses the HTML
2. The DOM is compiled into a Semantic Object Model (SOM) that preserves meaning while stripping layout noise
3. The SOM is serialized into a compact format with tagged interactive elements
4. Your LLM agent sees structured page context whose size and retained
   information you should evaluate on the target workflow

## Links

- [Plasmate](https://plasmate.app) -- the SOM engine
- [SOM Spec](https://plasmate.app/docs/som-spec) -- Semantic Object Model specification
- [Browser Use](https://github.com/browser-use/browser-use) -- AI agent browser framework
- [Claim and evidence registry](https://docs.plasmate.app/claims) -- allowed wording and retained evidence

## License

Apache-2.0
