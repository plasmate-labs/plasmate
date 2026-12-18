# Smolagents (Hugging Face) Integration

Give a smolagents agent a tool that lists link labels from saved HTML. The
native Plasmate compiler turns the markup into a Semantic Object Model
(SOM). Python reads the JSON locally. You can test the tool
without a model or API key.

## Installation

[Install the native engine](install) first. The Python package does not include
the executable or a prebuilt `PlasmateWebTool`. In a new directory on macOS
or Linux with Python 3.12, run

```sh
plasmate --version
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install smolagents==1.26.1
```

## Run the tool locally

Use the same shell to save and run the tool. Keep the function in a file
so the smolagents decorator can inspect its source.

```sh
cat > page_links.py <<'PYTHON'
import json
import subprocess

from smolagents import tool


@tool
def page_links(html: str) -> str:
    """List link labels in the main regions of an HTML document.

    Args:
        html: HTML markup to compile locally.
    """
    snapshot = subprocess.check_output(
        ["plasmate", "compile"], input=html, text=True
    )
    som = json.loads(snapshot)
    labels = [
        element["text"]
        for region in som["regions"]
        if region["role"] == "main"
        for element in region.get("elements", [])
        if element["role"] == "link" and element.get("text")
    ]
    return "\n".join(labels)


if __name__ == "__main__":
    sample = '<main><a href="/books">Books</a><button>Buy</button></main>'
    print(page_links(sample))
PYTHON
python page_links.py
```

Expect `Books` on its own line. The button is excluded by the role check.
Try replacing the sample with your own HTML containing a `<main>` element.

In your agent script, use `from page_links import page_links` and include
it in the agent's `tools` list. Pass HTML as the argument. The tool does
not download URLs or follow links.

## Links

- [Smolagents Docs](https://huggingface.co/docs/smolagents)
- [Plasmate Python SDK](sdk-python)
