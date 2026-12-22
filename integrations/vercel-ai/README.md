# @plasmate/ai

**Plasmate browser tools for the [Vercel AI SDK](https://sdk.vercel.ai)**

Plasmate is a headless browser MCP server that gives AI models structured access to the web via a [Semantic Object Model (SOM)](https://docs.plasmate.app/som) representation. This package is a thin wrapper that connects Plasmate to the Vercel AI SDK in one function call.

## Install the published adapter

Install the [native Plasmate engine](https://docs.plasmate.app/install) first.
The npm package named `plasmate` is a client SDK and supplies no executable.
The published adapter looks for the engine on PATH. If you used the
[home install](https://github.com/plasmate-labs/plasmate#install) on macOS or Linux, run this in
each new shell before starting Node. Appending the directory keeps any
existing Plasmate installation on PATH first.

```sh
export PATH="$PATH:$HOME/.local/bin"
plasmate --version
```

For other install locations, run `plasmate --version` in the same shell
or [pass the executable path](#custom-binary-path) to the adapter.

In an empty directory with Node.js 22, run:

```bash
npm init -y
npm install @plasmate/ai@0.5.1 ai@4.3.19 @ai-sdk/mcp@0.0.13 zod@3.25.76
```

Keep these versions together for this example. The published adapter imports
`experimental_createMCPClient` from `ai`. AI SDK 5 and 6 no longer export it.

## Quick Start

Save this as `check.mjs` and run `node check.mjs`. It starts the local engine
and checks for the page tool without a model account or a network request.

```js
import { createPlasmateTools } from '@plasmate/ai'

const { tools, close } = await createPlasmateTools()
try {
  if (!tools.fetch_page) throw new Error('Missing fetch_page tool')
  console.log('Ready to use fetch_page')
} finally {
  await close()
}
```

### Use the tools with a model

For the optional OpenAI example, run `npm install @ai-sdk/openai@1.3.24`
and configure `OPENAI_API_KEY` in your environment. Save this as
`research.mjs` and run `node research.mjs`. This makes paid API calls.

```js
import { createPlasmateTools } from '@plasmate/ai'
import { generateText } from 'ai'
import { openai } from '@ai-sdk/openai'

const { tools, close } = await createPlasmateTools()
try {
  const { text } = await generateText({
    model: openai('gpt-4o'),
    tools,
    maxSteps: 5,
    prompt: 'Use fetch_page to summarize https://plasmate.app',
  })
  console.log(text)
} finally {
  await close()
}
```

### Action availability guidance

The published 0.5.1 package exports only `createPlasmateTools`. The action
helpers below require a build from this repository. For a source build,
use `ai@5.0.0` or newer and `@ai-sdk/mcp@1.0.0` or newer in your app. AI SDK 4
rejects the dynamic tools returned by the source adapter before the first
model call. The source adapter imports
`createMCPClient` from that package, which the 0.x version pinned for the
published example does not export.

`plasmateActionGuidance` tells the model to honor SOM action targets with
`cache_key`, `html_id`, `enabled`, `blocked_reason`, `required`, `description`,
`placeholder`, `group`, `readonly`, `inert`, `value`, `checked`, `expanded`, `pressed`, and
`selected`, `current`, `controls`, `haspopup`, `name`, `accept`, `capture`,
`multiple`, `autocomplete`, `inputmode`, `enterkeyhint`, `autocapitalize`,
`dirname`, `spellcheck`, `target`, `rel`,
`download`, `form`, `list`, `popovertarget`, `popovertargetaction`,
`commandfor`, `command`, `button_type`, `formaction`, `formmethod`,
`formenctype`, `formtarget`, `formnovalidate`, `accesskey`, `aria_placeholder`, `aria_autocomplete`,
`active_descendant`, `errormessage`,
`keyshortcuts`, `roledescription`, `busy`, `live`, `atomic`, `relevant`,
`owns`, `flowto`, `details`, `multiline`, `multiselectable`, `orientation`,
`sort`, `level`, `posinset`, `setsize`, `valuemin`, `valuemax`, `valuenow`,
`valuetext`, `minlength`, `maxlength`, `min`, `max`, `step`,
`pattern`, and `invalid` fields before selecting or
reusing browser actions. Use
`extractPlasmateActionTargets()`, `preparePlasmateActionPlan()`, or
`formatPlasmateActionPlan()` when your app filters cached or extracted action
plans before passing them to the model.

## API

### `createPlasmateTools(options?)`

By default, starts `plasmate mcp` over stdio and returns tools for `generateText` and `streamText`.

**Options:**

| Option    | Type     | Default       | Description                              |
|-----------|----------|---------------|------------------------------------------|
| `binary`  | `string` | `'plasmate'`  | Path to the plasmate binary (if not in PATH) |
| `transport` (source build only) | `MCPClientConfig['transport']` | none | Connect through an MCP transport. Omit `binary` when using this option. |

**Returns:** `Promise<{ tools, close }>`

- `tools` — `Record<string, CoreTool>` ready to pass directly to `generateText` / `streamText`
- `close()` — Call this when done to close the connection or terminate the local subprocess.

### Connect to an existing local MCP server

If your host already runs Plasmate over Streamable HTTP, the Node app can
use that server without a `plasmate` executable on its PATH. This option
requires the repository source. From `integrations/vercel-ai` run `npm ci`
and `npm run build` with Node.js 22. With the server listening on
`http://127.0.0.1:9272/mcp`, set the same `PLASMATE_MCP_HTTP_TOKEN` in
your Node environment. Keep the token on the server side.

Run the [first extraction](examples/extract-http.mjs) from that directory:

```bash
node examples/extract-http.mjs
```

If your server uses a different `--port`, match it in the example. For
a server on port 19272, run `PLASMATE_MCP_HTTP_PORT=19272 node examples/extract-http.mjs`.
The example always connects to `127.0.0.1`.

You should see the start of the Plasmate installation guide. The example
calls `extract_text` directly without a model account. It requests
`https://docs.plasmate.app/install` with JavaScript disabled and limits
the preview with `max_chars: 600`. To preview your own public page, pass
its HTTPS URL as the only argument. For example, try the comparison page.

```bash
node examples/extract-http.mjs 'https://plasmate.app/compare'
```

The page URL goes to `extract_text`. The MCP connection stays on loopback.
Closing the session leaves the host’s server running.

### `plasmateActionGuidance`

A short system prompt string for Vercel AI SDK agents. Use it when browsing
forms or cached workflows so the model skips disabled SOM targets and prefers
required, read-only, described, and grouped controls.

### `isPlasmateActionTargetAvailable(target)`

Returns `false` for compact action targets with `enabled: false`,
`disabled: true`, `inert: true`, `readonly: true`, or any `blocked_reason`. Use this when trimming an action
menu before a Vercel AI SDK call.

### `normalizePlasmateActionTarget(target)`

Returns a copy of an action target with explicit `enabled` state. Targets with
`disabled: true`, `inert: true`, `readonly: true`, `enabled: false`, or any `blocked_reason` normalize to
`enabled: false` and keep or receive a `blocked_reason`.

### `getPlasmateActionTargetCacheKey(target)`

Returns a deterministic key for caching or comparing a compact action target.
The key is derived from stable action fields such as id, role, label, actions,
name, href, input type, group, and placeholder.

### `extractPlasmateActionTargets(som)`

Flattens a raw Plasmate SOM response into compact action targets. It traverses
nested `children` and `shadow.elements`, copies common action metadata from
`attrs` (`href`, `name`, `input_type`, `placeholder`, `description`, `required`,
`disabled`, `inert`, `readonly`, `html_id`, and `group`), and normalizes availability plus `cache_key` state.

### `preparePlasmateActionPlan(targets, options?)`

Normalizes a list of action targets, filters unavailable targets by default,
and optionally caps the returned menu with `maxTargets`. Pass
`includeUnavailable: true` when you want a trace or UI to show blocked targets.

### `indexPlasmateActionTargets(targets, options?)`

Returns normalized action targets indexed by `by_id`, `by_cache_key`,
`by_html_id`, `by_test_id`, and lowercase `accesskey` tokens, plus grouped
`by_role` and `by_action` buckets. Use this when cached Vercel AI workflows
need to resolve a saved target or scope a plan without scanning the full action
menu.

### `findPlasmateActionTarget(targets, value, options?)`

Finds one action target by `id`, `cache_key`, `html_id`, `test_id`,
case-insensitive `accesskey`, or the default auto lookup across all five replay
buckets.

### `findPlasmateActionTargetsByAccessKey(targets, key, options?)`

Returns action targets whose space-separated HTML `accesskey` tokens contain
`key`, ignoring surrounding whitespace and letter case.

### `findPlasmateActionTargetsByRole(targets, role, options?)`

Returns compact action targets for one SOM role, such as `button` or
`text_input`.

### `findPlasmateActionTargetsByAction(targets, action, options?)`

Returns compact action targets exposing one action, such as `click`, `type`, or
`select`.

```ts
const index = indexPlasmateActionTargets(actionTargets, {
  includeUnavailable: true,
})
const save = findPlasmateActionTarget(actionTargets, 'settings-save', {
  by: 'test_id',
  includeUnavailable: true,
})
const enabledClicks = findPlasmateActionTargetsByAction(actionTargets, 'click')
```

### `formatPlasmateActionPlan(targets, options?)`

Formats a prepared action menu as compact prompt text:

```ts
const actionTargets = extractPlasmateActionTargets(som)
const menu = formatPlasmateActionPlan(actionTargets, { maxTargets: 20 })

const { text } = await generateText({
  model: openai('gpt-4o'),
  tools,
  system: `${plasmateActionGuidance}\n\nAvailable actions:\n${menu}`,
  prompt: 'Update the billing plan if the selector is available.',
})
```

## Available Tools

| Tool            | Description                                                      |
|-----------------|------------------------------------------------------------------|
| `fetch_page`    | Fetch a URL and return a structured SOM representation           |
| `extract_text`  | Extract readable text content from the current page              |
| `extract_links` | Extract all links from the current page                          |
| `open_page`     | Open a URL in a headless browser session                         |
| `click`         | Click an element identified by its SOM marker                    |
| `type_text`     | Type text into a focused input element                           |
| `navigate_to`   | Navigate to a URL within an existing browser session             |
| `evaluate`      | Evaluate JavaScript in the context of the current page           |

## Usage Examples

### Basic web research

```ts
import { createPlasmateTools } from '@plasmate/ai'
import { generateText } from 'ai'
import { anthropic } from '@ai-sdk/anthropic'

const { tools, close } = await createPlasmateTools()

const { text } = await generateText({
  model: anthropic('claude-3-5-sonnet-20241022'),
  tools,
  maxSteps: 10,
  prompt: 'What are the latest AI news headlines on techcrunch.com?',
})

await close()
console.log(text)
```

### Custom binary path

With the source build on macOS or Linux, export `PLASMATE_INSTALL_DIR`
in the environment that starts Node to select a custom install. Use the
absolute directory containing `plasmate`. An explicit `binary` takes priority.
If the selected directory lacks the engine, discovery fails.

Without either setting, `createPlasmateTools()` checks PATH first,
then `$HOME/.local/bin/plasmate`, then `$HOME/.cargo/bin/plasmate`.
This covers the default `cargo install plasmate` location when an editor
starts Node without loading your shell profile.
For the published 0.5.1 adapter, add the engine directory to PATH or pass the
absolute engine path as shown below.

```ts
const { tools, close } = await createPlasmateTools({
  binary: '/usr/local/bin/plasmate',
})
```

### Next.js App Router route

```ts
// app/api/browse/route.ts
import { createPlasmateTools } from '@plasmate/ai'
import { streamText } from 'ai'
import { openai } from '@ai-sdk/openai'

export async function POST(req: Request) {
  const { prompt } = await req.json()

  const { tools, close } = await createPlasmateTools()

  const result = streamText({
    model: openai('gpt-4o'),
    tools,
    maxSteps: 5,
    prompt,
    onFinish: async () => {
      await close()
    },
  })

  return result.toDataStreamResponse()
}
```

### Error handling

```ts
import { createPlasmateTools } from '@plasmate/ai'

try {
  const { tools, close } = await createPlasmateTools()
  // ... use tools
  await close()
} catch (err) {
  // createPlasmateTools throws if plasmate binary is not found
  // or the MCP server fails to start
  console.error('Plasmate error:', err)
}
```

## How It Works

`createPlasmateTools` uses the Vercel AI SDK's `experimental_createMCPClient` with a stdio transport to spawn `plasmate mcp` as a child process. Plasmate speaks the [Model Context Protocol (MCP)](https://modelcontextprotocol.io) over stdin/stdout, and the AI SDK converts the MCP tool definitions into `CoreTool` objects that models can call natively.

```
generateText ──► CoreTool ──► MCP Client ──► plasmate mcp (stdio) ──► headless browser
```

## Requirements

- Node.js 18+
- `plasmate` CLI installed and in PATH (or specify via `binary` option)
- For the published adapter, use the AI SDK versions in the install section.

## License

MIT
