# Using Plasmate with Claude Desktop

Add Plasmate to your Claude Desktop MCP configuration for structured web
browsing with page-dependent output size.

## Quick Setup

### 1. Install Plasmate

```bash
# Pick one:
cargo install plasmate       # Rust (fastest)
npm install -g plasmate      # Node
pip install plasmate          # Python
brew install plasmate         # macOS
```

### 2. Add to Claude Desktop config

**macOS:** `~/Library/Application Support/Claude/claude_desktop_config.json`
**Windows:** `%APPDATA%\Claude\claude_desktop_config.json`

```json
{
  "mcpServers": {
    "plasmate": {
      "command": "plasmate",
      "args": ["mcp"]
    }
  }
}
```

### 3. Restart Claude Desktop

Claude now has access to these tools:

| Tool | What it does |
|------|-------------|
| `fetch_page` | Fetch a URL and return the Semantic Object Model (SOM); output size is page- and selector-dependent |
| `extract_text` | Get clean, readable text with optional `selector` narrowing and `max_chars` bounds; preserves authored metadata and accessible context such as page descriptions, image alt text, time values, legends, and table summaries |
| `extract_links` | Get all outbound URLs from a page (deduplicated) |
| `selector` parameter | Narrow page output with compact aliases such as `main`, `content`, `interactive`, `action:click`, or `action:type-text`; use it on fetch/extraction tools when you do not need the whole page |
| `ard_discover` | Inspect bounded static ARD tool-discovery signals without invoking page tools |
| `crawl_policy` | Check a URL's robots.txt policy without changing fetch behavior |
| `inspect_page` | Return bounded SOM with an optional deterministic visual fallback |
| `cache_status` | Inspect MCP SOM cache hits, misses, selector/effective-HTML entries, and avoided HTML work |
| `session_status` | Inspect active MCP browser sessions, loaded URLs, raw/effective HTML, SOM/node inventory, disabled/readonly interactive counts, capacity, age, and idle time |
| `trace_status` | Inspect whether a session's bounded, memory-only action trace is enabled and retained |
| `trace_export` | Export redacted `plasmate.trace.v1` events for one live session |
| `trace_clear` | Clear retained trace events while preserving the monotonic sequence |
| `replay_validate` | Validate a retained action against current session state without executing it |
| `open_page` | Open a persistent browser session; reports `cache_restored` on validated page-state cache hits |
| `evaluate` | Run JavaScript on the page |
| `click` | Click elements on an open page |
| `type_text` | Type into form fields |
| `select_option` | Select an option from a dropdown or native radio group |
| `navigate_to` | Navigate to a new URL in an open session; reports `cache_restored` on validated page-state cache hits |
| `scroll` | Scroll the page |
| `toggle` | Toggle a checkbox, radio, or details element |
| `clear` | Clear an input or textarea |
| `close_page` | End a persistent browser session |
| `screenshot_page` | Take a screenshot |
| `get_cookies` | Read cookies from a browser session |
| `set_cookies` | Add or update cookies in a browser session |
| `clear_cookies` | Remove cookies from a browser session |

### Tips

**Use `selector` to cut tokens further:**
Ask Claude: "Fetch stripe.com/docs but only the main content, not the nav"
Claude will call: `fetch_page(url="https://stripe.com/docs", selector="main")`

Selector values may be wrapped in matching single quotes, double quotes, or
backticks, including `role=...`, `action:...`, and `#id` forms. Surrounding
whitespace is ignored.

**Available selectors:** `landmark`/`landmarks` (a compact inventory of compiled regions without their elements), `main` (also `main_content`/`main-content`/`main region`), `nav`/`navigation`/`nav region`/`nav-region`/`nav regions`/`navigation region`/`navigation-region`/`navigation regions`/`search`/`search navigation`/`search navigations` (also `search_nav`/`search-navigation`/`search navigation`), `header`/`headers`/`banner`/`banners`, `footer`/`contentinfo`/`content_info`/`content-info`, `aside`/`asides`/`sidebar`/`sidebars`/`complementary`/`complementaries`, `content`/`article`/`region` (also `content_region`/`content-region`/`content region`), `form`/`forms`, `dialog`/`dialogs`, `h1` through `h6`, `interactive`, `current`/`current item`, `click`, `type`/`type_text`/`type-text`, `clear`/`clear_text`/`clear-text`, `select`/`select_option`/`select-option`, `toggle`, `submit`, `reset` (or the equivalent `action:<verb>` form, including whitespace-tolerant `action : verb` and `action = verb` forms), element roles such as `button`/`buttons`/`menuitem`/`menu items`/`option`/`options`/`tab`/`tabs`/`treeitem`/`tree items`, `link`/`links`/`a`/`area`, `paragraph`/`paragraphs`/`p`/`s`, `blockquote`/`blockquotes`/`quote`/`quotes`, `list`/`ul`/`ol`/`dl`, `menu` (ordinary lists), `feed`/`feeds` (ARIA feed elements), `unordered_list`/`ordered_list`/`definition_list`, `fieldset`/`group`, `hr`/`separator`, `details`/`summary`, `iframe`, `image`/`images`/`img`, `audio`, `video`, `canvas`, grouped `media`, and text inputs such as `text`, `text_input`/`text input`/`textbox`/`searchbox`, `search_input`/`search-input`/`search box`, `search_control`/`search-control`, `search_field`/`search-field`, and `query_input`/`query-input`, or any HTML id like `#my-section`.

Inline text tags `time`/`times`, `s`, `ins`, `del`, and `mark` are also accepted as paragraph selectors,
including their `role=` and `role:` forms.

The `current` selector also accepts `current-item` and `current_item` when
matching elements with a meaningful `aria-current` value. Token-valued state
can be narrowed with `current:page` or `current=page` (including spaced forms
such as `current : page`). The equivalent `aria-current:page` and
`aria-current=page` aliases are also accepted.

Time form controls also accept `time_input`/`time-input`/`time input` and
`time_picker`/`time-picker`/`time picker`, including plural forms.

Alert-dialog regions also accept `alertdialog`/`alertdialogs`, plus hyphenated
and space-separated forms (`alert-dialog`, `alert dialogs`, and so on).

Dialog regions also accept the modal and popup aliases `modal`/`modals`,
`popup`/`popups`, and `pop-up`/`pop-ups`.

The `section`/`sections` selectors target compiled Section elements, while the
`div` selector targets SOM group elements compiled from ordinary HTML
`<div>` containers. The plural `lists` selector is also accepted for list elements.

Source-specific media selectors are also accepted: `audio_item`/`audio-item`/
`audioitem`, `video_item`/`video-item`/`videoitem`, and
`canvas_item`/`canvas-item`/`canvasitem`, including plural forms, target only
the corresponding native media elements. Use `canvas` for
all canvas elements, or `canvas_item` to isolate canvas elements on a mixed
media page.

Use `label:<text>` or `label=<text>` for case-insensitive accessible-label or
authored-text matching on regions and elements. Use `testid:<text>` or
`testid=<text>` (also `data-testid:<text>`, `datatestid:<text>`, `data-test-id:<text>`, and
`data_test_id:<text>`) to match compiled stable test hooks.
When a compiled label is unavailable, element matching also checks `aria-label`,
`title`, `placeholder`, and `alt`; whitespace is normalized before matching.
Use `accesskey:<value>`, `accesskey=<value>`, `accesskey~=<value>`, or
`accesskey <value>` to find
controls that expose a keyboard access key when exploring keyboard-oriented
page flows. The whitespace form is useful when a selector is assembled from
natural-language tool input.

## Using with Cursor

Same config — add to Cursor's MCP settings:

```json
{
  "mcpServers": {
    "plasmate": {
      "command": "plasmate",
      "args": ["mcp"]
    }
  }
}
```
