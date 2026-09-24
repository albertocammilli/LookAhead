"""Gara e sfide senza interfaccia: regole WCA (medie, cutoff, tempo limite, arrotondamenti),
migliore e peggiore media possibile, storico e codici delle sfide.

    py -m unittest tests.test_competition
"""

import json
import math
import os
import random
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from cstimerpro import competition as K  # noqa: E402
from cstimerpro.events import EVENTS  # noqa: E402
from cstimerpro.scramblers import random_move  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402

INF = math.inf

# uno scramble per evento, nel formato dei generatori
SAMPLES = {
    "333": "R U2 F' L2 D B' R2 U F2 L' D2",
    "333oh": "F2 U' R2 B L' D2 R U F' L2",
    "333bf": "R U2 F' L2 D B' R2 U F2 L' Rw Uw'",
    "222": "R U2 F' R2 U F' R U' R2 F U",
    "pyram": "U L' R B' U' L r' b",
    "skewb": "R U' L B' R' U L' B R U' L",
    "sq1": "(1,0) / (-3,3) / (0,-3) / (5,-1) / (6,0) /",
}


def attempt(raw, penalty=PEN_OK, over=False):
    return K.Attempt(raw, penalty, "", 0.0, over_limit=over)


class RulesTests(unittest.TestCase):
    def test_attempt_value(self):
        self.assertEqual(attempt(12_349).value, 12_340)                    # troncato al centesimo
        self.assertEqual(attempt(12_349, PEN_PLUS2).value, 14_340)
        self.assertEqual(attempt(12_349, PEN_DNF).value, INF)
        self.assertEqual(attempt(12_349, over=True).value, INF)          # oltre il tempo limite
        self.assertEqual(attempt(630_499).value, 630_000)                 # oltre i 10 minuti: al secondo
        self.assertEqual(attempt(630_500).value, 631_000)
        self.assertEqual(attempt(598_700, PEN_PLUS2).value, 601_000)

    def test_averages(self):
        self.assertEqual(K.wca_average([10_000, 12_000, 11_000, 13_000, 9_000]), 11_000)
        self.assertEqual(K.wca_average([10_000, INF, 11_000, 13_000, 9_000]), 11_330)     # DNF è il peggiore
        self.assertEqual(K.wca_average([10_000, INF, 11_000, INF, 9_000]), INF)
        self.assertEqual(K.wca_average([10_010, 10_000, 10_000, 9_000, 20_000]), 10_000)  # 10 003,3 -> 10.00
        self.assertEqual(K.wca_average([10_010, 10_010, 10_000, 9_000, 20_000]), 10_010)  # 10 006,7 -> 10.01
        self.assertEqual(K.wca_average([600_000, 601_000, 603_000, 1, INF]), 601_000)     # al secondo
        self.assertEqual(K.wca_mean([30_000, 31_000, 33_010]), 31_340)
        self.assertEqual(K.wca_mean([30_000, INF, 33_000]), INF)

    def test_cutoff(self):
        self.assertIsNone(K.cutoff_passed("ao5", [70_000], 60_000))
        self.assertFalse(K.cutoff_passed("ao5", [70_000, 65_000], 60_000))
        self.assertTrue(K.cutoff_passed("ao5", [70_000, 55_000], 60_000))
        self.assertTrue(K.cutoff_passed("ao5", [70_000], 0))                  # senza cutoff
        self.assertTrue(K.round_finished("ao5", [70_000, 65_000], 60_000))    # fermato dal cutoff
        self.assertFalse(K.round_finished("ao5", [70_000, 55_000, 1], 60_000))
        self.assertTrue(K.round_finished("bo3", [70_000], 60_000))            # migliore di 3: un tentativo
        res = K.round_result("ao5", [70_000, 65_000], 60_000)
        self.assertEqual((res["best"], res["average"], res["made_cutoff"]), (65_000, None, False))
        res = K.round_result("ao5", [10_000, 12_000, 11_000, 13_000, 9_000], 60_000)
        self.assertEqual((res["average"], res["made_cutoff"]), (11_000, True))
        self.assertIsNone(K.round_result("bo3", [30_000, INF], 0)["average"])

    def test_bpa_wpa_and_needed_time(self):
        values = [10_000, 12_000, 11_000, 13_000]
        self.assertEqual(K.bpa_wpa(values), (11_000, 12_000))
        self.assertEqual(K.needed_for(values, 11_500), 11_500)               # 3 x 11.50 - 11 - 12
        self.assertEqual(K.needed_for(values, 12_500), INF)                  # va bene qualsiasi risultato
        self.assertIsNone(K.needed_for(values, 10_500))                      # impossibile
        self.assertIsNone(K.needed_for(values, math.nan))
        self.assertEqual(K.bpa_wpa([10_000, INF, 11_000, 13_000]), (11_330, INF))     # un altro DNF: DNF

    def test_result_text(self):
        self.assertEqual(K.format_result(12_340, ","), "12,34")
        self.assertEqual(K.format_result(65_210), "1:05.21")
        self.assertEqual(K.format_result(632_000), "10:32")
        self.assertEqual(K.format_result(INF), "DNF")
        self.assertEqual(K.format_result(None), "-")
        attempts = [attempt(v) for v in (12_500, 11_020, 13_010, 14_220, 11_510)]
        self.assertEqual(K.result_line("3x3", "ao5", attempts, 0),
                         "3x3 media 12.34: 12.50 (11.02) 13.01 (14.22) 11.51")
        stopped = [attempt(70_000), attempt(0, PEN_DNF)]
        self.assertEqual(K.result_line("4x4", "ao5", stopped, 60_000), "4x4 migliore 1:10.00: 1:10.00 DNF")


class StoreTests(unittest.TestCase):
    def test_save_and_reload(self):
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "competitions.json")
            store = K.CompetitionStore(path)
            self.assertEqual(store.limits_for("444"), K.TYPICAL_LIMITS["444"])
            rnd = K.Round(K.new_round_id(), 1.0, "333", "ao5", "Open", "Primo turno", "Anna", 0, 600_000,
                          [attempt(v) for v in (12_000, 11_000, 13_000, 14_000, 10_000)])
            rnd.attempts[1].extra = "E1"
            store.add_round(rnd)
            store.add_round(K.Round(K.new_round_id(), 2.0, "444", "ao5", "", "", "Anna", 90_000, 150_000,
                                    [attempt(95_000), attempt(99_000)]))
            self.assertTrue(store.add_received({"id": "abc", "n": "Bruno", "t": 5, "a": []}))
            self.assertFalse(store.add_received({"id": "abc", "n": "Bruno", "t": 5, "a": []}))   # già presente
            store.save()
            again = K.CompetitionStore(path)
            self.assertEqual([r.to_json() for r in again.rounds], [r.to_json() for r in store.rounds])
            self.assertEqual(again.rounds[0].attempts[1].extra, "E1")
            self.assertEqual(again.limits_for("444"), (90_000, 150_000))       # gli ultimi usati
            self.assertEqual(len(again.received["abc"]), 1)

    def test_damaged_file_is_set_aside(self):
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "competitions.json")
            with open(path, "w", encoding="utf-8") as f:
                f.write('{"rounds": [{"id": 1}]}')
            store = K.CompetitionStore(path)
            self.assertEqual(store.rounds, [])
            self.assertTrue(os.path.exists(path + ".rovinato"))


class CodeTests(unittest.TestCase):
    def scrambles(self, event, rng):
        if event == "444":
            return [random_move.scramble_444(rng) for _ in range(7)]
        if event == "minx":
            return [random_move.scramble_minx(rng) for _ in range(7)]
        if event == "clock":
            return [random_move.scramble_clock(rng) for _ in range(7)]
        return [SAMPLES[event]] * 7

    def test_challenge_round_trip_for_every_event(self):
        rng = random.Random(9)
        for event in EVENTS:
            n = K.ATTEMPTS[EVENTS[event].comp_format]
            scr = self.scrambles(event, rng)[:n + K.EXTRAS]
            ch = K.new_challenge(event, "Anna", scr[:n], scr[n:])
            code = K.challenge_code(ch)
            self.assertTrue(code.startswith(K.CHALLENGE_PREFIX))
            self.assertNotIn("t", json.loads(K._decode(K.CHALLENGE_PREFIX, code).partition(b"\0")[0]), event)
            # a capo e spazi aggiunti da chat ed e-mail non contano
            back = K.read_challenge(" " + code[:20] + "\n" + code[20:] + " ")
            self.assertEqual(back, ch, event)

    def test_codes_stay_short(self):
        rng = random.Random(10)
        ch = K.new_challenge("minx", "Anna", self.scrambles("minx", rng)[:5], [])
        self.assertLess(len(K.challenge_code(ch)), 400)
        ch = K.new_challenge("333", "Anna", [SAMPLES["333"]] * 5, [SAMPLES["333"]] * 2)
        self.assertLess(len(K.challenge_code(ch)), 150)

    def test_unknown_moves_travel_as_text(self):
        ch = K.new_challenge("333", "Anna", ["R U M' x"] * 5, ["R"] * 2)
        self.assertEqual(K.read_challenge(K.challenge_code(ch)), ch)

    def test_invalid_codes(self):
        good = K.challenge_code(K.new_challenge("333", "Anna", [SAMPLES["333"]] * 5, []))
        for bad in ("", "ciao", "SFIDA-", "SFIDA-!!!!", good[:-6], "RISULTATO-" + good[6:],
                    K._encode(K.CHALLENGE_PREFIX, b'{"id":"x","e":"999","n":"","k":1}\0'),
                    K._encode(K.CHALLENGE_PREFIX, b'{"id":"x","e":"333","n":"","k":5}\0\x01\xff')):
            with self.assertRaises(ValueError, msg=bad[:30]):
                K.read_challenge(bad)

    def test_result_codes(self):
        attempts = [attempt(12_000), attempt(13_000, PEN_PLUS2), attempt(0, PEN_DNF), attempt(700_000, over=True)]
        code = K.result_code("abc", "333", "Bruno", attempts)
        data = K.read_result("risultato-" + code[len(K.RESULT_PREFIX):])          # prefisso in minuscolo
        self.assertEqual((data["id"], data["n"]), ("abc", "Bruno"))
        self.assertEqual([a.value for a in K.result_attempts(data)], [a.value for a in attempts])
        for bad in ("RISULTATO-abc", K._encode(K.RESULT_PREFIX, b'{"id":"x","a":[[1,2]]}'),
                    K._encode(K.RESULT_PREFIX, b"[1,2]"), good_challenge()):
            with self.assertRaises(ValueError):
                K.read_result(bad)


def good_challenge():
    return K.challenge_code(K.new_challenge("333", "Anna", [SAMPLES["333"]] * 5, []))


if __name__ == "__main__":
    unittest.main()
