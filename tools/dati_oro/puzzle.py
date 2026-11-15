"""Dati d'oro dei puzzle: geometria e permutazioni, notazione, Square-1, Clock, ricostruzioni."""
import numpy as np

from .base import write

from cstimerpro import i18n, recon  # noqa: E402
from cstimerpro.puzzles import clock, geometry, models, notation, square1  # noqa: E402

GEO = ["cube2", "cube3", "cube4", "pyraminx", "skewb", "megaminx"]


def points(a):
    return [[float(x) for x in p] for p in a]


def geometry_data():
    out = {}
    for kind in GEO:
        p = geometry.get_puzzle(kind)
        bases = {}
        for name, (md, steps) in p.turns.items():
            bases[name] = {"axis": [float(x) for x in md.axis], "threshold": float(md.threshold) if abs(md.threshold) < 1e8 else None,
                           "angle": float(md.angle), "order": md.order, "upper": None if np.isinf(md.upper) else float(md.upper),
                           "steps": steps, "moving": int(p.moving_mask(md).sum())}
        out[kind] = {
            "faces": list(p.face_names),
            "stickers": [{"face": s.face, "poly3": points(s.poly3), "poly2": points(s.poly2), "center": [float(x) for x in s.center]}
                         for s in p.stickers],
            "face_polys3": [points(f) for f in p.face_polys3], "face_polys2": [points(f) for f in p.face_polys2],
            "cut_planes": [[[float(x) for x in ax], float(d)] for ax, d in p.cut_planes],
            "solved": p.solved.tolist(),
            "perms": {name: perm.tolist() for name, perm in p.perms.items()},
            "turns": bases,
        }
    return out


def rotation_cases():
    out = []
    for kind, move, fraction in (("cube3", "R", 1.0), ("cube3", "U2'", 0.5), ("cube3", "M", 0.25), ("cube4", "3Rw'", 1.0),
                                 ("megaminx", "R++", 0.3), ("megaminx", "BL2'", 1.0), ("pyraminx", "u'", 0.5), ("skewb", "B", 1.0),
                                 ("cube2", "x", 0.75)):
        mask, matrix = geometry.get_puzzle(kind).turn_rotation(move, fraction)
        out.append({"kind": kind, "move": move, "fraction": fraction, "mask": mask.tolist(), "matrix": points(matrix)})
    return out


# -- notazione ------------------------------------------------------------------------------

TEXTS = {
    "cube3": ["R U R' U'", "R2 U2' R'2 R3 R4 R0 R5 R'3", "r u f d l b", "Rw Uw2 Fw' 2Rw 1Rw 0Rw", "3Rw", "4Rw", "M E S M2 E' S2'",
              "x y z x2 y' z2'", "(R U R' U')3", "(R U)' (R U)2' (R U)0", "[R U] ((R U)2 F)2", "R U // croce\nF2 D // f2l\n\n// solo commento\nx",
              "R, U; F", "R U R' U' // prima\r\nF // seconda", "RUR'U'", "R2'U", "", "   ", "R Q U", "R (U", "R ) U", "R U)", "2R", "R'' U",
              "R2 2", "Rw2' rw", "M3", "X", "R++", "\tR\tU ", "R U // a // b", "(R U R' U')100", "R'U'F'", "(((R)))", "R2'2", "Fw3 f3"],
    "cube2": ["R U R' U'", "Rw r x", "M", "3Rw", "R2 U2 F2", "(R U)3'"],
    "cube4": ["R U R' U'", "Rw Uw' 3Rw 3Uw2 3Fw'", "r u 2Rw", "M", "4Rw", "3Rw2' x y2", "3r"],
    "pyraminx": ["R U L B", "r u l b", "R' u' L2 b2", "R3 U4", "x", "F", "(R U)2 (r u)'", "R2' U'2"],
    "skewb": ["R U L B", "R' U' L2 B2", "x y z2", "F", "r", "(R U)3", "R3 x4 y3"],
    "megaminx": ["R++ D-- R-- D++ U", "R++ D++ U'", "U F R L D B BL BR DR DL DBR DBL", "U2 F2' R' L3 D4 B5", "BL2' DBR' DBL2", "R+ D-",
                 "R+++", "x", "M", "(R++ D--)2 U'", "(R++ D--)'", "U'2 BR'"],
    "sq1": ["(1,0) / (0,3) /", "(1, 0)/(-5 , 6) / (12,0)", "/ /", "(0,0)", "(13,-13) /", "(1,0", "(1;0)", "1,0", "(a,b)", "( 3 ,-3)",
            "(3,-3)2", "((1,0) /)2", "(1,0) / (2,0)'", "(-0,0) /", "(7,-7)"],
    "clock": ["UR3+"],
}


def notation_data():
    cases = []
    for kind, texts in TEXTS.items():
        for text in texts:
            row = {"kind": kind, "text": text}
            try:
                alg = notation.parse(text, kind)
                row.update(moves=alg.moves, lines=[list(x) for x in alg.lines], stm=notation.stm(alg.moves),
                           inverse=notation.invert(alg.moves))
            except notation.NotationError as e:
                row.update(token=e.token, message=str(e))
                i18n.set_language("en")
                try:
                    notation.parse(text, kind)
                except notation.NotationError as en:
                    row["message_en"] = str(en)
                i18n.set_language("it")
            cases.append(row)
    return cases


# -- Square-1 e Clock -----------------------------------------------------------------------

def sq1_scramble(rng, turns):
    """Scramble valido: giri a caso, e il taglio solo quando si può fare."""
    state = square1.Square1State()
    moves = []
    while sum(1 for m in moves if m == "/") < turns:
        top, bottom = int(rng.integers(-5, 7)), int(rng.integers(-5, 7))
        trial = square1.rotate(state, top, bottom)
        if (top or bottom) and square1.can_slash(trial):
            moves += [f"({top},{bottom})", "/"]
            state = square1.slash(trial)
    return " ".join(moves)


def sq1_row(state):
    return {"pieces": list(state.pieces), "slice_solved": state.slice_solved, "can_slash": square1.can_slash(state),
            "solved": square1.is_solved(state),
            "layers": [[[p, slot] for p, slot in square1.layer_pieces(state, layer)] for layer in (0, 1)]}


def sq1_data():
    rng = np.random.default_rng(4001)
    scrambles = [sq1_scramble(rng, int(rng.integers(1, 14))) for _ in range(40)]
    scrambles += ["", "(3,0)", "(0,3) (0,-3)", "(6,6)", "/", "/ /", "(1,0) /", "(1,0) / (-1,0)", "(3,0) / (-3,0) /", "(1,0) / / (-1,0)",
                  "(6,0) / (6,0) / (6,0) / (6,0) /", "(0,-1) / (1,1) / (-1,0)", "rotto", "(1,0) / (2,0) / (1,0)",
                  "(2,0) /", "(0,1) /", "(1,0) / (5,0) /", "(3,0) / (0,1) /", "(1,0) / boh", "(1,0) / (-1,0) / (2,2) /"]
    cases = []
    for text in scrambles:
        row = {"scramble": text}
        try:
            row["state"] = sq1_row(square1.apply(square1.Square1State(), text))
        except ValueError as e:
            row["error"] = str(e)
        cases.append(row)
    pieces = [{"piece": p, "corner": square1.is_corner(p), "colors": list(square1.piece_colors(p))} for p in range(16)]
    return {"cases": cases, "pieces": pieces, "turns": [[v, square1.norm_turn(v)] for v in range(-30, 31)],
            "azimuths": [[slot, list(square1.slot_azimuth(slot))] for slot in range(24)]}


def clock_scramble(rng):
    first = " ".join(f"{t}{int(rng.integers(0, 7))}{'+' if rng.random() < 0.5 else '-'}" for t in clock.TURNS)
    second = " ".join(f"{t}{int(rng.integers(0, 7))}{'+' if rng.random() < 0.5 else '-'}" for t in ("U", "R", "D", "L", "ALL"))
    pins = " ".join(p for p in ("UR", "DR", "DL", "UL") if rng.random() < 0.5)
    return f"{first} y2 {second} {pins}".strip()


def clock_data():
    rng = np.random.default_rng(4002)
    scrambles = [clock_scramble(rng) for _ in range(40)]
    scrambles += ["", "UR1+", "UR13+", "UR0-", "ALL6+ y2 ALL6+", "y2", "y2 y2", "UR DL", "U12+", "UR3", "UR+", "XX3+", "ur3+", "UR3+ boh",
                  "UR3+ UR3-", "D5- L2+ ALL11-", "UR1+ DR1+ DL1+ UL1+ U1+ R1+ D1+ L1+ ALL1+ UR DR DL UL"]
    cases = []
    for text in scrambles:
        row = {"scramble": text}
        try:
            s = clock.apply(clock.ClockState(), text)
            row.update(dials=list(s.dials), front=s.front_is_front)
        except ValueError as e:
            row["error"] = str(e)
        cases.append(row)
    return cases


# -- modelli e ricostruzioni ----------------------------------------------------------------

def random_moves(rng, kind, n):
    names = sorted(geometry.get_puzzle(kind).perms)
    return [names[int(i)] for i in rng.integers(0, len(names), n)]


def state_row(kind, state):
    if kind == "sq1":
        return {"pieces": list(state.pieces), "slice_solved": state.slice_solved}
    if kind == "clock":
        return {"dials": list(state.dials), "front": state.front_is_front}
    return {"stickers": state.tolist()}


def model_data():
    rng = np.random.default_rng(4003)
    cases = []
    for kind in GEO:
        for n in (0, 1, 5, 25):
            scramble = " ".join(random_moves(rng, kind, n))
            state = models.apply_scramble(kind, scramble)
            cases.append({"kind": kind, "scramble": scramble, "state": state_row(kind, state), "solved": bool(models.is_solved(kind, state))})
        for scramble in ("R BOH", "non esiste", "x y z x' y2 z'" if kind != "megaminx" and kind != "pyraminx" else "U U'"):
            state = models.apply_scramble(kind, scramble)
            cases.append({"kind": kind, "scramble": scramble, "state": state_row(kind, state), "solved": bool(models.is_solved(kind, state))})
    for scramble in ("(1,0) / (-1,0) /", "(3,0) / (-3,0) /", "(1,0) / (2,0) /", "boh", "/", "(6,6)"):
        state = models.apply_scramble("sq1", scramble)
        cases.append({"kind": "sq1", "scramble": scramble, "state": state_row("sq1", state), "solved": bool(models.is_solved("sq1", state))})
    for scramble in ("UR3+ y2 U2-", "UR12+", "boh", ""):
        state = models.apply_scramble("clock", scramble)
        cases.append({"kind": "clock", "scramble": scramble, "state": state_row("clock", state), "solved": bool(models.is_solved("clock", state))})
    return cases


def recon_data():
    rng = np.random.default_rng(4004)
    cases = []

    def add(kind, scramble, text, raw):
        info = recon.analyze(kind, scramble, text, raw)
        row = {"kind": kind, "scramble": scramble, "text": text, "raw": raw, "moves": info.alg.moves, "stm": info.stm,
               "tps": float(info.tps), "lines": [list(x) for x in info.lines], "solved": bool(info.solved), "error": info.error}
        i18n.set_language("en")
        row["error_en"] = recon.analyze(kind, scramble, text, raw).error
        i18n.set_language("it")
        cases.append(row)

    for kind in GEO:
        for n in (3, 12, 30):
            moves = [m for m in random_moves(rng, kind, n) if m[0] not in "xyz"]
            scramble = " ".join(moves)
            solution = notation.invert(moves)
            half = len(solution) // 2
            text = " ".join(solution[:half]) + " // prima parte\n" + " ".join(solution[half:]) + " // il resto"
            add(kind, scramble, text, 12340)
            add(kind, scramble, " ".join(solution[:-1]) if solution else "U", 9000)
            if kind in ("cube2", "cube3", "cube4", "skewb"):
                add(kind, scramble, " ".join(solution) + " x y2 z'", 15000)
            add(kind, scramble, " ".join(solution) + " boh", 15000)
    add("cube3", "R U R' U'", "U R U' R'", 0)
    add("cube3", "R U R' U'", "U R U' R'", -5)
    add("cube3", "R U R' U'", "", 5000)
    add("cube3", "R U R' U'", "   \n ", 5000)
    add("cube3", "scramble rotto", "x", 5000)
    add("cube3", "R U R' U'", "(U R U' R')", 2000)
    add("cube3", "R U", "// solo commenti\n// niente mosse", 2000)
    add("clock", "UR3+", "UR3-", 5000)
    add("sq1", "(1,0) / (-1,0) /", "/ (1,0) / (-1,0)", 8000)
    add("sq1", "(1,0) / (-1,0) /", "(1,0) /", 8000)
    add("sq1", "(3,0) / (-3,0) /", "/ (3,0) / (-3,0) // tutto", 8000)
    add("sq1", "(1,0) /", "(1,0) / boh", 8000)
    add("sq1", "", "/ /", 8000)
    add("megaminx", "R++ D-- U", "U' D++ R--", 60000)
    return cases


def export():
    write("puzzles.json", {"geometry": geometry_data(), "rotations": rotation_cases()})
    write("notation.json", {"notation": notation_data(), "sq1": sq1_data(), "clock": clock_data(), "models": model_data(),
                            "recon": recon_data()})
