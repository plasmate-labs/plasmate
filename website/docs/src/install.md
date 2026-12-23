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
Check the download and installation before running the version check so a
cached binary cannot mask a failure. Use the full path even when the workspace
path contains a colon that would split a `PATH` entry.

```sh
(
  installer=$(curl -fsSL https://plasmate.app/install.sh) &&
    [ -n "$installer" ] &&
    PLASMATE_INSTALL_DIR="$PWD/.tools/bin" sh -c "$installer" &&
    "$PWD/.tools/bin/plasmate" --version
)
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

Once `plasmate --version` works, follow the [native MCP quickstart](quickstart-mcp)
to register the installed binary with Claude Code, Cursor, Claude Desktop or
Windsurf. Skip the download step. The client starts the server for you.

On macOS or Linux with Python 3, you can also [generate a desktop configuration](integration-mcp#configure-an-mcp-client)
using the executable path from your current shell.

## Optional client SDKs

Once `plasmate --version` works in your application environment, add the
client for your language.

| Client | Install in your project |
|--------|-------------------------|
| [Python 3.9+](sdk-python) | [Create a virtual environment](#python-virtual-environment) |
| [Node.js](sdk-node) | `npm install plasmate` |
| [Go 1.21+](sdk-go#installation) | `go get github.com/plasmate-labs/plasmate/sdk/go@v0.0.0-20261223020556-5c816f19825e` inside a Go module |

If you don’t have a Go module yet, [extract links from local HTML](sdk-go#try-the-sdk-before-creating-a-project)
with the standalone example before setting up a project.

### Python virtual environment

Already using an older 0.4.1 build? [Upgrade your existing environment](sdk-python#upgrade-an-existing-041-environment)
if Python cannot import `compile_html` or find the engine after a home or Cargo install.

From a new project directory on macOS or Linux, install the SDK without
modifying the Python installation managed by your operating system or Homebrew.

You'll need Git for this install. The pinned SDK fixes a problem in the
PyPI release that can make the first `fetch_page()` return `None`. Both
builds report version 0.4.1, so start with a fresh virtual environment.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install 'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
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
