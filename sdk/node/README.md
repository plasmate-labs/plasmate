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

### Try saved HTML offline from a source checkout

The published `plasmate@0.4.0` package lacks `compileHtml`, `compileFile`
and `compileStream`. To try these methods in a new Node.js 22 project,
start at the repository root. Use `--include=dev` to install the TypeScript
compiler for the SDK build even when `NODE_ENV=production`. The example
app installs the built package without needing TypeScript.

On macOS and Linux, the source SDK checks PATH, then `~/.local/bin`, then
Cargo installs. For `cargo install plasmate`, it checks `$CARGO_INSTALL_ROOT/bin`
if set, then `$CARGO_HOME/bin` if set, and then `~/.cargo/bin`. This lets
projects with a separate Cargo cache use an engine installed in your home
directory. If none of those locations has the engine, the SDK checks
`/usr/local/bin`, where the shell installer puts Plasmate when that directory
is writable. Use absolute paths for these directories. To override PATH, export an absolute
`PLASMATE_INSTALL_DIR`. Passing `new Plasmate({ binary: "/path/to/plasmate" })`
takes precedence over all other settings.

```bash
npm ci --include=dev --prefix sdk/node
mkdir plasmate-offline
cd plasmate-offline
npm init -y
npm pack ../sdk/node --silent
npm install ./plasmate-*.tgz
node --input-type=module <<'JS'
import { Plasmate } from 'plasmate';
const html = '<title>Store</title><main><a href="/cart">View cart</a></main>';
const som = await new Plasmate().compileHtml(html, { url: 'https://store.invalid/' });
console.log(som.title, som.regions[0].elements[0].attrs.href);
JS
```

Expect `Store /cart`. Keep the generated `.tgz` alongside `package.json`
and `package-lock.json` to reinstall with `npm ci --omit=dev` without the
SDK checkout. The native engine is still required.

If you already have a saved page, run this in the
same directory with the path to your file. The native engine reads the
file directly, so Node doesn't need to load the HTML into a string.

```bash
node -e 'const { Plasmate } = require("plasmate");
new Plasmate().compileFile(process.argv[1]).then(som => console.log(som.title, som.regions.length))' "page.html"
```

For HTML from a shell pipeline, pass a Node readable stream. This prints
`Store` without saving a temporary file or building an HTML string in Node.

```bash
printf '%s' '<title>Store</title><main>Cart</main>' | node -e '
const { Plasmate } = require("plasmate");
new Plasmate().compileStream(process.stdin).then(som => console.log(som.title))'
```

Use a dedicated UTF-8 stream. Compilation consumes it and can destroy it
on failure. The native engine still reads the whole document before returning SOM.

All three methods accept an optional second argument such as
`{ url: 'https://store.invalid/' }` for stable IDs. None visits the URL
or starts an MCP session. Output is limited to 16 MiB.

### Turn a saved page into Markdown

From the same `plasmate-offline` directory, use the native engine (tested with 0.6.0)
to prepare a document for a retrieval pipeline. This example prints a
Markdown heading and a link without contacting the store.

```bash
node --input-type=commonjs <<'JS'
const { Plasmate } = require('plasmate');
const html = '<title>Store</title><main><a href="/cart">View cart</a></main>';
new Plasmate().compileHtml(html, { format: 'markdown' })
  .then(markdown => process.stdout.write(markdown));
JS
```

The same option works with `compileFile` and `compileStream`. Omit
`format` or use `'json'` to get the parsed SOM instead.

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

### Extract links from local HTML

With the native engine and npm package installed, save this as `links.cjs`.
It reads a SOM from standard input, so you can query the same document
without starting a browser session or fetching a page.

```js
const { readFileSync } = require('node:fs');
const { findByTag } = require('plasmate');

const som = JSON.parse(readFileSync(0, 'utf8'));
for (const link of findByTag(som, 'link')) {
  if (link.attrs?.href) {
    console.log(link.text ?? '', link.attrs.href);
  }
}
```

Compile a snippet and pipe the JSON into the script.

```bash
printf '%s\n' '<main><a href="https://plasmate.app/">Plasmate</a></main>' | plasmate compile | node links.cjs
```

Expected output:

```text
Plasmate https://plasmate.app/
```

To query the live page from the Quick Start, use `findByTag(som, 'link')`
directly on the result of `fetchPage` after importing `findByTag` alongside
`Plasmate`.

### Query helper reference

The example above works with `plasmate@0.4.0`. The table below describes
the repository source, including newer helpers such as `getActionPlan`
and `findByTestId` that are absent from that npm release.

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
