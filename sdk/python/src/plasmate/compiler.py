"""Offline HTML compilation with the native Plasmate engine."""

import os
import subprocess
from typing import Optional, Union

from .types import Som


def compile_html(
    html: str,
    *,
    url: str = "https://localhost",
    binary: str = "plasmate",
    timeout: float = 30,
) -> Som:
    """Compile HTML from memory. The URL seeds stable IDs and is never fetched.

    Raises subprocess.CalledProcessError on engine failure (see stderr) or
    subprocess.TimeoutExpired if compilation exceeds the timeout in seconds.
    """
    return _compile([binary, "compile", "--url", url], timeout, html.encode("utf-8"))


def compile_file(
    path: Union[str, os.PathLike[str]],
    *,
    url: str = "https://localhost",
    binary: str = "plasmate",
    timeout: float = 30,
) -> Som:
    """Compile a saved UTF-8 HTML file offline with the native engine.

    Pass the original page URL for stable IDs. File errors raise
    subprocess.CalledProcessError with the engine diagnostic in stderr.
    """
    return _compile([binary, "compile", "--url", url, f"--file={os.fspath(path)}"], timeout)


def _compile(command: list[str], timeout: float, data: Optional[bytes] = None) -> Som:
    result = subprocess.run(
        command,
        input=data,
        capture_output=True,
        check=True,
        timeout=timeout,
    )
    return Som.model_validate_json(result.stdout)
