# LlamaIndex Integration

Search saved HTML by keyword with Plasmate and LlamaIndex. In this example
both pages mention returns in the navigation. Only the returns policy should
match. Plasmate separates the main content from the menu before LlamaIndex
indexes it.

## Installation

[Install the native engine](install) first. In a new directory on macOS or
Linux with Python 3.12, run

```sh
plasmate --version
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install llama-index-core==0.14.26
```

## Retrieve a policy locally

Run this in the same shell. The compiler reads HTML from stdin. The simple
keyword index and retriever work without embeddings or a model API key.

```sh
python - <<'PYTHON'
import json
import subprocess

from llama_index.core import Document, Settings, SimpleKeywordTableIndex

pages = {
    "policy-a.html": "<nav>Returns</nav><main><p>Shipping is free.</p></main>",
    "policy-b.html": "<nav>Returns</nav><main><p>Returns within 30 days.</p></main>",
}
documents = []
for source, html in pages.items():
    snapshot = subprocess.check_output(
        ["plasmate", "compile"], input=html, text=True
    )
    text = "\n".join(
        element["text"]
        for region in json.loads(snapshot)["regions"]
        if region["role"] == "main"
        for element in region.get("elements", [])
        if element.get("text")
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
