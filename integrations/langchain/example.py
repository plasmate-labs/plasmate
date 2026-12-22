#!/usr/bin/env python3
"""Read the LangChain guide with Plasmate, optionally using a model.

From the repository root with the native engine installed:
    python -m pip install ./sdk/python ./integrations/langchain
    python integrations/langchain/example.py
    python integrations/langchain/example.py --html page.html --url https://example.org/catalog

For the optional agent, configure OPENAI_API_KEY and run:
    python -m pip install "langchain>=1,<2" langchain-openai
    python integrations/langchain/example.py --agent
"""

import argparse
import json
import subprocess

from langchain_plasmate import PlasmateFetchTool, PlasmateSOMLoader, som_to_document
from plasmate import Plasmate

GUIDE = "https://docs.plasmate.app/integration-langchain"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--som", type=argparse.FileType("r", encoding="utf-8"), metavar="FILE",
        help="Read compiled SOM JSON offline from a file or - for stdin",
    )
    mode.add_argument(
        "--html", type=argparse.FileType("r", encoding="utf-8"), metavar="FILE",
        help="Compile saved HTML offline from a file or - for stdin",
    )
    parser.add_argument("--url", help="Source URL for --html (never fetched)")
    mode.add_argument("--agent", action="store_true", help="Use a paid OpenAI model")
    args = parser.parse_args()

    if args.url is not None and args.html is None:
        parser.error("--url requires --html")

    som = None
    if args.html is not None:
        from plasmate import compile_html

        try:
            page = compile_html(args.html.read(), url=args.url or "https://localhost")
        except (OSError, ValueError, subprocess.SubprocessError) as exc:
            parser.error(f"Cannot compile HTML: {exc}")
        som = page.model_dump(mode="json", exclude_none=True)
    elif args.som is not None:
        try:
            som = json.load(args.som)
        except (ValueError, OSError) as exc:
            parser.error(f"Cannot read SOM JSON: {exc}")
        if not isinstance(som, dict) or not isinstance(som.get("regions"), list):
            parser.error("Expected SOM JSON from plasmate compile")

    if som is not None:
        doc = som_to_document(som)
        print(doc.metadata["url"])
        print(doc.page_content)
        return

    with Plasmate() as client:
        fetch = PlasmateFetchTool(client=client)
        if args.agent:
            from langchain.agents import create_agent
            from langchain_openai import ChatOpenAI

            agent = create_agent(ChatOpenAI(model="gpt-4o"), tools=[fetch])
            result = agent.invoke({
                "messages": [{
                    "role": "user",
                    "content": f"Fetch {GUIDE} and summarize the installation steps.",
                }]
            })
            print(result["messages"][-1].content)
            return

        print(fetch.invoke(GUIDE)[:500])

        doc = PlasmateSOMLoader([GUIDE], client=client).load()[0]
        print(f"Document: {doc.metadata['title']}")
        print(f"HTML: {doc.metadata['html_bytes']:,} bytes")
        print(f"SOM: {doc.metadata['som_bytes']:,} bytes")
        print(f"Interactive elements: {doc.metadata['interactive_count']}")


if __name__ == "__main__":
    main()
