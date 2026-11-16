"""Dati d'oro: ingressi e risultati dell'app Python, che il core in Rust deve riprodurre.

    .venv\\Scripts\\python.exe tools\\esporta_dati_oro.py [blocco ...]

Scrive `lookahead/golden/*.json`. I dati sono sintetici e nascono da semi fissi: rilanciare lo
script deve dare gli stessi file (se cambiano, è cambiato il comportamento dell'app Python).
Nei JSON un DNF (infinito) è la stringa "DNF", un valore che manca (nan) è `null`, le date sono
millisecondi interi. Ogni blocco della riscrittura ha il suo modulo in `tools/dati_oro/`.
"""
import importlib
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

BLOCKS = ["tempi", "modello", "analisi", "progressi", "intuizioni", "gara", "puzzle", "stackmat", "casi", "scramble", "timer", "impostazioni", "personale"]


def main():
    for name in sys.argv[1:] or BLOCKS:
        importlib.import_module(f"dati_oro.{name}").export()


if __name__ == "__main__":
    main()
