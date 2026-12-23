# Install the Native MCP Server

On macOS or Linux, choose one of the two paths below. Both print the
engine version and the full path your MCP client will use, even when its
PATH differs from your terminal. The npm and PyPI packages are client SDKs.

## New installation

```bash
unset plasmate_bin
(
  installer=$(curl -fsSL https://plasmate.app/install.sh) &&
    [ -n "$installer" ] &&
    PLASMATE_INSTALL_DIR="$HOME/.local/bin" sh -c "$installer"
) &&
  "$HOME/.local/bin/plasmate" --version &&
  plasmate_bin="$HOME/.local/bin/plasmate" &&
  printf '%s\n' "$plasmate_bin"
```

## Existing installation

In a new terminal, run this to find an existing installation. It checks PATH
first, then the home install above. For Cargo installs, it checks
`$CARGO_INSTALL_ROOT/bin` and `$CARGO_HOME/bin` when those variables
are set, then `$HOME/.cargo/bin`.
The lookup converts relative paths to absolute paths so the client can
start the engine from another directory. Your terminal’s PATH stays unchanged.

```bash
unset plasmate_bin
candidate=$(
  PATH="$PATH:$HOME/.local/bin"
  PATH="$PATH${CARGO_INSTALL_ROOT:+:$CARGO_INSTALL_ROOT/bin}"
  PATH="$PATH${CARGO_HOME:+:$CARGO_HOME/bin}:$HOME/.cargo/bin"
  found=$(command -v plasmate) || exit 1
  case "$found" in
    (/*) printf '%s\n' "$found" ;;
    (*/plasmate) printf '%s/%s\n' "$PWD" "$found" ;;
    (*) exit 1 ;;
  esac
) &&
  "$candidate" --version &&
  plasmate_bin="$candidate" &&
  printf '%s\n' "$plasmate_bin"
```

Continue only if the last line is an absolute path. If the existing
installation check prints nothing, put the directory containing the
executable on PATH using its full path and try again.

## Claude Code

Run this in the same terminal as the successful check.

```bash
[ -n "${plasmate_bin:-}" ] && claude mcp add plasmate -- "$plasmate_bin" mcp
```

## Cursor, Claude Desktop, Windsurf, and other MCP clients

Replace `/absolute/path/to/plasmate` with the full path printed above.
Use the literal path in JSON, without `~` or `$HOME`.

```json
{
  "mcpServers": {
    "plasmate": {
      "command": "/absolute/path/to/plasmate",
      "args": ["mcp"]
    }
  }
}
```

Restart clients that do not reload MCP configuration automatically.

## Verify it works

Ask your agent to fetch `https://example.com`. A successful response contains a
structured SOM with regions, content, and interactive elements rather than raw
HTML.

The native server advertises its current capabilities with MCP `tools/list`.
Discover that surface instead of depending on a fixed tool count. It includes
stateless fetch and extraction, discovery and inspection, cache/session/trace
status, screenshots, stateful page interaction, cookies, and validation-only
replay.

SOM output size varies by page, selector, JavaScript mode, budget, and corpus.
Do not infer universal token, cost, latency, or task-success savings from a
single page. See the
[benchmark policy](https://github.com/plasmate-labs/plasmate/blob/master/docs/BENCHMARKING.md).

## v0.6.0 candidate status

The checked-in OCI Registry declaration is for the next v0.6.0 candidate. It is
not installable until the immutable, newly labeled v0.6.0 GHCR image is built
and anonymously pullable. The old v0.5.1 image must not be rebuilt or treated
as label-compliant.
