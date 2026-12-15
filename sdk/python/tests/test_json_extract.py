"""Tests for _extract_last_json hardened parser."""

import pytest

from plasmate.client import _extract_last_json, _parse_structured_tool_text


class TestExtractLastJson:
    """Ensure the three-phase parser handles real-world malformed output."""

    def test_clean_object(self):
        assert _extract_last_json('{"title": "Example"}') == {"title": "Example"}

    def test_clean_array(self):
        assert _extract_last_json('[1, 2, 3]') == [1, 2, 3]

    @pytest.mark.parametrize("payload, expected", [("true", True), ('"ok"', "ok"), ("42", 42)])
    def test_clean_scalar(self, payload, expected):
        assert _extract_last_json(payload) == expected

    def test_whitespace_padding(self):
        assert _extract_last_json('  \n{"a": 1}\n  ') == {"a": 1}

    def test_utf8_bom_prefix(self):
        assert _extract_last_json('\ufeff{"a": 1}') == {"a": 1}

    def test_utf8_bom_after_progress_line(self):
        text = 'Fetching fixture...\n\ufeff{"a": 1}'
        assert _extract_last_json(text) == {"a": 1}

    @pytest.mark.parametrize("payload, expected", [("true", True), ('"ok"', "ok")])
    def test_whitespace_before_bom_after_progress_line(self, payload, expected):
        text = f"Fetching fixture...\n  \ufeff{payload}"
        assert _extract_last_json(text) == expected

    def test_progress_line_before_json(self):
        """Plasmate may emit a status line before the JSON payload."""
        text = 'Fetching https://example.com...\n{"title": "Example", "url": "https://example.com"}'
        result = _extract_last_json(text)
        assert result == {"title": "Example", "url": "https://example.com"}

    def test_multiple_progress_lines(self):
        text = "Starting...\nConnecting...\nRendering JS...\n{\"ok\": true}"
        assert _extract_last_json(text) == {"ok": True}

    def test_json_embedded_in_log_line(self):
        """JSON embedded within a log message (no clean line break)."""
        text = 'INFO: result = {"status": "done", "count": 42} [finished]'
        result = _extract_last_json(text)
        assert result == {"status": "done", "count": 42}

    def test_array_embedded_in_log_line(self):
        """Array payloads embedded in tracing output are valid JSON too."""
        text = 'INFO: links = ["https://example.test/a", "https://example.test/b"]'
        assert _extract_last_json(text) == [
            "https://example.test/a",
            "https://example.test/b",
        ]

    def test_multiple_json_objects_returns_last(self):
        """When multiple JSON objects exist, return the last complete one."""
        text = '{"partial": true}\n{"final": true}'
        result = _extract_last_json(text)
        assert result == {"final": True}

    def test_nested_braces_in_strings(self):
        """Braces inside JSON string values must not confuse the parser."""
        text = '{"code": "if (x) { y }", "valid": true}'
        result = _extract_last_json(text)
        assert result == {"code": "if (x) { y }", "valid": True}

    def test_embedded_nested_object_returns_enclosing_payload(self):
        """A wrapped response must not be reduced to its last nested object."""
        text = 'INFO: result = {"meta": {"count": 42}, "ok": true} [finished]'
        assert _extract_last_json(text) == {"meta": {"count": 42}, "ok": True}

    def test_empty_string(self):
        assert _extract_last_json("") is None

    def test_none_input(self):
        # Defensive: should not crash even if None somehow gets through
        assert _extract_last_json(None) is None  # type: ignore[arg-type]

    def test_no_json_at_all(self):
        assert _extract_last_json("just some plain text") is None

    def test_truncated_json(self):
        """Incomplete JSON should return None, not crash."""
        assert _extract_last_json('{"title": "Example", "url":') is None

    def test_deeply_nested(self):
        text = '{"meta": {"stats": {"html_bytes": 1000, "som_bytes": 50}}}'
        result = _extract_last_json(text)
        assert result["meta"]["stats"]["html_bytes"] == 1000

    def test_trailing_garbage(self):
        """JSON followed by non-JSON text."""
        text = '{"ok": true}\nDone in 0.3s'
        result = _extract_last_json(text)
        assert result == {"ok": True}


class TestParseStructuredToolText:
    def test_empty_text_is_none(self):
        assert _parse_structured_tool_text("") is None

    def test_json_null_is_none(self):
        assert _parse_structured_tool_text("null") is None

    def test_valid_object(self):
        assert _parse_structured_tool_text('{"ok": true}') == {"ok": True}

    def test_unparseable_text_raises(self):
        with pytest.raises(RuntimeError, match="Tool returned unparseable output"):
            _parse_structured_tool_text("Fetching fixture...\nnot-json")
