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


def _moved(value, old: str, path: str):
    """`value` spostato da `old` a `path` se è un file dentro `old` (con / o con \\);
    altrimenti invariato (anche una cartella vicina come ...\\CsTimerPro2\\)."""
    if not isinstance(value, str):
        return value
    fold = str.lower if sys.platform == "win32" else str      # Windows: maiuscole indifferenti
    for sep in ("\\", "/"):
        a = old.replace("\\", "/").replace("/", sep) + sep
        if fold(value).startswith(fold(a)):
            return path.replace("\\", "/").replace("/", sep) + sep + value[len(a):]
    return value


def _repoint(path: str, old: str):
    """Immagine profilo e di sfondo copiate nella cartella nuova: anche i percorsi salvati
    nel profilo (`avatar`) e nelle impostazioni (`bg_image`) puntano lì."""
    import json
    from .model import atomic_write_json
    for name, key in (("settings.json", "bg_image"), ("personal.json", "avatar")):
        file = os.path.join(path, name)
        try:
            with open(file, encoding="utf-8") as f:
                data = json.load(f)
        except (OSError, ValueError):
            continue
        if not isinstance(data, dict) or key not in data:
            continue
        value = _moved(data[key], old, path)
        if value != data[key]:
            data[key] = value
            atomic_write_json(file, data)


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
