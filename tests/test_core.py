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
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from cstimerpro.model import Session, Solve, Store  # noqa: E402
from cstimerpro.paths import cache_dir  # noqa: E402
from cstimerpro.puzzles.geometry import get_puzzle  # noqa: E402
from cstimerpro.stackmat import StackmatDecoder, StackmatState, encode_packet, synthesize  # noqa: E402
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


def decode(sig, block=1024, sample_rate=48000, **kw):
    dec = StackmatDecoder(sample_rate, **kw)
    states = []
    for s in range(0, sig.size, block):
        states += dec.process(sig[s:s + block], now=min(s + block, sig.size) / sample_rate)
    return states


def stops_of(states):
    return [b.time_ms for a, b in zip(states, states[1:]) if a.running and not b.running]


def spiky(sig, rng, jumps=6, sample_rate=48000):
    """Come arriva da certi adattatori: solo un picco di due campioni a ogni fronte (positivo
    in salita, negativo in discesa). L'ampiezza dei picchi (0,004) sale e scende di 5 volte in
    20 ms in punti a caso, anche dentro i pacchetti (le mani sui sensori); rumore al 30% dei
    picchi deboli e ronzio a 50 Hz cinque volte più alto di loro."""
    d = np.diff(sig, prepend=sig[0]) / 2
    d = d + 0.5 * np.roll(d, 1)
    t = np.arange(d.size) / sample_rate
    gain = np.ones(d.size)
    g = 1.0
    for at in np.sort(rng.uniform(0, t[-1], jumps)):
        new = 6.0 - g                           # 1 -> 5 -> 1...
        gain = np.where(t >= at, g + (new - g) * np.clip((t - at) / 0.02, 0, 1), gain)
        g = new
    return (d * gain * 0.004 + rng.normal(0, 0.0003, d.size)
            + 0.02 * np.sin(2 * np.pi * 50 * t + rng.uniform(0, 6)))


class TestStackmat(unittest.TestCase):
    SEQ = [("I", 0)] * 3 + [("A", 0)] * 2 + [(" ", t) for t in range(0, 2000, 107)]

    def test_decode(self):
        seq = [("I", 0)] * 3 + [("A", 0)] * 2 + [(" ", t) for t in range(0, 2000, 150)] + [("S", 2345)] * 4
        pk = [encode_packet(h, t) for h, t in seq]
        for pol in (1, -1):
            sig = synthesize(pk, 48000, polarity=pol) * 0.2
            self.assertEqual(stops_of(decode(sig)), [2340])

    def test_decode_spikes_with_jumps_noise_and_hum(self):
        # timer che fermato manda 'I' con il tempo: è fermo già dal primo pacchetto
        seq = self.SEQ + [("I", 2345)] * 4
        for ms_digits, stop in ((False, 2340), (True, 2345)):
            pk = [encode_packet(h, t, ms_digits) for h, t in seq]
            # corsa e tempo (le mani, qui 'A', valgono solo dal secondo pacchetto di fila)
            expected = [(h == " ", t if ms_digits else t // 10 * 10) for h, t in seq]
            for seed, pol in ((0, 1), (1, -1), (2, 1), (3, -1)):
                with self.subTest(ms_digits=ms_digits, seed=seed):
                    sig = spiky(synthesize(pk, 48000, gap_bits=30, polarity=pol), np.random.default_rng(seed))
                    states = decode(sig, block=480)
                    got = [(st.running, st.time_ms) for st in states if st.on]
                    # al massimo un pacchetto perso per ogni salto di ampiezza (6), più il primo
                    self.assertGreaterEqual(len(got), len(expected) - 7)
                    rest = iter(expected)
                    self.assertTrue(all(g in rest for g in got))        # nessun pacchetto inventato
                    self.assertEqual(stops_of(states), [stop])
                    self.assertTrue(all(st.running == (st.head == " ") for st in states if st.on))

    def test_packet_stamp_is_counted_back_in_samples(self):
        # l'istante di un pacchetto non dipende da come arrivano i blocchi dell'audio
        pk = [encode_packet(h, t) for h, t in self.SEQ]
        sig = synthesize(pk, 48000, gap_bits=30) * 0.05
        stamps = [[st.stamp for st in decode(sig, block=b)] for b in (480, 2400, 4096)]
        self.assertEqual(len(stamps[0]), len(pk) - 1)
        for other in stamps[1:]:
            np.testing.assert_allclose(other, stamps[0], atol=1e-6)
        # fine del pacchetto i: 40 bit di riposo, poi 90 bit di dati e 30 di pausa per pacchetto
        ends = [(40 + i * 120 + 90) / 1200 for i in range(1, len(pk))]
        np.testing.assert_allclose(stamps[0], ends, atol=0.001)

    def test_hand_headers_need_two_packets_in_a_row(self):
        # l'intestazione non è nel checksum: un bit sbagliato fa di 'I' una 'A' (lampo verde)
        seq = ([("I", 0)] * 3 + [("A", 0)] + [("I", 0)] * 2 + [("C", 0)] * 3 + [("A", 0)] * 3
               + [(" ", 100), (" ", 207), ("C", 300), ("I", 300), ("I", 300)])
        sig = synthesize([encode_packet(h, t) for h, t in seq], 48000, gap_bits=30) * 0.05
        states = [st for st in decode(sig) if st.on]
        self.assertGreaterEqual(len(states), len(seq) - 1)
        # A isolata: resta I; C e A vere dal secondo pacchetto; C dopo la corsa: fermo
        self.assertEqual("".join(st.head for st in states[-14:]), "IIIICCCAA  SII")
        self.assertEqual([st.green for st in states[-14:]].count(True), 2)
        self.assertEqual(stops_of(states), [300])

    def test_frozen_time_does_not_look_running_without_header(self):
        # senza intestazione è in corsa il tempo che cresce: quando il segnale torna, un tempo
        # fermo riletto non è cresciuto (prima sembrava una corsa e diventava una solve fantasma)
        before = synthesize([encode_packet("S", 0)] * 3, 48000, gap_bits=30)
        after = synthesize([encode_packet("S", 5230)] * 4, 48000, gap_bits=30)
        states = decode(np.concatenate([before, np.zeros(int(1.5 * 48000)), after]) * 0.05, use_header=False)
        self.assertIn(False, [st.on for st in states])          # segnale perso nel silenzio
        self.assertIn(5230, [st.time_ms for st in states if st.on])
        self.assertFalse(any(st.running for st in states))


class TestStackmatTimer(unittest.TestCase):
    """Partenza, stop e segnale perso nel controllo del timer; i pacchetti hanno istanti finti."""

    @classmethod
    def setUpClass(cls):
        from PyQt6.QtWidgets import QApplication
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        from cstimerpro.ui import timer_controller as tc
        self.tc = tc
        self.timer = tc.TimerController()
        self.configure()
        self.done, self.lost, self.rejected = [], [], []
        self.timer.finished.connect(lambda ms, pen: self.done.append((ms, pen)))
        self.timer.stackmat_lost.connect(lambda: self.lost.append(True))
        self.timer.stackmat_rejected.connect(self.rejected.append)

    def configure(self, inspection=False):
        self.timer.configure("stackmat", 0.3, "any", "realtime", False, inspection, ".")

    def feed(self, at, head, ms=0):
        self.timer.stackmat_state(StackmatState(on=True, time_ms=ms, head=head, running=head == " ", stamp=at))

    def run_until(self, t0, ms, start_ms=0):
        """Pacchetti in corsa ogni 107 ms dall'istante t0 (Stackmat a zero) fino a `ms`."""
        for t in range(start_ms, ms, 107):
            self.feed(t0 + t / 1000 + 0.02, " ", t)

    def expire(self):
        with patch("cstimerpro.ui.timer_controller.time.perf_counter",
                   return_value=self.timer._sm_lost_at + self.tc.STACKMAT_GRACE_S + 0.1):
            self.timer._on_tick()

    def test_frozen_or_jumping_time_does_not_start_a_solve(self):
        tc = self.tc
        self.feed(10.0, "I", 5230)
        self.feed(10.1, " ", 5230)          # un solo pacchetto in corsa con un tempo grande: si aspetta
        self.assertEqual(self.timer.state, tc.IDLE)
        self.feed(10.2, " ", 5230)          # non cresce: è un tempo fermo
        self.assertEqual(self.timer.state, tc.IDLE)
        self.feed(10.3, " ", 9000)          # cresce più dell'orologio: pacchetto rovinato
        self.assertEqual(self.timer.state, tc.IDLE)
        self.feed(10.4, " ", 9100)          # due pacchetti che crescono con l'orologio: si parte
        self.assertEqual(self.timer.state, tc.RUNNING)
        self.assertAlmostEqual(self.timer.sm_ref, 10.4 - 9.1)
        self.feed(11.0, "I", 9690)
        self.assertEqual(self.done, [(9690, 0)])
        # un tempo piccolo basta da solo
        self.feed(20.0, "I", 0)
        self.feed(20.1, " ", 80)
        self.assertEqual(self.timer.state, tc.RUNNING)

    def test_stop_must_agree_with_the_running_time(self):
        tc = self.tc
        self.feed(99.0, "I", 0)
        self.run_until(100.0, 3000)
        self.feed(103.07, "I", 3000)
        self.assertEqual(self.done, [(3000, 0)])
        # uno stop incoerente si scarta, quello dopo si registra
        self.feed(199.0, "I", 0)
        self.run_until(200.0, 3000)
        self.feed(203.07, "S", 9000)        # oltre il tempo passato dalla partenza
        self.assertEqual(self.timer.state, tc.RUNNING)
        self.feed(203.17, "S", 3010)
        self.assertEqual(self.done[-1], (3010, 0))
        # due stop incoerenti di fila: niente tempo (sotto l'ultimo tempo in corsa)
        self.feed(299.0, "I", 0)
        self.run_until(300.0, 3000)
        self.feed(303.07, "I", 2500)
        self.feed(303.17, "I", 2500)
        self.assertEqual(self.timer.state, tc.IDLE)
        self.assertEqual((len(self.done), self.rejected), (2, [2500]))
        # azzerato durante la corsa: niente tempo
        self.feed(399.0, "I", 0)
        self.run_until(400.0, 1000)
        self.feed(401.0, "I", 0)
        self.assertEqual((self.timer.state, len(self.done)), (tc.IDLE, 2))

    def test_reference_follows_the_earliest_packet_and_confirmed_jumps(self):
        self.feed(99.0, "I", 0)
        self.feed(100.0, " ", 0)
        self.feed(100.9, " ", 600)          # arrivato in ritardo: il riferimento non cambia
        self.assertAlmostEqual(self.timer.sm_ref, 100.0)
        self.feed(101.0, " ", 1500)         # salto di 500 ms da solo: forse rovinato, ignorato
        self.assertAlmostEqual(self.timer.sm_ref, 100.0)
        self.feed(101.1, " ", 1100)
        self.feed(102.0, "S", 2600)         # coerente solo con il salto, che non c'è stato
        self.feed(102.1, "S", 2600)
        self.assertEqual((self.done, self.rejected), ([], [2600]))
        # lo stesso salto confermato dal pacchetto dopo sposta il riferimento
        self.feed(199.0, "I", 0)
        self.feed(200.0, " ", 0)
        self.feed(201.0, " ", 1500)
        self.feed(201.1, " ", 1600)
        self.assertAlmostEqual(self.timer.sm_ref, 199.5)
        self.feed(202.0, "S", 2600)
        self.assertEqual(self.done, [(2600, 0)])

    def test_signal_lost_keeps_timing_for_a_while(self):
        tc = self.tc
        lost = StackmatState(on=False)
        self.feed(99.0, "I", 0)
        self.run_until(100.0, 1000)
        self.timer.stackmat_state(lost)
        self.assertEqual(self.timer.state, tc.RUNNING)
        with patch("cstimerpro.ui.timer_controller.time.perf_counter",
                   return_value=self.timer._sm_lost_at + self.tc.STACKMAT_GRACE_S - 0.5):
            self.timer._on_tick()
        self.assertEqual(self.timer.state, tc.RUNNING)
        self.feed(104.5, "I", 4380)         # il segnale torna con lo Stackmat già fermo
        self.assertEqual((self.done, self.lost), ([(4380, 0)], []))
        # il segnale non torna: annullata, e quella corsa non si riprende più
        self.feed(199.0, "I", 0)
        self.run_until(200.0, 1000)
        self.timer.stackmat_state(lost)
        self.expire()
        self.assertEqual((self.timer.state, self.lost), (tc.IDLE, [True]))
        self.run_until(200.0, 9000, 8000)
        self.feed(209.1, "S", 9000)
        self.assertEqual((self.timer.state, len(self.done)), (tc.IDLE, 1))
        # anche l'ispezione aspetta il segnale, poi si annulla
        self.configure(inspection=True)
        self.feed(300.0, "I", 0)
        self.feed(300.1, "L", 0)
        self.assertEqual(self.timer.state, tc.INSPECT)
        self.timer.stackmat_state(lost)
        self.assertEqual(self.timer.state, tc.INSPECT)
        self.expire()
        self.assertEqual((self.timer.state, self.lost), (tc.IDLE, [True, True]))

    def test_inspection_ends_when_the_stackmat_started(self):
        # partenza vista in ritardo (segnale tornato a solve iniziata): la penalità dipende da
        # quando lo Stackmat è partito, non da quando arriva il pacchetto
        self.configure(inspection=True)
        self.feed(49.9, "I", 0)
        self.feed(50.0, "L", 0)
        self.assertEqual(self.timer.state, self.tc.INSPECT)
        self.feed(67.0, " ", 1500)          # partito a 65,5: 15,5 s di ispezione
        self.feed(67.1, " ", 1600)
        self.assertEqual(self.timer.state, self.tc.RUNNING)
        self.feed(68.0, "S", 2500)
        self.assertEqual(self.done, [(2500, PEN_PLUS2)])


if __name__ == "__main__":
    unittest.main()
