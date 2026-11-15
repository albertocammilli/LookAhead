"""Funzioni comuni dell'esportazione dei dati d'oro."""
import json
import math
import os
import sys

# la lingua va scelta prima di importare l'app: molti testi nascono all'importazione
os.environ["CSTIMERPRO_LANGUAGE"] = "it"

PROJECT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, PROJECT)
OUT = os.path.join(PROJECT, "lookahead", "golden")

import numpy as np  # noqa: E402


def enc(v):
    """Valore di una statistica per il JSON: "DNF" se infinito, null se manca."""
    if v is None:
        return None
    v = float(v)
    if math.isnan(v):
        return None
    if math.isinf(v):
        return "DNF"
    assert v == int(v), v
    return int(v)


def enc_array(a):
    return [enc(x) for x in np.asarray(a, dtype=np.float64).tolist()]


def ms(seconds: float) -> int:
    """Secondi dell'app Python in millisecondi interi."""
    return round(seconds * 1000)


def write(name, data):
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, name)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
        f.write("\n")
    print(f"{name}: {os.path.getsize(path) / 1024:.0f} KB")
