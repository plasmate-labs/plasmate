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
Pass the variable to `sh` on the receiving side of the pipe.

```sh
curl -fsSL https://plasmate.app/install.sh | PLASMATE_INSTALL_DIR="$PWD/.tools/bin" sh
export PATH="$PWD/.tools/bin:$PATH"
plasmate --version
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
| [Python](sdk-python) | `python3 -m pip install plasmate` |
| [Node.js](sdk-node) | `npm install plasmate` |

## Using as a Rust Library

Plasmate is a Rust crate. Add it to your `Cargo.toml`:

```toml
[dependencies]
plasmate = "0.4"
```

```rust
use plasmate::Plasmate;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let p = Plasmate::new()?;
    let som = p.fetch("https://example.com").await?;
    println!("{}", som.text());
    Ok(())
}
```

## Next Steps

- [Quick Start](quickstart) -  fetch your first page
- [MCP Setup](integration-mcp) -  connect to Claude, Cursor, or Windsurf
- [Python SDK](sdk-python) -  use Plasmate from Python
- [Node.js SDK](sdk-node) -  use Plasmate from JavaScript
