"""Senza interfaccia: sessioni di allenamento, file rovinati, ricerca nella lista, annulla, classifica
dei PB, obiettivi misurabili, ricostruzioni, frasi del Riepilogo, impostazioni ed eventi nuovi.

    py -m unittest tests.test_modes_core
"""

import json
import math
import os
import sys
import tempfile
import unittest
from datetime import date, datetime, timedelta
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from cstimerpro import analysis as A  # noqa: E402
from cstimerpro import insights as I  # noqa: E402
from cstimerpro.events import CSTIMER_SCRTYPE, EVENT_ORDER, EVENTS  # noqa: E402
from cstimerpro.model import (KIND_NORMAL, KIND_PHASES, KIND_TRAINING, Session, SessionView, Solve,  # noqa: E402
                              Store)
from cstimerpro.progress import goal_progress, new_measurable_goal, period_deadline, record_hits  # noqa: E402
from cstimerpro.recon import analyze  # noqa: E402
from cstimerpro.search import matching, parse_query  # noqa: E402
from cstimerpro.settings import DEFAULTS, PB_RANK_LIMIT, SETTINGS_VERSION, Settings  # noqa: E402
from cstimerpro.stats import SessionStats, best_values, pb_set, ranks_of  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_value  # noqa: E402
from cstimerpro.undo import UNDO_LIMIT, DeletedSolve, UndoStack  # noqa: E402

INF = math.inf


def fmt(v):
    return format_value(v, False, ".")


def session(values, start=0.0, step=60.0, kind=KIND_NORMAL, event="333", **kw):
    s = Session("S", event, kind=kind, solves=[Solve(int(v), date=start + i * step) for i, v in enumerate(values)],
                **kw)
    s.ensure_stats(False)
    return s


class ModelTests(unittest.TestCase):
    def test_solve_json(self):
        s = Solve(12340, PEN_PLUS2, "R U", 5.0, "bella", case="pll_Ua", recon="R U R'")
        back = Solve.from_json(json.loads(json.dumps(s.to_json())))
        self.assertEqual(back, s)
        self.assertEqual(len(Solve(1000).to_json()), 5)                  # senza extra: formato di prima
        self.assertEqual(Solve.from_json([1000, 0, "", 1.0]).comment, "")
        # i tempi divisi dei vecchi file (funzione rimossa) si ignorano e non si riscrivono
        old = Solve.from_json([1000, 0, "", 1.0, "", {"splits": [500, 500], "case": "pll_H"}])
        self.assertFalse(hasattr(old, "splits"))
        self.assertEqual(old.to_json(), [1000, 0, "", 1.0, "", {"case": "pll_H"}])

    def test_damaged_solves_and_sessions_are_skipped(self):
        for bad in (None, 5, "x", [1000, 0, "", None], [1000, "x"], ["x"], [True, 0, "", 1.0], [1000, 0, "", float("nan")],
                    [1000, 0, "", "1.0"]):
            with self.assertRaises((TypeError, ValueError), msg=repr(bad)):
                Solve.from_json(bad)
        self.assertEqual(Solve.from_json([1000, 7, "", 1.0]).penalty, PEN_OK)      # penalità sconosciuta: nessuna
        s = Session.from_json({"name": "x", "event": 5, "created": None,
                               "solves": [[1000, 0, "", 1.0], [1000, 0, "", None], "x", [2000, 0, "", 2.0]]})
        self.assertEqual(([x.raw for x in s.solves], s.event, s.created), ([1000, 2000], "333", 1.0))
        with self.assertRaises(TypeError):
            Session.from_json([1, 2])

    def test_session_kinds(self):
        b = Session("T", "222", kind=KIND_TRAINING, training={"set": "cll", "cases": ["cll_S_B"]})
        back = Session.from_json(json.loads(json.dumps(b.to_json())))
        self.assertEqual((back.kind, back.training), (b.kind, b.training))
        self.assertNotIn("kind", Session("N", "333").to_json())
        weird = Session.from_json({"name": "x", "event": "333", "kind": "boh", "phases": ["a"]})
        self.assertEqual(weird.kind, KIND_NORMAL)
        self.assertFalse(hasattr(weird, "phases"))

    def test_store_falls_back_to_the_backup(self):
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "sessions.json")
            good = {"format": "cstimerpro", "version": 1, "current": "b",
                    "sessions": [{"id": "b", "name": "Riserva", "event": "222", "solves": [[5000, 0, "", 1.0, ""]]}]}
            with open(path + ".bak", "w", encoding="utf-8") as f:
                json.dump(good, f)
            for broken in ([1, 2], {"sessions": "abc"}, "testo", 5, None):
                with open(path, "w", encoding="utf-8") as f:
                    json.dump(broken, f)
                store = Store(path)
                self.assertEqual([s.name for s in store.sessions], ["Riserva"], repr(broken))
                self.assertEqual(store.current.solves[0].raw, 5000)
            # forma giusta ma con solve e sessioni rovinate: si salta solo quello che non va
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"current": ["x"], "sessions": [
                    {"id": "a", "name": "Principale", "event": "333",
                     "solves": [[1000, 0, "", None], [1000, "x"], [12000, 0, "R", 2.0, ""]]},
                    "rotta", [1, 2], {"id": "c", "kind": "phases", "solves": []}]}, f)
            store = Store(path)
            self.assertEqual([s.name for s in store.sessions], ["Principale"])
            self.assertEqual([x.raw for x in store.current.solves], [12000])
            # niente da leggere da nessuna parte: si parte con una sessione vuota
            os.remove(path + ".bak")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"sessions": {"a": 1}}, f)
            self.assertEqual(len(Store(path).sessions), 1)
            with self.assertRaises(ValueError):
                with open(path, "w", encoding="utf-8") as f:
                    json.dump([1], f)
                Store.read_backup(path)

    def test_old_phase_sessions_and_splits_are_purged(self):
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "sessions.json")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"current": "old", "sessions": [
                    {"id": "old", "kind": "phases", "phases": ["A", "B"], "event": "333",
                     "solves": [[9000, 0, "", 1.0, "", {"splits": [4000, 5000]}]]},
                    {"id": "keep", "event": "333", "solves": [[8000, 0, "", 2.0, "", {"splits": [8000]}]]}]}, f)
            store = Store(path)
            self.assertEqual([s.id for s in store.sessions], ["keep"])
            self.assertEqual(store.current_id, "keep")
            with open(path, encoding="utf-8") as f:
                saved = json.load(f)
            self.assertEqual(saved["sessions"][0]["solves"][0], [8000, 0, "", 2.0, ""] + [{}])

    def test_store_names_and_lookup(self):
        with tempfile.TemporaryDirectory() as temp:
            store = Store(os.path.join(temp, "sessions.json"))
            first = store.current
            with self.assertRaises(ValueError):
                store.new_session("333", kind=KIND_PHASES)
            tr = store.new_session("333", kind=KIND_TRAINING, training={"set": "pll", "cases": []})
            self.assertEqual(tr.name, "Algorithm trainer PLL (3x3)")
            tr2 = store.new_session("333", kind=KIND_TRAINING, training={"set": "oll", "cases": []})
            self.assertIs(store.session_for_event("333"), first)
            self.assertIsNone(store.session_for_event("333", KIND_PHASES))
            self.assertIs(store.session_for_event("333", KIND_TRAINING, "pll"), tr)
            self.assertIs(store.session_for_event("333", KIND_TRAINING, "oll"), tr2)
            self.assertIsNone(store.session_for_event("222", KIND_PHASES))

    def test_insert_keeps_the_statistics_aligned(self):
        rng = np.random.default_rng(3)
        s = session(rng.integers(9000, 15000, 40))
        s.stats.series("ao12")
        s.stats.series("mo3")
        removed = s.solves[17]
        s.delete_solve(17)
        s.insert_solve(17, removed)
        fresh = SessionStats()
        fresh.recompute(s.solves, False)
        for kind in ("ao5", "ao12", "mo3"):
            np.testing.assert_array_equal(s.stats.series(kind), fresh.series(kind))
        np.testing.assert_array_equal(s.stats.vals, fresh.vals)

    def test_views_of_special_sessions(self):
        tr = session([5000, 6000], kind=KIND_TRAINING, training={"set": "pll", "cases": ["pll_H"]})
        tr.solves[0].case = "pll_H"
        view = SessionView.of(tr, False)
        self.assertEqual(view.cases, ("pll_H", ""))
        self.assertEqual(view.training["set"], "pll")

    def test_special_sessions_stay_out_of_the_analysis(self):
        normal = session([10000, 11000])
        tr = session([1000], kind=KIND_TRAINING, training={"set": "pll", "cases": []})
        data = A.collect([normal, tr], False)
        self.assertEqual(data["333"].n, 2)
        self.assertEqual(data["all"].n, 3)                             # ma contano per attività e streak


class StatsTests(unittest.TestCase):
    def test_pb_ranking(self):
        a, da = np.array([10, 12, INF]), np.array([5.0, 6.0, 7.0])
        b, db = np.array([11, 10]), np.array([1.0, 2.0])
        top = best_values([(a, da), (b, db)], 3)
        np.testing.assert_array_equal(top[0], [10, 10, 11])
        np.testing.assert_array_equal(top[1], [2.0, 5.0, 1.0])          # a parità prima il più vecchio
        # il 10 fatto dopo è PB2, non un altro PB
        np.testing.assert_array_equal(ranks_of(a, da, top), [2, 0, 0])
        np.testing.assert_array_equal(ranks_of(b, db, top), [3, 1])
        np.testing.assert_array_equal(ranks_of([9, 10, 11], [9.0, 9.0, 9.0], top), [1, 3, 0])
        self.assertEqual(best_values([], 3).size, 0)
        np.testing.assert_array_equal(ranks_of([5], [1.0], best_values([], 3)), [0])

    def test_equal_average_after_a_pb_is_only_pb2(self):
        # PB ao5, poi entra un tempo che non conta (il peggiore) ed esce un altro peggiore:
        # la media resta uguale, il PB è solo il primo
        now = datetime(2026, 9, 22, 12).timestamp()
        s = session([9100, 9200, 9300, 9400] * 2 + [9000, 5000, 5100, 5200, 5300], start=now, step=10)
        s.add_solve(Solve(9500, date=now + 1000))
        st = s.ensure_stats(False)
        ao5 = st.series("ao5")
        self.assertEqual((ao5[-2], ao5[-1]), (5200, 5200))
        ranks = ranks_of(ao5, st.dates, best_values([(ao5, st.dates)], 3))
        self.assertEqual((ranks[-2], ranks[-1]), (1, 2))
        self.assertNotIn(len(s.solves) - 1, pb_set(ao5))
        self.assertEqual([m for _, m in record_hits([s], s, ["ao5"], ["ever"], rank_max=3)], ["PB2 ao5!"])
        self.assertEqual(record_hits([s], s, ["ao5"], ["ever"]), [])    # senza PB2: nessuna notifica

    def test_record_notification_ranks(self):
        now = datetime(2026, 9, 22, 12).timestamp()
        a = session([10000, 11000, 12000] + [20000] * 14, start=now - 1000, step=10)
        b = session([10500], start=now - 2000)                          # un'altra sessione dello stesso evento
        a.add_solve(Solve(11500, date=now))
        msgs = [m for _, m in record_hits([a, b], a, ["single"], ["ever"], rank_max=5)]
        self.assertEqual(msgs, ["PB4 singolo!"])
        self.assertEqual(record_hits([a, b], a, ["single"], ["ever"], rank_max=3), [])
        self.assertEqual(record_hits([a, b], a, ["single"], ["day"], rank_max=5), [])     # solo con "di sempre"
        a.add_solve(Solve(11000, date=now + 1))                        # pari al secondo: sta dopo di lui
        msgs = [m for _, m in record_hits([a], a, ["single"], ["ever"], rank_max=5, ever_label=" della sessione")]
        self.assertEqual(msgs, ["PB3 singolo della sessione!"])
        a.add_solve(Solve(10000, date=now + 1.5))                      # pari al PB: è PB2, non un altro PB
        msgs = [m for _, m in record_hits([a], a, ["single"], ["ever"], rank_max=5)]
        self.assertEqual(msgs, ["PB2 singolo!"])
        a.add_solve(Solve(9000, date=now + 2))
        self.assertEqual([m for _, m in record_hits([a], a, ["single"], ["ever"], rank_max=5)], ["Nuovo PB singolo!"])
        # all'inizio di una sessione non si festeggia ogni solve: servono 4 tempi per posizione
        c = session([10000, 11000, 12000], start=now)
        c.add_solve(Solve(10500, date=now + 500))
        self.assertEqual(record_hits([c], c, ["single"], ["ever"], rank_max=5), [])

    def test_record_hits_with_the_given_precision(self):
        now = datetime(2026, 9, 22, 12).timestamp()
        a = session([10005, 10009], start=now - 100, step=10)
        a.add_solve(Solve(10001, date=now))
        # al centesimo 10.00 pareggia il PB, al millesimo lo batte
        self.assertEqual(record_hits([a], a, ["single"], ["ever"], millis=False), [])
        self.assertEqual([m for _, m in record_hits([a], a, ["single"], ["ever"], millis=True)],
                         ["Nuovo PB singolo!"])


class SearchTests(unittest.TestCase):
    def setUp(self):
        today = date(2026, 9, 24)
        noon = datetime(2026, 9, 24, 12).timestamp()
        yesterday = noon - 86400
        self.today = today
        self.s = Session("S", "333", solves=[
            Solve(12340, date=yesterday, comment="Bella solve, cross facile"),
            Solve(11050, date=yesterday + 60, comment="PERCHÉ così lenta?"),
            Solve(9990, PEN_PLUS2, date=noon),
            Solve(15000, PEN_DNF, date=noon + 60, comment="pop"),
            Solve(12390, date=noon + 120, comment="bella"),
            Solve(65200, date=noon - 86400 * 30),
        ])

    def found(self, text):
        return matching(self.s, parse_query(text, self.today), False).tolist()

    def test_words_and_phrases(self):
        self.assertEqual(self.found("bella"), [0, 4])
        self.assertEqual(self.found("perche"), [1])                     # accenti e maiuscole non contano
        self.assertEqual(self.found('"cross facile"'), [0])
        self.assertEqual(self.found("bella cross"), [0])                # le condizioni si sommano
        self.assertEqual(self.found("nessuno"), [])

    def test_times(self):
        self.assertEqual(self.found("12"), [0, 4])                      # tutti i 12.xx
        self.assertEqual(self.found("11.9"), [2])                       # 9.99+2: conta il tempo con il +2
        self.assertEqual(self.found("12.3"), [0, 4])
        self.assertEqual(self.found("<11.5"), [1])
        self.assertEqual(self.found(">=12.39"), [4, 5])
        self.assertEqual(self.found("11-12"), [1, 2])
        self.assertEqual(self.found("1:05"), [5])

    def test_dates_and_penalties(self):
        self.assertEqual(self.found("oggi"), [2, 3, 4])
        self.assertEqual(self.found("ieri"), [0, 1])
        self.assertEqual(self.found("23/09"), [0, 1])
        self.assertEqual(self.found("23/09-24/09 bella"), [0, 4])
        self.assertEqual(self.found("dnf"), [3])
        self.assertEqual(self.found("+2"), [2])
        self.assertTrue(parse_query("  ").empty)
        # "25/12" a settembre è il Natale dell'anno scorso
        q = parse_query("25/12", self.today)
        self.assertEqual(datetime.fromtimestamp(q.date_ranges[0][0]).year, 2025)

    def test_impossible_dates_never_raise(self):
        # date prima del 1970 (su Windows non si convertono), anni a metà, 29/02 in un anno
        # non bisestile, fuori scala: diventano parole (o un intervallo vuoto), mai un errore
        for text in ("21/09/202", "1/1/1969", "31/12/1969-2/1/1970", "29/02", "31/02", "1/1/9999",
                     "1/1/1-1/1/9999", "last:20000d", "last:99999999999999999999d", "0/0", "99/99/99"):
            q = parse_query(text, self.today)
            self.assertIsInstance(matching(self.s, q, False), np.ndarray, text)
        self.assertEqual(parse_query("1/1/1969", self.today).words, ["1/1/1969"])
        self.assertEqual(parse_query("29/02", date(2028, 1, 10)).words, ["29/02"])      # 29/02/2027 non esiste
        self.assertEqual(self.found("last:20000d"), [0, 1, 2, 3, 4, 5])
        self.assertEqual(self.found("last:2d"), [0, 1, 2, 3, 4])


class UndoTests(unittest.TestCase):
    def test_undo_redo(self):
        st = UndoStack()
        self.assertIsNone(st.undo())
        a, b, c = (DeletedSolve("s", i, Solve(1000 * i)) for i in (1, 2, 3))
        st.push(a)
        st.push(b)
        self.assertIs(st.undo(), b)
        self.assertIs(st.undo(), a)
        self.assertIsNone(st.undo())
        self.assertIs(st.redo(), a)
        st.push(c)                                                       # una nuova eliminazione azzera "ripeti"
        self.assertIsNone(st.redo())
        for i in range(UNDO_LIMIT + 10):
            st.push(DeletedSolve("s", i, Solve(1)))
        n = 0
        while st.undo() is not None:
            n += 1
        self.assertEqual(n, UNDO_LIMIT)

    def test_undo_of_a_deleted_session_is_not_redone(self):
        st = UndoStack()
        st.push(DeletedSolve("sparita", 0, Solve(1000)))
        st.push(DeletedSolve("ok", 0, Solve(2000)))
        alive = {"ok"}.__contains__
        self.assertEqual(st.undo(alive).session_id, "ok")
        self.assertEqual(st.undo(alive).session_id, "sparita")       # restituita, per avvisare
        self.assertEqual(st.redo().session_id, "ok")
        self.assertIsNone(st.redo())                                  # quella della sessione sparita no


class GoalTests(unittest.TestCase):
    def test_countdown_days_follow_the_language(self):
        from cstimerpro import i18n
        from cstimerpro.progress import countdown
        goal = dict(created=0, deadline=1000 + 5 * 86400 + 3600, done=False)
        self.assertEqual(countdown(goal, now=1000), "5 g 01:00:00")
        old = i18n.language()
        try:
            i18n.set_language("en")
            self.assertEqual(countdown(goal, now=1000), "5 d 01:00:00")
        finally:
            i18n.set_language(old)

    def test_record_goal(self):
        t0 = 1_000_000.0
        s = session([11000, 15000], start=t0 - 100, step=10)             # prima dell'obiettivo: non contano
        goal = new_measurable_goal("record", "333", None, t0, "duration", 3600, metric="single", target=12000,
                                   start=14000, fmt=fmt)
        self.assertEqual(goal["text"], "singolo sotto 12.00")
        p = goal_progress(goal, [s], False)
        self.assertEqual((p["value"], p["fraction"], p["reached"]), (INF, 0.0, False))
        s.add_solve(Solve(13000, date=t0 + 10))
        p = goal_progress(goal, [s], False)
        self.assertEqual((p["value"], p["fraction"]), (13000, 0.5))       # da 14.00 a 12.00: a metà
        s.add_solve(Solve(11990, date=t0 + 20))
        self.assertTrue(goal_progress(goal, [s], False)["reached"])
        ao5 = new_measurable_goal("record", "333", None, t0, "duration", 3600, metric="ao5", target=12000, fmt=fmt)
        self.assertEqual(goal_progress(ao5, [s], False)["value"], INF)    # servono 5 solve dopo la creazione

    def test_count_goal(self):
        t0 = 2_000_000.0
        s = session([11000], start=t0 - 10)
        other = session([9000, 9000], start=t0 + 5, event="222")
        special = session([9000] * 5, start=t0 + 5, kind=KIND_TRAINING, training={"set": "pll", "cases": []})
        goal = new_measurable_goal("count", "333", None, t0, "day", count=3, target=12000, fmt=fmt)
        self.assertEqual(goal["text"], "3 solve sotto 12.00 (oggi)")
        self.assertEqual(goal["deadline"], period_deadline("day", t0))
        for v in (11500, 12500, 11000):
            s.add_solve(Solve(v, date=t0 + 20))
        s.add_solve(Solve(1000, PEN_DNF, date=t0 + 30))
        p = goal_progress(goal, [s, other, special], False)
        self.assertEqual((p["value"], p["reached"]), (2, False))
        any_goal = new_measurable_goal("count", None, None, t0, "duration", 3600, count=6)
        self.assertEqual(any_goal["text"], "6 solve")
        p = goal_progress(any_goal, [s, other, special], False)
        self.assertEqual((p["value"], p["reached"]), (6, True))          # anche DNF e altri eventi
        with self.assertRaises(ValueError):
            new_measurable_goal("record", None, None, t0, "day", target=12000)
        with self.assertRaises(ValueError):
            new_measurable_goal("count", None, None, t0, "day", count=3, target=12000)
        with self.assertRaises(ValueError):
            new_measurable_goal("count", "333", None, t0, "duration", 0, count=3)

    def test_count_goal_with_averages_does_not_overlap(self):
        t0 = 3_000_000.0
        s = session([], start=t0)
        goal = new_measurable_goal("count", "333", None, t0 - 1, "duration", 3600, metric="ao5", target=12000,
                                   count=2, fmt=fmt)
        self.assertEqual(goal["text"], "2 ao5 sotto 12.00")
        for i in range(7):                                                # 7 solve buone: 3 ao5 di fila
            s.add_solve(Solve(11000, date=t0 + i))
        p = goal_progress(goal, [s], False)
        self.assertEqual((p["value"], p["reached"]), (1, False))          # dopo la prima ne servono 5 nuove
        for i in range(3):
            s.add_solve(Solve(11000, date=t0 + 10 + i))
        self.assertEqual(goal_progress(goal, [s], False)["value"], 2)
        custom = new_measurable_goal("count", "333", None, t0 - 1, "duration", 3600, metric="ao7", count=1, fmt=fmt)
        self.assertEqual((custom["text"], goal_progress(custom, [s], False)["value"]), ("1 ao7", 1))
        with self.assertRaises(ValueError):
            new_measurable_goal("count", "333", None, t0, "duration", 60, metric="ao2")
        late = session([9000] * 5, start=goal["deadline"] + 1)          # dopo la scadenza: non contano
        self.assertEqual(goal_progress(goal, [s, late], False)["value"], 2)

    def test_streak_goal(self):
        t0 = 4_000_000.0
        goal = new_measurable_goal("streak", "333", None, t0, "duration", 3600, target=15000, count=3, fmt=fmt)
        self.assertEqual(goal["text"], "3 solve di fila sotto 15.00")
        a = session([14000, 14000, 16000, 14000], start=t0 + 1, step=10)
        b = session([14000], start=t0 + 100)                              # altra sessione dello stesso evento
        p = goal_progress(goal, [a, b], False)
        self.assertEqual((p["value"], p["current"], p["reached"]), (2, 2, False))
        a.add_solve(Solve(14500, date=t0 + 200))
        p = goal_progress(goal, [a, b], False)
        self.assertEqual((p["value"], p["current"], p["reached"]), (3, 3, True))
        no_dnf = new_measurable_goal("streak", "333bf", None, t0, "duration", 3600, count=2)
        self.assertEqual(no_dnf["text"], "2 solve di fila senza DNF")
        bld = session([60000], start=t0 + 1, event="333bf")
        bld.add_solve(Solve(50000, PEN_DNF, date=t0 + 2))
        bld.add_solve(Solve(55000, PEN_PLUS2, date=t0 + 3))
        self.assertEqual(goal_progress(no_dnf, [bld], False)["value"], 1)
        with self.assertRaises(ValueError):
            new_measurable_goal("streak", None, None, t0, "duration", 60, count=3)

    def test_daily_goal(self):
        day0 = datetime(2026, 9, 21, 9, 0).timestamp()                     # lunedì mattina
        goal = new_measurable_goal("daily", "333", None, day0, "duration", 7 * 86400, count=2, target=12000,
                                   days=3, consecutive=True, fmt=fmt)
        self.assertEqual(goal["text"], "2 solve sotto 12.00 al giorno per 3 giorni di fila")
        s = session([], start=day0)
        for day, times in ((0, [11000, 11000]), (1, [11000, 13000]), (2, [11000, 11000]),
                           (3, [11000, 11500, 11900])):
            for i, v in enumerate(times):
                s.add_solve(Solve(v, date=day0 + day * 86400 + 60 * (i + 1)))
        today = date(2026, 9, 24)
        p = goal_progress(goal, [s], False, today=today)
        self.assertEqual((p["value"], p["current"], p["today"], p["reached"]), (2, 2, 3, False))  # martedì rompe
        loose = dict(goal, consecutive=False)
        self.assertTrue(goal_progress(loose, [s], False, today=today)["reached"])        # 3 giorni buoni su 4
        with self.assertRaises(ValueError):                                # 10 giorni non entrano in una settimana
            new_measurable_goal("daily", "333", None, day0, "week", count=1, days=10)

    def test_pb_goal(self):
        from cstimerpro.progress import pb_and_baseline
        t0 = 6_000_000.0
        s = session([15000, 13000, 14000, 16000], start=t0 - 1000, step=10)
        self.assertEqual(pb_and_baseline([s], "single", False), (13000, 14500))   # PB e mediana recente
        self.assertEqual(pb_and_baseline([session([])], "single", False), (None, None))
        best, typical = pb_and_baseline([s], "single", False)
        goal = new_measurable_goal("pb", "333", None, t0, "duration", 3600, metric="single", target=best,
                                   start=typical, fmt=fmt)
        self.assertEqual(goal["text"], "Battere il PB singolo (13.00)")
        s.add_solve(Solve(13750, date=t0 + 1))
        p = goal_progress(goal, [s], False)
        self.assertEqual((p["fraction"], p["reached"]), (0.5, False))     # da 14.50 al PB di 13.00: a metà
        s.add_solve(Solve(13000, date=t0 + 2))
        self.assertFalse(goal_progress(goal, [s], False)["reached"])      # pareggiare non basta
        s.add_solve(Solve(12990, date=t0 + 3))
        self.assertTrue(goal_progress(goal, [s], False)["reached"])
        with self.assertRaises(ValueError):                               # nessun PB ancora
            new_measurable_goal("pb", "333", None, t0, "duration", 60, target=None)

    def test_day_mean_goal(self):
        day0 = datetime(2026, 9, 21, 8, 0).timestamp()
        goal = new_measurable_goal("daymean", "333", None, day0, "duration", 7 * 86400, target=13000, count=3,
                                   fmt=fmt)
        self.assertEqual(goal["text"], "media della giornata sotto 13.00 (almeno 3 solve)")
        s = session([], start=day0)
        for day, times in ((0, [12000, 12500]),                            # buona ma solo 2 solve
                           (1, [12000, 14000, 13500]),                     # 13.17: sopra
                           (2, [12000, 12500, 13000])):                    # 12.50: sotto
            for i, v in enumerate(times):
                s.add_solve(Solve(v, date=day0 + day * 86400 + 60 * (i + 1)))
        s.add_solve(Solve(9000, PEN_DNF, date=day0 + 2 * 86400 + 600))    # i DNF non entrano nella media
        p = goal_progress(goal, [s], False, today=date(2026, 9, 23))
        self.assertEqual((p["value"], p["best"], p["today_mean"], p["today_count"], p["reached"]),
                         (1, 12500, 12500, 4, True))
        more = new_measurable_goal("daymean", "333", None, day0, "duration", 7 * 86400, target=13200, count=3,
                                   days=2, consecutive=True, fmt=fmt)
        self.assertEqual(more["text"], "media della giornata sotto 13.20 (almeno 3 solve) per 2 giorni di fila")
        self.assertTrue(goal_progress(more, [s], False, today=date(2026, 9, 23))["reached"])
        with self.assertRaises(ValueError):
            new_measurable_goal("daymean", "333", None, day0, "duration", 3600, count=3)   # senza tempo

    def test_success_rate_goal(self):
        t0 = 7_000_000.0
        goal = new_measurable_goal("success", "333bf", None, t0, "duration", 3600, count=5, pct=60)
        self.assertEqual(goal["text"], "60% di solve riuscite su 5 tentativi")
        s = session([], start=t0, event="333bf")
        for i, pen in enumerate([PEN_OK, PEN_DNF, PEN_DNF, PEN_OK]):
            s.add_solve(Solve(60000, pen, date=t0 + 1 + i))
        p = goal_progress(goal, [s], False)
        self.assertEqual((p["value"], p["needed"], p["attempts"], p["reached"]), (2, 3, 4, False))
        self.assertLess(p["fraction"], 1)
        s.add_solve(Solve(60000, date=t0 + 10))                            # 3 su 5 = 60%: basta
        p = goal_progress(goal, [s], False)
        self.assertEqual((p["value"], p["current"], p["reached"]), (3, 3, True))
        timed = new_measurable_goal("success", "333", None, t0, "duration", 3600, count=4, pct=75, target=15000,
                                    fmt=fmt)
        self.assertEqual(timed["text"], "75% di solve sotto 15.00 su 4 tentativi")
        with self.assertRaises(ValueError):
            new_measurable_goal("success", "333bf", None, t0, "duration", 60, count=5, pct=0)

    def test_goal_status_and_archive(self):
        from cstimerpro.progress import goal_archive_info, goal_status
        t0 = 5_000_000.0
        goal = new_measurable_goal("count", None, None, t0, "duration", 1000, count=1)
        self.assertEqual(goal_status(goal, t0 + 10), "active")
        self.assertEqual(goal_status(goal, t0 + 1001), "expired")
        self.assertEqual(goal_archive_info(goal), {"elapsed": None, "left": None})
        goal.update(done=True, completed=t0 + 250)
        self.assertEqual(goal_status(goal, t0 + 1001), "done")
        self.assertEqual(goal_archive_info(goal), {"elapsed": 250, "left": 0.75})

    def test_missed_goals_stay_in_place_until_closed(self):
        from cstimerpro.backup import restored_personal
        from cstimerpro.progress import GOALS_VERSION, goal_place, migrate_goals
        t0 = 5_000_000.0
        goal = new_measurable_goal("count", None, None, t0, "duration", 1000, count=1)
        self.assertEqual(goal_place(goal, t0 + 10), "active")
        self.assertEqual(goal_place(goal, t0 + 1001), "missed")          # scaduto: resta al suo posto
        goal["archived"] = True                                          # chiuso con la ×
        self.assertEqual(goal_place(goal, t0 + 1001), "archive")
        self.assertEqual(goal_place(dict(goal, done=True, archived=False), t0 + 10), "archive")
        # i dati di prima: quelli già scaduti erano nell'archivio e ci restano, una volta sola
        old = new_measurable_goal("count", None, None, t0, "duration", 1000, count=1)
        live = new_measurable_goal("count", None, None, t0, "duration", 5000, count=1)
        data = migrate_goals({"goals": [old, live, "rotto", {"id": "senza scadenza"}]}, now=t0 + 2000)
        self.assertEqual((old.get("archived"), live.get("archived")), (True, None))
        self.assertEqual(data["goals_version"], GOALS_VERSION)
        migrate_goals(data, now=t0 + 9000)                               # dopo: scade e resta al suo posto
        self.assertEqual(goal_place(live, t0 + 9000), "missed")
        # un backup vecchio ripristinato: lo stesso
        past = new_measurable_goal("count", None, None, 1000.0, "duration", 10, count=1)
        restored = restored_personal({"personal": {"name": "x", "goals": [past]}}, None)
        self.assertTrue(restored["goals"][0]["archived"])
        self.assertEqual(restored["goals_version"], GOALS_VERSION)
        new = new_measurable_goal("count", None, None, 1000.0, "duration", 10, count=1)
        restored = restored_personal({"personal": {"goals": [new], "goals_version": GOALS_VERSION}}, None)
        self.assertNotIn("archived", restored["goals"][0])

    def test_period_deadlines(self):
        now = datetime(2026, 9, 24, 15, 30).timestamp()                   # giovedì
        self.assertEqual(datetime.fromtimestamp(period_deadline("day", now)), datetime(2026, 9, 25))
        self.assertEqual(datetime.fromtimestamp(period_deadline("week", now)), datetime(2026, 9, 28))
        self.assertEqual(datetime.fromtimestamp(period_deadline("month", now)), datetime(2026, 10, 1))
        self.assertEqual(period_deadline("duration", now, 90), now + 90)


class ReconTests(unittest.TestCase):
    def test_solved_stm_and_tps(self):
        info = analyze("cube3", "R U", "U' R' y2", 2000)                # risolto anche se girato
        self.assertTrue(info.solved)
        self.assertEqual((info.stm, info.tps, info.error), (2, 1.0, ""))
        self.assertFalse(analyze("cube3", "R U", "U'", 1000).solved)

    def test_lines(self):
        info = analyze("cube3", "R U F", "F' // cross\n\nU' R' // f2l", 3000)
        self.assertEqual(info.lines, [("cross", 1), ("f2l", 2)])          # le righe vuote non contano
        self.assertEqual(info.tps, 1.0)

    def test_errors_and_other_puzzles(self):
        self.assertIn("Q", analyze("cube3", "R", "R' Q", 1000).error)
        self.assertTrue(analyze("sq1", "(1,0) /", "/ (-1,0)", 1000).solved)
        self.assertIn("impossibile", analyze("sq1", "", "(2,0) /", 1000).error)
        self.assertTrue(analyze("megaminx", "R++ U", "U' R--", 1000).solved)
        self.assertEqual(analyze("clock", "UR1+", "UR1-", 1000).stm, 0)     # niente ricostruzione per il Clock
        self.assertEqual(analyze("cube3", "R", "   ", 1000).stm, 0)


def synthetic(evening=0.0, warmup=0.0, days=60, noise=0.03, seed=1):
    """Tre sedute al giorno (8, 14, 20) da 20 solve: la sera `evening` più veloce, le prime 5
    di ogni seduta `warmup` più lente."""
    rng = np.random.default_rng(seed)
    start = datetime(2026, 5, 1)
    solves = []
    for d in range(days):
        for hour in (8, 14, 20):
            t0 = (start + timedelta(days=d, hours=hour)).timestamp()
            for k in range(20):
                factor = 1 + rng.normal(0, noise)
                if hour == 20:
                    factor -= evening
                if k < 5:
                    factor += warmup
                solves.append(Solve(int(15000 * factor), date=t0 + 40 * k))
    s = Session("S", "333", solves=solves)
    return A.build_event_data("333", [s], False)


class InsightTests(unittest.TestCase):
    def test_no_habits_without_real_differences(self):
        self.assertEqual(I.habits(synthetic()), [])

    def test_evening_and_warm_up(self):
        found = I.habits(synthetic(evening=0.06, warmup=0.05))
        texts = [x.text for x in found]
        evening = [x for x in found if "**la sera**" in x.text]
        self.assertEqual(len(evening), 1, texts)
        self.assertEqual((evening[0].family, evening[0].tone), ("when", "good"))
        warm = [x for x in found if "**prime 5 solve**" in x.text]
        self.assertEqual(len(warm), 1, texts)
        self.assertEqual((warm[0].family, warm[0].tone), ("fatigue", "bad"))
        self.assertTrue(any("tra le 20 e le 21" in t for t in texts))

    def test_milestones(self):
        self.assertEqual(I.milestone(13_400), 13_000)
        self.assertEqual(I.milestone(13_000), 12_000)
        self.assertEqual(I.milestone(95_000), 90_000)
        self.assertEqual(I.sub_label(13_000, fmt), "sub-13")
        self.assertEqual(I.sub_label(90_000, fmt), "sub-1:30")
        self.assertEqual(I.sub_label(12_500, fmt), "sub-12.50")

    def test_cases(self):
        means = {"pll_Ua": (2000.0, 5), "pll_H": (1500.0, 3), "pll_Z": (3500.0, 4), "pll_T": (1000.0, 2)}
        found = I.case_insights("PLL", means, {"pll_Z": "Z", "pll_Ua": "Ua", "pll_H": "H"}, 6, fmt)
        self.assertIn("**Z** (3.50), **Ua** (2.00), **H** (1.50)", found[0].text)
        self.assertIn("**2**", found[1].text)                            # casi scelti mai fatti
        self.assertEqual({x.family for x in found}, {"cases"})
        self.assertIn("cases", I.FAMILIES)


class SettingsAndEventsTests(unittest.TestCase):
    def test_first_launch_follows_windows(self):
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "settings.json")
            with patch("cstimerpro.settings.windows_prefers_light", return_value=True):
                self.assertEqual(Settings(path)["theme"], "light")
            with patch("cstimerpro.settings.windows_prefers_light", return_value=False):
                self.assertEqual(Settings(path)["theme"], "dark")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"theme": "midnight", "settings_version": SETTINGS_VERSION}, f)
            with patch("cstimerpro.settings.windows_prefers_light", return_value=True):
                self.assertEqual(Settings(path)["theme"], "midnight")     # dal secondo avvio vale la scelta

    def test_new_keys_are_validated(self):
        self.assertNotIn("confirm_delete", DEFAULTS)
        with tempfile.TemporaryDirectory() as temp:
            s = Settings(os.path.join(temp, "settings.json"))
            s.update_from({"pb_rank_max": 99, "training_pick": "boh", "pct_decimals": 1})
            self.assertEqual((s["pb_rank_max"], s["training_pick"], s["pct_decimals"]), (PB_RANK_LIMIT, "deck", True))
            s.update_from({"pb_rank_max": True})
            self.assertEqual(s["pb_rank_max"], PB_RANK_LIMIT)
            s.update_from({"pb_rank_max": 0, "training_pick": "adaptive"})
            self.assertEqual((s["pb_rank_max"], s["training_pick"]), (1, "adaptive"))

    def test_training_orientation_default_is_white_top_green_front(self):
        self.assertEqual((DEFAULTS["training_top"], DEFAULTS["training_front"]), ("white", "green"))
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "settings.json")
            # il vecchio predefinito (giallo) passa al nuovo una volta sola
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"training_top": "yellow", "training_front": "red", "training_orientation_version": 2}, f)
            s = Settings(path)
            self.assertEqual((s["training_top"], s["training_front"]), ("white", "green"))
            # poi la scelta dell'utente resta, con qualsiasi colore
            s.update_from({"training_top": "orange", "training_front": "blue"})
            s.save()
            s = Settings(path)
            self.assertEqual((s["training_top"], s["training_front"]), ("orange", "blue"))

    def test_damaged_settings_never_raise(self):
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "settings.json")
            for data in ([1], "x", {"defaults_version": "abc", "settings_version": [2], "theme": "midnight",
                                    "training_orientation_version": None}):
                with open(path, "w", encoding="utf-8") as f:
                    json.dump(data, f)
                s = Settings(path)
                self.assertEqual(s["language"], DEFAULTS["language"])
            s.update_from({"dashboard_widgets": "streak", "chart_metrics": [1, 2], "colors": {"bg": 5},
                           "theme": 3, "hold_time": "lento", "improvement_ref": ["week"], "notify_kinds": "ao5",
                           "language": ["it"], "corner_radius": float("nan"), "ui_scale": True})
            for key in ("dashboard_widgets", "chart_metrics", "notify_kinds", "hold_time", "improvement_ref",
                        "language", "corner_radius", "ui_scale"):
                self.assertEqual(s[key], DEFAULTS[key], key)
            self.assertIsInstance(s.color("bg"), str)
            s.update_from([1])                                            # niente da fare
            s.update_from({"dashboard_widgets": ["goal", "streak"]})
            self.assertEqual(s["dashboard_widgets"], ["goal", "streak"])

    def test_reset_all_keeps_language_and_scale(self):
        with tempfile.TemporaryDirectory() as temp:
            s = Settings(os.path.join(temp, "settings.json"))
            s.update_from({"language": "it", "ui_scale": 150, "theme": "light", "hold_time": 0.5})
            s.reset()
            self.assertEqual((s["language"], s["ui_scale"], s["hold_time"]), ("it", 150, DEFAULTS["hold_time"]))
            s.reset("language")                                           # dalla sua pagina sì
            s.reset("scale")
            self.assertEqual((s["language"], s["ui_scale"]), (DEFAULTS["language"], DEFAULTS["ui_scale"]))

    def test_old_folder_paths_follow_only_inside_it(self):
        from cstimerpro import paths
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {"APPDATA": temp}):
            old = os.path.join(temp, "CsTimerPro")
            os.makedirs(old)
            sibling = os.path.join(temp, "CsTimerPro2", "sfondo.png")
            with open(os.path.join(old, "settings.json"), "w", encoding="utf-8") as f:
                json.dump({"bg_image": sibling, "stackmat_device": os.path.join(old, "x")}, f)
            with open(os.path.join(old, "personal.json"), "w", encoding="utf-8") as f:
                json.dump({"avatar": old.replace("\\", "/") + "/a.png", "bio": old + "\\b"}, f)
            new = paths.data_dir()
            with open(os.path.join(new, "settings.json"), encoding="utf-8") as f:
                settings = json.load(f)
            with open(os.path.join(new, "personal.json"), encoding="utf-8") as f:
                personal = json.load(f)
            self.assertEqual(settings["bg_image"], sibling)                # cartella vicina: invariata
            self.assertEqual(settings["stackmat_device"], os.path.join(old, "x"))   # non è un percorso
            self.assertEqual(personal["avatar"], new.replace("\\", "/") + "/a.png")
            self.assertEqual(personal["bio"], old + "\\b")

    def test_puzzle_colors_keep_opposite_faces(self):
        with tempfile.TemporaryDirectory() as temp:
            s = Settings(os.path.join(temp, "settings.json"))
        cube = dict(zip("URFDLB", s.puzzle_face_colors("cube3")))
        sq1 = dict(zip("URFDLB", s.puzzle_face_colors("sq1")))
        # Square-1 come TNoodle: giallo sopra, rosso davanti, verde a destra, blu a sinistra
        self.assertEqual((sq1["U"], sq1["F"], sq1["R"], sq1["L"], sq1["B"], sq1["D"]),
                         (cube["D"], cube["R"], cube["F"], cube["B"], cube["L"], cube["U"]))
        opposite = {cube[a]: cube[b] for a, b in ("UD", "DU", "FB", "BF", "RL", "LR")}
        for a, b in ("UD", "FB", "RL"):
            self.assertEqual(opposite[sq1[a]], sq1[b])

    def test_events(self):
        self.assertEqual(sorted(EVENT_ORDER), sorted(EVENTS))
        self.assertEqual(EVENT_ORDER[:3], ["333", "222", "444"])
        for cs, ev in (("444wca", "444"), ("mgmp", "minx"), ("clkwca", "clock"), ("sqrs", "sq1")):
            self.assertEqual(CSTIMER_SCRTYPE[cs], ev)
        self.assertNotIn("444bld", CSTIMER_SCRTYPE)                      # 4BLD è un altro evento
        self.assertEqual(EVENTS["333bf"].comp_format, "bo3")
        self.assertEqual(EVENTS["sq1"].comp_format, "ao5")
        self.assertEqual(EVENTS["222"].training, ("cll", "eg"))
        self.assertEqual(EVENTS["333"].training, ("oll", "pll", "coll", "zbls", "zbll"))
        self.assertEqual(EVENTS["333oh"].training, EVENTS["333"].training)


if __name__ == "__main__":
    unittest.main()
