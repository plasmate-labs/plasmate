from unittest.mock import Mock

from plasmate import Som

from langchain_plasmate import PlasmateSOMLoader, som_to_document


def test_loader_forwards_selector() -> None:
    client = Mock()
    client.fetch_page.return_value = {
        "title": "Fixture",
        "url": "fixture",
        "regions": [],
        "meta": {
            "html_bytes": 0,
            "som_bytes": 0,
            "element_count": 0,
            "interactive_count": 0,
        },
    }
    loader = PlasmateSOMLoader(["fixture"], client=client, selector="main")

    documents = loader.load()

    assert len(documents) == 1
    client.fetch_page.assert_called_once_with("fixture", selector="main")


def test_loader_fetches_single_url_string_once() -> None:
    url = "https://docs.plasmate.app/integration-langchain"
    client = Mock()
    client.fetch_page.return_value = {"regions": []}

    documents = PlasmateSOMLoader(url, client=client).load()

    client.fetch_page.assert_called_once_with(url)
    assert [doc.metadata["url"] for doc in documents] == [url]


def test_compiled_document_matches_url_loader() -> None:
    som = {
        "som_version": "1.0",
        "lang": "en",
        "url": "https://example.org/catalog",
        "title": "Catalog",
        "regions": [
            {
                "id": "main",
                "role": "main",
                "elements": [{"id": "item", "role": "paragraph", "text": "Desk lamp"}],
            }
        ],
        "meta": {"html_bytes": 72, "som_bytes": 300, "element_count": 1, "interactive_count": 0},
        "structured_data": {"meta": {"description": "Lighting"}},
    }
    client = Mock()
    client.fetch_page.return_value = som

    doc = som_to_document(som)

    assert som_to_document(Som.model_validate(som)) == doc
    assert doc == PlasmateSOMLoader(som["url"], client=client).load()[0]
    assert "Desk lamp" in doc.page_content
    assert doc.metadata["description"] == "Lighting"
    assert doc.metadata["element_count"] == 1
    assert doc.metadata["url"] == som["url"]


def test_document_keeps_rows_beyond_tool_preview() -> None:
    from langchain_plasmate.som_output import som_to_text

    table = {
        "role": "table",
        "attrs": {
            "headers": ["Product"],
            "rows": [["Chair"], ["Book"], ["Desk"], ["Desk lamp"]],
        },
    }
    som = {"regions": [{"role": "main", "elements": [table]}]}

    assert "Desk lamp" in som_to_document(som).page_content
    assert "Desk lamp" not in som_to_text(som)


def test_document_keeps_options_beyond_tool_preview() -> None:
    from langchain_plasmate.som_output import som_to_text

    products = ["Chair", "Desk", "Fan", "Book", "Vase", "Desk lamp"]
    select = {
        "role": "select",
        "label": "Product",
        "actions": ["select"],
        "attrs": {"options": [{"text": product} for product in products]},
    }
    som = {"regions": [{"role": "main", "elements": [select]}]}

    assert "[Chair, Desk, Fan, Book, Vase, Desk lamp]" in som_to_document(som).page_content
    assert "[Chair, Desk, Fan, Book, Vase] (+1 more)" in som_to_text(som)


def test_document_keeps_list_items_beyond_tool_preview() -> None:
    from langchain_plasmate.som_output import som_to_text

    items = [{"text": f"Product {n}"} for n in range(1, 7)]
    listing = {"role": "list", "attrs": {"ordered": True, "items": items}}
    som = {"regions": [{"role": "main", "elements": [listing]}]}

    content = som_to_document(som).page_content
    assert "6. Product 6" in content
    assert "more items" not in content
    preview = som_to_text(som)
    assert "Product 6" not in preview
    assert "[1 more items]" in preview


def test_native_list_summary_keeps_omitted_count() -> None:
    from langchain_plasmate.som_output import som_to_text

    items = [{"text": str(n)} for n in range(5)] + [{"text": "[2 more items]"}]
    listing = {"role": "list", "attrs": {"ordered": True, "items": items}}
    som = {"regions": [{"role": "main", "elements": [listing]}]}

    for content in (som_to_document(som).page_content, som_to_text(som)):
        assert "[2 more items]" in content
        assert "6. " not in content
