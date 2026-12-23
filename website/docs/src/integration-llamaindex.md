# LlamaIndex Integration

Search saved HTML by keyword with Plasmate and LlamaIndex. In this example
both pages mention returns in the navigation. Only the returns policy should
match. Plasmate separates the main content from the menu before LlamaIndex
indexes it.

## Installation

[Install the native engine](install) first. In a new directory on macOS or
Linux with Git and Python 3.12, install LlamaIndex and the pinned Python SDK.
If Plasmate is missing from PATH, the SDK also checks `$HOME/.local/bin`
and Cargo’s default directory, `$HOME/.cargo/bin`.

```sh
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install llama-index-core==0.14.26 \
  'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

## Retrieve a policy locally

Run this in the same shell. The SDK compiles both pages locally. The simple
keyword index and retriever work without embeddings or a model API key.

```sh
python - <<'PYTHON'
from llama_index.core import Document, Settings, SimpleKeywordTableIndex
from plasmate import compile_html, find_by_role

pages = {
    "policy-a.html": "<nav>Returns</nav><main><p>Shipping is free.</p></main>",
    "policy-b.html": "<nav>Returns</nav><main><p>Returns within 30 days.</p></main>",
}
documents = []
for source, html in pages.items():
    som = compile_html(html)
    text = "\n".join(
        element.text
        for region in find_by_role(som, "main")
        for element in region.elements
        if element.text
    )
    if text:
        documents.append(Document(text=text, metadata={"source": source}))

Settings.llm = None
index = SimpleKeywordTableIndex.from_documents(documents)
retriever = index.as_retriever(retriever_mode="simple")
for hit in retriever.retrieve("returns"):
    print(hit.metadata["source"], hit.text)
PYTHON
```

After the model-disabled notice, expect one result

```text
policy-b.html Returns within 30 days.
```

Change the query to `shipping` to retrieve the other policy. To index your
own files, replace the sample strings with their HTML. This example skips
pages without text directly inside a main region.

## From saved HTML to web pages

For live URLs, use the [Python SDK](sdk-python) and pass
`client.extract_text(url)` to `Document(text=..., metadata={"source": url})`.
That indexes page text including navigation. To keep the main-region check,
use the regions from `client.fetch_page(url)` instead.
