"""Offline HTML compilation with the native Plasmate engine."""

import subprocess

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
    result = subprocess.run(
        [binary, "compile", "--url", url],
        input=html.encode("utf-8"),
        capture_output=True,
        check=True,
        timeout=timeout,
    )
    return Som.model_validate_json(result.stdout)
