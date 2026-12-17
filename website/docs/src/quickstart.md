# Quick Start

Choose one installation method, then use Plasmate to turn HTML into a Semantic Object Model (SOM).

## Install

### From the install script

On macOS or Linux, install the CLI for your user and verify it in the same
terminal. This puts the new binary first on your PATH for the examples below.

```sh
(
  installer=$(curl -fsSL https://plasmate.app/install.sh) &&
    PLASMATE_INSTALL_DIR="$HOME/.local/bin" sh -c "$installer"
) && export PATH="$HOME/.local/bin:$PATH" && plasmate --version
```

To keep the CLI available in new terminals, add `export PATH="$HOME/.local/bin:$PATH"`
to your shell profile.

### From GitHub Releases

Download the binary for your platform from [GitHub Releases](https://github.com/plasmate-labs/plasmate/releases):

- `plasmate-aarch64-macos` (Apple Silicon)
- `plasmate-x86_64-macos` (Intel Mac)
- `plasmate-x86_64-linux` (Linux x86_64)
- `plasmate-aarch64-linux` (Linux ARM64)

In the directory where you saved the release binary, run this block to install
it for your user and verify the version. It selects the filename for your
machine and puts the new executable first on your current shell’s PATH.

```sh
(
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) asset=plasmate-aarch64-macos ;;
    Darwin-x86_64) asset=plasmate-x86_64-macos ;;
    Linux-x86_64) asset=plasmate-x86_64-linux ;;
    Linux-aarch64|Linux-arm64) asset=plasmate-aarch64-linux ;;
    *) echo "No release binary for this platform" >&2; exit 1 ;;
  esac
  mkdir -p "$HOME/.local/bin" &&
    install -m 755 "$asset" "$HOME/.local/bin/plasmate" &&
    "$HOME/.local/bin/plasmate" --version
) && export PATH="$HOME/.local/bin:$PATH"
```

To use `plasmate` in new terminals, add `export PATH="$HOME/.local/bin:$PATH"`
to your shell profile if that directory isn’t already on PATH.

### From Docker

```sh
docker run -p 9222:9222 plasmate/browser
```

### From Source

With Git, Rust 1.88 or later and a C linker, build the CLI and put it on
your current shell’s PATH. The last command compiles a local HTML sample
so you can verify the build without fetching a page.

```sh
git clone https://github.com/plasmate-labs/plasmate.git
cd plasmate
cargo build --locked --bin plasmate --target-dir target &&
  export PATH="$PWD/target/debug:$PATH" &&
  printf '%s\n' '<main><h1>First page</h1></main>' | plasmate compile
```

Look for a `main` region containing a `heading` with the text `First page`.
You can now run the CLI examples below in the same terminal.

## Usage

### One-shot fetch (CLI)

Fetch a page and output its SOM representation:

```sh
plasmate fetch https://news.ycombinator.com
```

This prints the Semantic Object Model to stdout: title, regions, elements, compression ratio, and timing.

### Persistent server (AWP)

Start the AWP WebSocket server:

```sh
plasmate serve --protocol awp
```

Connect on `ws://127.0.0.1:9222`. The server accepts AWP messages (JSON over WebSocket).

### Persistent server (CDP compatibility)

Start the documented CDP compatibility subset for a supported Puppeteer/CDP
workflow:

```sh
plasmate serve --protocol cdp
```

Leave the server running. In a second terminal, install Puppeteer Core in your project with Node.js 22.12 or later.

```sh
npm install puppeteer-core@25.7.0
```

Save the following as `first-page.mjs` and run `node first-page.mjs`. It prints the page title and region count from the SOM, then disconnects from the server.

```js
import puppeteer from 'puppeteer-core';

const browser = await puppeteer.connect({
  browserWSEndpoint: 'ws://127.0.0.1:9222/devtools/browser/plasmate',
  protocolTimeout: 10000,
});

try {
  const page = await browser.newPage();
  await page.goto('https://news.ycombinator.com');
  const cdp = await page.createCDPSession();
  const { som } = await cdp.send('Plasmate.getSom');
  console.log(som.title, som.regions.length);
} finally {
  await browser.disconnect();
}
```

### Benchmark mode

Run the built-in throughput benchmark against a set of local pages:

```sh
plasmate throughput-bench --base-url http://localhost:8765 --pages 100
```

## AWP Protocol (Quick Reference)

AWP's foundational v0.1 core has seven methods. The current native handler also
exposes session-listing, network-interception, plugin, cookie, and proxy-pool
extensions:

| Method | Description |
|--------|-------------|
| `awp.hello` | Handshake and capability negotiation |
| `session.create` | Create a new browsing session |
| `session.close` | Close and clean up a session |
| `page.navigate` | Navigate to a URL, returns SOM |
| `page.observe` | Get the current SOM snapshot |
| `page.act` | Perform an action (click, type) |
| `page.extract` | Extract structured data, interactive elements, or specific fields |

Click, type, select, scroll, toggle, and clear are actions carried by
`page.act`, not separate AWP wire methods.

### Example AWP session (Python)

Leave `plasmate serve --protocol awp` running. In a second terminal, install
`websockets` with `python3 -m pip install websockets` in your virtual environment.
Save this example as `first_session.py` and run `python3 first_session.py`.

AWP uses string request IDs. Navigation returns the page title and status.
Call `page.observe` in the same session to read the SOM regions.

```python
import asyncio
import json

import websockets


async def main():
    async with websockets.connect("ws://127.0.0.1:9222") as ws:
        async def call(request_id, method, **params):
            await ws.send(json.dumps({
                "id": request_id, "method": method, "params": params
            }))
            reply = json.loads(await ws.recv())
            if "error" in reply:
                raise RuntimeError(reply["error"]["message"])
            return reply["result"]

        await call("1", "awp.hello", client_name="my-agent", awp_version="0.1")
        session = await call("2", "session.create")
        sid = session["session_id"]
        try:
            page = await call("3", "page.navigate", session_id=sid,
                              url="https://news.ycombinator.com")
            print(f"Title: {page['title']}")
            snapshot = await call("4", "page.observe", session_id=sid)
            print(f"Regions: {len(snapshot['som']['regions'])}")
        finally:
            await call("5", "session.close", session_id=sid)


asyncio.run(main())
```

## SOM Output Structure

Compile a single link locally to see where Plasmate stores its destination.

```sh
printf '%s' '<main><a href="/plans">Plans</a></main>' | plasmate compile
```

Plasmate 0.6.0 produced this snapshot. You can save the JSON as `page.json`
to try a parser without installing the engine.

```json
{
  "som_version": "0.1",
  "url": "https://localhost",
  "title": "",
  "lang": "en",
  "regions": [
    {
      "id": "r_main",
      "role": "main",
      "elements": [
        {
          "id": "e_226bb575d4e5",
          "role": "link",
          "text": "Plans",
          "actions": [
            "click"
          ],
          "attrs": {
            "href": "/plans"
          }
        }
      ]
    }
  ],
  "meta": {
    "html_bytes": 39,
    "som_bytes": 303,
    "element_count": 1,
    "interactive_count": 1
  }
}
```

The first link’s label is in `regions[0].elements[0].text`. Its destination
is in `regions[0].elements[0].attrs.href`. To extract it with Go 1.21 or
later, run the following command in the directory containing `page.json`.
It downloads the [Go SDK example](sdk-go#try-the-sdk-before-creating-a-project)
and prints `/plans` without creating a Go module.

```sh
go run github.com/plasmate-labs/plasmate/sdk/go/examples/links@v0.0.0-20261217150016-16a288fcfd77 < page.json
```

## What's Next

- Read the full [Product Spec](spec) for architecture details
- Read the [AWP Protocol](awp) specification
- Check the [Roadmap](roadmap) for what's coming in v0.2
