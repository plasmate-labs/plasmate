# Scrapy Integration

Export a page title and its structured regions to a JSON Lines file with
Scrapy. Start with local HTML, then use the same spider with the
[Python SDK](sdk-python) to fetch a live page.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux, use Git and Python 3.11 or later to set up a fresh virtual environment.

The command uses the same SDK revision as the [offline Python quick start](sdk-python#query-local-html),
which finds the engine in `$HOME/.local/bin` or `$HOME/.cargo/bin`
even when neither directory is on `PATH`. The PyPI
release of plasmate 0.4.1 can mistake the MCP initialization reply for the
page and leave the feed empty. Both builds report the same version, so use
a new environment even if you already have the SDK.

```bash
python3 -m venv .venv
. .venv/bin/activate
python -m pip install scrapy==2.20.0 \
  'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@12056bdf8bb66adb1dd03032f0f9c58c35f3aea6#subdirectory=sdk/python'
```

## Quick Start

Save this as `example_spider.py`. The asynchronous
`start()` method can yield items directly. Leave out `start_urls`
so Scrapy does not download a second copy of the page.

```python
import scrapy
from plasmate import AsyncPlasmate, compile_file


class ExampleSpider(scrapy.Spider):
    name = "example"
    html_file = None
    url = "https://example.com"

    async def start(self):
        if self.html_file:
            page = compile_file(self.html_file, url=self.url)
            som = page.model_dump(mode="json", exclude_none=True)
        else:
            async with AsyncPlasmate() as client:
                som = await client.fetch_page(self.url)
        yield {
            "url": som["url"],
            "title": som["title"],
            "regions": som["regions"],
        }
```

Save a small catalog page and let the spider compile it offline. Use fresh
filenames because `>` and `-O` overwrite existing files.

```bash
printf '%s' '<title>Bookshop</title><main><a href="/books">Books</a></main>' > shop.html
python -m scrapy runspider example_spider.py -a html_file=shop.html -a url=https://shop.example/catalog -O shop.jl
python - <<'PY'
import json
from urllib.parse import urljoin

with open("shop.jl", encoding="utf-8") as feed:
    item = json.loads(next(feed))
link = item["regions"][0]["elements"][0]
print(item["title"], link["text"], urljoin(item["url"], link["attrs"]["href"]))
PY
```

Look for `Bookshop Books https://shop.example/books`. The compiler
stores the original page URL without downloading the page. The feed reader
uses that address to resolve relative links.

For your own UTF-8 HTML, set `html_file` to the file path and `url` to the
original address. The last command assumes the first element is a link.

## Fetch a live page

Omit the `html_file` argument to let the SDK fetch the page once.

```bash
python -m scrapy runspider example_spider.py -O example.jl
python -c 'import json; print(json.loads(open("example.jl").readline())["title"])'
```

Look for `Example Domain`. The `regions` array in `example.jl` contains the
page paragraph.

## Fetch vs middleware

This example calls the SDK directly. Plasmate does not ship Scrapy downloader
middleware, so Scrapy request settings such as retries do not apply to the
SDK fetch.

## Links

- [Scrapy Docs](https://docs.scrapy.org)
- [Plasmate Python SDK](sdk-python)
