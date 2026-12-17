"""Generate Browser Use context from the bundled store without a network request."""

from pathlib import Path

from plasmate_browser_use import PlasmateExtractor


if __name__ == "__main__":
    fixture = Path(__file__).resolve().parents[3] / "tests/fixtures/ecommerce.html"
    context = PlasmateExtractor().get_page_context_from_html(
        fixture.read_text(encoding="utf-8"),
        url="https://store.example/products",
        selector="main",
    )
    print(context)
