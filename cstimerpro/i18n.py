"""Translate source messages through a UTF-8 catalog. No user-entered text is translated.

The language is selected at startup; switching it in Settings applies on restart.
Add a locale JSON beside en.json, then add its code to LANGUAGES to extend the app.
"""
from __future__ import annotations

import json
import os
from pathlib import Path

LANGUAGES = {"en": "English", "it": "Italiano"}
_language = os.environ.get("CSTIMERPRO_LANGUAGE", "en")
_catalogs: dict[str, dict[str, str]] = {}


def language() -> str:
    return _language


def set_language(code: str) -> None:
    global _language
    _language = code if code in LANGUAGES else "en"
    if _language != "it" and _language not in _catalogs:
        path = Path(__file__).with_name("locales") / f"{_language}.json"
        _catalogs[_language] = json.loads(path.read_text(encoding="utf-8"))


def init_language(settings_path: str) -> None:
    try:
        value = json.loads(Path(settings_path).read_text(encoding="utf-8")).get("language", "en")
    except (OSError, ValueError, AttributeError):
        value = "en"
    set_language(value)
    # Spawned audio and scramble workers use the same language.
    os.environ["CSTIMERPRO_LANGUAGE"] = language()


def tr(source: str, *values) -> str:
    if _language != "it" and _language not in _catalogs:
        set_language(_language)
    text = _catalogs.get(_language, {}).get(source, source)
    return text.format(*values) if values else text


def qt_locale_name() -> str:
    return {"en": "en_GB", "it": "it_IT"}.get(_language, "en_GB")
