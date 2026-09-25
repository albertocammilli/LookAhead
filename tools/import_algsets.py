"""Importa COLL, ZBLS, ZBLL, EG-1, EG-2 e PBL da Alg-Trainer di Tao Yu (licenza MIT) in
cstimerpro/assets/algsets. Per ogni caso prende la prima variante che si legge e dà uno stato
del set con il gruppo indicato dalla fonte; poi controlla che i casi siano tutti diversi.

    py tools/import_algsets.py              # scarica js/alg_list.js dal commit fissato
    py tools/import_algsets.py alg_list.js  # file già scaricato
"""

from __future__ import annotations

import json
import os
import re
import sys
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
OUT = os.path.join(ROOT, "cstimerpro", "assets", "algsets")
COMMIT = "cb95945c3e4839ee1e4b058d4a79bc022615b220"
BASE = f"https://raw.githubusercontent.com/tao-yu/Alg-Trainer/{COMMIT}/"
SOURCE = f"Alg-Trainer di Tao Yu (github.com/tao-yu/Alg-Trainer, commit {COMMIT[:7]}, licenza MIT)"
SETS = ("coll", "zbls", "zbll", "eg")

# i dati importati servono a cases.py: al primo avvio si parte da file vuoti
os.makedirs(OUT, exist_ok=True)
for _s in SETS:
    if not os.path.exists(os.path.join(OUT, f"{_s}.json")):
        with open(os.path.join(OUT, f"{_s}.json"), "w", encoding="utf-8") as _f:
            json.dump({"cases": []}, _f)

from cstimerpro.cases import AUF, alg_cube, case_cube, case_key, cases_of, valid_state  # noqa: E402

ORIENT_LABELS = {"S": "Sune", "Sune": "Sune", "AS": "Anti-Sune", "AntiSune": "Anti-Sune", "PI": "Pi", "Pi": "Pi",
                 "H": "H", "T": "T", "U": "U", "L": "L"}
SHORT = {"Sune": "S", "Anti-Sune": "AS", "Pi": "Pi", "H": "H", "T": "T", "U": "U", "L": "L"}
CLL_ORDER = ["Sune", "Anti-Sune", "Pi", "H", "T", "U", "L", "Angoli orientati"]
ZBLS_GROUPS = ["Angolo e spigolo sopra", "Angolo sopra, spigolo nello slot",
               "Angolo nello slot, spigolo sopra", "Angolo e spigolo nello slot"]


# ------------------------------------------------------------------ lettura del JavaScript
class _JS:
    """Letterali JavaScript (oggetti, liste, stringhe, commenti) in oggetti Python."""

    WORD = re.compile(r"[-\w.$]+")

    def __init__(self, text: str, pos: int):
        self.s, self.i = text, pos

    def _ws(self):
        while self.i < len(self.s):
            if self.s[self.i].isspace():
                self.i += 1
            elif self.s.startswith("//", self.i):
                end = self.s.find("\n", self.i)
                self.i = len(self.s) if end < 0 else end
            elif self.s.startswith("/*", self.i):
                self.i = self.s.index("*/", self.i) + 2
            else:
                return

    def value(self):
        self._ws()
        c = self.s[self.i]
        if c in "{[":
            close = "}" if c == "{" else "]"
            self.i += 1
            out = {} if c == "{" else []
            while True:
                self._ws()
                if self.s[self.i] == close:
                    self.i += 1
                    return out
                if c == "{":
                    key = self._string() if self.s[self.i] in "\"'`" else self._word()
                    self._ws()
                    self.i += 1                                  # ":"
                    out[key] = self.value()
                else:
                    out.append(self.value())
                self._ws()
                if self.s[self.i] == ",":
                    self.i += 1
        if c in "\"'`":
            return self._string()
        return self._word()

    def _word(self):
        m = self.WORD.match(self.s, self.i)
        self.i = m.end()
        return m.group()

    def _string(self):
        q = self.s[self.i]
        self.i += 1
        out = []
        while self.s[self.i] != q:
            if self.s[self.i] == "\\":
                self.i += 1
            out.append(self.s[self.i])
            self.i += 1
        self.i += 1
        return "".join(out)


def read_sets(text: str) -> dict:
    out = {}
    for m in re.finditer(r"^var\s+(\w+)\s*=\s*", text, re.M):
        out[m.group(1)] = _JS(text, m.end()).value()
    return out


# ------------------------------------------------------------------ classificazione degli stati
def orient_group(cc) -> str:
    """Gruppo dell'orientamento degli angoli sopra (Sune, Pi...), come nel CLL."""
    return ORIENT[min(tuple(cc.mul(u).co[:4]) for u in AUF)]


def layer_type(cp4: list[int]) -> str:
    """Permutazione di uno strato del 2x2 (pezzi 0-3 in ordine lungo lo strato): a posto a
    meno di un giro, scambio diagonale (anche due scambi adiacenti) o scambio adiacente."""
    if any(all(cp4[i] == (i + k) % 4 for i in range(4)) for k in range(4)):
        return "-"
    if any(all(cp4[i] == (k - i) % 4 for i in range(4)) for k in range(4)):
        return "Diag"
    return "Adj"


def u_type(cc) -> str:
    return layer_type(cc.cp[:4])


def d_type(cc) -> str:
    return layer_type([p - 4 for p in cc.cp[4:]])


def first_valid(text: str, set_: str, check=lambda cc: True):
    """Prima variante (separate da "/") che si legge e dà uno stato del set accettato da `check`."""
    for alt in text.split("/"):
        alg = " ".join(alt.split())
        if not alg:
            continue
        try:
            cc = alg_cube(alg, set_ == "eg")
        except (ValueError, KeyError, IndexError):
            continue
        if valid_state(set_, cc) and check(cc):
            return alg, cc
    raise SystemExit(f"{set_}: nessuna variante valida in {text!r}")


def distinct(set_: str, rows_cc: list, extra: list = ()):
    keys = {}
    for row, cc in list(rows_cc) + [(None, case_cube(c.id)) for c in extra]:
        key = case_key(set_, cc)
        if key in keys:
            raise SystemExit(f"{set_}: {row and row[0]} è lo stesso caso di {keys[key]}")
        keys[key] = row[0] if row else "?"


# ------------------------------------------------------------------ set
def import_coll(src) -> list:
    by_key = {case_key("cll", case_cube(c.id)): c for c in cases_of("cll")}
    out = []
    for label, cases in src["COLL"].items():
        group = ORIENT_LABELS[label]
        for text in cases:
            alg, cc = first_valid(text, "coll", lambda cc: orient_group(cc) == group)
            cll = by_key[case_key("coll", cc)]
            out.append(([f"coll_{cll.id[4:]}", group, "", cll.name, alg], cc))
    cll_order = [c.id[4:] for c in cases_of("cll")]
    out.sort(key=lambda rc: cll_order.index(rc[0][0][5:]))
    distinct("coll", out)
    return out


def import_eg(src) -> list:
    out = []
    for n, d in ((1, "Adj"), (2, "Diag")):
        rows = []
        for label, cases in src[f"EG{n}"].items():
            group = ORIENT_LABELS[label]
            for i, text in enumerate(cases, 1):
                alg, cc = first_valid(text, "eg", lambda cc: d_type(cc) == d and orient_group(cc) == group)
                rows.append(([f"eg{n}_{SHORT[group]}_{i}", f"EG-{n}", group, f"EG-{n} {group} {i}", alg], cc))
        rows.sort(key=lambda rc: CLL_ORDER.index(rc[0][2]))
        out += rows
    # PBL: nella fonte (Ortega) il cubo si può capovolgere; qui lo strato sotto resta sotto
    alts = [a for text in src["OrtegaPBL"]["PBL"] for a in text.split("/") if a.strip()]
    alts += [f"z2 {' '.join(a.split())} z2" for a in alts]
    found = {}
    for alt in alts:
        try:
            alg, cc = first_valid(alt, "eg", lambda cc: orient_group(cc) == "Angoli orientati")
        except SystemExit:
            continue
        found.setdefault((u_type(cc), d_type(cc)), (alg, cc))
    for n, d in ((1, "Adj"), (2, "Diag")):
        for u in ("-", "Adj", "Diag"):
            alg, cc = found[(u, d)]
            cid = f"eg{n}_PBL_{'N' if u == '-' else u}"
            out.append(([cid, f"EG-{n}", "Angoli orientati", f"PBL {u}/{d}", alg], cc))
    distinct("eg", out, [c for c in cases_of("eg") if c.group == "EG-0"])
    return out


def import_zbll(src) -> list:
    out = []
    prefixes = {"S": "Sune", "AS": "Anti-Sune", "Pi": "Pi", "H": "H", "T": "T", "U": "U", "L": "L"}
    for sub, cases in src["zbll_full"].items():
        group = prefixes[re.match(r"[A-Za-z]+", sub).group()]
        corners = set()
        for i, text in enumerate(cases, 1):
            alg, cc = first_valid(text, "zbll", lambda cc: orient_group(cc) == group)
            corners.add(case_key("coll", cc))
            out.append(([f"zbll_{sub}_{i}", group, sub, f"{sub}-{i}", alg], cc))
        if len(corners) != 1:
            print(f"attenzione: {sub} mescola {len(corners)} casi COLL")
    distinct("zbll", out, [c for c in cases_of("zbll") if c.group == "PLL"])
    return out


def _pair(cc):
    corner, edge = cc.cp.index(4), cc.ep.index(8)
    return (corner, cc.co[corner], edge, cc.eo[edge])


def import_zbls(src) -> list:
    out = []
    for key, cases in src["ZBLS"].items():
        n = int(key)
        pairs = set()
        for i, text in enumerate(cases, 1):
            alg, cc = first_valid(text, "zbls", lambda cc: _pair(cc) != (4, 0, 8, 0))
            corner, _co, edge, _eo = _pair(cc)
            group = ZBLS_GROUPS[2 * (corner == 4) + (edge == 8)]
            pairs.add(min(_pair(cc.mul(u)) for u in AUF))
            out.append(([f"zbls_{n}_{i}", group, f"F2L {n}", f"F2L {n}-{i}", alg], cc))
        if len(pairs) != 1:
            raise SystemExit(f"zbls: F2L {n} mescola casi di F2L diversi")
    out.sort(key=lambda rc: (ZBLS_GROUPS.index(rc[0][1]), int(rc[0][0].split("_")[1]), int(rc[0][0].split("_")[2])))
    distinct("zbls", out)
    return out


def write(set_: str, rows: list):
    body = ",\n".join("  " + json.dumps(r, ensure_ascii=False) for r, _cc in rows)
    head = json.dumps({"set": set_, "source": SOURCE}, ensure_ascii=False)[:-1]
    with open(os.path.join(OUT, f"{set_}.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f'{head}, "cases": [\n{body}\n]}}\n')
    print(f"{set_}: {len(rows)} casi")


def fetch(path: str) -> str:
    with urllib.request.urlopen(BASE + path, timeout=60) as r:
        return r.read().decode("utf-8")


ORIENT = {}


def main():
    text = open(sys.argv[1], encoding="utf-8").read() if len(sys.argv) > 1 else fetch("js/alg_list.js")
    src = read_sets(text)
    ORIENT.update({min(tuple(case_cube(c.id).mul(u).co[:4]) for u in AUF): c.group for c in cases_of("cll")})
    results = {"coll": import_coll(src), "zbls": import_zbls(src), "zbll": import_zbll(src), "eg": import_eg(src)}
    for set_, rows in results.items():
        write(set_, rows)
    if len(sys.argv) <= 1:
        with open(os.path.join(OUT, "LICENSE-Alg-Trainer.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write(fetch("LICENSE"))


if __name__ == "__main__":
    main()
