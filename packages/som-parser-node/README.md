# som-parser

Parse and query [SOM (Semantic Object Model)](https://plasmate.app/docs/som-spec) data in JavaScript and TypeScript. SOM is a structured JSON format that represents web pages as semantic elements (links, buttons, headings, forms, etc.) instead of raw HTML, making it easy for AI agents and automation tools to understand and interact with web content.

## Install

```bash
npm install som-parser
```

## Quick Start

### Extract a link from saved SOM

Save this as `links.mjs` alongside your `node_modules` directory and run
`node links.mjs`. It prints `View cart /cart` with just the npm package.

```javascript
import { parseSom, getLinks } from 'som-parser';

const som = parseSom({
  som_version: '0.1',
  url: 'https://example.com/',
  title: 'Store',
  lang: 'en',
  regions: [{
    id: 'r_main',
    role: 'main',
    elements: [{
      id: 'e_c067e4c51adb',
      role: 'link',
      text: 'View cart',
      actions: ['click'],
      attrs: { href: '/cart' },
    }],
  }],
  meta: { html_bytes: 62, som_bytes: 314, element_count: 1, interactive_count: 1 },
});

for (const link of getLinks(som)) {
  console.log(link.text, link.href);
}
```

To query your own SOM file, pass `readFileSync('page.json', 'utf8')` to
`parseSom` in place of the object above. Import `readFileSync` from `node:fs`.

### Start from saved HTML

[Install the native Plasmate engine](https://github.com/plasmate-labs/plasmate#install)
and check `plasmate --version`. Save this second example as `compile.mjs`
and run `node compile.mjs`. It compiles the HTML offline and prints the
same link. Replace the HTML and original page URL to try your own page.

```javascript
import { execFileSync } from 'node:child_process';
import { fromPlasmate, getLinks } from 'som-parser';

const input = '<title>Store</title><main><a href="/cart">View cart</a></main>';
const output = execFileSync('plasmate', ['compile', '--url', 'https://example.com/'], {
  input, encoding: 'utf8',
});
const som = fromPlasmate(output);
for (const link of getLinks(som)) {
  console.log(link.text, link.href);
}
```

### Plan agent actions (source checkout only)

The npm 0.3.0 release lacks the action helpers below and `getTokenEstimate`.
To use them without keeping a linked checkout, start in the Plasmate
repository root. Replace the project path with the directory containing
your Node project's `package.json`. Build and pack the parser there as a
local dependency.

```bash
project="/absolute/path/to/your/node-project"
(
  set -e
  cd packages/som-parser-node
  npm ci --include=dev
  archive=$(npm pack --foreground-scripts=false --silent --pack-destination "$project")
  cd "$project"
  npm install "./$archive"
)
```

Keep the generated `.tgz` beside `package.json` for future `npm ci` runs.
Include it with your project when copying it to another machine. You can
now move or remove the Plasmate checkout.

Append this to the first `links.mjs` example and run `node links.mjs` again.
The extra line shows the action and destination, `click /cart`.

```javascript
import { getActionPlan } from 'som-parser';

for (const target of getActionPlan(som)) {
  if (target.enabled) console.log(target.actions.join(', '), target.href);
}
```

The following reference examples assume an existing `som` from either quick start.

```typescript
import {
  findActionTarget,
  findActionTargetByHref,
  findActionTargetsByAction,
  findActionTargetsByHref,
  findActionTargetsByLabel,
  findActionTargetsByRole,
  findByAction,
  findByLabel,
  getActionPlan,
} from 'som-parser';

const plan = getActionPlan(som);
// Compact action targets with id, cache_key, role, actions, enabled, labels, link target/rel/download cues, form/list context, form submission metadata, submitter override cues, popover/command relation cues, text-entry/input hints, validation/range cues, and ARIA owns/flowto/details plus orientation/sort/value state.
const available = plan.filter((item) => item.enabled);
const save = findActionTarget(som, 'plasmate-action:v1:...', { enabledOnly: true });
const saveByLabel = findActionTarget(som, 'Save', { by: 'label', enabledOnly: true });
const billing = findActionTargetByHref(som, '/billing');
const billingLinks = findActionTargetsByHref(som, '/bill');
const labeledActions = findActionTargetsByLabel(som, 'save');
const buttons = findActionTargetsByRole(som, 'button', { enabledOnly: true });
const clicks = findActionTargetsByAction(som, 'click', { enabledOnly: true });

const clickable = findByAction(som, 'click');
// Elements that can be clicked.

const fields = findByLabel(som, 'email');
```

Targets compiled with `aria-disabled="true"` remain in the plan with
`enabled: false`, `aria_disabled: true`, and `blocked_reason: 'aria-disabled'`.

Action lookup accepts the same compact aliases used by MCP selectors, including
`action:click`, `action=type_text`, quoted values, and `select-option`. `submit`
and `reset` also match compiled button types, including image submitters.

### Convert to markdown

```typescript
import { toMarkdown } from 'som-parser';

const md = toMarkdown(som);
// # Page Title
// ## Welcome
// - [Home](/)
// This is a paragraph...
```

### Get compression ratio

```typescript
import { getCompressionRatio } from 'som-parser';

const ratio = getCompressionRatio(som);
// e.g. 6.25 (HTML was 6.25x larger than the SOM representation)
```

### Estimate token usage

```typescript
import { getTokenEstimate } from 'som-parser';

const tokens = getTokenEstimate(som);
// Approximate input size for an LLM (~4 SOM bytes per token)
```

## API Reference

### Parser

| Function | Description |
|----------|-------------|
| `parseSom(input: string \| object): Som` | Parse JSON string or object into a typed Som. Throws on invalid input. |
| `isValidSom(input: unknown): input is Som` | Type guard to check if a value conforms to the SOM schema. |
| `fromPlasmate(jsonOutput: string): Som` | Parse raw Plasmate CLI output, handling extra text around the JSON. |

### Query Utilities

| Function | Description |
|----------|-------------|
| `getAllElements(som): SomElement[]` | Flatten all elements from all regions into a single array. |
| `findByRole(som, role): SomElement[]` | Find elements by role (e.g., `'link'`, `'button'`, `'heading'`). |
| `findById(som, id): SomElement \| undefined` | Find a single element by its SOM id. |
| `findByLabel(som, label, options?): SomElement[]` | Find elements by accessible label. Case-insensitive substring by default; pass `{ exact: true }` for exact match. |
| `findByText(som, text, options?): SomElement[]` | Find elements by text content. Case-insensitive substring by default; pass `{ exact: true }` for exact match. |
| `findByAction(som, action): SomElement[]` | Find elements that expose a specific action. |
| `findByHint(som, hint): SomElement[]` | Find elements tagged with a semantic hint. |
| `getActionPlan(som): ActionPlanItem[]` | Return compact action targets with cache keys, availability, link target/rel/download cues, form/list and form submission context, submitter override cues, popover/command relation cues, text-entry/input-affordance cues, validation/range constraints, ARIA live-region cues, ARIA owns/flowto/details relationships, ARIA widget affordances, orientation/sort/value state, and set-position cues for agent planning. |
| `getActionPlanCacheKey(item): string` | Return a deterministic key for caching or comparing an action target. |
| `findActionTarget(som, value, options?): ActionPlanItem \| undefined` | Resolve a target by SOM id, cache key, HTML id, test id, href, explicit label, or auto lookup. |
| `findActionTargetByHref(som, href, options?): ActionPlanItem \| undefined` | Resolve the first compact action target with an exact href match. |
| `findActionTargetsByHref(som, href, options?): ActionPlanItem[]` | Find compact action targets by href; use `{ exact: true }` for exact matching. |
| `findActionTargetsByLabel(som, label, options?): ActionPlanItem[]` | Find compact action targets by accessible label. |
| `findActionTargetsByRole(som, role, options?): ActionPlanItem[]` | Find compact action targets by exact SOM role. |
| `findActionTargetsByAction(som, action, options?): ActionPlanItem[]` | Find compact action targets that expose an action. |
| `getInteractiveElements(som): SomElement[]` | Get all elements that have actions. |
| `getLinks(som): Array<{ text, href, id }>` | Extract all links with text, URL, and id. |
| `getForms(som): SomRegion[]` | Get all form regions. |
| `getInputs(som): SomElement[]` | Get all input elements (text_input, textarea, select, checkbox, radio). |
| `getHeadings(som): Array<{ level, text, id }>` | Extract heading hierarchy with levels. |
| `getText(som): string` | Extract all visible text content, joined with newlines. |
| `getTextByRegion(som): Array<{ region, role, text }>` | Extract text grouped by region. |
| `getCompressionRatio(som): number` | Return html_bytes / som_bytes from meta. |
| `getTokenEstimate(som): number` | Estimate tokens from som_bytes using a ~4-bytes/token heuristic. |
| `toMarkdown(som): string` | Convert SOM to a readable markdown representation. |
| `filter(som, predicate): SomElement[]` | Generic filter across all elements. |

### Types

All SOM types are exported: `Som`, `SomElement`, `SomRegion`, `SomMeta`, `SomElementAttrs`, `RegionRole`, `ElementRole`, `ElementAction`, `SemanticHint`, and more.

## Links

- [SOM Spec](https://plasmate.app/docs/som-spec)
- [Plasmate](https://github.com/plasmate-labs/plasmate)

## License

Apache-2.0
