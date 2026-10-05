"""Casi dell'Algorithm trainer (senza Qt): OLL, PLL, COLL, ZBLS e ZBLL del 3x3, CLL ed EG
del 2x2.

Ogni caso è definito dall'algoritmo che lo risolve: lo stato si ottiene applicando al cubo
risolto l'algoritmo inverso e riportando i centri al loro posto (2x2: l'angolo DBL). OLL, PLL
e CLL vengono dalla wiki di speedsolving.com; COLL, ZBLS, ZBLL, EG-1, EG-2 e PBL da Alg-Trainer
di Tao Yu (licenza MIT), importati e verificati da `tools/import_algsets.py` in
`assets/algsets`. I test controllano che i casi di ogni set siano tutti diversi e li coprano
tutti (57 OLL, 21 PLL, 42 COLL, 302 ZBLS, 493 ZBLL, 42 CLL, 128 EG).

Due stati sono lo stesso caso se differiscono per le mosse libere: gli AUF prima e dopo
(ZBLS: solo prima; OLL: la permutazione non conta) e, nell'EG, anche gli strati D. Il numero
di stati di un caso dà la sua probabilità in una solve vera.

Gli stati sono visti con il giallo sopra e il verde davanti: il caso sopra, con F2L (o il
primo strato del 2x2) bianco sotto. Gli scramble lasciano sempre lo strato risolto sotto: i
colori scelti per l'allenamento cambiano solo l'anteprima e il canale, non le mosse (vedi
`scramblers.training`).
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import json
import math
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from .puzzles import notation
from .puzzles.geometry import get_puzzle
from .scramblers.cube3 import MOVE_CUBES, CubieCube, parity

SET_NAMES = {"oll": "OLL", "pll": "PLL", "coll": "COLL", "zbls": "ZBLS", "zbll": "ZBLL", "cll": "CLL", "eg": "EG"}
TWO_BY_TWO = {"cll", "eg"}
ALGSET_DIR = Path(__file__).parent / "assets" / "algsets"


@dataclass(frozen=True)
class Case:
    id: str              # "oll_27", "pll_Ua", "cll_S_B", "zbll_T1_3"
    set: str             # chiave di SET_NAMES
    group: str           # gruppo di riconoscimento ("Knight move", "Con headlights", "Sune", "EG-1"...)
    name: str            # nome mostrato ("OLL 27 · Sune", "Ua", "Sune B · Niklas", "T1-3")
    alg: str
    sub: str = ""        # sottogruppo nei set grandi ("T1", "Sune", "F2L 3")

    @property
    def label(self) -> str:
        """Nome corto per le tabelle: senza il soprannome dopo " · "."""
        return self.name.split(" · ")[0]


# (numero, soprannome, algoritmo)
_OLL = [
    (1, "Runway", "R U2' R2' F R F' U2 R' F R F'"),
    (2, "Zamboni", "R U' R2' D' r U r' D R2 U R'"),
    (3, "Anti-Mouse", "f R U R' U' f' U' F R U R' U' F'"),
    (4, "Mouse", "f R U R' U' f' U F R U R' U' F'"),
    (5, "Lefty Square", "l' U2 L U L' U l"),
    (6, "Righty Square", "r U2 R' U' R U' r'"),
    (7, "Lightning", "r U R' U R U2 r'"),
    (8, "Reverse Lightning", "l' U' L U' L' U2 l"),
    (9, "Kite", "R U R' U' R' F R2 U R' U' F'"),
    (10, "Anti-Kite", "R U R' U R' F R F' R U2' R'"),
    (11, "Downstairs", "r' R2 U R' U R U2' R' U M'"),
    (12, "Upstairs", "r R2' U' R U' R' U2 R U' r' R"),
    (13, "Gun", "F U R U2' R' U' R U R' F'"),
    (14, "Anti-Gun", "R' F R U R' F' R F U' F'"),
    (15, "Squeegee", "l' U' l L' U' L U l' U l"),
    (16, "Anti-Squeegee", "r U r' R U R' U' r U' r'"),
    (17, "Slash", "R U R' U R' F R F' U2 R' F R F'"),
    (18, "Crown", "R U2 R2 F R F' U2 M' U R U' r'"),
    (19, "Bunny", "S' R U R' S U' R' F R F'"),
    (20, "Checkers", "r' R U R U R' U' r R' M' U R U' r'"),
    (21, "Double Sune", "R U R' U R U' R' U R U2 R'"),
    (22, "Pi", "R U2' R2' U' R2 U' R2' U2' R"),
    (23, "Headlights", "R2' D' R U2 R' D R U2 R"),
    (24, "Chameleon", "r U R' U' r' F R F'"),
    (25, "Bowtie", "F R' F' r U R U' r'"),
    (26, "Anti-Sune", "R U2 R' U' R U' R'"),
    (27, "Sune", "R U R' U R U2' R'"),
    (28, "Stealth", "r U R' U' r' R U R U' R'"),
    (29, "Spotted Chameleon", "R U R' U' R U' R' F' U' F R U R'"),
    (30, "Anti-Spotted Chameleon", "F U R U2' R' U' R U2 R' U' F'"),
    (31, "Couch", "R' U' F U R U' R' F' R"),
    (32, "Anti-Couch", "S R U R' U' R' F R f'"),
    (33, "Shoelaces", "R U R' U' R' F R F'"),
    (34, "City", "R U R2' U' R' F R U R U' F'"),
    (35, "Fish Salad", "R U2' R2' F R F' R U2' R'"),
    (36, "Wario", "L' U' L U' L' U L U L F' L' F"),
    (37, "Mounted Fish", "F R' F' R U R U' R'"),
    (38, "Mario", "R U R' U R U' R' U' R' F R F'"),
    (39, "Fung", "L F' L' U' L U F U' L'"),
    (40, "Anti-Fung", "R' F R U R' U' F' U R"),
    (41, "Awkward Fish", "R U R' U R U2 R' F R U R' U' F'"),
    (42, "Lefty Awkward Fish", "R' U' R U' R' U2' R F R U R' U' F'"),
    (43, "Anti-P", "R' U' F' U F R"),
    (44, "P", "F U R U' R' F'"),
    (45, "Suit up", "F R U R' U' F'"),
    (46, "Seein' Headlights", "R' U' R' F R F' U R"),
    (47, "Anti-Breakneck", "F R' F' R U2 R U' R' U R U2' R'"),
    (48, "Breakneck", "F R U R' U' R U R' U' F'"),
    (49, "Right back squeezy", "r U' r2' U r2 U r2' U' r"),
    (50, "Right front squeezy", "R' F R2 B' R2' F' R2 B R'"),
    (51, "Bottlecap", "F U R U' R' U R U' R' F'"),
    (52, "Rice Cooker", "R U R' U R U' B U' B' R'"),
    (53, "Frying Pan", "l' U' L U' L' U L U' L' U2 l"),
    (54, "Anti-Frying Pan", "r U R' U R U' R' U R U2' r'"),
    (55, "Highway", "R' F R U R U' R2' F' R2 U' R' U R U R'"),
    (56, "Streetlights", "r U r' U R U' R' U R U' R' r U' r'"),
    (57, "Mummy", "R U R' U' M' U R U' r'"),
]
_OLL_GROUPS = [
    ("OCLL", (21, 22, 23, 24, 25, 26, 27)),
    ("Dot", (1, 2, 3, 4, 17, 18, 19, 20)),
    ("Knight move", (13, 14, 15, 16)),
    ("Square", (5, 6)),
    ("Fish", (9, 10, 35, 37)),
    ("Lightning bolt", (7, 8, 11, 12, 39, 40)),
    ("Awkward", (29, 30, 41, 42)),
    ("P", (31, 32, 43, 44)),
    ("T", (33, 45)),
    ("C", (34, 46)),
    ("W", (36, 38)),
    ("L", (47, 48, 49, 50, 53, 54)),
    ("I", (51, 52, 55, 56)),
    ("Corners oriented", (28, 57)),
]

_PLL = [
    (tr('Con headlights'), [
        ("Aa", "x R' U R' D2 R U' R' D2 R2 x'"),
        ("Ab", "x R2' D2 R U R' D2 R U' R x'"),
        ("F", "R' U' F' R U R' U' R' F R2 U' R' U' R U R' U R"),
        ("Ga", "R2 U R' U R' U' R U' R2 D U' R' U R D'"),
        ("Gb", "R' U' R U D' R2 U R' U R U' R U' R2 D"),
        ("Gc", "R2 U' R U' R U R' U R2 D' U R U' R' D"),
        ("Gd", "R U R' U' D R2 U' R U' R' U R' U R2 D'"),
        ("Ja", "x R2' F R F' R U2 r' U r U2 x'"),
        ("Jb", "R U R' F' R U R' U' R' F R2 U' R' U'"),
        ("Ra", "R U' R' U' R U R D R' U' R D' R' U2 R'"),
        ("Rb", "R' U2 R U2 R' F R U R' U' R' F' R2' U'"),
        ("T", "R U R' U' R' F R2 U' R' U' R U R' F'"),
    ]),
    (tr('Senza headlights'), [
        ("E", "x' R U' R' D R U R' D' R U R' D R U' R' D' x"),
        ("Na", "R U R' U R U R' F' R U R' U' R' F R2 U' R' U2 R U' R'"),
        ("Nb", "R' U R U' R' F' U' F R U R' F R' F' R U' R"),
        ("V", "R U' R U R' D R D' R U' D R2 U R2 D' R2"),
        ("Y", "F R U' R' U' R U R' F' R U R' U' R' F R F'"),
    ]),
    (tr('Solo spigoli'), [
        ("H", "M2' U M2' U2 M2' U M2'"),
        ("Z", "M' U M2' U M2' U M' U2 M2'"),
        ("Ua", "R U R' U R' U' R2 U' R' U R' U R"),
        ("Ub", "R' U R' U' R3 U' R' U R U R2"),
    ]),
]

# CLL del 2x2: nomi CxLL (insieme OLL degli angoli + lettera), algoritmi della wiki (CLL 3x3:
# sugli angoli il caso è lo stesso)
_CLL = [
    ("Sune", "S", [
        ("U", "Sune", "R U R' U R U2 R'"),
        ("D", "", "R U R' U L' U R U' L U2 R'"),
        ("R", "", "L' U2 L U2 L F' L' F"),
        ("F", "", "F R' F' R U2 R U2 R'"),
        ("L", "Anti Niklas", "B L' U2 L B' L' B U2 B' L"),
        ("B", "Niklas", "R U' L' U R' U' L"),
    ]),
    ("Anti-Sune", "AS", [
        ("U", "Anti-Sune", "R' U' R U' R' U2 R"),
        ("D", "", "L' U' L U' R U' L' U R' U2 L"),
        ("R", "", "F' L F L' U2 L' U2 L"),
        ("F", "", "L U2 L' U2 r' U L U' x"),
        ("L", "Niklas", "R' U L U' R U L'"),
        ("B", "Anti Niklas", "L' B U2 B' L B L' U2 L B'"),
    ]),
    ("Pi", "Pi", [
        ("U", "Bruno", "R U2 R2 U' R2 U' R2 U2 R"),
        ("D", "", "R' U' R U' R' U F' U F R"),
        ("R", "", "F' U' L' U L2 F L' U2 L' U2 L"),
        ("F", "", "R B' R B R2 U2 F R' F' R"),
        ("L", "", "F U R U' R2 F' R U2 R U2 R'"),
        ("B", "", "F R' F' R U2 F R' F' R2 U2 R'"),
    ]),
    ("H", "H", [
        ("U", "Double Sune", "R U2 R' U' R U R' U' R U' R'"),
        ("D", "Triple FRURUF", "F R U R' U' R U R' U' R U R' U' F'"),
        ("R", "", "R U2 R2 F R F' U2 R' F R F'"),
        ("F", "", "R' F R F' U2 R2 B' R' B R'"),
    ]),
    ("T", "T", [
        ("U", "", "F R' F R2 U' R' U' R U R' F2"),
        ("D", "", "F2 L2 F' U R U' R' F L2 F2"),
        ("R", "", "r' U' R U L U' R' U x"),
        ("F", "", "l' U2 R' D2 R U2 R' D2 R2 x'"),
        ("L", "", "l U L' U' R' U L U' x"),
        ("B", "", "R' U R U2 L' R' U R U' L"),
    ]),
    ("U", "U", [
        ("U", "", "R2 F' U F U' F' U' F2 R F' R"),
        ("D", "", "F R U R' U' F'"),
        ("R", "", "R2 D R' U2 R D' R' U2 R'"),
        ("F", "", "R2 F2 R' B2 R F2 R' B2 R'"),
        ("L", "", "L2 D' L U2 L' D L U2 L"),
        ("B", "", "B' R' U2 L' U R U' L U2 B"),
    ]),
    ("L", "L", [
        ("U", "Triple Sune", "L B' D2 B L' U2 L B' D2 B L'"),
        ("D", "", "R U2 R2 F R F' R U2 R'"),
        ("R", "", "x' U' R U L' U' R' U r"),
        ("F", "", "L' U2 L' D' L U2 L' D L2"),
        ("L", "", "R U2 R D R' U2 R D' R2"),
        ("B", "", "F R' F' R U R U' R'"),
    ]),
    (tr('Angoli orientati'), "PBL", [
        ("Adj", tr('Scambio adiacente'), "R U2 R' U' R U2 L' U R' U' L"),
        ("Diag", tr('Scambio diagonale'), "F R U' R' U' R U R' F' R U R' U' R' F R F'"),
    ]),
]


_PBL_EG0 = {"Adj": "PBL Adj/-", "Diag": "PBL Diag/-"}


def _load(set_: str) -> list[Case]:
    """Casi importati (`assets/algsets/<set>.json`), righe [id, gruppo, sottogruppo, nome, algoritmo].
    Gruppi e sottogruppi scritti in italiano dallo script di import (ZBLS, "Angoli orientati")
    passano da tr come quelli definiti qui; gli altri non hanno traduzione e restano uguali."""
    with open(ALGSET_DIR / f"{set_}.json", encoding="utf-8") as f:
        rows = json.load(f)["cases"]
    return [Case(cid, set_, tr(group), name, alg, tr(sub) if sub else sub) for cid, group, sub, name, alg in rows]


def _build() -> dict[str, Case]:
    out = {}

    def add(case: Case):
        out[case.id] = case

    names = {n: (nick, alg) for n, nick, alg in _OLL}
    for group, numbers in _OLL_GROUPS:
        for n in numbers:
            nick, alg = names[n]
            add(Case(f"oll_{n}", "oll", group, f"OLL {n} · {nick}", alg))
    for group, cases in _PLL:
        for name, alg in cases:
            add(Case(f"pll_{name}", "pll", group, name, alg))
    cll = []
    for group, short, cases in _CLL:
        for letter, nick, alg in cases:
            if short == "PBL":
                name = nick
            else:
                name = f"{group} {letter}" + (f" · {nick}" if nick and nick != group else "")
            cll.append((group, short, letter, name, alg))
            add(Case(f"cll_{short}_{letter}", "cll", group, name, alg))
    # COLL con gli angoli orientati: basta una PLL qualsiasi dello stesso scambio di angoli
    plls = {name: alg for _group, cases in _PLL for name, alg in cases}
    for case in _load("coll"):
        add(case)
    add(Case("coll_PBL_Adj", "coll", tr('Angoli orientati'), tr('Scambio adiacente'), plls["T"]))
    add(Case("coll_PBL_Diag", "coll", tr('Angoli orientati'), tr('Scambio diagonale'), plls["Y"]))
    for case in _load("zbls"):
        add(case)
    for case in _load("zbll"):
        add(case)
    for group, cases in _PLL:
        for name, alg in cases:
            add(Case(f"zbll_PLL_{name}", "zbll", "PLL", f"PLL {name}", alg, group))
    # EG-0 è il CLL; EG-1, EG-2 e gli altri PBL sono importati
    for group, short, letter, name, alg in cll:
        label = _PBL_EG0[letter] if short == "PBL" else f"EG-0 {name}"
        add(Case(f"eg0_{short}_{letter}", "eg", "EG-0", label, alg, group))
    for case in _load("eg"):
        add(case)
    return out


CASES: dict[str, Case] = _build()


def cases_of(set_: str) -> list[Case]:
    return [c for c in CASES.values() if c.set == set_]


def _grouped(cases, attr: str) -> list[tuple[str, list[Case]]]:
    out: dict[str, list[Case]] = {}
    for c in cases:
        out.setdefault(getattr(c, attr), []).append(c)
    return list(out.items())


def groups_of(set_: str) -> list[tuple[str, list[Case]]]:
    """Gruppi di un insieme nell'ordine in cui compaiono, con i loro casi."""
    return _grouped(cases_of(set_), "group")


def subgroups_of(cases: list[Case]) -> list[tuple[str, list[Case]]]:
    """Sottogruppi dei casi di un gruppo, nell'ordine; "" se il set non ne ha."""
    return _grouped(cases, "sub")


# ============================================================================ stato dei casi
_Y_ROTATIONS = ([], ["y"], ["y2"], ["y'"])
_UP_ROTATIONS = ([], ["x"], ["x2"], ["x'"], ["z"], ["z'"])
_U = [MOVE_CUBES[0], MOVE_CUBES[1], MOVE_CUBES[2]]       # U, U2, U'
AUF = [CubieCube()] + _U                                # nessuna, U, U2, U'
_D = [MOVE_CUBES[9], MOVE_CUBES[10], MOVE_CUBES[11]]     # D, D2, D'
LAYERS = [u.mul(d) for u in AUF for d in [CubieCube()] + _D]     # U e D insieme (EG)


def _corners(cc: CubieCube) -> tuple:
    return tuple(cc.cp), tuple(cc.co)


def _cmul(a: tuple, b: tuple) -> tuple:
    """Prima a, poi b, solo gli angoli (come `CubieCube.mul`)."""
    acp, aco = a
    bcp, bco = b
    return tuple(acp[j] for j in bcp), tuple((aco[j] + o) % 3 for j, o in zip(bcp, bco))


def _rotations() -> list[tuple]:
    """Le 24 rotazioni del cubo viste dagli angoli: x = R L', y = U D'."""
    x = _corners(MOVE_CUBES[3].mul(MOVE_CUBES[14]))
    y = _corners(MOVE_CUBES[0].mul(MOVE_CUBES[11]))
    found = [_corners(CubieCube())]
    for r in found:                 # la lista cresce mentre la si scorre: visita in ampiezza
        for g in (x, y):
            n = _cmul(r, g)
            if n not in found:
                found.append(n)
    return found


_ROTATIONS = _rotations()
_LAYER_CORNERS = [_corners(c) for c in LAYERS]


def normalize_2x2(cc: CubieCube) -> CubieCube:
    """Il 2x2 girato con l'angolo DBL al suo posto (quello che lo scramble in U, R, F tiene
    fermo). Restano solo gli angoli."""
    s = _corners(cc)
    for r in _ROTATIONS:
        cp, co = _cmul(s, r)
        if cp[6] == 6 and co[6] == 0:
            return CubieCube(cp, co)
    raise ValueError(tr('stato del 2x2 non valido'))


def _home_rotation(state) -> list[str]:
    """Rotazione che riporta i centri del 3x3 (adesivi) al loro posto."""
    puzzle = get_puzzle("cube3")
    for up in _UP_ROTATIONS:
        for y in _Y_ROTATIONS:
            st = puzzle.apply(state, up + y)
            if all(int(st[9 * f + 4]) == f for f in range(6)):
                return up + y
    raise ValueError(tr('centri non riconosciuti'))


def alg_cube(alg: str, two_by_two: bool = False) -> CubieCube:
    """Stato risolto da `alg` tenendo il cubo con i centri al loro posto (2x2: con l'angolo DBL
    al suo posto): l'inverso applicato al cubo risolto, girato prima quanto serve perché alla
    fine sia dritto. Così anche le rotazioni all'inizio (y R U R') valgono come scritte.
    NotationError se l'algoritmo non si legge."""
    puzzle = get_puzzle("cube3")
    moves = notation.invert(notation.parse(alg, "cube3").moves)
    state = puzzle.apply(puzzle.solved_state(), moves)
    if two_by_two:
        s = _corners(CubieCube.from_facelets([int(x) for x in state]))
        for r in _ROTATIONS:
            cp, co = _cmul(r, s)
            if cp[6] == 6 and co[6] == 0:
                return CubieCube(cp, co)
        raise ValueError(tr('stato del 2x2 non valido'))
    rotation = _home_rotation(state)
    if rotation:
        state = puzzle.apply(puzzle.solved_state(), rotation + moves)
    return CubieCube.from_facelets([int(x) for x in state])


@lru_cache(maxsize=None)
def case_cube(case_id: str) -> CubieCube:
    """Stato del caso sul 3x3 (per il 2x2 contano solo gli angoli)."""
    case = CASES[case_id]
    return alg_cube(case.alg, case.set in TWO_BY_TWO)


def valid_state(set_: str, cc: CubieCube) -> bool:
    """Lo stato è del tipo del set: quello che il passaggio precedente lascia risolto è risolto."""
    d_corners = cc.cp[4:] == [4, 5, 6, 7] and cc.co[4:] == [0] * 4
    if set_ == "cll":
        return d_corners
    if set_ == "eg":
        return sorted(cc.cp[4:]) == [4, 5, 6, 7] and cc.co[4:] == [0] * 4 and cc.cp[6] == 6
    if set_ == "zbls":        # tutto tranne la coppia DFR/FR e l'ultimo strato
        return (cc.cp[5:] == [5, 6, 7] and cc.co[5:] == [0] * 3 and cc.ep[4:8] == [4, 5, 6, 7]
                and cc.ep[9:] == [9, 10, 11] and cc.eo[4:8] == [0] * 4 and cc.eo[9:] == [0] * 3)
    f2l = d_corners and cc.ep[4:] == list(range(4, 12)) and cc.eo[4:] == [0] * 8
    if set_ == "oll":
        return f2l
    if set_ == "pll":
        return f2l and cc.co[:4] == [0] * 4 and cc.eo[:4] == [0] * 4
    return f2l and cc.eo[:4] == [0] * 4                  # coll, zbll: spigoli orientati


def _zbls_raw(c: CubieCube) -> tuple:
    """Coppia DFR/FR (posizione e orientamento) e orientamento degli spigoli sopra e in FR."""
    corner, edge = c.cp.index(4), c.ep.index(8)
    return corner, c.co[corner], edge, c.eo[edge], tuple(c.eo[p] for p in (0, 1, 2, 3, 8))


def _variants(set_: str, cc: CubieCube) -> list[tuple]:
    """Lo stato descritto dopo ogni combinazione di mosse libere del set: la chiave del caso
    è la minima, il numero di descrizioni diverse è quello degli stati del caso."""
    if set_ == "oll":                     # orientamento, a meno di un U
        return [(tuple(c.co[:4]), tuple(c.eo[:4])) for c in (cc.mul(u) for u in AUF)]
    if set_ == "zbls":                    # AUF solo prima: dopo resta l'ultimo strato
        return [_zbls_raw(cc.mul(u)) for u in AUF]
    if set_ == "eg":                      # angoli, a meno di U e D prima e dopo
        s = _corners(cc)
        return [_cmul(_cmul(a, s), b) for a in _LAYER_CORNERS for b in _LAYER_CORNERS]
    both = [a.mul(cc).mul(b) for a in AUF for b in AUF]
    if set_ == "pll":
        return [(tuple(c.cp[:4]), tuple(c.ep[:4])) for c in both]
    if set_ == "zbll":
        return [(tuple(c.cp[:4]), tuple(c.co[:4]), tuple(c.ep[:4])) for c in both]
    return [(tuple(c.cp[:4]), tuple(c.co[:4])) for c in both]          # cll, coll: angoli


def case_key(set_: str, cc: CubieCube) -> tuple:
    """Chiave che non cambia con le mosse libere: uguale per tutti gli stati dello stesso caso."""
    return min(_variants(set_, cc))


@lru_cache(maxsize=None)
def probabilities(set_: str) -> dict[str, float]:
    """Probabilità di ogni caso in una solve vera (il salto del passaggio escluso): è
    proporzionale al numero di stati del caso."""
    sizes = {c.id: len(set(_variants(set_, case_cube(c.id)))) for c in cases_of(set_)}
    total = sum(sizes.values())
    return {cid: n / total for cid, n in sizes.items()}


def _random_edges(rng, cp: list[int]) -> list[int]:
    """Spigoli dell'ultimo strato in un ordine casuale con la parità degli angoli `cp`."""
    while True:
        ep = list(range(4))
        rng.shuffle(ep)
        if parity(ep) == parity(cp):
            return ep + list(range(4, 12))


def _random_ll(rng) -> CubieCube:
    """Ultimo strato casuale con gli spigoli orientati, F2L risolto."""
    cp = list(range(4))
    rng.shuffle(cp)
    co = [rng.randrange(3) for _ in range(3)]
    cp += [4, 5, 6, 7]
    return CubieCube(cp, co + [-sum(co) % 3, 0, 0, 0, 0], _random_edges(rng, cp))


def random_case_cube(case_id: str, rng) -> CubieCube:
    """Stato casuale del caso: mosse libere a caso e, dove non contano, i pezzi dell'ultimo
    strato a caso (OLL: permutazione; COLL: spigoli; ZBLS: tutto l'ultimo strato)."""
    case = CASES[case_id]
    cc = case_cube(case_id)
    if case.set == "zbls":
        return _random_ll(rng).mul(cc).mul(rng.choice(AUF))
    if case.set == "eg":
        return normalize_2x2(rng.choice(LAYERS).mul(cc).mul(rng.choice(LAYERS)))
    if case.set in ("oll", "coll"):
        cp = cc.cp
        if case.set == "oll":
            cp = list(range(4))
            rng.shuffle(cp)
            cp += [4, 5, 6, 7]
        cc = CubieCube(cp, cc.co, _random_edges(rng, cp), cc.eo)
    return rng.choice(AUF).mul(cc).mul(rng.choice(AUF))


def case_channel(case_id: str, top: str, front: str = "green") -> str:
    """Canale degli scramble di un caso: "case:<caso>@v2-<sopra>-<davanti>", per esempio
    "case:pll_Ua@v2-yellow-green". I colori scelgono solo l'anteprima: le mosse sono le stesse."""
    return f"case:{case_id}@v2-{top}-{front}"


def parse_case_channel(channel: str) -> tuple[str, str]:
    """Caso e colore sopra di un canale "case:..." (i vecchi canali senza colori: "white")."""
    case_id, _, top = channel[5:].partition("@")
    if top.startswith("v2-"):
        top = top.split("-")[1]
    return case_id, top or "white"


# ============================================================================ tempi per caso
def values_by_case(cases, vals) -> dict[str, list[float]]:
    """Tempi (ms, inf = DNF) di ogni caso dell'allenamento, nell'ordine delle solve.
    `cases` e `vals`: caso e valore di ogni solve."""
    per: dict[str, list[float]] = {}
    for case, v in zip(cases, vals):
        if case in CASES:
            per.setdefault(case, []).append(float(v))
    return per


def case_means(cases, vals) -> dict[str, tuple[float, int]]:
    """Media (DNF esclusi; inf se sono tutti DNF) e numero di solve di ogni caso."""
    out = {}
    for case, values in values_by_case(cases, vals).items():
        ok = [v for v in values if math.isfinite(v)]
        out[case] = (sum(ok) / len(ok) if ok else math.inf, len(values))
    return out


# ============================================================================ estrazione
def next_case(case_ids: list[str], mode: str, rng, deck: list[str], means: dict[str, float]) -> str:
    """Prossimo caso tra `case_ids`. `deck` (modificata qui) sono i casi rimasti del giro
    ("tutti prima di ripetere"); `means` la media di ogni caso, per l'estrazione adattiva."""
    if mode == "deck":
        deck[:] = [c for c in deck if c in case_ids]
        if not deck:
            deck.extend(case_ids)
            rng.shuffle(deck)
        return deck.pop()
    if mode == "random":
        return rng.choice(case_ids)
    if mode == "real":
        probs = probabilities(CASES[case_ids[0]].set)
        weights = [probs.get(c, 0.0) or 1e-9 for c in case_ids]
    else:
        known = [means[c] for c in case_ids if math.isfinite(means.get(c, math.nan))]
        avg = sum(known) / len(known) if known else 1.0
        # più lento della media = più probabile; i casi mai fatti un po' più dei più lenti
        never = max(known, default=1.0) * 1.2
        weights = [((means[c] if math.isfinite(means.get(c, math.nan)) else never) / avg) ** 2 for c in case_ids]
    return rng.choices(case_ids, weights=weights)[0]
