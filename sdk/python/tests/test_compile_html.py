import shutil
import subprocess
from unittest.mock import patch

import pytest

from plasmate import Som, compile_html, find_by_role


@pytest.mark.skipif(shutil.which("plasmate") is None, reason="requires native engine")
def test_compile_local_html():
    url = "https://library.invalid/catalog"
    som = compile_html('<main><a href="/books">Bücher</a></main>', url=url)

    assert isinstance(som, Som)
    assert som.url == url
    link = find_by_role(som, "main")[0].elements[0]
    assert link.text == "Bücher"
    assert link.attrs.href == "/books"


def test_compile_preserves_engine_error():
    error = subprocess.CalledProcessError(1, "plasmate", stderr=b"compile failed")
    with patch("plasmate.compiler.subprocess.run", side_effect=error) as run:
        with pytest.raises(subprocess.CalledProcessError) as caught:
            compile_html("Bücher", binary="/custom path/plasmate", timeout=5)
    assert caught.value.stderr == b"compile failed"
    run.assert_called_once_with(
        ["/custom path/plasmate", "compile", "--url", "https://localhost"],
        input="Bücher".encode(),
        capture_output=True,
        check=True,
        timeout=5,
    )
