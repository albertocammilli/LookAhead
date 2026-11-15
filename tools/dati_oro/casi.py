"""Dati d'oro dei casi dell'Algorithm trainer: elenco, stati, chiavi, probabilità, estrazioni."""
import importlib
import math
import random

from .base import write
from .casuale import Recorder

from cstimerpro import cases, i18n, orientation  # noqa: E402
from cstimerpro.puzzles import notation  # noqa: E402
from cstimerpro.scramblers.cube3 import MOVE_CUBES, CubieCube, random_cube  # noqa: E402

SETS = ["oll", "pll", "coll", "zbls", "zbll", "cll", "eg"]


def cube_row(cc):
    return [list(cc.cp), list(cc.co), list(cc.ep), list(cc.eo)]


def flat(key):
    """Una chiave (tuple di tuple) come lista piatta: l'ordine tra chiavi resta lo stesso."""
    out = []
    for part in key:
        if isinstance(part, tuple):
            out.extend(flat(part))
        else:
            out.append(int(part))
    return out


def english():
    """Gruppo, sottogruppo, nome ed etichetta di ogni caso in inglese (i testi nascono
    all'importazione del modulo: si ricarica con l'altra lingua e poi si torna all'italiano)."""
    i18n.set_language("en")
    importlib.reload(cases)
    out = {c.id: [c.group, c.sub, c.name, c.label] for c in cases.CASES.values()}
    i18n.set_language("it")
    importlib.reload(cases)
    return out


def case_rows():
    en = english()
    rows = []
    for c in cases.CASES.values():
        cc = cases.case_cube(c.id)
        rows.append({"id": c.id, "set": c.set, "group": c.group, "sub": c.sub, "name": c.name, "label": c.label,
                     "en": en[c.id], "alg": c.alg, "cube": cube_row(cc), "key": flat(cases.case_key(c.set, cc)),
                     "states": len(set(cases._variants(c.set, cc))), "prob": cases.probabilities(c.set)[c.id]})
    return rows


def group_rows():
    out = {}
    for s in SETS:
        out[s] = [[group, [[sub, [c.id for c in sub_cases]] for sub, sub_cases in cases.subgroups_of(group_cases)]]
                  for group, group_cases in cases.groups_of(s)]
    return out


def alg_rows():
    algs = ["y U' L' U L", "U' F' U F", "R U R' x'", "R U R'", "", "x y z", "x2 R U R' U' y'", "z' M2 U M2 U2 M2 U M2", "r U R' U' r' F R F'",
            "(R U R' U')3", "R Q", "R (U", "y' R U R' U R U2 R'", "x R' U R' D2 R U' R' D2 R2 x'", "M E S", "Rw Uw Fw", "d R U R'",
            "z2 R U2 R' U' R U' R'", "x' y2 F R U R' U' F'"]
    rows = []
    for alg in algs:
        for two in (False, True):
            row = {"alg": alg, "two": two}
            try:
                row["cube"] = cube_row(cases.alg_cube(alg, two))
            except notation.NotationError as e:
                row["error"] = str(e)
                i18n.set_language("en")
                try:
                    cases.alg_cube(alg, two)
                except notation.NotationError as en:
                    row["error_en"] = str(en)
                i18n.set_language("it")
            rows.append(row)
    return rows


def state_rows():
    """Stati qualsiasi visti da ogni set: validi o no, chiave e numero di stati."""
    rng = random.Random(6001)
    rec = Recorder(6002)
    states = [CubieCube(), MOVE_CUBES[0], MOVE_CUBES[3], MOVE_CUBES[10], MOVE_CUBES[0].mul(MOVE_CUBES[9])]
    states += [random_cube(rng) for _ in range(12)]
    for cid in ("oll_27", "oll_20", "pll_Ua", "pll_Na", "cll_S_B", "coll_S_B", "coll_PBL_Diag", "zbll_T1_3", "zbll_PLL_E",
                "zbls_3_2", "zbls_41_1", "eg0_S_B", "eg1_Pi_4", "eg2_PBL_Adj", "eg0_PBL_Diag", "zbls_1_1"):
        states += [cases.case_cube(cid), cases.random_case_cube(cid, rec)]
    rows = []
    for cc in states:
        row = {"cube": cube_row(cc), "valid": [cases.valid_state(s, cc) for s in SETS]}
        if sorted(cc.cp) == list(range(8)):
            row["keys"] = [flat(cases.case_key(s, cc)) for s in SETS]
            row["counts"] = [len(set(cases._variants(s, cc))) for s in SETS]
        rows.append(row)
    return rows


def normalize_rows():
    """Il 2x2 girato in tutti i modi torna con l'angolo DBL al suo posto."""
    rng = random.Random(6003)
    rows = []
    turns = [[], [3, 14], [0, 11], [3, 14, 0, 11], [0, 11, 0, 11, 3, 14], [3, 14, 3, 14, 3, 14, 0, 11, 0, 11, 0, 11]]
    for _ in range(12):
        cc = random_cube(rng)
        cc = CubieCube(cc.cp, cc.co)
        for moves in turns:
            turned = cc.apply_moves(moves)
            rows.append({"cube": cube_row(turned), "out": cube_row(cases.normalize_2x2(turned))})
    return rows


def random_rows():
    rec = Recorder(6004)
    rng = random.Random(6005)
    rows = []
    ids = ["oll_27", "oll_20", "pll_Ua", "pll_Na", "cll_S_B", "coll_S_B", "coll_PBL_Diag", "zbll_T1_3", "zbll_PLL_E",
           "zbls_3_2", "zbls_41_1", "eg0_S_B", "eg1_Pi_4", "eg2_PBL_Adj"]
    by_set = {s: [c.id for c in cases.cases_of(s)] for s in SETS}
    for s in SETS:
        ids += rng.sample(by_set[s], 12)
    for cid in ids:
        for _ in range(3):
            cc = cases.random_case_cube(cid, rec)
            rows.append({"case": cid, "draws": rec.take(), "cube": cube_row(cc)})
    return rows


def extraction_rows():
    rec = Recorder(6006)
    rows = []

    def add(ids, mode, deck, means):
        deck = list(deck)
        before = list(deck)
        got = cases.next_case(ids, mode, rec, deck, means)
        rows.append({"ids": ids, "mode": mode, "deck": before, "deck_after": deck,
                     "means": [None if not math.isfinite(means.get(c, math.nan)) else means[c] for c in ids],
                     "draws": rec.take(), "case": got})
        return deck

    pll = ["pll_Ua", "pll_Ub", "pll_H", "pll_Z", "pll_T"]
    deck = []
    for _ in range(12):
        deck = add(pll, "deck", deck, {})
    add(["pll_Ua", "pll_T"], "deck", ["pll_Z", "pll_T"], {})
    add(["pll_Ua", "pll_T"], "deck", ["pll_Z", "pll_H"], {})
    add(["pll_Ua"], "deck", [], {})
    for _ in range(10):
        add(pll, "random", [], {})
        add(["pll_Ua", "pll_H"], "real", [], {})
        add(["oll_21", "oll_20", "oll_27", "oll_1"], "real", ["oll_1"], {})
        add(["eg1_S_1", "eg2_S_1", "eg0_S_B", "eg0_PBL_Diag"], "real", [], {})
        add(["pll_Ua", "boh", "pll_H"], "real", [], {})
        add(["pll_Ua", "pll_Ub", "pll_H"], "adaptive", [], {"pll_Ua": 2000.0, "pll_Ub": 1000.0})
        add(["pll_Ua", "pll_Ub", "pll_H"], "adaptive", [], {})
        add(["pll_Ua", "pll_Ub", "pll_H", "pll_Z"], "adaptive", [], {"pll_Ua": 2512.5, "pll_Ub": math.inf, "pll_Z": 1873.25})
        add(["pll_Ua", "pll_Ub"], "boh", [], {"pll_Ua": 1500.0, "pll_Ub": 4500.0, "pll_H": 100.0})
    return rows


def channel_rows():
    rows = [{"case": c, "top": t, "front": f, "channel": cases.case_channel(c, t, f)}
            for c, t, f in (("pll_Ua", "yellow", "green"), ("pll_Ua", "white", "red"), ("eg1_S_1", "blue", "orange"))]
    parsed = [[ch, list(cases.parse_case_channel(ch))]
              for ch in ("case:pll_Ua@v2-yellow-green", "case:pll_Ua@v2-white-red", "case:pll_Ua", "case:pll_Ua@yellow", "case:pll_Ua@",
                         "case:eg1_S_1@v2-blue", "case:@v2-red-green", "case:x@v2-", "case:x@v2", "case:a@b@c", "case:", "333")]
    return {"made": rows, "parsed": parsed}


def orientation_rows():
    rows = []
    for top in list(orientation.VECTORS) + ["viola"]:
        row = {"top": top, "fronts": orientation.fronts(top), "orders": {}}
        for front in orientation.VECTORS:
            try:
                row["orders"][front] = orientation.face_order(top, front)
            except (ValueError, KeyError):
                row["orders"][front] = None
        rows.append(row)
    i18n.set_language("en")
    importlib.reload(orientation)
    en = dict(orientation.COLORS)
    i18n.set_language("it")
    importlib.reload(orientation)
    return {"orders": rows, "names": [[c, name, en[c]] for c, name in orientation.COLORS.items()]}


def export():
    write("cases.json", {"sets": {s: cases.SET_NAMES[s] for s in SETS}, "two_by_two": sorted(cases.TWO_BY_TWO),
                         "cases": case_rows(), "groups": group_rows(), "algs": alg_rows(), "states": state_rows(),
                         "normalize": normalize_rows(), "random": random_rows(), "extraction": extraction_rows(),
                         "channels": channel_rows(), "orientation": orientation_rows()})
