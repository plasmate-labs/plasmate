# AutoGen Integration

Give an AutoGen tool a saved HTML fragment and get back the button labels
it can offer for a form. Plasmate compiles the HTML locally. The tool skips
buttons marked disabled and ignores links, even when both expose a click action.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux with Python 3.12, run

```sh
plasmate --version
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install autogen-core==0.7.5
```

## Run a tool without a model

Run this in the same shell. AutoGen's `FunctionTool` accepts a JSON object
with an `html` field. The function sends that HTML to the native compiler
on stdin, so you don't need a Python adapter or an API key.

```sh
python - <<'PYTHON'
import asyncio
import json
import subprocess

from autogen_core import CancellationToken
from autogen_core.tools import FunctionTool


def button_labels(html: str) -> list[str]:
    snapshot = subprocess.check_output(
        ["plasmate", "compile"], input=html, text=True
    )
    return [
        element["text"]
        for region in json.loads(snapshot)["regions"]
        for element in region.get("elements", [])
        if element["role"] == "button"
        and element.get("text")
        and not element.get("attrs", {}).get("disabled")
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
