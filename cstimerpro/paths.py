"""Percorsi dei dati locali."""

from __future__ import annotations

import os
import shutil
import sys

DATA_FOLDER = "LookAhead"
OLD_DATA_FOLDER = "CsTimerPro"        # nome di prima: i dati si copiano da lì al primo avvio


def _base() -> str:
    if sys.platform == "win32":
        return os.environ.get("APPDATA") or os.path.expanduser("~")
    if sys.platform == "darwin":
        return os.path.expanduser("~/Library/Application Support")
    return os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share")


def _repoint(path: str, old: str):
    """Immagine profilo e di sfondo copiate nella cartella nuova: anche i percorsi salvati
    nelle impostazioni e nel profilo puntano lì."""
    import json
    for name in ("settings.json", "personal.json"):
        file = os.path.join(path, name)
        if not os.path.isfile(file):
            continue
        with open(file, encoding="utf-8") as f:
            text = f.read()
        new_text = text
        for a, b in ((json.dumps(old)[1:-1], json.dumps(path)[1:-1]), (old.replace("\\", "/"), path.replace("\\", "/"))):
            new_text = new_text.replace(a, b)
        if new_text != text:
            with open(file, "w", encoding="utf-8") as f:
                f.write(new_text)


def data_dir() -> str:
    """Cartella dei dati: %APPDATA%\\LookAhead su Windows. Se non c'è ancora ma c'è quella
    del vecchio nome (CsTimerPro), se ne fa una copia: la vecchia resta come riserva."""
    base = _base()
    path = os.path.join(base, DATA_FOLDER)
    if not os.path.isdir(path):
        old = os.path.join(base, OLD_DATA_FOLDER)
        if os.path.isdir(old):
            try:
                shutil.copytree(old, path)
                _repoint(path, old)
            except OSError:
                shutil.rmtree(path, ignore_errors=True)     # copia a metà: si riparte vuoti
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
