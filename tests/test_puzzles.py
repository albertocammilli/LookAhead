"""Notazione delle mosse, modelli dei puzzle (4x4, Megaminx, Square-1, Clock), scramble dei
nuovi eventi e dei casi dell'allenamento. Senza interfaccia.

    py -m unittest tests.test_puzzles
"""

import math
import os
import random
import sys
import unittest
from collections import Counter

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from cstimerpro.cases import (CASES, TWO_BY_TWO, CubieCube, _variants, alg_cube, case_channel,  # noqa: E402
                              case_cube, case_key, cases_of, groups_of, next_case, parse_case_channel,
                              probabilities, random_case_cube, subgroups_of, valid_state)
from cstimerpro.paths import cache_dir  # noqa: E402
from cstimerpro.puzzles import clock, square1  # noqa: E402
from cstimerpro.puzzles.geometry import get_puzzle  # noqa: E402
from cstimerpro.puzzles.models import apply_moves, apply_scramble, is_solved, solved_state  # noqa: E402
from cstimerpro.puzzles.notation import NotationError, invert, parse, stm  # noqa: E402
from cstimerpro.scramblers import random_move  # noqa: E402

GEO_ORDERS = {"cube2": 4, "cube3": 4, "cube4": 4, "pyraminx": 3, "skewb": 3, "megaminx": 5}


def f2l_solved(cc, corners_only=False):
    """Primi due strati risolti (per il CLL solo gli angoli dello strato sotto)."""
    ok = cc.cp[4:] == [4, 5, 6, 7] and cc.co[4:] == [0] * 4
    return ok if corners_only else ok and cc.ep[4:] == list(range(4, 12)) and cc.eo[4:] == [0] * 8


def same(kind, a, b):
    p = get_puzzle(kind)
    return np.array_equal(p.apply(p.solved_state(), a), p.apply(p.solved_state(), b))


class NotationTests(unittest.TestCase):
    def test_cube_suffixes_and_wide_moves(self):
        self.assertEqual(parse("R2' U'2 r x' R3 F1 Rw2", "cube3").moves, ["R2", "U2", "Rw", "x'", "R'", "F", "Rw2"])
        self.assertEqual(parse("R4 U0", "cube3").moves, [])                 # mosse che non fanno nulla
        self.assertEqual(parse("3Rw' Uw", "cube4").moves, ["3Rw'", "Uw"])
        with self.assertRaises(NotationError):
            parse("3Rw", "cube3")                                            # solo dal 4x4
        with self.assertRaises(NotationError):
            parse("M", "cube4")                                              # slice solo sul 3x3

    def test_groups_repeat_and_invert(self):
        self.assertEqual(parse("(R U R' U')2", "cube3").moves, ["R", "U", "R'", "U'"] * 2)
        self.assertEqual(parse("(R U)'", "cube3").moves, ["U'", "R'"])
        self.assertEqual(parse("((R U)2 D)2", "cube3").moves, ["R", "U", "R", "U", "D"] * 2)
        with self.assertRaises(NotationError) as err:
            parse("(R U", "cube3")
        self.assertEqual(err.exception.token, "(")
        with self.assertRaises(NotationError) as err:
            parse("R U Q2 F", "cube3")
        self.assertEqual(err.exception.token, "Q2")

    def test_lines_are_phases_named_by_their_comment(self):
        alg = parse("y2 // ispezione\nR U R' // cross\n\nU R U' R' // f2l\n// fine", "cube3")
        self.assertEqual(alg.moves, ["y2", "R", "U", "R'", "U", "R", "U'", "R'"])
        self.assertEqual(alg.lines, [("ispezione", 0, 1), ("cross", 1, 4), ("f2l", 4, 8), ("fine", 8, 8)])
        self.assertEqual(stm(alg.moves), 7)                                  # le rotazioni non contano

    def test_other_puzzles(self):
        self.assertEqual(parse("U l' B2 r", "pyraminx").moves, ["U", "l'", "B'", "r"])
        self.assertEqual(parse("R U' x2", "skewb").moves, ["R", "U'", "x2"])
        self.assertEqual(parse("R++ D-- U'\nBL2' DBR", "megaminx").moves, ["R++", "D--", "U'", "BL2'", "DBR"])
        self.assertEqual(parse("(1,0) / (-3,3)/(13,0) (0,0) (-6,6)", "sq1").moves,
                         ["(1,0)", "/", "(-3,3)", "/", "(1,0)", "(6,6)"])
        self.assertEqual(stm(parse("(1,0) / (-3,3) /", "sq1").moves), 4)

    def test_invert(self):
        self.assertEqual(invert(["R", "U2", "R'", "x"]), ["x'", "R", "U2'", "R'"])
        self.assertEqual(invert(["R++", "U'", "/", "(1,-3)"]), ["(-1,3)", "/", "U", "R--"])


class GeometryTests(unittest.TestCase):
    def test_every_move_is_undone_by_its_inverse(self):
        for kind in GEO_ORDERS:
            p = get_puzzle(kind)
            solved = p.solved_state()
            for name in p.perms:
                back = parse(" ".join(invert([name])), kind).moves
                self.assertTrue(np.array_equal(p.apply(solved, [name] + back), solved), (kind, name))

    def test_move_orders(self):
        for kind, order in GEO_ORDERS.items():
            p = get_puzzle(kind)
            solved = p.solved_state()
            bases = [n for n in p.perms if not n.endswith(("'", "2")) or n.endswith(("++", "--"))]
            self.assertTrue(bases)
            for name in bases:
                n = 4 if name in ("x", "y", "z") else order              # le rotazioni sono sempre di 90°
                self.assertFalse(np.array_equal(p.apply(solved, [name]), solved), (kind, name))
                self.assertTrue(np.array_equal(p.apply(solved, [name] * n), solved), (kind, name))

    def test_slices_and_wide_moves(self):
        self.assertTrue(same("cube3", ["M"], ["R", "L'", "x'"]))
        self.assertTrue(same("cube3", ["Rw"], ["L", "x"]))
        self.assertTrue(same("cube4", ["Rw", "x'"], ["Lw"]))
        self.assertTrue(same("cube4", ["3Rw"], ["L", "x"]))
        self.assertTrue(same("cube2", ["Rw"], ["x"]))

    def test_megaminx_pochmann_moves(self):
        # R++ gira tutto tranne la faccia L di 2/5: cinque volte è il puzzle di partenza
        self.assertTrue(same("megaminx", ["R++"] * 2, ["R--"] * 3))
        self.assertTrue(same("megaminx", ["D++", "D--"], []))
        self.assertFalse(is_solved("megaminx", apply_scramble("megaminx", "R++ D-- U")))


class ModelsTests(unittest.TestCase):
    def test_solved_in_any_orientation(self):
        for kind in ("cube2", "cube3", "cube4", "skewb"):
            self.assertTrue(is_solved(kind, apply_moves(kind, solved_state(kind), ["x", "y"])), kind)
            self.assertFalse(is_solved(kind, apply_moves(kind, solved_state(kind), ["R"])), kind)
        self.assertTrue(is_solved("sq1", solved_state("sq1")))
        self.assertTrue(is_solved("clock", solved_state("clock")))

    def test_unreadable_scramble_shows_the_solved_puzzle(self):
        self.assertTrue(is_solved("cube3", apply_scramble("cube3", "R U Q")))
        self.assertTrue(is_solved("sq1", apply_scramble("sq1", "(2,0) /")))          # "/" impossibile
        self.assertFalse(is_solved("sq1", apply_scramble("sq1", "(3,0) /")))
        with self.assertRaises(ValueError):
            apply_moves("cube3", solved_state("cube3"), ["Q"])


class Square1Tests(unittest.TestCase):
    def test_slash_needs_both_cuts_free(self):
        st = square1.Square1State()
        self.assertTrue(square1.can_slash(square1.rotate(st, 1, 0)))       # spigolo e angolo, allineati
        self.assertFalse(square1.can_slash(square1.rotate(st, 2, 0)))      # un angolo sul taglio
        self.assertFalse(square1.can_slash(square1.rotate(st, 0, 1)))
        with self.assertRaises(square1.IllegalMove):
            square1.apply(st, "(2,0) /")
        twice = square1.slash(square1.slash(st))
        self.assertEqual(twice, st)

    def test_solved_up_to_layer_turns(self):
        st = square1.Square1State()
        self.assertTrue(square1.is_solved(square1.rotate(st, 3, -3)))
        self.assertFalse(square1.is_solved(square1.slash(st)))              # strato centrale girato
        mixed = square1.apply(st, "(1,0) / (-1,0) / (0,3) /")
        self.assertFalse(square1.is_solved(mixed))
        for layer in (0, 1):
            pieces = square1.layer_pieces(mixed, layer)
            self.assertEqual(sum(2 if square1.is_corner(p) else 1 for p, _ in pieces), 12)

    def test_piece_colors(self):
        self.assertEqual(square1.piece_colors(0), ("U", "F", "L"))
        self.assertEqual(square1.piece_colors(1), ("U", "L"))
        self.assertEqual(len(square1.piece_colors(9)), 3)
        self.assertEqual(square1.piece_colors(8)[0], "D")


class Square1DrawingTests(unittest.TestCase):
    """Ordine di disegno dello Square-1 in 3D: prima i pezzi dall'altra parte dei piani che
    li separano (strati, taglio durante "/")."""

    @staticmethod
    def drawn_centers(R, turn=None):
        from PyQt6.QtGui import QColor
        from cstimerpro.ui.puzzle_draw import sq1_draw_order, sq1_pieces
        pieces = sq1_pieces(square1.Square1State(), [QColor("#ffffff")] * 6, turn)
        drawn = sq1_draw_order(R, pieces, bool(turn and turn[2]))
        # centro di ogni pezzo nel riferimento del puzzle (le facce arrivano girate verso chi guarda)
        return [np.mean([poly.mean(axis=0) for poly, _ in faces], axis=0) @ R for faces in drawn]

    @staticmethod
    def levels(centers):
        return [0 if c[1] > 0.3 else 2 if c[1] < -0.3 else 1 for c in centers]

    def test_layers_from_above_and_below(self):
        from cstimerpro.ui.puzzle_view import view_matrix
        levels = self.levels(self.drawn_centers(view_matrix(-35.0, 28.0)))     # da sopra
        self.assertEqual(levels, sorted(levels, reverse=True))                  # sotto, centro, sopra
        levels = self.levels(self.drawn_centers(view_matrix(-35.0, -28.0)))    # da sotto
        self.assertEqual(levels, sorted(levels))

    def test_slash_draws_the_far_half_first(self):
        from cstimerpro.ui.puzzle_draw import SQ1_TWIST_AXIS
        from cstimerpro.ui.puzzle_view import view_matrix
        R = view_matrix(-35.0, 28.0)
        eye_side = (R.T @ np.array([0.0, 0.0, 10.0])) @ SQ1_TWIST_AXIS > 0
        near = [int((c @ SQ1_TWIST_AXIS > 0) == eye_side) for c in self.drawn_centers(R, turn=(0.0, 0.0, 0.5))]
        self.assertEqual(near, sorted(near))                   # la metà vicina tutta dopo l'altra
        self.assertEqual(set(near), {0, 1})


class ClockTests(unittest.TestCase):
    def test_moves_and_flip(self):
        st = clock.apply_move(clock.ClockState(), "UR1+")
        self.assertEqual(st.dials[:9], (0, 1, 1, 0, 1, 1, 0, 0, 0))
        self.assertEqual(st.dials[9], 11)                   # l'angolo dietro gira al contrario
        st = clock.apply_move(st, "UR1-")
        self.assertEqual(st, clock.ClockState())
        flipped = clock.apply_move(clock.apply_move(clock.ClockState(), "ALL3+"), "y2")
        self.assertFalse(flipped.front_is_front)
        self.assertEqual(flipped.dials[9:], (3,) * 9)
        self.assertEqual(clock.apply(clock.ClockState(), "UR1+ UR DL"), clock.apply_move(clock.ClockState(), "UR1+"))

    def test_wca_scramble_format(self):
        rng = random.Random(4)
        for _ in range(20):
            moves = random_move.scramble_clock(rng).split()
            self.assertEqual(len(moves), 15)
            self.assertEqual(moves[9], "y2")
            names = [m.rstrip("0123456789+-") for m in moves if m != "y2"]
            self.assertEqual(names, list(random_move.CLOCK_FRONT) + list(random_move.CLOCK_BACK))
            for m in moves:
                if m != "y2":
                    amount = int(m.rstrip("+-")[len(m.rstrip("0123456789+-")):]) * (1 if m[-1] == "+" else -1)
                    self.assertTrue(-5 <= amount <= 6, m)
        self.assertFalse(is_solved("clock", apply_scramble("clock", random_move.scramble_clock(rng))))


class RandomMoveTests(unittest.TestCase):
    def test_444(self):
        rng = random.Random(1)
        axis = {"U": 0, "D": 0, "R": 1, "L": 1, "F": 2, "B": 2}
        for _ in range(30):
            moves = random_move.scramble_444(rng).split()
            self.assertEqual(len(moves), 40)
            self.assertEqual(parse(" ".join(moves), "cube4").moves, moves)
            self.assertTrue(all(m.rstrip("2'") in ("U", "D", "R", "L", "F", "B", "Uw", "Rw", "Fw") for m in moves))
            # sullo stesso asse ogni strato una volta sola, finché non si cambia asse
            run: list[str] = []
            for m in moves:
                layer = m.rstrip("2'")
                if run and axis[run[-1][0]] != axis[layer[0]]:
                    run = []
                self.assertNotIn(layer, run, moves)
                run.append(layer)

    def test_megaminx(self):
        rng = random.Random(2)
        for _ in range(20):
            lines = random_move.scramble_minx(rng).split("\n")
            self.assertEqual(len(lines), 7)
            for line in lines:
                moves = line.split()
                self.assertEqual(len(moves), 11)
                self.assertEqual([m[0] for m in moves[:10]], ["R", "D"] * 5)
                self.assertEqual(moves[10], "U" if moves[9] == "D++" else "U'")
            self.assertEqual(len(parse("\n".join(lines), "megaminx").moves), 77)


class Square1ScramblerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from cstimerpro.scramblers.square1 import Square1Scrambler
        cls.gen = Square1Scrambler(None)            # tabelle in memoria (~1,5 s)

    def test_scramble_reaches_the_random_state(self):
        from cstimerpro.scramblers.square1 import FullCube, invert_moves, moves_to_string, random_cube
        rng = random.Random(7)
        for _ in range(3):
            target = random_cube(rng, self.gen.solver.t)
            scr = moves_to_string(invert_moves(self.gen.solver.solve(target.copy())))
            cube = FullCube()
            for move in parse(scr, "sq1").moves:
                if move == "/":
                    cube.do_move(0)
                    continue
                top, bottom = (int(x) for x in move[1:-1].split(","))
                if top % 12:
                    cube.do_move(top % 12)
                if bottom % 12:
                    cube.do_move(-(bottom % 12))
            self.assertEqual(cube, target, scr)

    def test_scramble_is_legal_in_the_tnoodle_model(self):
        rng = random.Random(8)
        for _ in range(3):
            scr = self.gen.generate(rng)
            self.assertRegex(scr, r"^\(-?\d,-?\d\)")
            moves = parse(scr, "sq1").moves
            state = square1.apply(square1.Square1State(), moves)           # nessuna "/" impossibile
            self.assertFalse(square1.is_solved(state))
            self.assertTrue(square1.is_solved(square1.apply(state, invert(moves))))


# (casi, stati possibili tranne quelli già risolti): la somma degli stati dei casi li copre tutti
SET_SIZES = {
    "oll": (57, 27 * 8 - 1),                     # orientamenti di angoli e spigoli
    "pll": (21, 24 * 24 // 2 - 4),               # permutazioni con la stessa parità; risolto: 4 AUF
    "coll": (42, 24 * 27 - 4),                   # angoli dell'ultimo strato
    "zbls": (302, 15 * 10 * 8 - 8),              # angolo e spigolo della coppia, orientamento degli spigoli
    "zbll": (493, 24 * 27 * 24 // 2 - 4),        # ultimo strato con gli spigoli orientati
    "cll": (42, 24 * 27 - 4),
    "eg": (128, 24 * 24 * 27 - 16),              # strato sotto fatto ma non permutato
}


class CaseTests(unittest.TestCase):
    def test_every_set_is_complete_and_distinct(self):
        for set_, (total, states) in SET_SIZES.items():
            cases = cases_of(set_)
            self.assertEqual(len(cases), total, set_)
            keys = {case_key(set_, case_cube(c.id)) for c in cases}
            self.assertEqual(len(keys), total, set_)
            self.assertEqual(sum(len(g) for _, g in groups_of(set_)), total)
            self.assertEqual(sum(len(set(_variants(set_, case_cube(c.id)))) for c in cases), states, set_)
            for c in cases:
                self.assertTrue(valid_state(set_, case_cube(c.id)), c.id)
                if set_ in ("oll", "pll", "cll"):
                    self.assertTrue(f2l_solved(case_cube(c.id), corners_only=set_ == "cll"), c.id)

    def test_imported_group_names_have_a_translation(self):
        # gruppi e sottogruppi scritti in italiano nei JSON (ZBLS, "Angoli orientati") passano da tr
        import json
        from cstimerpro.cases import ALGSET_DIR
        catalog = json.loads((ALGSET_DIR.parents[1] / "locales" / "en.json").read_text(encoding="utf-8"))
        italian = ("angol", "spigol", "orientat", "sopra", "nello", "senza", "solo")
        for set_ in ("coll", "zbls", "zbll", "eg"):
            rows = json.loads((ALGSET_DIR / f"{set_}.json").read_text(encoding="utf-8"))["cases"]
            for _cid, group, sub, _name, _alg in rows:
                for label in (group, sub):
                    if label and any(w in label.lower() for w in italian):
                        self.assertIn(label, catalog, f"{set_}: {label}")

    def test_imported_sets_are_organized(self):
        self.assertEqual([g for g, _ in groups_of("eg")], ["EG-0", "EG-1", "EG-2"])
        self.assertEqual([len(c) for _, c in groups_of("eg")], [42, 43, 43])
        zbll = dict(groups_of("zbll"))
        self.assertEqual([s for s, _ in subgroups_of(zbll["T"])], [f"T{i}" for i in range(1, 7)])
        self.assertEqual([len(c) for _, c in subgroups_of(zbll["T"])], [12] * 6)
        self.assertEqual(len(zbll["H"]), 40)
        self.assertEqual(len(zbll["PLL"]), 21)
        for sub, cases in subgroups_of(zbll["Sune"]):             # un sottogruppo = un caso COLL
            self.assertEqual(len({case_key("coll", case_cube(c.id)) for c in cases}), 1, sub)
        # i COLL hanno il nome del CLL con gli stessi angoli
        self.assertEqual(CASES["coll_S_B"].name, CASES["cll_S_B"].name)
        self.assertEqual(case_key("coll", case_cube("coll_S_B")), case_key("cll", case_cube("cll_S_B")))
        where_names = {(False, False): "Angolo e spigolo sopra", (False, True): "Angolo sopra, spigolo nello slot",
                       (True, False): "Angolo nello slot, spigolo sopra", (True, True): "Angolo e spigolo nello slot"}
        for c in cases_of("zbls"):                                 # il gruppo dice dov'è la coppia
            cc = case_cube(c.id)
            self.assertEqual(c.group, where_names[(cc.cp.index(4) == 4, cc.ep.index(8) == 8)], c.id)
        self.assertEqual(CASES["zbll_T1_3"].label, "T1-3")
        self.assertEqual(CASES["cll_S_B"].label, "Sune B")

    def test_eg_layers(self):
        """EG-0/1/2: strato sotto a posto, con uno scambio adiacente o diagonale."""
        def d_perm(cc):
            d = [p - 4 for p in cc.cp[4:]]
            if any(all(d[i] == (i + k) % 4 for i in range(4)) for k in range(4)):
                return "-"
            return "Diag" if any(all(d[i] == (k - i) % 4 for i in range(4)) for k in range(4)) else "Adj"
        for c in cases_of("eg"):
            self.assertEqual(d_perm(case_cube(c.id)), {"EG-0": "-", "EG-1": "Adj", "EG-2": "Diag"}[c.group], c.id)
        self.assertEqual(CASES["eg0_S_B"].alg, CASES["cll_S_B"].alg)

    def test_rotations_at_the_start_of_an_algorithm(self):
        """Con "y U' L' U L" si inserisce da davanti a destra: la rotazione vale prima delle mosse."""
        self.assertTrue(valid_state("zbls", alg_cube("y U' L' U L")))
        self.assertEqual(alg_cube("y U' L' U L").cp, alg_cube("U' F' U F").cp)
        self.assertEqual(alg_cube("R U R' x'").cp, alg_cube("R U R'").cp)          # alla fine non conta
        two = alg_cube("y' R U R' U R U2 R'", two_by_two=True)
        self.assertEqual((two.cp[6], two.co[6]), (6, 0))

    def test_case_channels(self):
        # i colori scelti fanno parte del canale (anteprima), il caso si rilegge sempre
        self.assertEqual(case_channel("pll_Ua", "yellow"), "case:pll_Ua@v2-yellow-green")
        self.assertEqual(case_channel("pll_Ua", "white", "red"), "case:pll_Ua@v2-white-red")
        self.assertNotEqual(case_channel("pll_Ua", "white"), case_channel("pll_Ua", "yellow"))
        for top in ("white", "yellow"):
            self.assertEqual(parse_case_channel(case_channel("eg1_S_1", top)), ("eg1_S_1", top))
        self.assertEqual(parse_case_channel("case:pll_Ua"), ("pll_Ua", "white"))      # vecchio formato

    def test_probabilities(self):
        for set_ in SET_SIZES:
            self.assertAlmostEqual(sum(probabilities(set_).values()), 1.0)
        eg = probabilities("eg")
        by_group = {g: sum(eg[c.id] for c in cases) for g, cases in groups_of("eg")}
        self.assertAlmostEqual(by_group["EG-1"] / by_group["EG-2"], 4)         # 16 scambi adiacenti, 4 diagonali
        pll = probabilities("pll")
        self.assertAlmostEqual(pll["pll_Ua"] / pll["pll_H"], 4)
        self.assertAlmostEqual(pll["pll_E"] / pll["pll_H"], 2)
        oll = probabilities("oll")
        self.assertAlmostEqual(oll["oll_21"] / oll["oll_20"], 2)
        self.assertAlmostEqual(oll["oll_27"] / oll["oll_20"], 4)

    def test_random_state_keeps_the_case(self):
        rng = random.Random(3)
        for cid in ("oll_27", "oll_20", "pll_Ua", "pll_Na", "cll_S_B", "coll_S_B", "coll_PBL_Diag", "zbll_T1_3",
                    "zbll_PLL_E", "zbls_3_2", "zbls_41_1", "eg0_S_B", "eg1_Pi_4", "eg2_PBL_Adj"):
            set_ = CASES[cid].set
            seen = set()
            for _ in range(8):
                cc = random_case_cube(cid, rng)
                self.assertEqual(case_key(set_, cc), case_key(set_, case_cube(cid)), cid)
                self.assertTrue(valid_state(set_, cc), cid)
                seen.add((tuple(cc.cp), tuple(cc.co), tuple(cc.ep)))
            self.assertGreater(len(seen), 1, cid)                  # lo stato cambia davvero

    def test_times_by_case(self):
        from cstimerpro.cases import case_means, values_by_case
        cases = ["pll_H", "", "pll_H", "pll_Ua", "boh", "pll_Ua"]
        vals = [1000, 5, 3000, math.inf, 7, math.inf]
        self.assertEqual(values_by_case(cases, vals), {"pll_H": [1000.0, 3000.0], "pll_Ua": [math.inf, math.inf]})
        self.assertEqual(case_means(cases, vals), {"pll_H": (2000.0, 2), "pll_Ua": (math.inf, 2)})

    def test_extraction(self):
        rng = random.Random(5)
        ids = ["pll_Ua", "pll_Ub", "pll_H", "pll_Z", "pll_T"]
        deck: list[str] = []
        for _ in range(3):                         # tutti prima di ripetere, a ogni giro
            self.assertEqual(sorted(next_case(ids, "deck", rng, deck, {}) for _ in ids), sorted(ids))
        # i casi tolti dalla scelta spariscono anche dal giro in corso
        deck[:] = ["pll_Z", "pll_T"]
        self.assertEqual(next_case(["pll_Ua", "pll_T"], "deck", rng, deck, {}), "pll_T")
        real = Counter(next_case(["pll_Ua", "pll_H"], "real", rng, [], {}) for _ in range(2000))
        self.assertGreater(real["pll_Ua"], 2.5 * real["pll_H"])
        means = {"pll_Ua": 2000.0, "pll_Ub": 1000.0}
        adaptive = Counter(next_case(["pll_Ua", "pll_Ub", "pll_H"], "adaptive", rng, [], means) for _ in range(3000))
        self.assertGreater(adaptive["pll_H"], adaptive["pll_Ua"])           # mai fatto: il più probabile
        self.assertGreater(adaptive["pll_Ua"], 2 * adaptive["pll_Ub"])      # il più lento prima del veloce


class CaseScrambleTests(unittest.TestCase):
    """Lo scramble di un caso, fatto con il giallo sopra e il verde davanti, dà proprio quel caso."""

    @classmethod
    def setUpClass(cls):
        from cstimerpro.scramblers.cube3 import ThreeByThreeScrambler
        from cstimerpro.scramblers.small import TwoByTwoScrambler
        cls.three = ThreeByThreeScrambler(cache_dir())
        cls.two = TwoByTwoScrambler(cache_dir())

    def check(self, cid, rng):
        from cstimerpro.scramblers.cube3 import MOVE_NAMES, SOLVED
        from cstimerpro.scramblers.training import case_scramble
        scr = case_scramble(cid, rng, self.three, self.two)
        cc = SOLVED.apply_moves([MOVE_NAMES.index(m) for m in scr.split()])
        set_ = CASES[cid].set
        if set_ in TWO_BY_TWO:
            cc = CubieCube(cc.cp, cc.co)
        self.assertEqual(case_key(set_, cc), case_key(set_, case_cube(cid)), (cid, scr))
        self.assertTrue(valid_state(set_, cc), (cid, scr))
        return scr

    def test_cases(self):
        rng = random.Random(11)
        for cid in ("oll_1", "oll_27", "oll_57", "pll_Ua", "pll_Gd", "pll_V", "cll_S_B", "cll_PBL_Diag"):
            self.check(cid, rng)
        for cid in random.Random(12).sample(sorted(c.id for c in cases_of("cll")), 6):
            self.check(cid, rng)

    def test_3x3_case_scrambles_look_like_scrambles(self):
        # non l'algoritmo al contrario: una sequenza lunga come uno scramble, su tutte le facce
        rng = random.Random(21)
        for cid in ("pll_H", "pll_Ua", "pll_T", "oll_27", "coll_S_B", "zbll_T1_3"):
            scr = self.check(cid, rng)
            self.assertGreaterEqual(len(scr.split()), 16, (cid, scr))
            self.assertLessEqual(len(scr.split()), 21, (cid, scr))
            self.assertGreaterEqual(len({m[0] for m in scr.split()}), 4, (cid, scr))

    def test_new_sets(self):
        """Lo strato risolto resta sotto: il caso compare sopra qualunque siano i colori scelti,
        che cambiano solo il canale (le mosse sono le stesse)."""
        rng = random.Random(13)
        pick = random.Random(14)
        for set_ in ("coll", "zbls", "zbll", "eg"):
            for cid in pick.sample(sorted(c.id for c in cases_of(set_)), 2):
                for top in ("white", "yellow"):
                    self.assertEqual(parse_case_channel(case_channel(cid, top))[0], cid)
                    scr = self.check(cid, rng)
                    faces = {m[0] for m in scr.split()}
                    if set_ == "eg":                    # 2x2: solo U R F
                        self.assertLessEqual(faces, set("URF"), scr)
                    else:
                        self.assertLessEqual(len(scr.split()), 21, scr)


if __name__ == "__main__":
    unittest.main()
