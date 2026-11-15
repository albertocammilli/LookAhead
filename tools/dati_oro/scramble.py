"""Dati d'oro degli scrambler: tabelle dei risolutori, stati casuali e scramble.

Ogni scramble è registrato con le estrazioni casuali che lo hanno prodotto (`casuale.Recorder`):
il core in Rust le ripete e deve dare lo stesso scramble, oppure, dove la ricerca dipende dal
tempo (3x3), uno scramble che porta allo stesso stato.
"""
import os
import random
import shutil
import tempfile

import numpy as np

from .base import write
from .casuale import Recorder

from cstimerpro import cases  # noqa: E402
from cstimerpro.scramblers import cube3, non_wca, random_move, small, square1, training  # noqa: E402

CACHE = os.path.join(tempfile.gettempdir(), "lookahead_tabelle")


def cache_dir():
    """Tabelle dell'app Python in una cartella temporanea (copiate da quelle dell'utente, se ci
    sono, per non ricostruirle): la cartella dei dati veri non si tocca mai."""
    os.makedirs(CACHE, exist_ok=True)
    real = os.path.join(os.environ.get("APPDATA", ""), "LookAhead", "tables")
    if os.path.isdir(real):
        for name in os.listdir(real):
            if not os.path.exists(os.path.join(CACHE, name)):
                shutil.copy2(os.path.join(real, name), os.path.join(CACHE, name))
    return CACHE


def cube_row(cc):
    return [list(cc.cp), list(cc.co), list(cc.ep), list(cc.eo)]


def histogram(table, skip=None):
    a = np.asarray(table).astype(np.int64)
    if skip is not None:
        a = a[a != skip]
    return np.bincount(a).tolist()


# -- 3x3 ------------------------------------------------------------------------------------

def reached(scramble):
    """Lo stato a cui porta uno scramble del 3x3 e le mosse wide in fondo (3BLD)."""
    names = scramble.split()
    plain = [n for n in names if n in cube3.MOVE_NAMES]
    assert names[:len(plain)] == plain and len(plain) <= 21, scramble
    return cube3.SOLVED.apply_moves([cube3.MOVE_NAMES.index(n) for n in plain]), names[len(plain):]


def cube3_data(three):
    t = three.solver.t
    rng = random.Random(7001)
    coords = []
    for i in range(60):
        cc = cube3.random_cube(rng) if i >= 6 else cube3.SOLVED.apply_moves([rng.randrange(18) for _ in range(i)])
        tw, fl = cube3.twist_of(cc.co), cube3.flip_of(cc.eo)
        ss, ue, de = (cube3.combo_coord(cc.ep, f) for f in (8, 0, 4))
        cp = cube3.perm_rank(cc.cp)
        sl = ss // 24
        coords.append({"cube": cube_row(cc), "coords": [tw, fl, ss, ue, de, cp],
                       "prune": [int(t.p_ts[tw * cube3.N_SLICE + sl]), int(t.p_fs[fl * cube3.N_SLICE + sl]),
                                 int(t.p_tf[tw * cube3.N_FLIP + fl])]})
    phase2 = []
    for i in range(60):
        moves = [cube3.PHASE2_MOVES[rng.randrange(10)] for _ in range(rng.randrange(0, 30))]
        cc = cube3.SOLVED.apply_moves(moves)
        ss, ue, de = (cube3.combo_coord(cc.ep, f) for f in (8, 0, 4))
        cp, sp = cube3.perm_rank(cc.cp), ss % 24
        ud = int(t.ud_merge[ue, de % 24])
        phase2.append({"cube": cube_row(cc), "state": [cp, ud, sp], "prune": [int(t.p_cs[cp * 24 + sp]), int(t.p_es[ud * 24 + sp])]})
    rec = Recorder(7002)
    scrambles = []
    for i in range(50):
        bld = i % 2 == 1
        scr = three.generate_bld(rec) if bld else three.generate(rec)
        # la soluzione trovata dipende dal tempo: si registra lo stato a cui porta lo scramble
        cc, suffix = reached(scr)
        scrambles.append({"bld": bld, "draws": rec.take(), "cube": cube_row(cc), "suffix": suffix})
    return {"histograms": [histogram(x) for x in (t.p_ts, t.p_fs, t.p_tf, t.p_cs, t.p_es)], "coords": coords, "phase2": phase2,
            "scrambles": scrambles}


# -- puzzle piccoli -------------------------------------------------------------------------

def small_data(two, pyra, skewb):
    rng = random.Random(7003)
    out = {}
    for name, gen in (("222", two), ("pyram", pyra), ("skewb", skewb)):
        s = gen.solver
        dist = np.frombuffer(s.dist_bytes, dtype=np.uint8)
        walks = []
        for _ in range(40):
            moves = [rng.randrange(s.n_moves) for _ in range(rng.randrange(0, 25))]
            idx = 0
            for m in moves:
                idx = s.move(idx, m)
            walks.append({"moves": moves, "index": idx, "distance": s.distance(idx)})
        rec = Recorder(7004 + len(out))
        scrambles = []
        for _ in range(40):
            scr = gen.generate(rec)
            scrambles.append({"draws": rec.take(), "scramble": scr})
        out[name] = {"size": s.size, "moves": s.move_names, "inverse": [s.inverse_name(m) for m in range(s.n_moves)],
                     "histogram": histogram(dist, 255), "walks": walks, "scrambles": scrambles}
    # il 2x2 dagli angoli del 3x3 (casi del trainer, 2x2 senza barre)
    corners = []
    for _ in range(40):
        moves = [rng.choice((0, 1, 2, 3, 4, 5, 6, 7, 8)) for _ in range(rng.randrange(0, 20))]
        cc = cube3.SOLVED.apply_moves(moves)
        pstate = training.corners_to_2x2(cc)
        idx = two.solver.index_from_sticker_perm(pstate)
        best = two.best_exact(idx, max(two.solver.distance(idx), 9)) if len(corners) < 12 else None
        corners.append({"cube": cube_row(cc), "pstate": pstate, "index": idx, "distance": two.solver.distance(idx), "best": best})
    out["corners"] = corners
    return out


# -- Square-1 -------------------------------------------------------------------------------

def sq1_data(sq):
    t = sq.solver.t
    rec = Recorder(7010)
    states = []
    for _ in range(30):
        c = square1.random_cube(rec, t)
        states.append({"draws": rec.take(), "cube": [c.ul, c.ur, c.dl, c.dr, c.ml],
                       "solution": sq.solver.solve(c.copy())})
    scrambles = []
    for _ in range(40):
        scr = sq.generate(rec)
        scrambles.append({"draws": rec.take(), "scramble": scr})
    strings = [[moves, square1.moves_to_string(moves), square1.invert_moves(moves)]
               for moves in ([], [0], [0, 0], [1, 0, -3, 0, 5, -2, 0], [12, 0], [6, -6], [7, -9, 0, 11, -11], [0, 3, 0, 0, -6, 0, 3, 3],
                             [1, 2, 3, 0, -1, -2, -3], [12, -12, 0, 6])]
    return {"histograms": [histogram(t.shape_prun), histogram(t.sq_prun)], "states": states, "scrambles": scrambles, "strings": strings}


# -- random-move ----------------------------------------------------------------------------

def random_move_data():
    rec = Recorder(7020)
    out = {}
    for name, fn in (("444", random_move.scramble_444), ("minx", random_move.scramble_minx), ("clock", random_move.scramble_clock)):
        rows = []
        for _ in range(25):
            scr = fn(rec)
            rows.append({"draws": rec.take(), "scramble": scr})
        out[name] = rows
    out["444_short"] = []
    for length in (0, 1, 7):
        scr = random_move.scramble_444(rec, length)
        out["444_short"].append({"length": length, "draws": rec.take(), "scramble": scr})
    return out


# -- eventi non WCA -------------------------------------------------------------------------

def non_wca_data(three, two):
    rec = Recorder(7030)
    states = []
    for kind in ("333lsls", "333corners", "333edges", "222nobar"):
        for _ in range(25):
            if kind == "333lsls":
                cc = non_wca.partial_cube(rec)
            elif kind == "222nobar":
                cc = non_wca.no_bar_cube(rec)
            else:
                cc = non_wca.half_cube(kind, rec)
            states.append({"kind": kind, "draws": rec.take(), "cube": cube_row(cc)})
    scrambles = []
    for kind in ("333lsls", "333corners", "333edges", "222nobar"):
        for _ in range(20):
            scr = non_wca.generate(kind, rec, two if kind == "222nobar" else three)
            row = {"kind": kind, "draws": rec.take()}
            if kind == "222nobar":
                row["scramble"] = scr
            else:
                row["cube"] = cube_row(reached(scr)[0])
            scrambles.append(row)
    rng = random.Random(7031)
    bars = []
    for _ in range(40):
        colors = [rng.randrange(6) for _ in range(24)]
        bars.append([colors, non_wca.has_bar(colors)])
    bars.append([[f for f in range(6) for _ in range(4)], True])
    bars.append([[0, 1, 1, 0, 2, 3, 3, 2, 4, 5, 5, 4, 0, 1, 1, 0, 2, 3, 3, 2, 4, 5, 5, 4], False])
    return {"states": states, "scrambles": scrambles, "bars": bars}


# -- Algorithm trainer ----------------------------------------------------------------------

def training_data(two):
    rec = Recorder(7040)
    rng = random.Random(7041)
    ids = ["cll_S_B", "cll_PBL_Diag", "eg0_S_B", "eg1_Pi_4", "eg2_PBL_Adj", "eg0_PBL_Diag"]
    ids += rng.sample([c.id for c in cases.cases_of("cll")], 12) + rng.sample([c.id for c in cases.cases_of("eg")], 22)
    rows = []
    for cid in ids:
        for _ in range(2):
            scr = training.case_scramble(cid, rec, None, two)
            rows.append({"case": cid, "draws": rec.take(), "scramble": scr})
    merges = []
    for _ in range(40):
        moves = [rng.randrange(18) for _ in range(rng.randrange(0, 14))]
        merges.append([moves, training._merge(moves)])
    merges += [[m, training._merge(m)] for m in ([3, 5], [3, 3], [4, 3], [0, 3, 5, 0], [0, 3, 5, 2], [4, 4, 4], [3, 4, 5, 3])]
    openings = []
    for n in (0, 1, 4, 9):
        for _ in range(5):
            moves = training._random_opening(rec, n)
            openings.append({"n": n, "draws": rec.take(), "moves": moves})
    relabels = [[i, training._relabel(list(range(18)), swap)] for i, swap in enumerate(training.AXIS_SWAPS)]
    return {"two": rows, "merges": merges, "openings": openings, "relabels": relabels,
            "limits": [training.MIN_CASE_LENGTH, training.MAX_LENGTH, training.OPENING_MOVES, training.OPENING_TRIES]}


def export():
    cache = cache_dir()
    three = cube3.ThreeByThreeScrambler(cache)
    two = small.TwoByTwoScrambler(cache)
    pyra = small.PyraminxScrambler(cache)
    skewb = small.SkewbScrambler(cache)
    sq = square1.Square1Scrambler(cache)
    write("scramble.json", {"cube3": cube3_data(three), "small": small_data(two, pyra, skewb), "sq1": sq1_data(sq),
                            "random_move": random_move_data(), "non_wca": non_wca_data(three, two), "training": training_data(two)})
