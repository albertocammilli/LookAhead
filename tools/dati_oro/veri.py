"""Confronto sui dati veri dell'utente: non fa parte dei dati d'oro e non va versionato.

    set LOOKAHEAD_DATI_VERI=<cartella con sessions.json e, se ci sono, cstimer*.txt>
    set LOOKAHEAD_USCITA_VERI=<cartella fuori dal progetto>
    .venv\\Scripts\\python.exe tools\\esporta_dati_oro.py veri
    cargo test -p la-store --test golden_import -- --ignored

Scrive nella cartella di uscita gli stessi file dei dati d'oro (`model.json`, `cstimer.json`),
ma ricavati dai dati veri; il test `dati_veri` di `la-store` li legge da lì.
"""
import glob
import json
import os

from .base import ms
from .modello import NOW, cstimer_case, legacy_case


def dump(path, data):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
    print(f"{path}: {os.path.getsize(path) / 1024:.0f} KB")


def export():
    source, out = os.environ["LOOKAHEAD_DATI_VERI"], os.environ["LOOKAHEAD_USCITA_VERI"]
    os.makedirs(out, exist_ok=True)
    legacy = []
    for name in ("sessions.json", "sessions.json.bak"):
        path = os.path.join(source, name)
        if os.path.exists(path):
            with open(path, encoding="utf-8") as f:
                legacy.append(legacy_case(json.load(f)))
    dump(os.path.join(out, "model.json"), {"legacy": legacy, "now": ms(NOW)})
    cases = []
    for path in sorted(glob.glob(os.path.join(source, "cstimer*.txt"))):
        with open(path, encoding="utf-8") as f:
            cases.append(cstimer_case(os.path.basename(path), json.load(f)))
    dump(os.path.join(out, "cstimer.json"), {"now": ms(NOW), "cases": cases})
