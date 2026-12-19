from unittest.mock import Mock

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
        "url": "https://example.org/catalog",
        "title": "Catalog",
        "regions": [
            {"role": "main", "elements": [{"role": "paragraph", "text": "Desk lamp"}]}
        ],
        "meta": {"element_count": 1},
        "structured_data": {"meta": {"description": "Lighting"}},
    }
    client = Mock()
    client.fetch_page.return_value = som

    doc = som_to_document(som)

    assert doc == PlasmateSOMLoader(som["url"], client=client).load()[0]
    assert "Desk lamp" in doc.page_content
    assert doc.metadata["description"] == "Lighting"
    assert doc.metadata["element_count"] == 1
    assert doc.metadata["url"] == som["url"]
