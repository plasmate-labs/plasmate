# CrewAI Integration

Use a CrewAI tool to find required text fields in a saved form. Plasmate
compiles the HTML locally, so you can check what the tool returns before
connecting it to an agent or paying for a model call.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux with Python 3.12, run

```sh
plasmate --version
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install crewai==1.15.52
```

## Quick Start

Run this in the same shell. The CrewAI `@tool` decorator exposes the
function as a tool. Calling its `run` method directly needs no model key.

```sh
python - <<'PYTHON'
import json
import subprocess

from crewai.tools import tool


@tool("Required text fields")
def required_fields(html: str) -> list[str]:
    """List labels of required text inputs in saved HTML."""
    snapshot = subprocess.check_output(
        ["plasmate", "compile"], input=html, text=True
    )
    return [
        element["label"]
        for region in json.loads(snapshot)["regions"]
        for element in region.get("elements", [])
        if element["role"] == "text_input"
        and element.get("attrs", {}).get("required")
        and element.get("label")
    ]


form = """
<form>
  <label for="email">Email</label><input id="email" required>
  <label for="company">Company</label><input id="company">
</form>
"""
print(required_fields.run(html=form))
PYTHON
```

Look for `['Email']`. Add `required` to the second input and run the block
again to see `['Email', 'Company']`.

The tool checks labeled text inputs directly inside SOM regions. It does
not run page scripts or submit the form. For live pages, see the
[Python SDK](sdk-python). To use the tool in a crew, pass
`tools=[required_fields]` when creating an agent and configure your model
provider before calling `crew.kickoff()`.

[CrewAI documentation](https://docs.crewai.com)
