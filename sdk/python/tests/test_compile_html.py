import os
import shutil
import subprocess
from unittest.mock import patch

import pytest

from plasmate import Som, compile_file, compile_html, find_by_role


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


@pytest.mark.skipif(shutil.which("plasmate") is None, reason="requires native engine")
def test_compile_saved_page(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    page = tmp_path / "-saved catalog.html"
    html = '<main><a href="/books">Bücher</a></main>'
    page.write_text(html, encoding="utf-8")
    url = "https://library.invalid/catalog"
    saved = compile_file(page.relative_to(tmp_path), url=url)
    assert saved.url == url
    assert saved.regions == compile_html(html, url=url).regions

    page.unlink()
    with pytest.raises(subprocess.CalledProcessError) as caught:
        compile_file(page.name)
    assert caught.value.stderr


@pytest.mark.skipif(shutil.which("plasmate") is None, reason="requires native engine")
def test_compile_saved_markdown(tmp_path):
    from plasmate import compile_file_markdown

    page = tmp_path / "saved catalog.html"
    page.write_text(
        '<main><h1>Library</h1><a href="/books">Bücher</a></main>',
        encoding="utf-8",
    )
    markdown = compile_file_markdown(page)
    assert "## Library" in markdown
    assert "[Bücher](/books)" in markdown


@pytest.mark.skipif(shutil.which("plasmate") is None, reason="requires native engine")
def test_compile_html_markdown(tmp_path):
    from plasmate import compile_file_markdown, compile_html_markdown

    html = '<main><h1>Library</h1><a href="/books">Bücher</a></main>'
    page = tmp_path / "catalog.html"
    page.write_text(html, encoding="utf-8")
    url = "https://library.invalid/catalog"
    markdown = compile_html_markdown(html, url=url)
    assert "[Bücher](/books)" in markdown
    assert markdown == compile_file_markdown(page, url=url)


@pytest.mark.skipif(shutil.which("plasmate") is None, reason="requires native engine")
@pytest.mark.skipif(os.name != "posix", reason="POSIX installer")
def test_first_compile_after_home_install(tmp_path, monkeypatch):
    local = tmp_path / ".local" / "bin"
    local.mkdir(parents=True)
    (local / "plasmate").symlink_to(shutil.which("plasmate"))
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path / "empty"))
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)

    som = compile_html('<main><a href="/books">Books</a></main>')
    assert find_by_role(som, "main")[0].elements[0].text == "Books"


@pytest.mark.skipif(os.name != "posix", reason="POSIX installer")
def test_engine_precedence(tmp_path, monkeypatch):
    from plasmate import AsyncPlasmate, Plasmate
    from plasmate._engine import resolve_binary

    for directory in ("custom dir", "bin", ".local/bin"):
        engine = tmp_path / directory / "plasmate"
        engine.parent.mkdir(parents=True)
        engine.touch(mode=0o755)
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path / "bin"))
    monkeypatch.setenv("PLASMATE_INSTALL_DIR", "relative")
    assert resolve_binary(None) == "plasmate"

    custom = tmp_path / "custom dir"
    monkeypatch.setenv("PLASMATE_INSTALL_DIR", str(custom))
    for client in (Plasmate, AsyncPlasmate):
        assert client()._binary == str(custom / "plasmate")
        assert client(binary="other")._binary == "other"


@pytest.mark.skipif(
    os.name != "posix" or not shutil.which("plasmate"), reason="requires POSIX engine"
)
@pytest.mark.parametrize("cargo_dir", [".cargo", "custom cargo", "install root"])
def test_first_compile_after_cargo_install(tmp_path, monkeypatch, cargo_dir):
    cargo = tmp_path / cargo_dir
    (cargo / "bin").mkdir(parents=True)
    (cargo / "bin" / "plasmate").symlink_to(shutil.which("plasmate"))
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path / "empty"))
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)
    monkeypatch.delenv("CARGO_HOME", raising=False)
    monkeypatch.delenv("CARGO_INSTALL_ROOT", raising=False)
    monkeypatch.setattr("plasmate._engine._SYSTEM_BIN", tmp_path / "system")
    if cargo_dir == "install root":
        monkeypatch.setenv("CARGO_INSTALL_ROOT", str(cargo))
    elif cargo_dir != ".cargo":
        monkeypatch.setenv("CARGO_HOME", str(cargo))

    som = compile_html('<main><a href="/books">Books</a></main>')
    assert find_by_role(som, "main")[0].elements[0].text == "Books"


@pytest.mark.skipif(os.name != "posix", reason="POSIX engine lookup")
def test_cargo_lookup_respects_install_order(tmp_path, monkeypatch):
    from plasmate._engine import resolve_binary

    system_bin = tmp_path / "system"
    monkeypatch.setattr("plasmate._engine._SYSTEM_BIN", system_bin)
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path / "empty"))
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)
    monkeypatch.setenv("CARGO_INSTALL_ROOT", ".cargo")
    monkeypatch.setenv("CARGO_HOME", ".cargo")
    cargo = tmp_path / ".cargo/bin/plasmate"
    cargo.parent.mkdir(parents=True)
    cargo.touch(mode=0o755)
    assert resolve_binary(None) == "plasmate"

    system_bin.mkdir()
    system = system_bin / "plasmate"
    system.touch(mode=0o644)
    assert resolve_binary(None) == "plasmate"
    system.chmod(0o755)
    assert resolve_binary(None) == str(system)

    monkeypatch.delenv("CARGO_HOME")
    assert resolve_binary(None) == str(cargo)
    root = tmp_path / "install root"
    installed = root / "bin/plasmate"
    installed.parent.mkdir(parents=True)
    installed.touch(mode=0o644)
    monkeypatch.setenv("CARGO_INSTALL_ROOT", str(root))
    assert resolve_binary(None) == str(cargo)
    installed.chmod(0o755)
    assert resolve_binary(None) == str(installed)

    local = tmp_path / ".local/bin/plasmate"
    local.parent.mkdir(parents=True)
    local.touch(mode=0o755)
    assert resolve_binary(None) == str(local)


@pytest.mark.skipif(
    os.name != "posix" or not shutil.which("plasmate"), reason="requires POSIX engine"
)
def test_first_compile_after_system_install(tmp_path, monkeypatch):
    system_bin = tmp_path / "usr/local/bin"
    system_bin.mkdir(parents=True)
    (system_bin / "plasmate").symlink_to(shutil.which("plasmate"))
    monkeypatch.setattr("plasmate._engine._SYSTEM_BIN", system_bin)
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path / "empty"))
    monkeypatch.delenv("PLASMATE_INSTALL_DIR", raising=False)
    monkeypatch.delenv("CARGO_HOME", raising=False)
    monkeypatch.delenv("CARGO_INSTALL_ROOT", raising=False)

    som = compile_html('<main><a href="/books">Books</a></main>')
    assert find_by_role(som, "main")[0].elements[0].text == "Books"


@pytest.mark.skipif(
    os.name != "posix" or not shutil.which("plasmate"), reason="requires POSIX engine"
)
def test_first_compile_without_home_env(tmp_path, monkeypatch):
    import pwd
    from types import SimpleNamespace

    engine = tmp_path / ".local/bin/plasmate"
    engine.parent.mkdir(parents=True)
    engine.symlink_to(shutil.which("plasmate"))
    for name in ("HOME", "PLASMATE_INSTALL_DIR", "CARGO_HOME", "CARGO_INSTALL_ROOT"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("PATH", str(tmp_path / "empty"))
    monkeypatch.setattr("plasmate._engine._SYSTEM_BIN", tmp_path / "system")
    monkeypatch.setattr(pwd, "getpwuid", lambda uid: SimpleNamespace(pw_dir=str(tmp_path)))

    som = compile_html('<main><a href="/books">Books</a></main>')
    assert find_by_role(som, "main")[0].elements[0].text == "Books"
