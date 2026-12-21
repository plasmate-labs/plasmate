# Scrapy Integration

Export a page title and its structured regions to a JSON Lines file with
Scrapy. Start with local HTML, then use the same spider with the
[Python SDK](sdk-python) to fetch a live page.

## Installation

[Install the native engine](install) first. In an empty directory on macOS
or Linux, use Git and Python 3.11 or later to set up a fresh virtual environment.

The command uses the same SDK revision as the [offline Python quick start](sdk-python#query-local-html),
so you can run `compile_html()` in this environment. The PyPI
release of plasmate 0.4.1 can mistake the MCP initialization reply for the
page and leave the feed empty. Both builds report the same version, so use
a new environment even if you already have the SDK.

```bash
plasmate --version
python3 -m venv .venv
. .venv/bin/activate
python -m pip install scrapy==2.20.0 \
  'plasmate @ git+https://github.com/plasmate-labs/plasmate.git@8e389eb210aef7fb4ef75788b0475403023a0216#subdirectory=sdk/python'
```

## Quick Start

Save this as `example_spider.py`. The asynchronous
`start()` method can yield items directly. Leave out `start_urls`
so Scrapy does not download a second copy of the page.

```python
import json
from pathlib import Path

import scrapy
from plasmate import AsyncPlasmate


class ExampleSpider(scrapy.Spider):
    name = "example"
    snapshot = None

    async def start(self):
        if self.snapshot:
            som = json.loads(Path(self.snapshot).read_text(encoding="utf-8"))
        else:
            async with AsyncPlasmate() as client:
                som = await client.fetch_page("https://example.com")
        yield {
            "url": som["url"],
            "title": som["title"],
            "regions": som["regions"],
        }
```

Compile a small catalog page and pass the saved SOM to the spider with
`-a snapshot=shop.json`. This works offline. Use fresh filenames because
`--output` and `-O` overwrite existing files.

```bash
printf '%s' '<title>Bookshop</title><main><a href="/books">Books</a></main>' | plasmate compile --url https://shop.example/catalog --output shop.json
python -m scrapy runspider example_spider.py -a snapshot=shop.json -O shop.jl
python - <<'PY'
import json
from urllib.parse import urljoin

with open("shop.jl", encoding="utf-8") as feed:
    item = json.loads(next(feed))
link = item["regions"][0]["elements"][0]
print(item["title"], link["text"], urljoin(item["url"], link["attrs"]["href"]))
PY
```

Look for `Bookshop Books https://shop.example/books`. The compiler stores
`--url` as the page address without fetching it. Without that option the
address defaults to `https://localhost`, so relative links resolve against
your machine.

For your own saved HTML, replace the first command with
`plasmate compile --file index.html --url https://shop.example/catalog --output shop.json`
and substitute the original page URL. The last command assumes the first
element is a link, as in the sample.

## Fetch a live page

Omit the snapshot argument to let the SDK fetch the page once.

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
