# plasmate

Agent-native headless browser for Node.js. HTML in, Semantic Object Model out.

## Install

The npm package is a client for the native Plasmate engine. If you already
have the engine, check that `plasmate --version` works in your terminal.
Otherwise, install it on macOS or Linux and add it to the current shell's PATH.

```bash
curl -fsSL https://plasmate.app/install.sh | PLASMATE_INSTALL_DIR="$HOME/.local/bin" sh
export PATH="$HOME/.local/bin:$PATH"
plasmate --version
```

## Quick Start

In the same terminal, create a project with Node.js 22 and npm.

```bash
mkdir plasmate-demo
cd plasmate-demo
npm init -y
npm install plasmate
```

Save this as `first-page.cjs`. The `.cjs` extension selects CommonJS, which
works around a module resolution error in the ESM entry point of `plasmate@0.4.0`.

```js
const { Plasmate } = require('plasmate');

async function main() {
  const browser = new Plasmate();
  try {
    const som = await browser.fetchPage('https://plasmate.app/', { javascript: false });
    console.log(`${som.title}: ${som.regions.length} regions`);
  } finally {
    browser.close();
  }
}

main().catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
```

Run `node first-page.cjs`. Look for the Plasmate page title and a count of
regions extracted from the HTML. The count can change as the site evolves.

## API

This reference describes the repository source. The published `plasmate@0.4.0`
client supports the Quick Start but lacks newer methods such as `inspectPage`,
`extractLinks` and `navigateTo`.

### `new Plasmate(options?)`

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `binary` | `string` | `"plasmate"` | Path to the plasmate binary |
| `timeout` | `number` | `30000` | Response timeout in milliseconds |

The package also exports `SDK_VERSION`, the runtime client version sent during MCP initialization.

### Stateless (one-shot)

- **`som(url, options?)`** - Convenience alias for `fetchPage`, returns typed `Som`; options include `budget`, `javascript`, and `selector`
- **`fetchPage(url, options?)`** - Returns SOM JSON; options include `budget`, `javascript`, and `selector`
- **`extractText(url, options?)`** - Returns clean text; options include `javascript`, `maxChars`, and `selector`
- **`extractLinks(url, options?)`** - Returns deduplicated outbound URLs; options include `javascript`, `maxLinks`, and `selector`
- **`inspectPage(url, options?)`** - Returns a bounded structured report with optional screenshot data; options include `javascript`, `selector`, `visualMode` (`never`, `auto`, or `always`), `width`, `height`, and `screenshotTimeoutMs`

### Stateful (interactive sessions)

- **`openPage(url, options?)`** - Returns `{ sessionId, som }`; `options.selector` can reduce the initial SOM while keeping the full page available to the session, and `options.trace` opts into bounded, privacy-safe in-memory action tracing
- **`navigateTo(sessionId, url, options?)`** - Navigate an existing session using an absolute or session-relative URL; `options.selector` can reduce the returned SOM and `options.trace` opts into bounded, privacy-safe in-memory action tracing
- **`sessionStatus()`** - Return session capacity and compact page-state details for active sessions
- **`traceStatus(sessionId)`** - Return bounded, privacy-safe action-tracing status for a session opened with `trace: true`
- **`evaluate(sessionId, expression)`** - Run JS, get result
- **`click(sessionId, elementId)`** - Click element, get updated SOM
- **`closePage(sessionId)`** - Close session

### Lifecycle

- **`close()`** - Shut down the plasmate process
- **`start()`** - Eagerly initialize the MCP transport before the first tool call
- **`isStarted`** - Read-only boolean showing whether the MCP transport is initialized

## SOM Types

The SDK exports full TypeScript types matching the [SOM Specification v1.0](../../specs/som-schema.json):

```typescript
import type { Som, SomRegion, SomElement, SomMeta, StructuredData } from 'plasmate';
import type { RegionRole, ElementRole, SemanticHint, ElementAction } from 'plasmate';
```

Key types:

- **`Som`** - Root document: `som_version`, `url`, `title`, `lang`, `regions`, `meta`, `structured_data?`
- **`SomRegion`** - Semantic region with `id`, `role` (navigation, main, aside, header, footer, form, dialog, content), form submission metadata, and `elements`
- **`SomElement`** - Element with `id`, `role` (link, button, text\_input, etc.), `text?`, `actions?`, `attrs?`, `children?`, `hints?`
- **`SomMeta`** - Metadata: `html_bytes`, `som_bytes`, `element_count`, `interactive_count`
- **`StructuredData`** - Extracted JSON-LD, OpenGraph, Twitter Cards, meta tags, and links

## Query Helpers

The SDK includes query helpers for searching and traversing SOM documents:

```typescript
import {
  findActionTarget,
  findActionTargetByTestId,
  findActionTargetByHref,
  findActionTargetsByAction,
  findActionTargetsByHref,
  findActionTargetsByLabel,
  findActionTargetByAccessKey,
  findActionTargetsByAccessKey,
  findActionTargetsByRole,
  findByRole, findById, findByTestId, findByTag, findInteractive,
  findByLabel, findByPlaceholder, findByAccessKey, findByText, flatElements, getActionPlan, getTokenEstimate,
} from 'plasmate';

const browser = new Plasmate();
const som = await browser.som('https://example.com');

// Find the main content region
const [main] = findByRole(som, 'main');

// Look up an element by its stable ID
const el = findById(som, 'e5');

// Look up an element by its stable test locator
const submit = findByTestId(som, 'submit-button');

// Resolve a test locator directly to an actionable target
const submitTarget = findActionTargetByTestId(som, 'submit-button');

// Find all links
const links = findByTag(som, 'link');

// Get all interactive elements (those with actions)
const interactive = findInteractive(som);

// Get compact action targets for cached agent workflows
const actionPlan = getActionPlan(som).filter((target) => target.enabled);
console.log(actionPlan.map((target) => [target.id, target.cache_key, target.actions, target.expanded]));

// Resolve a stored replay id from SOM id, cache key, HTML id, test id, or explicit label
const save = findActionTarget(som, 'plasmate-action:v1:...', { enabledOnly: true });
const saveByLabel = findActionTarget(som, 'Save', { by: 'label', enabledOnly: true });
const shortcut = findActionTargetByAccessKey(som, 's', { enabledOnly: true });
const shortcuts = findActionTargetsByAccessKey(som, 's');
const labeledActions = findActionTargetsByLabel(som, 'save');
const enabledButtons = findActionTargetsByRole(som, 'button', { enabledOnly: true });
const enabledClicks = findActionTargetsByAction(som, 'click', { enabledOnly: true });

// Action lookup accepts the same compact aliases used by MCP selectors, including
quoted values such as `"action:click"`, as well as `action:click`,
`action=type_text`, and `select_option`. `submit` and `reset`
also match controls by their compiled button type (including image submitters).
Role and action prefixes also accept whitespace separators, such as
`role button` and `action click`.

// Search by visible text or accessible label (case-insensitive)
const matches = findByText(som, 'sign in');
const exactMatches = findByText(som, 'Sign in', { exact: true });
const labeled = findByLabel(som, 'email');
const placeholderMatches = findByPlaceholder(som, 'search');
const exactPlaceholder = findByPlaceholder(som, 'Search products', { exact: true });
const shortcutMatches = findByAccessKey(som, 's');

// Flatten all elements across all regions
const all = flatElements(som);

// Estimate token count
const tokens = getTokenEstimate(som);
console.log(`~${tokens} tokens`);

// Compare source HTML size with the serialized SOM size
const ratio = getCompressionRatio(som);
console.log(`${ratio}x smaller than source HTML`);

browser.close();
```

| Function | Returns | Description |
|----------|---------|-------------|
| `findByRole(som, role)` | `SomRegion[]` | Find regions by canonical role or common selector alias (for example, `main-content`, `role:main`, `navigation`, `article`, or `document`) |
| `findById(som, id)` | `SomElement \| undefined` | Find element by stable ID |
| `findByTestId(som, testId)` | `SomElement \| undefined` | Find the first element by its stable test locator; matching is case-insensitive and ignores surrounding or repeated whitespace |
| `findByTag(som, tag)` | `SomElement[]` | Find elements by canonical role or case-insensitive selector alias (for example, `a`, `anchor`, `anchors`, `h1`, `heading 2`, `heading-2`, `heading_2`, `buttons`, `search box`, `text area`, `email`, `datetime-local`, `slider`, `range`, `spin button`, `radio button`, `check box`, `current`, `current-item`, `current-items`, `aria-current`, `current:page`, `aria-current=step`, `audio`, `video`, `media`, `progress-bar`, `role:text-input`, or `"role=paragraph"`). Source-role metadata is matched across case, spaces, hyphens, and underscores. |
| `findInteractive(som)` | `SomElement[]` | All elements with actions |
| `getActionPlan(som)` | `ActionPlanItem[]` | Compact action targets with cache keys, availability, link target/rel/download cues, form/list and form submission context, submitter override cues, popover/command relation cues, text-entry/input-affordance cues, validation/range constraints, ARIA live-region cues, ARIA owns/flowto/details relationships, ARIA widget affordances, orientation/sort/value state, and set-position cues |
| `getActionPlanCacheKey(item)` | `string` | Deterministic key for caching or comparing action targets |
| `findActionTarget(som, value, options?)` | `ActionPlanItem \| undefined` | Resolve a target by SOM id, cache key, HTML id, test id, access-key token, href, or explicit label; test-id matching is case-insensitive and whitespace-normalized |
| `findActionTargetByHref(som, href, options?)` | `ActionPlanItem \| undefined` | Resolve the first compact action target with an exact href match |
| `findActionTargetsByHref(som, href, options?)` | `ActionPlanItem[]` | Find compact action targets by href; use `exact: true` for an exact match |
| `findActionTargetsByLabel(som, label, options?)` | `ActionPlanItem[]` | Find compact action targets by accessible label |
| `findActionTargetByAccessKey(som, key, options?)` | `ActionPlanItem \| undefined` | Resolve the first compact action target exposing an exact access-key token |
| `findActionTargetsByAccessKey(som, key, options?)` | `ActionPlanItem[]` | Find compact action targets exposing an exact access-key token |
| `findActionTargetsByRole(som, role, options?)` | `ActionPlanItem[]` | Find compact action targets by canonical SOM role or case-insensitive plural/selector alias (for example, `a`, `anchor`, `anchors`, `h1`, `heading 2`, `heading-2`, `heading_2`, `buttons`, `current`, `current-item`, `current-items`, `aria-current`, `current:page`, `aria-current=step`, `text area`, `email`, `datetime-local`, `progress-bar`, `role:button`, `role button`, `role: "button"`, `role = text-input`, or `role=text-input`). Source-role metadata is matched across case, spaces, hyphens, and underscores. |
| `findActionTargetsByAction(som, action, options?)` | `ActionPlanItem[]` | Find compact action targets that expose an action |
| `findByLabel(som, label, options?)` | `SomElement[]` | Case-insensitive accessible-label search |
| `findByPlaceholder(som, placeholder, options?)` | `SomElement[]` | Case-insensitive native or ARIA placeholder search; pass `{ exact: true }` for an exact, case-sensitive match |
| `findByAccessKey(som, key)` | `SomElement[]` | Find elements whose space-separated `accesskey` tokens contain the key, case-insensitively |
| `findByText(som, text, options?)` | `SomElement[]` | Case-insensitive substring search; pass `{ exact: true }` for an exact, case-sensitive match |
| `flatElements(som)` | `SomElement[]` | Flatten all elements |
| `getCompressionRatio(som)` | `number` | Return html_bytes / som_bytes (`Infinity` for an empty SOM) |
| `getTokenEstimate(som)` | `number` | Estimate token count (~4 bytes/token) |

Current-state aliases match elements that expose a meaningful `aria-current` value:
`current`, `current-item`, `current-items`, and `aria-current`. Use
`current:page` or `current=page` (and the equivalent `aria-current` forms) for
one exact token, or `current=true` / `current=false` / `not-current` for
boolean state (`false`, `none`, and blank values are treated as not current).
These selectors work with both `findByTag` and
`findActionTargetsByRole`, including spaced forms such as `current : page`.

## How It Works

The SDK spawns `plasmate mcp` as a child process and communicates via JSON-RPC 2.0 over stdio. The plasmate binary handles HTML parsing, JavaScript execution (V8), and SOM compilation in Rust.

## License

Apache-2.0
