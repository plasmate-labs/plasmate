# AutoGen Integration

Give an AutoGen tool a saved HTML fragment and get back the button labels
it can offer for a form. Plasmate compiles the HTML locally. The tool skips
buttons marked disabled and ignores links, even when both expose a click action.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux with Git and Python 3.12, install AutoGen and the [Python SDK](sdk-python).
If Plasmate is missing from PATH, the pinned SDK checks
`$HOME/.local/bin` and then `$HOME/.cargo/bin`, the default location
for `cargo install plasmate`.

```sh
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install autogen-core==0.7.5 \
  'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

## Run a tool without a model

Run this in the same shell. AutoGen's `FunctionTool` accepts a JSON object
with an `html` field. The SDK passes that HTML to the local compiler.
You can run this example without an API key.

```sh
python - <<'PYTHON'
import asyncio

from autogen_core import CancellationToken
from autogen_core.tools import FunctionTool
from plasmate import compile_html


def button_labels(html: str) -> list[str]:
    page = compile_html(html)
    return [
        element.text
        for region in page.regions
        for element in region.elements
        if element.role == "button"
        and element.text
        and not (element.attrs and element.attrs.disabled)
    ]


tool = FunctionTool(button_labels, description="List available button labels in HTML")
html = """
<main>
  <button>Save</button>
  <button disabled>Delete</button>
  <a href="/">Home</a>
</main>
"""
print(asyncio.run(tool.run_json({"html": html}, CancellationToken())))
PYTHON
```

Expect `['Save']`. Remove `disabled` from the second button and run the block
again to see `['Save', 'Delete']`.

The tool inspects direct elements in each SOM region. It does not click
anything or run page scripts. For a live browsing session, see the
[native MCP server](integration-mcp) or the [Python SDK](sdk-python).

[AutoGen documentation](https://microsoft.github.io/autogen/)
