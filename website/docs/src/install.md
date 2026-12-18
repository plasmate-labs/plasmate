# Installation

Install the native `plasmate` executable first. It provides both the command-line
tool and the MCP server. The Python and Node.js packages are client SDKs and
do not install the executable.

## Quick Install

On macOS or Linux (ARM64 or x86-64), run the installer to download the latest
release for your machine.

```sh
curl -fsSL https://plasmate.app/install.sh | sh
```

The installer uses `/usr/local/bin` when writable and `$HOME/.local/bin`
otherwise. If it prints a PATH command, run that command in your current
shell and add it to your shell profile for future sessions.

If your CI runner has a read-only home directory, set `PLASMATE_INSTALL_DIR`
to an absolute path in a writable workspace. The installer creates the directory.
Pass the variable to `sh` on the receiving side of the pipe. Run the binary
directly so the job uses the version it just installed, even when the workspace
path contains a colon that would split a `PATH` entry.

```sh
curl -fsSL https://plasmate.app/install.sh | PLASMATE_INSTALL_DIR="$PWD/.tools/bin" sh
"$PWD/.tools/bin/plasmate" --version
```

For a manual install, choose the [release binary for your platform](quickstart#from-github-releases).
If you have a Rust toolchain, you can also build and install the CLI with
`cargo install plasmate`.

## Verify

```bash
plasmate --version
plasmate fetch https://example.com
```

If you see SOM output, you're good to go.

## MCP Server (Claude Code / Cursor / Windsurf)

Plasmate ships a native MCP server for any MCP-compatible AI client. Install the
native `plasmate` executable first, then start `plasmate mcp`.

### Claude Code (one-liner)

```bash
claude mcp add plasmate -- plasmate mcp
```

### Claude Desktop / Cursor / Windsurf

Add to your MCP config (e.g. `~/.claude/settings.json` or the app's MCP settings):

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

Works with Claude Code, Claude Desktop, Cursor, Windsurf, and any MCP client.
Discover the current stateless fetch/extraction, inspection, cache/session
status, screenshot, stateful interaction, and validation tools through MCP
`tools/list` instead of relying on a fixed tool count. See the [MCP setup
guide](integration-mcp) for full details.

## Optional client SDKs

Once `plasmate --version` works in your application environment, add the
client for your language.

| Client | Install in your project |
|--------|-------------------------|
| [Python 3.9+](sdk-python) | [Create a virtual environment](#python-virtual-environment) |
| [Node.js](sdk-node) | `npm install plasmate` |
| [Go 1.21+](sdk-go#installation) | `go get github.com/plasmate-labs/plasmate/sdk/go@latest` inside a Go module |

If you don’t have a Go module yet, [extract links from local HTML](sdk-go#try-the-sdk-before-creating-a-project)
with the standalone example before setting up a project.

### Python virtual environment

From a new project directory on macOS or Linux, install the SDK without
modifying the Python installation managed by your operating system or Homebrew.

You'll need Git for this install. The pinned SDK fixes a problem in the
PyPI release that can make the first `fetch_page()` return `None`. Both
builds report version 0.4.1, so start with a fresh virtual environment.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install 'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@b93a8a2cf8e51ef1d2b91528d9fee66953a00876#subdirectory=sdk/python'
```

Keep this shell open and [query local HTML](sdk-python#query-local-html)
to check that the SDK can read a snapshot from the native engine.

## Using as a Rust Library

Compile HTML you already have into a SOM. The compiler records the page URL in the snapshot without fetching it.

```sh
cargo new catalog-demo
cd catalog-demo
cargo add plasmate@0.5.1
```

Replace the contents of `src/main.rs` with the following code.

```rust
use plasmate::som::compiler::compile;

fn main() {
    let html = "<title>Catalog</title><main><a href='/books'>Books</a></main>";
    let som = compile(html, "https://example.com/").expect("compile catalog");
    println!("{} | regions = {}", som.title, som.regions.len());
}
```

Run `cargo run` from the project directory. You should see `Catalog` followed by the region count.

## Next Steps

- [Quick Start](quickstart) -  fetch your first page
- [MCP Setup](integration-mcp) -  connect to Claude, Cursor, or Windsurf
- [Python SDK](sdk-python) -  use Plasmate from Python
- [Node.js SDK](sdk-node) -  use Plasmate from JavaScript
