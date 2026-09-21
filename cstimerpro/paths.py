"""Percorsi dei dati locali."""

from __future__ import annotations

import os
import sys


def data_dir() -> str:
    """Cartella dei dati: %APPDATA%\\CsTimerPro su Windows."""
    if sys.platform == "win32":
        base = os.environ.get("APPDATA") or os.path.expanduser("~")
    elif sys.platform == "darwin":
        base = os.path.expanduser("~/Library/Application Support")
    else:
        base = os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share")
    path = os.path.join(base, "CsTimerPro")
    os.makedirs(path, exist_ok=True)
    return path


def data_file() -> str:
    return os.path.join(data_dir(), "sessions.json")


def settings_file() -> str:
    return os.path.join(data_dir(), "settings.json")


def scramble_file() -> str:
    return os.path.join(data_dir(), "scrambles.json")


def cache_dir() -> str:
    path = os.path.join(data_dir(), "tables")
    os.makedirs(path, exist_ok=True)
    return path
