# Scrapy Integration

Export a page title and its structured regions to a JSON Lines file with
Scrapy and the [Python SDK](sdk-python). Plasmate fetches the page once.
Scrapy handles the resulting item and file export.

## Installation

[Install the native engine](install) first. In a Python virtual environment, run

```bash
plasmate --version
python -m pip install plasmate scrapy==2.20.0
```

## Quick Start

Save this as `example_spider.py`. The asynchronous
`start()` method can yield items directly. Leave out `start_urls`
so Scrapy does not download a second copy of the page.

```python
import scrapy
from plasmate import AsyncPlasmate


class ExampleSpider(scrapy.Spider):
    name = "example"

    async def start(self):
        async with AsyncPlasmate() as client:
            som = await client.fetch_page("https://example.com")
        yield {
            "url": som["url"],
            "title": som["title"],
            "regions": som["regions"],
        }
```

Run the spider in the same environment and print the first exported title.

```bash
python -m scrapy runspider example_spider.py -O example.jl
python -c 'import json; print(json.loads(open("example.jl").readline())["title"])'
```

Look for `Example Domain`. The `regions` array in `example.jl` contains the
page paragraph. Use a fresh output filename if you want to keep a previous
run because `-O` overwrites the file.

## Fetch vs middleware

This example calls the SDK directly. Plasmate does not ship Scrapy downloader
middleware, so Scrapy request settings such as retries do not apply to the
SDK fetch.

## Links

- [Scrapy Docs](https://docs.scrapy.org)
- [Plasmate Python SDK](sdk-python)
