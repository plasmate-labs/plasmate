# CrewAI Integration

Use a CrewAI tool to find required text fields in a saved form. Plasmate
compiles the HTML locally, so you can check what the tool returns before
connecting it to an agent or paying for a model call.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux with Git and Python 3.12, install CrewAI and the [Python SDK](sdk-python).
If Plasmate is missing from PATH, the pinned SDK checks
`$HOME/.local/bin` and then `$HOME/.cargo/bin`, the default location
for `cargo install plasmate`.

```sh
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install crewai==1.15.52 \
  'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

## Quick Start

Run this in the same shell. The CrewAI `@tool` decorator exposes the
function as a tool. Calling its `run` method directly needs no model key.

```sh
python - <<'PYTHON'
from crewai.tools import tool
from plasmate import compile_html


@tool("Required text fields")
def required_fields(html: str) -> list[str]:
    """List labels of required text inputs in saved HTML."""
    page = compile_html(html)
    return [
        element.label
        for region in page.regions
        for element in region.elements
        if element.role == "text_input"
        and element.attrs
        and element.attrs.required
        and element.label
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
