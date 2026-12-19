"""Generate Browser Use context from saved HTML without a network request."""

import argparse
import sys
from pathlib import Path

from plasmate_browser_use import PlasmateExtractor


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "html", nargs="?", type=Path,
        help="UTF-8 HTML file or - for standard input (default: bundled store)",
    )
    parser.add_argument("--url", help="Original page URL for stable element IDs")
    args = parser.parse_args()

    path = args.html or Path(__file__).resolve().parents[3] / "tests/fixtures/ecommerce.html"
    try:
        if path == Path("-"):
            html = sys.stdin.buffer.read().decode("utf-8")
            if not html.strip():
                parser.error("Expected HTML on standard input")
        else:
            html = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        parser.error(f"Cannot read {path} as UTF-8 HTML: {error}")

    context = PlasmateExtractor().get_page_context_from_html(
        html,
        url=args.url or ("https://localhost" if args.html else "https://store.example/products"),
        selector="main" if args.html is None else None,
    )
    print(context)


if __name__ == "__main__":
    main()
