"""Locate the native engine for offline compilation and MCP clients."""

import os
import shutil
from pathlib import Path
from typing import Optional

_SYSTEM_BIN = Path("/usr/local/bin")


def resolve_binary(binary: Optional[str]) -> str:
    if binary is not None:
        return binary
    if os.name != "posix":
        return "plasmate"

    install_dir = os.environ.get("PLASMATE_INSTALL_DIR")
    if install_dir and os.path.isabs(install_dir):
        installed = Path(install_dir) / "plasmate"
        if installed.is_file() and os.access(installed, os.X_OK):
            return str(installed)

    if shutil.which("plasmate"):
        return "plasmate"
    cargo_home = os.environ.get("CARGO_HOME")
    home = os.environ.get("HOME")
    if home is None:
        home = os.path.expanduser("~")
    if home and os.path.isabs(home):
        local = Path(home) / ".local" / "bin" / "plasmate"
        if local.is_file() and os.access(local, os.X_OK):
            return str(local)
        if not cargo_home:
            cargo_home = os.path.join(home, ".cargo")

    for root in (os.environ.get("CARGO_INSTALL_ROOT"), cargo_home):
        if not root or not os.path.isabs(root):
            continue
        cargo = Path(root) / "bin" / "plasmate"
        if cargo.is_file() and os.access(cargo, os.X_OK):
            return str(cargo)

    system = _SYSTEM_BIN / "plasmate"
    if system.is_file() and os.access(system, os.X_OK):
        return str(system)
    return "plasmate"
