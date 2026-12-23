# Smolagents (Hugging Face) Integration

Give a smolagents agent a tool that lists link labels from saved HTML. The
native Plasmate compiler turns the markup into a Semantic Object Model
(SOM). The Python SDK reads the result locally. You can test the tool
without a model or API key.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux with Git and Python 3.12, install smolagents and the [Python SDK](sdk-python).
If Plasmate is missing from PATH, the pinned SDK checks
`$HOME/.local/bin` and then `$HOME/.cargo/bin`, the default location
for `cargo install plasmate`.

```sh
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install smolagents==1.26.1 \
  'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

## Run the tool locally

Use the same shell to save and run the tool. Keep the function in a file
so the smolagents decorator can inspect its source.

```sh
cat > page_links.py <<'PYTHON'
from plasmate import compile_html
from smolagents import tool


@tool
def page_links(html: str) -> str:
    """List link labels in the main regions of an HTML document.

    Args:
        html: HTML markup to compile locally.
    """
    page = compile_html(html)
    labels = [
        element.text
        for region in page.regions
        if region.role == "main"
        for element in region.elements
        if element.role == "link" and element.text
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
