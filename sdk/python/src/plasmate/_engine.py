"""Locate the native engine for offline compilation and MCP clients."""

import os
import shutil
from pathlib import Path
from typing import Optional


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
    home = os.environ.get("HOME")
    if home and os.path.isabs(home):
        local = Path(home) / ".local" / "bin" / "plasmate"
        if local.is_file() and os.access(local, os.X_OK):
            return str(local)
    return "plasmate"
