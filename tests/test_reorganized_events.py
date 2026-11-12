"""Vincoli degli scramble e migrazione delle funzioni eliminate."""

import json
import os
import random
import tempfile
import unittest

from cstimerpro.competition import CompetitionStore
from cstimerpro.model import REMOVED_COPY, Store
from cstimerpro.puzzles.geometry import get_puzzle
from cstimerpro.scramblers.cube3 import MOVE_NAMES, SOLVED, parity
from cstimerpro.scramblers.non_wca import generate, half_cube, has_bar, no_bar_cube, partial_cube
from cstimerpro.scramblers.training import corners_to_2x2


class RemovedDataTests(unittest.TestCase):
    def test_phases_are_removed_from_primary_and_backup_and_not_resurrected(self):
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "sessions.json")
            data = {"current": "old", "sessions": [
                {"id": "old", "kind": "phases", "event": "333", "solves": [[9000, 0, "", 1, ""]]},
                {"id": "keep", "event": "222", "solves": [[5000, 0, "R", 2, "keep", {"splits": [5000]}]]},
                {"id": "trainer", "event": "333", "kind": "training", "training": {"set": "pll"}, "solves": []},
            ]}
            for file in (path, path + ".bak"):
                with open(file, "w", encoding="utf-8") as f:
                    json.dump(data, f)
            store = Store(path)
            self.assertEqual([s.id for s in store.sessions], ["keep", "trainer"])
            self.assertEqual(store.current_id, "keep")
            self.assertEqual(store.current.solves[0].raw, 5000)
            for file in (path, path + ".bak"):
                with open(file, encoding="utf-8") as f:
                    cleaned = json.load(f)
                self.assertEqual([s["id"] for s in cleaned["sessions"]], ["keep", "trainer"])
                self.assertNotIn("splits", cleaned["sessions"][0]["solves"][0][5])
            os.remove(path)
            self.assertEqual([s.id for s in Store(path).sessions], ["keep", "trainer"])

    def test_cross_and_f2l_sessions_are_removed_after_a_copy(self):
        # senza la rimozione diventerebbero sessioni 3x3 (evento sconosciuto = 3x3)
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "sessions.json")
            data = {"current": "cross", "sessions": [
                {"id": "cross", "event": "333cross", "solves": [[2000, 0, "R", 1, ""]]},
                {"id": "f2l", "event": "333f2l", "solves": [[7000, 0, "R", 2, ""]]},
                {"id": "lsll", "event": "333lsls", "name": "LSLS", "solves": [[4000, 0, "R", 3, ""]]},
                {"id": "keep", "event": "333", "solves": [[9000, 0, "R", 4, ""]]},
            ]}
            for file in (path, path + ".bak"):
                with open(file, "w", encoding="utf-8") as f:
                    json.dump(data, f)
            store = Store(path)
            self.assertEqual([(s.id, s.event) for s in store.sessions], [("lsll", "333lsls"), ("keep", "333")])
            self.assertEqual(store.current_id, "lsll")
            for file in (path, path + ".bak"):
                with open(file, encoding="utf-8") as f:
                    self.assertEqual([s["id"] for s in json.load(f)["sessions"]], ["lsll", "keep"])
            copy = os.path.join(folder, REMOVED_COPY)
            with open(copy, encoding="utf-8") as f:
                self.assertEqual(json.load(f), data)                    # la copia ha ancora tutto
            # un backup vecchio ripristinato dopo: via le sessioni, la copia resta quella
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"sessions": data["sessions"][:1]}, f)
            self.assertEqual([s.event for s in Store(path).sessions], ["333"])
            with open(copy, encoding="utf-8") as f:
                self.assertEqual(json.load(f), data)

    def test_all_removed_sessions_leave_a_usable_default(self):
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "sessions.json")
            with open(path, "w") as f:
                json.dump({"sessions": [{"id": "old", "kind": "phases"}], "current": "old"}, f)
            store = Store(path)
            self.assertTrue(store.current.is_normal)
            self.assertEqual(store.current.solves, [])

    def test_challenges_are_removed_but_competitions_remain(self):
        from cstimerpro.competition import Round
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "competitions.json")
            normal = Round("keep", 1, "333", "ao5", "Gara", "Finale", "", 0, 600000, [])
            old = normal.to_json() | {"id": "old", "challenge": "abc"}
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"rounds": [normal.to_json(), old], "received": {"abc": []}, "challenges": {"abc": {}}}, f)
            store = CompetitionStore(path)
            self.assertEqual([r.id for r in store.rounds], ["keep"])
            with open(path, encoding="utf-8") as f:
                cleaned = json.load(f)
            self.assertNotIn("challenges", cleaned)
            self.assertNotIn("received", cleaned)
            self.assertEqual(len(cleaned["rounds"]), 1)


class ConstrainedStatesTests(unittest.TestCase):
    def check_partial(self, cc):
        self.assertEqual(cc.ep[4:8], [4, 5, 6, 7])
        self.assertEqual(cc.eo[4:8], [0] * 4)
        self.assertEqual(sum(cc.co) % 3, 0)
        self.assertEqual(sum(cc.eo) % 2, 0)
        self.assertEqual(parity(cc.cp), parity(cc.ep))
        for pos in (4, 6, 7):
            self.assertEqual((cc.cp[pos], cc.co[pos]), (pos, 0))
        for pos in (8, 10, 11):
            self.assertEqual((cc.ep[pos], cc.eo[pos]), (pos, 0))
        self.assertNotEqual((cc.cp[5], cc.co[5], cc.ep[9], cc.eo[9]), (5, 0, 9, 0))

    def check_half(self, cc, kind):
        """Solo una metà mescolata, l'altra risolta, stato raggiungibile e non risolto."""
        still = (cc.ep, cc.eo) if kind == "333corners" else (cc.cp, cc.co)
        moved = (cc.cp, cc.co) if kind == "333corners" else (cc.ep, cc.eo)
        self.assertEqual(still[0], list(range(len(still[0]))))
        self.assertEqual(still[1], [0] * len(still[1]))
        self.assertEqual(sorted(moved[0]), list(range(len(moved[0]))))
        self.assertEqual(parity(moved[0]), 0)                           # niente parità
        self.assertEqual(sum(moved[1]) % (3 if kind == "333corners" else 2), 0)
        self.assertTrue(moved[0] != sorted(moved[0]) or any(moved[1]))

    def test_partial_states_keep_cross_and_green_red_slot(self):
        rng = random.Random(43)
        states = []
        for _ in range(100):
            cc = partial_cube(rng)
            self.check_partial(cc)
            states.append(tuple(cc.cp + cc.co + cc.ep + cc.eo))
        self.assertGreater(len(set(states)), 95)

    def test_half_blind_states_scramble_only_corners_or_only_edges(self):
        rng = random.Random(7)
        for kind in ("333corners", "333edges"):
            states = []
            for _ in range(200):
                cc = half_cube(kind, rng)
                self.check_half(cc, kind)
                states.append(tuple(cc.cp + cc.co + cc.ep + cc.eo))
            self.assertGreater(len(set(states)), 195)
            # tutti i pezzi si muovono e si girano, anche l'ultimo
            moved = [(s[:8], s[8:16]) if kind == "333corners" else (s[16:28], s[28:]) for s in states]
            for pos in range(len(moved[0][0])):
                self.assertTrue(any(p[pos] != pos for p, _ in moved), pos)
                self.assertTrue(any(o[pos] for _, o in moved), pos)

    def test_no_bars_on_any_face(self):
        rng = random.Random(19)
        for _ in range(100):
            cc = no_bar_cube(rng)
            colors = [v // 4 for v in corners_to_2x2(cc)]
            self.assertFalse(has_bar(colors))
            self.assertEqual(sum(cc.co) % 3, 0)
        self.assertTrue(has_bar([f for f in range(6) for _ in range(4)]))

    def test_generated_scrambles_reach_constrained_states(self):
        from cstimerpro.paths import cache_dir
        from cstimerpro.scramblers.cube3 import ThreeByThreeScrambler
        from cstimerpro.scramblers.small import TwoByTwoScrambler
        three = ThreeByThreeScrambler(cache_dir())
        two = TwoByTwoScrambler(cache_dir())
        rng = random.Random(26)
        for kind in ("333lsls", "333corners", "333edges"):
            for _ in range(10):
                scr = generate(kind, rng, three)
                self.assertLessEqual(len(scr.split()), 21, scr)
                cc = SOLVED.apply_moves([MOVE_NAMES.index(m) for m in scr.split()])
                if kind == "333lsls":
                    self.check_partial(cc)
                else:
                    self.check_half(cc, kind)
        # sul modello geometrico: con "solo angoli" spigoli e centri restano al loro posto
        cube = get_puzzle("cube3")
        solved = cube.solved_state()
        for kind in ("333corners", "333edges"):
            colors = cube.apply(solved, generate(kind, rng, three).split())
            same = sum(a == b for a, b in zip(colors, solved))
            self.assertGreaterEqual(same, 30 if kind == "333corners" else 24)
            self.assertLess(same, 54)
        puzzle = get_puzzle("cube2")
        for _ in range(5):
            scr = generate("222nobar", rng, two)
            colors = puzzle.apply(puzzle.solved_state(), scr.split())
            self.assertEqual(len(scr.split()), 11)
            self.assertFalse(has_bar(colors), scr)


if __name__ == "__main__":
    unittest.main()
