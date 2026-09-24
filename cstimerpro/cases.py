"""Casi dell'allenamento: OLL e PLL del 3x3, CLL del 2x2 (senza Qt).

Ogni caso è definito dall'algoritmo che lo risolve (il primo della wiki di speedsolving.com
per quel caso, o uno equivalente dello stesso caso): lo stato si ottiene applicando al cubo
risolto l'algoritmo inverso e riportando i centri al loro posto. I test controllano che i
casi di ogni gruppo siano tutti diversi e li coprano tutti (57 OLL, 21 PLL, 42 CLL).

Gli scramble si applicano tenendo il giallo sopra e il verde davanti: il caso compare
sopra, con F2L (o il primo strato del 2x2) bianco sotto.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from functools import lru_cache

from .puzzles import notation
from .puzzles.geometry import get_puzzle
from .scramblers.cube3 import MOVE_CUBES, CubieCube, parity

SET_NAMES = {"oll": "OLL", "pll": "PLL", "cll": "CLL"}


@dataclass(frozen=True)
class Case:
    id: str              # "oll_27", "pll_Ua", "cll_S_B"
    set: str             # oll | pll | cll
    group: str           # gruppo di riconoscimento ("Knight move", "Con headlights", "Sune"...)
    name: str            # nome mostrato ("OLL 27 · Sune", "Ua", "Sune B · Niklas")
    alg: str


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
    ("Con headlights", [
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
    ("Senza headlights", [
        ("E", "x' R U' R' D R U R' D' R U R' D R U' R' D' x"),
        ("Na", "R U R' U R U R' F' R U R' U' R' F R2 U' R' U2 R U' R'"),
        ("Nb", "R' U R U' R' F' U' F R U R' F R' F' R U' R"),
        ("V", "R U' R U R' D R D' R U' D R2 U R2 D' R2"),
        ("Y", "F R U' R' U' R U R' F' R U R' U' R' F R F'"),
    ]),
    ("Solo spigoli", [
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
    ("Angoli orientati", "PBL", [
        ("Adj", "Scambio adiacente", "R U2 R' U' R U2 L' U R' U' L"),
        ("Diag", "Scambio diagonale", "F R U' R' U' R U R' F' R U R' U' R' F R F'"),
    ]),
]


def _build() -> dict[str, Case]:
    out = {}
    names = {n: (nick, alg) for n, nick, alg in _OLL}
    for group, numbers in _OLL_GROUPS:
        for n in numbers:
            nick, alg = names[n]
            out[f"oll_{n}"] = Case(f"oll_{n}", "oll", group, f"OLL {n} · {nick}", alg)
    for group, cases in _PLL:
        for name, alg in cases:
            out[f"pll_{name}"] = Case(f"pll_{name}", "pll", group, name, alg)
    for group, short, cases in _CLL:
        for letter, nick, alg in cases:
            if short == "PBL":
                name = nick
            else:
                name = f"{group} {letter}" + (f" · {nick}" if nick and nick != group else "")
            out[f"cll_{short}_{letter}"] = Case(f"cll_{short}_{letter}", "cll", group, name, alg)
    return out


CASES: dict[str, Case] = _build()


def cases_of(set_: str) -> list[Case]:
    return [c for c in CASES.values() if c.set == set_]


def groups_of(set_: str) -> list[tuple[str, list[Case]]]:
    """Gruppi di un insieme nell'ordine in cui compaiono, con i loro casi."""
    out: dict[str, list[Case]] = {}
    for c in cases_of(set_):
        out.setdefault(c.group, []).append(c)
    return list(out.items())


# ============================================================================ stato dei casi
_Y_ROTATIONS = ([], ["y"], ["y2"], ["y'"])
_UP_ROTATIONS = ([], ["x"], ["x2"], ["x'"], ["z"], ["z'"])
_U = [MOVE_CUBES[0], MOVE_CUBES[1], MOVE_CUBES[2]]       # U, U2, U'
AUF = [CubieCube()] + _U                                # nessuna, U, U2, U'


def _upright(state):
    """Stato del 3x3 (adesivi) ruotato con i centri al loro posto."""
    puzzle = get_puzzle("cube3")
    for up in _UP_ROTATIONS:
        for y in _Y_ROTATIONS:
            st = puzzle.apply(state, up + y)
            if all(int(st[9 * f + 4]) == f for f in range(6)):
                return st
    raise ValueError("centri non riconosciuti")


@lru_cache(maxsize=None)
def case_cube(case_id: str) -> CubieCube:
    """Stato del caso sul 3x3 (per il CLL contano solo gli angoli): l'inverso
    dell'algoritmo applicato al cubo risolto."""
    puzzle = get_puzzle("cube3")
    moves = notation.invert(notation.parse(CASES[case_id].alg, "cube3").moves)
    state = _upright(puzzle.apply(puzzle.solved_state(), moves))
    return CubieCube.from_facelets([int(x) for x in state])


def case_key(set_: str, cc: CubieCube) -> tuple:
    """Chiave che non cambia con gli AUF: uguale per tutti gli stati dello stesso caso."""
    if set_ == "oll":                     # orientamento, a meno di un U
        return min((tuple(c.co[:4]), tuple(c.eo[:4])) for c in (cc.mul(u) for u in AUF))
    both = [a.mul(cc).mul(b) for a in AUF for b in AUF]
    if set_ == "pll":
        return min((tuple(c.cp[:4]), tuple(c.ep[:4])) for c in both)
    return min((tuple(c.cp[:4]), tuple(c.co[:4])) for c in both)


def _all_ll_states(set_: str):
    """Tutti gli stati dell'ultimo strato del gruppo (per le probabilità)."""
    import itertools
    perms = list(itertools.permutations(range(4)))
    if set_ == "oll":
        for co in itertools.product(range(3), repeat=3):
            for eo in itertools.product(range(2), repeat=3):
                yield CubieCube(co=list(co) + [(-sum(co)) % 3] + [0] * 4,
                                eo=list(eo) + [sum(eo) % 2] + [0] * 8)
    elif set_ == "pll":
        for cp in perms:
            for ep in perms:
                if parity(cp) == parity(ep):
                    yield CubieCube(cp=list(cp) + [4, 5, 6, 7], ep=list(ep) + list(range(4, 12)))
    else:
        for cp in perms:
            for co in itertools.product(range(3), repeat=3):
                yield CubieCube(cp=list(cp) + [4, 5, 6, 7], co=list(co) + [(-sum(co)) % 3] + [0] * 4)


@lru_cache(maxsize=None)
def probabilities(set_: str) -> dict[str, float]:
    """Probabilità di ogni caso in una solve vera (il salto del passaggio escluso)."""
    ids = {case_key(set_, case_cube(c.id)): c.id for c in cases_of(set_)}
    counts = dict.fromkeys(ids.values(), 0)
    for cc in _all_ll_states(set_):
        cid = ids.get(case_key(set_, cc))
        if cid is not None:
            counts[cid] += 1
    total = sum(counts.values())
    return {cid: n / total for cid, n in counts.items()}


def random_case_cube(case_id: str, rng) -> CubieCube:
    """Stato casuale del caso: AUF casuali prima e dopo; per l'OLL anche la permutazione
    dell'ultimo strato è casuale (con la parità giusta)."""
    case = CASES[case_id]
    cc = case_cube(case_id)
    if case.set == "oll":
        cp, ep = list(range(4)), list(range(4))
        rng.shuffle(cp)
        while True:
            rng.shuffle(ep)
            if parity(ep) == parity(cp):
                break
        cc = CubieCube(cp + [4, 5, 6, 7], cc.co, ep + list(range(4, 12)), cc.eo)
    return rng.choice(AUF).mul(cc).mul(rng.choice(AUF))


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
