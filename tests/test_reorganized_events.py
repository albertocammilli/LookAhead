"""Vincoli degli scramble e migrazione delle funzioni eliminate."""

import json
import os
import random
import tempfile
import unittest

from cstimerpro.competition import CompetitionStore
from cstimerpro.model import Store
from cstimerpro.puzzles.geometry import get_puzzle
from cstimerpro.scramblers.cube3 import MOVE_NAMES, SOLVED, parity
from cstimerpro.scramblers.non_wca import generate, has_bar, no_bar_cube, partial_cube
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
    def check_partial(self, cc, kind):
        self.assertEqual(cc.ep[4:8], [4, 5, 6, 7])
        self.assertEqual(cc.eo[4:8], [0] * 4)
        self.assertEqual(sum(cc.co) % 3, 0)
        self.assertEqual(sum(cc.eo) % 2, 0)
        self.assertEqual(parity(cc.cp), parity(cc.ep))
        if kind == "333lsls":
            for pos in (4, 6, 7):
                self.assertEqual((cc.cp[pos], cc.co[pos]), (pos, 0))
            for pos in (8, 10, 11):
                self.assertEqual((cc.ep[pos], cc.eo[pos]), (pos, 0))
            self.assertNotEqual((cc.cp[5], cc.co[5], cc.ep[9], cc.eo[9]), (5, 0, 9, 0))

    def test_partial_states_keep_cross_and_green_red_slot(self):
        rng = random.Random(43)
        for kind in ("333f2l", "333lsls"):
            states = []
            for _ in range(100):
                cc = partial_cube(kind, rng)
                self.check_partial(cc, kind)
                states.append(tuple(cc.cp + cc.co + cc.ep + cc.eo))
            self.assertGreater(len(set(states)), 95)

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
        for kind in ("333f2l", "333lsls"):
            for _ in range(10):
                scr = generate(kind, rng, three)
                self.assertLessEqual(len(scr.split()), 21, scr)
                cc = SOLVED.apply_moves([MOVE_NAMES.index(m) for m in scr.split()])
                self.check_partial(cc, kind)
        puzzle = get_puzzle("cube2")
        for _ in range(5):
            scr = generate("222nobar", rng, two)
            colors = puzzle.apply(puzzle.solved_state(), scr.split())
            self.assertEqual(len(scr.split()), 11)
            self.assertFalse(has_bar(colors), scr)


if __name__ == "__main__":
    unittest.main()
