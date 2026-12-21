"""Offline HTML compilation with the native Plasmate engine."""

import os
import subprocess
from typing import Optional, Union

from ._engine import resolve_binary
from .types import Som


def compile_html(
    html: str,
    *,
    url: str = "https://localhost",
    binary: Optional[str] = None,
    timeout: float = 30,
) -> Som:
    """Compile HTML from memory. The URL seeds stable IDs and is never fetched.

    Raises subprocess.CalledProcessError on engine failure (see stderr) or
    subprocess.TimeoutExpired if compilation exceeds the timeout in seconds.
    """
    command = [resolve_binary(binary), "compile", "--url", url]
    output = _run_compile(command, timeout, html.encode("utf-8"))
    return Som.model_validate_json(output)


def compile_html_markdown(
    html: str,
    *,
    url: str = "https://localhost",
    binary: Optional[str] = None,
    timeout: float = 30,
) -> str:
    """Convert HTML from memory to Markdown offline using the native engine."""
    command = [resolve_binary(binary), "compile", "--url", url, "--format", "markdown"]
    return _run_compile(command, timeout, html.encode("utf-8")).decode("utf-8")


def compile_file(
    path: Union[str, os.PathLike[str]],
    *,
    url: str = "https://localhost",
    binary: Optional[str] = None,
    timeout: float = 30,
) -> Som:
    """Compile a saved UTF-8 HTML file offline with the native engine.

    Pass the original page URL for stable IDs. File errors raise
    subprocess.CalledProcessError with the engine diagnostic in stderr.
    """
    return Som.model_validate_json(_run_compile(_file_command(binary, url, path), timeout))


def compile_file_markdown(
    path: Union[str, os.PathLike[str]],
    *,
    url: str = "https://localhost",
    binary: Optional[str] = None,
    timeout: float = 30,
) -> str:
    """Convert a saved UTF-8 HTML file to Markdown offline using the native engine."""
    command = _file_command(binary, url, path) + ["--format", "markdown"]
    return _run_compile(command, timeout).decode("utf-8")


def _file_command(binary: Optional[str], url: str, path: Union[str, os.PathLike[str]]) -> list[str]:
    return [resolve_binary(binary), "compile", "--url", url, f"--file={os.fspath(path)}"]


def _run_compile(command: list[str], timeout: float, data: Optional[bytes] = None) -> bytes:
    result = subprocess.run(
        command,
        input=data,
        capture_output=True,
        check=True,
        timeout=timeout,
    )
    return result.stdout
