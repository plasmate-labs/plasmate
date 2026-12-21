"""Parse and validate SOM JSON."""

from __future__ import annotations

import json
from typing import Any, Optional, Union

from pydantic import ValidationError

from .types import Som


def parse_som(input: Union[str, bytes, dict]) -> Som:
    """Parse JSON text, bytes, or a dict into a validated Som object.

    Args:
        input: JSON text, encoded JSON bytes, or a dictionary conforming to the SOM schema.

    Returns:
        A validated Som instance.

    Raises:
        ValueError: If the input is not valid JSON.
        ValidationError: If the input does not conform to the SOM schema.
    """
    if isinstance(input, (str, bytes)):
        try:
            data = json.loads(input)
        except json.JSONDecodeError as e:
            raise ValueError(f"Invalid JSON: {e}") from e
    elif isinstance(input, dict):
        data = input
    else:
        raise TypeError(f"Expected str, bytes, or dict, got {type(input).__name__}")

    return Som.model_validate(data)


def is_valid_som(input: Any) -> bool:
    """Check if input conforms to the SOM schema.

    Args:
        input: A JSON string, dict, or any other value.

    Returns:
        True if the input is valid SOM, False otherwise.
    """
    try:
        parse_som(input)
        return True
    except (ValueError, ValidationError, TypeError):
        return False


def _extract_json_objects(text: str) -> list[Any]:
    """Extract complete JSON objects from mixed Plasmate CLI output."""
    decoder = json.JSONDecoder()
    objects: list[Any] = []
    position = 0
    while position < len(text):
        idx = text.find("{", position)
        if idx == -1:
            break
        try:
            data, end = decoder.raw_decode(text, idx)
        except json.JSONDecodeError:
            position = idx + 1
            continue
        objects.append(data)
        position = end
    return objects


def _unwrap_fetch_page(data: dict) -> Any:
    """Read the text block shared by legacy and modern MCP fetch_page results."""
    result = data.get("result") if data.get("jsonrpc") == "2.0" else data
    if not isinstance(result, dict) or result.get("isError"):
        return data
    content = result.get("content")
    if not isinstance(content, list) or len(content) != 1:
        return data
    block = content[0]
    if not isinstance(block, dict) or block.get("type") != "text":
        return data
    try:
        return json.loads(block.get("text"))
    except (TypeError, json.JSONDecodeError):
        return data


def from_plasmate(json_output: Union[str, bytes]) -> Som:
    """Parse CLI output or a saved MCP fetch_page result or response into a Som.

    Plasmate CLI outputs JSON that may be the SOM directly or wrapped
    in a container object with a ``som`` key. It may also include progress
    lines before or after the JSON payload.

    Args:
        json_output: Plasmate output as text or UTF-8 bytes.

    Returns:
        A validated Som instance.

    Raises:
        ValueError: If the output cannot be parsed.
    """
    if isinstance(json_output, bytes):
        json_output = json_output.decode("utf-8")
    objects = _extract_json_objects(json_output)
    if not objects:
        raise ValueError("No JSON object found in Plasmate output")

    last_error: Optional[ValidationError] = None
    result: Optional[Som] = None
    for data in objects:
        if isinstance(data, dict) and "som_version" not in data:
            data = data["som"] if "som" in data else _unwrap_fetch_page(data)

        try:
            result = Som.model_validate(data)
        except ValidationError as exc:
            last_error = exc

    if result is not None:
        return result
    assert last_error is not None
    raise last_error
