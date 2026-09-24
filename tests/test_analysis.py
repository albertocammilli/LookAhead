"""Test di nomi delle sessioni, import da csTimer, medie aggiuntive e analisi.

    py -m unittest discover -s tests
"""

import json
import math
import os
import sys
import tempfile
import unittest
from datetime import datetime

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from cstimerpro import analysis as A  # noqa: E402
from cstimerpro.model import Session, Solve, Store, default_name_number, session_name  # noqa: E402
from cstimerpro.stats import SessionStats, rolling_average, rolling_mean  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402


class TempDirCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self._appdata = os.environ.get("APPDATA")
        os.environ["APPDATA"] = self.tmp.name          # mai i dati reali dell'utente

    def tearDown(self):
        if self._appdata is None:
            os.environ.pop("APPDATA", None)
        else:
            os.environ["APPDATA"] = self._appdata
        self.tmp.cleanup()

    def path(self, name):
        return os.path.join(self.tmp.name, name)


class TestSessionNames(TempDirCase):
    def test_default_names(self):
        st = Store(self.path("s.json"))
        self.assertEqual(st.sessions[0].name, "Sessione 1 (3x3)")
        self.assertEqual(st.new_session("222").name, "Sessione 2 (2x2)")
        self.assertEqual(st.new_session("333oh").name, "Sessione 3 (3x3 OH)")
        st.sessions[0].name = "Allenamento"
        self.assertEqual(st.default_name("333bf"), "Sessione 4 (3BLD)")
        self.assertEqual(default_name_number("Sessione 12 (Skewb)"), 12)
        self.assertIsNone(default_name_number("Allenamento"))
        self.assertEqual(session_name(7, "pyram"), "Sessione 7 (Pyraminx)")

    def test_reorder(self):
        st = Store(self.path("s.json"))
        a = st.sessions[0]
        b = st.new_session("222")
        c = st.new_session("skewb")
        st.reorder([c.id, a.id])
        self.assertEqual([s.id for s in st.sessions], [c.id, a.id, b.id])


class TestCsTimerImport(TempDirCase):
    def _write(self, data) -> str:
        p = self.path("cstimer.txt")
        with open(p, "w", encoding="utf-8") as f:
            json.dump(data, f)
        return p

    def test_import_renames_and_replaces_placeholder(self):
        meta = {"1": {"name": 1, "opt": {}, "rank": 2}, "2": {"name": 2, "opt": {"scrType": "222so"}, "rank": 1},
                "3": {"name": "Gara", "opt": {"scrType": "pyrso"}, "rank": 3},
                "5": {"name": 5, "opt": {"scrType": "666wca"}, "rank": 4}}
        t = 1_700_000_000
        data = {"session1": [[[0, 12340], "R U", "", t], [[2000, 13000], "F", "ciao", t + 60]],
                "session2": [[[-1, 5000], "U", "", t + 5]],
                "session3": [[[0, 4000], "L", "", t + 9]],
                "session5": [[[0, 60000], "Rw", "", t + 20]],
                "properties": {"sessionData": json.dumps(meta)}}
        st = Store(self.path("s.json"))
        n_s, n_t, skipped = st.import_cstimer(self._write(data))
        self.assertEqual((n_s, n_t), (3, 4))
        self.assertEqual(len(skipped), 1)
        # l'ordine segue il rank di csTimer; la sessione vuota iniziale sparisce
        self.assertEqual([s.name for s in st.sessions], ["Sessione 2 (2x2)", "Sessione 1 (3x3)", "Gara"])
        self.assertEqual(st.current.name, "Sessione 1 (3x3)")
        s1 = st.sessions[1]
        self.assertEqual((s1.solves[1].penalty, s1.solves[1].comment), (PEN_PLUS2, "ciao"))
        self.assertEqual(st.sessions[0].solves[0].penalty, PEN_DNF)
        self.assertEqual(st.next_session_number(), 3)

    def test_existing_sessions_are_kept(self):
        st = Store(self.path("s.json"))
        st.sessions[0].solves.append(Solve(10000))
        data = {"session1": [[[0, 12340], "R U", "", 1_700_000_000]],
                "properties": {"sessionData": json.dumps({"1": {"name": 1, "opt": {}}})}}
        st.import_cstimer(self._write(data))
        self.assertEqual([s.name for s in st.sessions], ["Sessione 1 (3x3)", "Sessione 1 (3x3) (2)"])


class TestExtraAverages(unittest.TestCase):
    def test_rolling_mean(self):
        v = np.array([10000.0, 11000.0, 12005.0, math.inf, 9000.0])
        r = rolling_mean(v, 3, False)
        self.assertTrue(math.isnan(r[1]))
        self.assertEqual(r[2], 11000.0)          # 11001.67 -> 11.00
        self.assertTrue(math.isinf(r[3]))

    def test_series_cache(self):
        class S:
            def __init__(self, raw):
                self.raw, self.penalty = raw, PEN_OK

        st = SessionStats()
        st.recompute([S(10000 + 37 * i % 900) for i in range(80)], False)
        a50 = st.series("ao50")
        np.testing.assert_array_equal(a50, rolling_average(st.vals, 50, False))
        st.append(S(15000))
        self.assertEqual(st.series("ao50").size, 81)
        self.assertIs(st.series("ao5"), st.series("ao5"))          # in cache, non ricalcolata


def _session(name, event, times, t0, step=60.0):
    s = Session(name=name, event=event)
    s.solves = [Solve(raw=abs(int(x)), penalty=PEN_DNF if x < 0 else PEN_OK, date=t0 + i * step)
                for i, x in enumerate(times)]
    return s


class TestAnalysis(unittest.TestCase):
    def test_describe(self):
        v = np.array([10000.0, 12000.0, 14000.0, math.inf, 16000.0, 18000.0])
        d = A.describe(v, False, raws=v.clip(0, 20000), pens=np.array([0, 0, 2000, -1, 0, 0]))
        self.assertEqual((d["n"], d["ok"], d["dnf"], d["plus2"]), (6, 5, 1, 1))
        self.assertEqual(d["mean"], 14000.0)
        self.assertEqual(d["median"], 14000.0)
        self.assertEqual(d["best"], 10000.0)
        self.assertAlmostEqual(d["sd"], np.std([10, 12, 14, 16, 18], ddof=1) * 1000)
        self.assertEqual(d["ao5_best"], 14000.0)   # 10 12 14 DNF 16 -> (12+14+16)/3
        subx = dict(d["subx"])
        self.assertTrue(all(subx[x] == int((v[np.isfinite(v)] < x).sum()) for x in subx))

    def test_pb_history(self):
        t0 = datetime(2026, 1, 10, 12).timestamp()
        a = _session("A", "333", [20000, 18000, 19000, 15000], t0)
        b = _session("B", "333", [17000, 14000], t0 + 30)        # intercalata per data
        ed = A.build_event_data("333", [a, b], False)
        singles = A.pb_history(ed)["single"]
        self.assertEqual([p.value for p in singles], [20000.0, 17000.0, 14000.0])
        self.assertEqual(singles[1].prev, 20000.0)
        self.assertEqual(ed.sessions[singles[2].session].name, "B")

    def test_periods(self):
        d = datetime(2026, 9, 17, 15, 30)
        self.assertEqual(A.period_start("week", d), datetime(2026, 9, 14))
        self.assertEqual(A.period_start("month", d), datetime(2026, 9, 1))
        self.assertEqual(A.shift_period("month", datetime(2026, 12, 1), 1), datetime(2027, 1, 1))
        self.assertEqual(A.shift_period("month", datetime(2026, 1, 1), -1), datetime(2025, 12, 1))
        self.assertEqual(A.period_label("week", datetime(2026, 9, 14)), "14–20 settembre 2026")
        self.assertEqual(A.period_label("day", datetime(2026, 9, 14)), "lunedì 14 settembre 2026")

    def test_streaks(self):
        days = {10, 11, 12, 20, 21}
        st = A.streaks(days, 22)
        self.assertEqual((st["current"], st["longest"], st["longest_end"]), (2, 3, 12))
        self.assertEqual(A.streaks(days, 25)["current"], 0)

    def test_group_and_report(self):
        t_aug = datetime(2026, 8, 5, 18).timestamp()
        t_sep = datetime(2026, 9, 3, 18).timestamp()
        old = _session("S1", "333", [20000] * 30, t_aug)
        new = _session("S2", "333", [15000] * 10 + [25000] * 2, t_sep)
        data = A.collect([old, new], False)
        rows = A.group_stats(data["333"], "month", False)
        self.assertEqual([(r["start"].month, r["n"]) for r in rows], [(8, 30), (9, 12)])
        rep = A.period_report(data, "month", datetime(2026, 9, 1), False, now=datetime(2026, 9, 20))
        p = rep["events"]["333"]
        self.assertEqual((rep["n"], rep["prev_n"], rep["days_active"]), (12, 30, 1))
        self.assertEqual(p["base_mean"], 20000.0)
        self.assertEqual(p["below_base"], 10)
        self.assertAlmostEqual(p["vs_base"], (20000 - (15000 * 10 + 25000 * 2) / 12) / 20000 * 100)
        self.assertEqual(sum(rep["activity"]), 12)
        self.assertTrue(any(r.kind == "single" and r.value == 15000.0 for r in p["pbs"]))

    def test_histogram(self):
        v = np.array([9000.0, 10000.0, 10500.0, 11000.0, 60000.0, math.inf])
        edges = A.hist_bins([v])
        counts = A.histogram(v, edges)
        self.assertEqual(int(counts.sum()), 5)            # i fuori scala finiscono nelle classi estreme
        self.assertTrue(np.all(np.diff(edges) > 0))


if __name__ == "__main__":
    unittest.main()
