"""Test delle parti critiche (senza interfaccia).

    python -m unittest discover -s tests -v
"""

import json
import math
import os
import random
import sys
import tempfile
import unittest

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from cstimerpro.model import Session, Solve, Store  # noqa: E402
from cstimerpro.paths import cache_dir  # noqa: E402
from cstimerpro.puzzles.geometry import get_puzzle  # noqa: E402
from cstimerpro.stackmat import StackmatDecoder, encode_packet, synthesize  # noqa: E402
from cstimerpro.stats import SessionStats, average_of, rolling_average  # noqa: E402
from cstimerpro.timefmt import (PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, format_solve,  # noqa: E402
                                parse_manual)


class TestParsing(unittest.TestCase):
    def test_integer_input(self):
        self.assertEqual(parse_manual("1234"), (12340, PEN_OK))
        self.assertEqual(parse_manual("5"), (50, PEN_OK))
        self.assertEqual(parse_manual("12345"), (83450, PEN_OK))
        self.assertEqual(parse_manual("1234567"), ((3600 + 23 * 60 + 45) * 1000 + 670, PEN_OK))

    def test_plus_two(self):
        # il tempo scritto con '+' comprende già i 2 secondi: grezzo = scritto - 2
        self.assertEqual(parse_manual("1034+"), (8340, PEN_PLUS2))
        self.assertEqual(parse_manual("16.48+"), (14480, PEN_PLUS2))
        raw, pen = parse_manual("16.48+")
        self.assertEqual(format_solve(raw, pen), "16.48+")
        self.assertEqual(format_ms(raw), "14.48")
        self.assertEqual(parse_manual("16+", "s"), (14000, PEN_PLUS2))
        self.assertIsNone(parse_manual("2.00+"))
        self.assertIsNone(parse_manual("1.50+"))
        self.assertEqual(format_solve(10340, PEN_PLUS2), "12.34+")
        self.assertEqual(format_solve(360, PEN_PLUS2, sep=","), "2,36+")

    def test_separators(self):
        self.assertEqual(parse_manual("12.34"), (12340, PEN_OK))
        self.assertEqual(parse_manual("12,34"), (12340, PEN_OK))
        self.assertEqual(parse_manual("12.3"), (12300, PEN_OK))
        self.assertEqual(parse_manual("1:23.45"), (83450, PEN_OK))
        self.assertEqual(parse_manual("1:23,45+"), (81450, PEN_PLUS2))

    def test_dnf_and_invalid(self):
        self.assertEqual(parse_manual("dnf"), (0, PEN_DNF))
        self.assertEqual(parse_manual("DNF(12.34)"), (12340, PEN_DNF))
        self.assertIsNone(parse_manual("abc"))
        self.assertIsNone(parse_manual(""))
        self.assertIsNone(parse_manual("0"))

    def test_format(self):
        self.assertEqual(format_ms(83450), "1:23.45")
        self.assertEqual(format_ms(12349), "12.34")                 # troncato
        self.assertEqual(format_ms(12345, round_half=True), "12.35")  # medie arrotondate
        self.assertEqual(format_ms(12345, millis=True), "12.345")
        self.assertEqual(format_solve(12340, PEN_DNF), "DNF")


def ms(*secs):
    return [s * 1000 if not math.isinf(s) else math.inf for s in secs]


class TestAverages(unittest.TestCase):
    def test_ao5(self):
        self.assertEqual(average_of(ms(10, 11, 12, 13, 14), False), 12000)
        # un DNF e' il peggiore ed e' escluso
        self.assertEqual(average_of(ms(10, 11, 12, 13, math.inf), False), 12000)
        # due DNF -> DNF
        self.assertTrue(math.isinf(average_of(ms(10, 11, 12, math.inf, math.inf), False)))

    def test_rounding(self):
        # media dei 3 centrali = 10.005 -> 10.01
        self.assertEqual(average_of([9000, 10000, 10000, 10010, 20000], False), 10000)
        self.assertEqual(average_of([9000, 10000, 10005, 10010, 20000], False), 10010)

    def test_ao12_ao100_ao1000(self):
        v = ms(*range(1, 13))
        self.assertEqual(average_of(v, False), 6500)
        v2 = v[:10] + [math.inf, math.inf]
        self.assertTrue(math.isinf(average_of(v2, False)))
        base = [10000.0] * 100
        self.assertFalse(math.isinf(average_of(base[:95] + [math.inf] * 5, False)))
        self.assertTrue(math.isinf(average_of(base[:94] + [math.inf] * 6, False)))
        big = [10000.0] * 1000
        self.assertFalse(math.isinf(average_of(big[:950] + [math.inf] * 50, False)))
        self.assertTrue(math.isinf(average_of(big[:949] + [math.inf] * 51, False)))

    def test_rolling_matches_incremental(self):
        rng = random.Random(3)

        class S:
            def __init__(self, raw, penalty):
                self.raw, self.penalty = raw, penalty

        solves = [S(rng.randint(5000, 20000), rng.choice([0, 0, 0, 0, 2000, -1])) for _ in range(130)]
        a = SessionStats()
        a.recompute(solves, False)
        b = SessionStats()
        b.recompute([], False)
        for s in solves:
            b.append(s)
        for kind in ("ao5", "ao12", "ao100"):
            np.testing.assert_array_equal(a.series(kind), b.series(kind))
        self.assertTrue(math.isnan(rolling_average(np.array([1.0, 2.0]), 5, False)[-1]))


    def test_penalty_and_delete_update_only_what_changes(self):
        """+2 / DNF / eliminazione ricalcolano solo le finestre toccate: stesso risultato
        di un ricalcolo completo, anche per le medie calcolate su richiesta."""
        rng = random.Random(7)
        solves = [Solve(rng.randint(5000, 20000), rng.choice([0, 0, 0, 2000, -1]), date=1000.0 + i)
                  for i in range(160)]
        kinds = ("ao5", "ao12", "mo3", "ao25", "ao100")
        st = SessionStats()
        st.recompute(solves, False)
        for k in kinds:
            st.series(k)
        for _ in range(25):
            i = rng.randrange(len(solves))
            if rng.random() < 0.6:
                solves[i].penalty = rng.choice([0, 2000, -1])
                st.update(i, solves[i])
            else:
                del solves[i]
                st.remove(i)
            ref = SessionStats()
            ref.recompute(solves, False)
            np.testing.assert_array_equal(st.vals, ref.vals)
            np.testing.assert_array_equal(st.dates, ref.dates)
            for k in kinds:
                np.testing.assert_array_equal(st.series(k), ref.series(k), err_msg=k)

    def test_session_keeps_its_stats_in_step(self):
        s = Session(name="x", event="333")
        s.solves = [Solve(10000 + 100 * i) for i in range(20)]
        st = s.ensure_stats(False)
        self.assertIs(s.ensure_stats(False), st)               # già aggiornate: nessun ricalcolo
        s.add_solve(Solve(9000))
        s.set_penalty(3, PEN_DNF)
        s.delete_solve(0)
        ref = SessionStats()
        ref.recompute(s.solves, False)
        self.assertTrue(st.valid_for(len(s.solves), False))
        np.testing.assert_array_equal(st.series("ao12"), ref.series("ao12"))
        self.assertEqual(st.raw_total(), sum(x.raw for x in s.solves))


class TestStore(unittest.TestCase):
    def test_incremental_save_writes_the_same_file(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "sessions.json")
            store = Store(path)
            store.new_session("222")
            for s in store.sessions:
                s.solves = [Solve(10000 + i, date=100.0 + i, comment="è") for i in range(30)]
            store.save()
            store.sessions[0].solves[2].comment = "cambiato"
            store.sessions[1].name = "Rinominata"
            store.mark_dirty(store.sessions[0].id)
            store.save()                                        # il nome nuovo non è segnato...
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
            self.assertEqual(data["sessions"][0]["solves"][2][4], "cambiato")
            self.assertNotEqual(data["sessions"][1]["name"], "Rinominata")
            store.mark_dirty()                                  # ...finché non si segna tutto
            store.save()
            with open(path, encoding="utf-8") as f:
                self.assertEqual(json.load(f), json.loads(json.dumps(store.to_data())))
            self.assertEqual(Store(path).to_data(), store.to_data())


class TestFormat(unittest.TestCase):
    def test_shared_formatters(self):
        from cstimerpro.timefmt import format_pct, format_span, format_value
        self.assertEqual(format_value(math.nan, False, "."), "-")
        self.assertEqual(format_value(math.inf, False, "."), "DNF")
        self.assertEqual(format_value(12345.0, False, ","), "12,34")
        self.assertEqual(format_span(3_723_000), "1 h 02 min")
        self.assertEqual(format_span(75_000), "1 min 15 s")
        self.assertEqual(format_span(75_000, seconds=False), "1 min")
        self.assertEqual(format_span(math.nan), "-")
        from cstimerpro.timefmt import set_pct_decimals
        self.assertEqual(format_pct(-3.04, sign=True), "−3%")
        self.assertEqual(format_pct(-3.04), "3%")
        self.assertEqual(format_pct(0.2, sign=True), "0%")          # niente "+0%"
        self.assertEqual(format_pct(None), "-")
        set_pct_decimals(True)
        try:
            self.assertEqual(format_pct(-3.04, sign=True), "−3,04%")
            self.assertEqual(format_pct(83.333, symbol=False), "83,33")
        finally:
            set_pct_decimals(False)


class TestGeometry(unittest.TestCase):
    def test_cubie_model_matches_geometry(self):
        from cstimerpro.scramblers import cube3 as C
        pz = get_puzzle("cube3")
        rng = random.Random(1)
        for _ in range(100):
            seq = [rng.randrange(18) for _ in range(25)]
            cc = C.SOLVED.apply_moves(seq)
            st = pz.apply(pz.solved_state(), [C.MOVE_NAMES[m] for m in seq])
            self.assertEqual(list(st), cc.to_facelets())

    def test_move_directions(self):
        cube = get_puzzle("cube3")
        # R porta gli adesivi di F su U (centro di F in alto a destra)
        st = cube.apply(cube.solved_state(), "R")
        self.assertEqual(st[8], 2)            # U9 ora verde (F)
        skewb = get_puzzle("skewb")
        # R di Skewb (vertice DRB, orario): il centro di D va su R
        st = skewb.apply(skewb.solved_state(), "R")
        r_center = next(i for i, s in enumerate(skewb.stickers) if s.face == 1 and len(s.poly3) == 4)
        self.assertEqual(st[r_center], 3)
        pyra = get_puzzle("pyraminx")
        # U orario visto dall'alto: la punta di F va su L, quella di R va su F
        st = pyra.apply(pyra.solved_state(), "u")
        f_tip = 0                              # primo triangolo di F (vertice U)
        self.assertEqual(st[f_tip], 2)         # colore di R


class TestScramblers(unittest.TestCase):
    rng = random.SystemRandom()

    def test_333(self):
        from cstimerpro.scramblers.cube3 import MOVE_CUBES, MOVE_NAMES, SOLVED, ThreeByThreeScrambler
        g = ThreeByThreeScrambler(cache_dir())
        for _ in range(3):
            scr = g.generate(self.rng)
            moves = scr.split()
            self.assertLessEqual(len(moves), 21)
            cc = SOLVED.apply_moves([MOVE_NAMES.index(m) for m in moves])
            self.assertFalse(cc.is_solved())
            self.assertFalse(any(cc == m for m in MOVE_CUBES))
        for _ in range(3):
            scr = g.generate_bld(self.rng).split()
            wide = [m for m in scr if "w" in m]
            self.assertLessEqual(len(wide), 2)
            self.assertTrue(all(m in scr[-2:] for m in wide))

    def test_small(self):
        from cstimerpro.scramblers.small import PyraminxScrambler, SkewbScrambler, TwoByTwoScrambler
        for cls, minimum in ((TwoByTwoScrambler, 4), (SkewbScrambler, 7)):
            g = cls(cache_dir())
            for _ in range(10):
                scr = g.generate(self.rng)
                self.assertEqual(len(scr.split()), 11)
                p = g.puzzle.apply(np.arange(g.puzzle.n), scr)
                self.assertGreaterEqual(g.solver.distance(g.solver.index_from_sticker_perm(p)), minimum)
        g = PyraminxScrambler(cache_dir())
        for _ in range(10):
            scr = g.generate(self.rng).split()
            core = [m for m in scr if m[0].isupper()]
            tips = [m for m in scr if m[0].islower()]
            self.assertEqual(len(core), 11)
            self.assertEqual(scr[11:], tips)


def _start_worker_and_die(pid_q, cache):
    """Processo "finestra": avvia il generatore di scramble e muore senza fermarlo."""
    import multiprocessing as mp
    from cstimerpro.scramblers.worker import worker_main
    ctx = mp.get_context("spawn")
    in_q, out_q = ctx.Queue(), ctx.Queue()
    proc = ctx.Process(target=worker_main, args=(cache, in_q, out_q, {"clock": "clock"}))
    proc.start()
    in_q.put(("want", "clock", 1))
    out_q.get(timeout=60)                      # il generatore è partito e risponde
    pid_q.put(proc.pid)
    pid_q.close()
    pid_q.join_thread()
    os._exit(0)


class TestWorkerProcess(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "win32", "attesa dei processi con le API di Windows")
    def test_scramble_worker_exits_with_its_window(self):
        import _winapi
        import multiprocessing as mp
        ctx = mp.get_context("spawn")
        pid_q = ctx.Queue()
        with tempfile.TemporaryDirectory() as temp:
            window = ctx.Process(target=_start_worker_and_die, args=(pid_q, temp))
            window.start()
            pid = pid_q.get(timeout=60)
            window.join(30)
            try:
                handle = _winapi.OpenProcess(_winapi.SYNCHRONIZE, False, pid)
            except OSError:
                return                                   # già uscito
            try:
                # la finestra non c'è più: il generatore se ne accorge e si ferma
                self.assertEqual(_winapi.WaitForSingleObject(handle, 15_000), _winapi.WAIT_OBJECT_0)
            finally:
                _winapi.CloseHandle(handle)


class TestStackmat(unittest.TestCase):
    def test_decode(self):
        seq = [("I", 0)] * 3 + [("A", 0)] * 2 + [(" ", t) for t in range(0, 2000, 150)] + [("S", 2345)] * 4
        pk = [encode_packet(h, t) for h, t in seq]
        for pol in (1, -1):
            sig = synthesize(pk, 48000, polarity=pol) * 0.2
            dec = StackmatDecoder(48000)
            states = []
            for s in range(0, sig.size, 1024):
                states += dec.process(sig[s:s + 1024])
            stops = [b.time_ms for a, b in zip(states, states[1:]) if a.running and not b.running]
            self.assertEqual(stops, [2340])


if __name__ == "__main__":
    unittest.main()
