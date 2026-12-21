# som-parser

Parse and query [SOM (Semantic Object Model)](https://plasmate.app/docs/som-spec) output in Python. SOM is a structured JSON format that represents web pages as semantic regions and elements, designed for AI agents, browser automation, and web scraping. This library provides Pydantic v2 models for type-safe parsing, validation, and a rich set of query utilities to extract exactly what you need.

## Install

For current Plasmate output and the action helpers below, install this
pinned snapshot in a fresh virtual environment. Python 3.9+ and pip are
enough to parse saved JSON. Pip downloads the repository archive and
builds only the parser, so you don't need Git or Rust.

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install 'som-parser @ https://github.com/plasmate-labs/plasmate/archive/448d107681513b895b4bce6860d6d70dcd8e0e59.zip#subdirectory=packages/som-parser-python'
```

If you only need the first saved JSON example, `python -m pip install som-parser`
also works. The PyPI release rejects pages containing the `details` role
and lacks `find_action_target`. Both builds report 0.3.0. If you already
installed the PyPI release, use a new environment or add
`--force-reinstall --no-deps` to the pinned install command to replace
just the parser, then restart Python.

## Quick Start

### Query saved SOM with Python alone

Try this saved link without installing the native engine.
For a saved JSON string, use `Som.model_validate_json(text)` instead of
`Som.model_validate(data)`.

```python
from som_parser import ElementRole, Som

data = {
    "som_version": "0.1",
    "url": "https://example.com/",
    "title": "Store",
    "lang": "en",
    "regions": [{
        "id": "r_main",
        "role": "main",
        "elements": [{
            "id": "e_c067e4c51adb",
            "role": "link",
            "html_id": "cart",
            "text": "View cart",
            "actions": ["click"],
            "attrs": {"href": "/cart", "test_id": "cart-link"},
        }],
    }],
    "meta": {
        "html_bytes": 96, "som_bytes": 353,
        "element_count": 1, "interactive_count": 1,
    },
}

som = Som.model_validate(data)
for region in som.regions:
    for element in region.elements:
        if element.role == ElementRole.LINK and element.attrs:
            print(element.attrs.href)  # /cart
```

### Query a saved MCP response

If you already called Plasmate’s `fetch_page`, save the JSON-RPC response
or just its `result` object as `page.json`. With the pinned parser, you can
find the first clickable link without fetching the page again.

```python
from pathlib import Path
from som_parser import from_plasmate, find_action_targets_by_role

page = from_plasmate(Path("page.json").read_bytes())
links = find_action_targets_by_role(page, "link", enabled_only=True)
for link in links:
    if "click" in link["actions"]:
        print(link["id"], link.get("label") or link.get("href"))
        break
```

### Compile HTML and find links offline

With the pinned parser installed, [install the native Plasmate engine](https://github.com/plasmate-labs/plasmate#install)
and check that `plasmate --version` works in the same terminal.

This example sends HTML to Plasmate on standard input. The URL identifies
the page for stable IDs. Plasmate does not request it.

```python
import subprocess
from som_parser import from_plasmate, get_links

html = (
    '<title>Store</title><main>'
    '<details open><summary>Options</summary>Delivery</details>'
    '<a id="cart" data-testid="cart-link" href="/cart">View cart</a></main>'
)
data = subprocess.check_output(
    ["plasmate", "compile", "--url", "https://example.com/"],
    input=html.encode("utf-8"),
)
som = from_plasmate(data)
print(som.title)
for link in get_links(som):
    print(link["text"], link["href"])
```

Expected output:

```text
Store
View cart /cart
```

The pinned parser accepts the UTF-8 bytes returned by
`subprocess.check_output` directly. If an older snapshot raises a
`TypeError` in `text.find`, pass `data.decode("utf-8")` to both
`from_plasmate` and `parse_som`, or reinstall the snapshot above.

To try your own page, replace `html` with the contents of a saved HTML file
and set `--url` to its original address. For full link elements, import
`find_by_role` from `som_parser` and call `find_by_role(som, "link")`.

### Plan agent actions

Continue in the same Python session with `data` from either example and
the pinned parser installed.

```python
from som_parser import find_action_target, parse_som

som = parse_som(data)
cart = find_action_target(som, "View cart", by="label", enabled_only=True)
if cart and "click" in cart["actions"]:
    print(cart["role"], cart["label"])  # link View cart
```

If the link text changes, you can still look up the same element by its
HTML `id` or `data-testid`. Both lookups return the SOM element whose ID
identifies the action target.

```python
from som_parser import find_by_html_id, find_by_test_id

by_id = find_by_html_id(som, "cart")
by_test = find_by_test_id(som, "cart-link")
assert by_id.id == by_test.id == cart["id"]
```

### Convert to markdown

```python
from som_parser import parse_som, to_markdown

som = parse_som(data)
print(to_markdown(som))
```

## API Reference

### Parser

| Function | Description |
|----------|-------------|
| `parse_som(input: str \| bytes \| dict) -> Som` | Parse JSON text, bytes or dict into a validated Som object |
| `is_valid_som(input) -> bool` | Check if input conforms to the SOM schema |
| `from_plasmate(json_output: str \| bytes) -> Som` | Parse CLI output or a saved MCP `fetch_page` response |

### Query Utilities

| Function | Description |
|----------|-------------|
| `get_all_elements(som) -> list[SomElement]` | Flatten all elements from all regions |
| `find_by_role(som, role) -> list[SomElement]` | Find elements by role (enum or string); common aliases such as `anchor`, `buttons`, `text input`, `textbox`, plural role names, and heading selectors such as `h2`, `heading level 2`, or `heading level: 2` are accepted |
| `find_by_id(som, id) -> SomElement \| None` | Find a single element by its SOM id |
| `find_by_html_id(som, html_id) -> SomElement \| None` | Find a single element by its original HTML `id` attribute |
| `find_by_test_id(som, test_id) -> SomElement \| None` | Find the first element by its stable test locator, case-insensitively |
| `find_by_label(som, label, exact=False) -> list[SomElement]` | Search elements by accessible label |
| `find_by_text(som, text, exact=False) -> list[SomElement]` | Search elements by text content |
| `find_by_action(som, action) -> list[SomElement]` | Find elements that expose a specific action |
| `find_by_hint(som, hint) -> list[SomElement]` | Find elements tagged with a semantic hint |
| `get_action_plan(som) -> list[dict]` | Return compact `{id, cache_key, role, actions, enabled, label}` action targets with availability, link target/rel/download cues, form/list and form submission context, submitter override cues, popover/command relation cues, text-entry/input-affordance cues, validation/range constraints, ARIA live-region cues, ARIA owns/flowto/details relationships, ARIA widget affordances, orientation/sort/value state, and set-position cues |
| `get_action_plan_cache_key(item) -> str` | Return a deterministic key for caching or comparing an action target |
| `find_action_target(som, value, by="auto", enabled_only=False) -> dict \| None` | Resolve a replay id by SOM id, cache key, HTML id, test id, href, explicit label, or auto lookup |
| `find_action_target_by_href(som, href, enabled_only=False) -> dict \| None` | Resolve the first compact action target with an exact href match |
| `find_action_targets_by_href(som, href, enabled_only=False) -> list[dict]` | Return all compact action targets with an exact href match |
| `find_action_targets_by_label(som, label, exact=False, enabled_only=False) -> list[dict]` | Search compact action targets by accessible label |
| `find_action_targets_by_role(som, role, enabled_only=False) -> list[dict]` | Find compact action targets by SOM role, common alias, or heading-level alias such as `h2`/`heading-2` |
| `find_action_targets_by_action(som, action, enabled_only=False) -> list[dict]` | Find compact action targets that expose an action |
| `get_interactive_elements(som) -> list[SomElement]` | Get elements that have actions |
| `get_links(som) -> list[dict]` | Extract all links as `{text, href, id}` dicts |
| `get_forms(som) -> list[SomRegion]` | Get all form regions |
| `get_inputs(som) -> list[SomElement]` | Get all input elements |
| `get_headings(som) -> list[dict]` | Extract heading hierarchy as `{level, text, id}` |
| `get_text(som) -> str` | Extract all visible text content |
| `get_text_by_region(som) -> list[dict]` | Extract text grouped by region |
| `get_compression_ratio(som) -> float` | Return `html_bytes / som_bytes` |
| `get_token_estimate(som) -> int` | Estimate tokens from `som_bytes` using a ~4-bytes/token heuristic |
| `to_markdown(som) -> str` | Convert SOM to readable markdown |
| `filter_elements(som, predicate) -> list[SomElement]` | Generic filter with a callable |

### Types

All Pydantic v2 models are exported from the top level:

- `Som`, `SomRegion`, `SomElement`, `SomElementAttrs`, `SomMeta`
- `StructuredData`, `LinkElement`, `SelectOption`, `ListItem`
- `RegionRole`, `ElementRole`, `ElementAction`, `SemanticHint` (enums)

## Links

- [SOM Spec](https://plasmate.app/docs/som-spec)
- [Plasmate](https://plasmate.app)
- [GitHub Repository](https://github.com/plasmate-labs/plasmate)

## License

Apache-2.0
