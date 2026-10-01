"""Medie personalizzabili (mo3, ao25, ao50, aoN), riquadro "Rispetto al solito", scala
dell'interfaccia, linee di tendenza, scritta "solve", impostazioni riorganizzate, finestre
separate e riavvio. Nessuna finestra visibile e nessun dato reale (APPDATA temporanea).

    py -m unittest tests.test_features
"""

import json
import math
import os
import sys
import tempfile
import unittest
from datetime import date, datetime, time as dtime, timedelta
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from PyQt6.QtCore import Qt  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402

from cstimerpro.analysis import linear_trend  # noqa: E402
from cstimerpro.model import Solve  # noqa: E402
from cstimerpro.progress import improvement_summary  # noqa: E402
from cstimerpro.settings import (DEFAULT_AVERAGES, DEFAULTS, Settings, THEMES, clean_averages,  # noqa: E402
                                 read_ui_scale)
from cstimerpro.stats import SessionStats, average_of, trim_count  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK  # noqa: E402


def solves(values, dnf=()):
    return [Solve(raw=int(v), penalty=PEN_DNF if i in dnf else PEN_OK) for i, v in enumerate(values)]


class AverageTests(unittest.TestCase):
    def test_trim_rule(self):
        # fino ad ao12 il migliore e il peggiore, poi il 5% per eccesso
        expected = {3: 1, 5: 1, 12: 1, 13: 1, 25: 2, 50: 3, 100: 5, 200: 10, 1000: 50}
        self.assertEqual({n: trim_count(n) for n in expected}, expected)

    def test_extra_averages_append_like_a_full_recompute(self):
        rng = np.random.default_rng(3)
        vals = rng.integers(9000, 16000, 80)
        dnf = {7, 30, 31, 55}
        all_solves = solves(vals, dnf)
        st = SessionStats()
        st.recompute(all_solves[:60], False)
        kinds = ("mo3", "ao25", "ao50", "ao7")
        for k in kinds:
            st.series(k)                     # calcolate e messe in cache
        for s in all_solves[60:]:
            st.append(s)
        ref = SessionStats()
        ref.recompute(all_solves, False)
        for k in kinds:
            np.testing.assert_array_equal(st.series(k), ref.series(k), err_msg=k)

    def test_current_and_best(self):
        vals = [10000, 12000, 11000, 30000, 9000] + [10500] * 20
        st = SessionStats()
        st.recompute(solves(vals, dnf={3}), False)
        # mo3: media semplice, un DNF la rende DNF
        self.assertTrue(math.isinf(st.series("mo3")[4]))
        self.assertEqual(st.current("mo3"), 10500.0)
        self.assertEqual(st.best("mo3"), (10000.0, 6))        # 9.00, 10.50, 10.50
        # ao25: esclusi i 2 migliori e i 2 peggiori (DNF compreso)
        window = np.array([v if i != 3 else math.inf for i, v in enumerate(vals)], dtype=float)
        self.assertEqual(st.current("ao25"), average_of(window, False))
        self.assertEqual(st.best("ao25")[1], 24)
        self.assertTrue(math.isnan(st.best("ao50")[0]))
        self.assertEqual(st.best("ao50")[1], -1)


class ImprovementTests(unittest.TestCase):
    def test_references(self):
        today = 800000
        days = [today] * 3 + [today - 1] * 2 + [today - 3] * 2 + [today - 20] + [today - 200]
        vals = [15000, 16000, math.inf, 20000, 18000, 17000, 19000, 21000, 30000]
        month = improvement_summary(days, vals, today, "month")
        self.assertEqual(month["today_count"], 2)             # il DNF non conta
        self.assertEqual(month["today_mean"], 15500)
        self.assertEqual(month["base_count"], 5)
        self.assertAlmostEqual(month["base_mean"], 19000)
        self.assertGreater(month["delta"], 0)                 # più veloce
        week = improvement_summary(days, vals, today, "week")
        self.assertEqual(week["base_count"], 4)
        prev = improvement_summary(days, vals, today, "prev_day")
        self.assertEqual((prev["base_day"], prev["base_mean"]), (today - 1, 19000))
        always = improvement_summary(days, vals, today, "all")
        self.assertEqual(always["base_count"], 6)
        slower = improvement_summary([today, today - 1], [20000, 10000], today, "prev_day")
        self.assertAlmostEqual(slower["delta"], -100)
        empty = improvement_summary(days, vals, today + 5, "month")
        self.assertEqual(empty["today_count"], 0)
        self.assertTrue(math.isnan(empty["delta"]))


class SettingsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.tmp.name, "settings.json")

    def tearDown(self):
        self.tmp.cleanup()

    def test_averages_are_cleaned(self):
        self.assertEqual(clean_averages([50, 5, 5, 2, "x", True, 12.0, 10 ** 7]), [5, 12, 50])
        self.assertIsNone(clean_averages("5, 12"))
        s = Settings(self.path)
        s.update_from({"stats_averages": [100, 25, 25]}, notify=False)
        self.assertEqual(s["stats_averages"], [25, 100])
        s.update_from({"stats_averages": "rotto"}, notify=False)
        self.assertEqual(s["stats_averages"], [25, 100])
        self.assertEqual(DEFAULTS["stats_averages"], list(DEFAULT_AVERAGES))

    def test_old_values_are_migrated(self):
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump({"timer_update": "inspection", "improvement_days": 14, "improvement_ref": "boh",
                       "ui_scale": 125}, f)
        s = Settings(self.path)
        self.assertEqual(s["timer_update"], "solve")         # prima mostrava "In corso"
        self.assertEqual(s["improvement_ref"], "month")
        self.assertNotIn("improvement_days", s.values)
        self.assertEqual(read_ui_scale(self.path), 125)

    def test_ui_scale_is_read_safely(self):
        self.assertEqual(read_ui_scale(os.path.join(self.tmp.name, "manca.json")), 100)
        for bad, expected in (("{rotto", 100), ('{"ui_scale": "grande"}', 100), ('{"ui_scale": 900}', 300),
                              ('[1, 2]', 100)):
            with open(self.path, "w", encoding="utf-8") as f:
                f.write(bad)
            self.assertEqual(read_ui_scale(self.path), expected, bad)

    def test_page_reset_touches_only_its_colors(self):
        s = Settings(self.path)
        s.apply_theme("light")
        s.set_color("timer_ready", "#123456")
        s.set_color("panel", "#654321")
        s.set("timer_size", 70)
        changed = []
        s.add_listener(changed.append)
        s.reset("display")
        # i colori del timer tornano quelli del tema attuale (chiaro), gli altri restano
        self.assertEqual(s.color("timer_ready"), THEMES["light"]["timer_ready"])
        self.assertEqual(s.color("panel"), "#654321")
        self.assertEqual(s["theme"], "light")
        self.assertEqual(s["timer_size"], DEFAULTS["timer_size"])
        self.assertIn("colors", changed[-1])


class RecordAndGoalTests(unittest.TestCase):
    def test_pb_of_ever_and_any_average(self):
        from cstimerpro.model import Session
        from cstimerpro.progress import record_hits
        now = datetime(2026, 9, 22, 12).timestamp()
        old = Session("Vecchia", "333", solves=[Solve(9000, date=now - 86400 * 40)])
        cur = Session("Oggi", "333", solves=[Solve(12000, date=now - 30), Solve(11000, date=now - 20),
                                            Solve(10000, date=now - 10), Solve(9500, date=now)])
        for x in (old, cur):
            x.stats.recompute(x.solves, False)
        hits = record_hits([old, cur], cur, ["single", "mo3"], ["ever", "day"])
        # il singolo è il migliore di oggi ma non di sempre; la mo3 non c'era mai stata prima
        self.assertEqual(hits, [("single", "Miglior singolo del giorno!"), ("mo3", "Nuovo PB mo3!")])
        self.assertEqual(record_hits([cur], cur, ["single"], ["ever"], ever_label=" della sessione"),
                         [("single", "Nuovo PB singolo della sessione!")])

    def test_notify_kinds(self):
        from cstimerpro.settings import clean_kinds
        self.assertEqual(clean_kinds(["ao12", "single", "mo3", "ao5", "ao5", "boh", "ao1", 3]),
                         ["single", "mo3", "ao5", "ao12"])
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "settings.json")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"notify_single": True, "notify_ao5": False, "notify_ao12": True,
                           "input_method": "stackmat", "stackmat_auto": False}, f)
            s = Settings(path)
            self.assertEqual(s["notify_kinds"], ["single", "ao12"])      # dalle vecchie caselle
            # barra spaziatrice e Stackmat sono un solo metodo: lo Stackmat resta rilevato
            self.assertEqual((s["input_method"], s["stackmat_auto"]), ("space", True))

    def test_goal_scope(self):
        from cstimerpro.progress import goal_applies, new_goal
        everywhere = new_goal("F2L", 60)
        self.assertIsNone(everywhere["event"])
        event = new_goal("PLL", 60, event="333")
        session = new_goal("sub 15", 60, event="333", session="s1")
        legacy = {"id": "x", "text": "vecchio", "created": 0, "deadline": 1, "done": False}
        self.assertTrue(all(goal_applies(g, "333", "s1") for g in (everywhere, event, session, legacy)))
        self.assertTrue(goal_applies(event, "333", "s2"))
        self.assertFalse(goal_applies(session, "333", "s2"))
        self.assertFalse(goal_applies(event, "222", "s3"))
        self.assertTrue(goal_applies(legacy, "222", "s3"))
        self.assertIsNone(new_goal("x", 60, session="s1")["session"])   # sessione solo con un evento


class TrendTests(unittest.TestCase):
    def test_line_is_recovered(self):
        x = np.arange(50, dtype=float)
        y = 20000 - 30 * x
        y[[3, 9]] = math.inf                          # DNF esclusi
        slope, icpt = linear_trend(x, y)
        self.assertAlmostEqual(slope, -30)
        self.assertAlmostEqual(icpt, 20000)
        self.assertIsNone(linear_trend(x[:5], y[:5]))
        self.assertIsNone(linear_trend([1] * 20, range(20)))
        # timestamp grandi: le x centrate non perdono precisione
        t = 1.7e9 + np.arange(12) * 86400 * 30.0
        slope, icpt = linear_trend(t, 18000 - t * 1e-5, weights=np.arange(1, 13), min_points=3)
        self.assertAlmostEqual(slope, -1e-5, places=9)


class ArrowTurnTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    @staticmethod
    def frontal_face(view):
        """Indice della faccia perfettamente davanti (None se nessuna)."""
        for i, (n, _ups) in enumerate(view._frames):
            if (view.rotation @ n)[2] > 1 - 1e-9:
                return i
        return None

    def test_arrow_puts_the_next_face_exactly_in_front(self):
        from cstimerpro.ui.puzzle_view import PuzzleView, axis_angle, ease_out_sine, rot_y
        self.assertEqual((ease_out_sine(0), ease_out_sine(1)), (0.0, 1.0))
        self.assertGreater(ease_out_sine(0.5), 0.5)           # veloce all'inizio, lento alla fine
        v = PuzzleView()
        v.set_puzzle("cube3")
        v.configure_turns(350, 3)
        start = v.rotation.copy()
        self.assertIsNone(self.frontal_face(v))             # vista iniziale di tre quarti
        # → : arriva davanti la faccia che stava a destra
        right = max(range(6), key=lambda i: (start @ v._frames[i][0])[0])
        self.assertTrue(v.turn("right"))
        _start, _axis, deg, target = v._turn
        self.assertNotAlmostEqual(deg, 90.0, places=1)        # da tre quarti non è un giro di 90°
        mid = v._turned(0.5)
        self.assertAlmostEqual(axis_angle(mid @ start.T)[1], deg * ease_out_sine(0.5), places=6)
        v._finish_turn()
        np.testing.assert_array_equal(v.rotation, target)
        np.testing.assert_allclose(np.abs(v.rotation).sum(axis=0), 1, atol=1e-9)   # dritta: assi allineati
        front = self.frontal_face(v)
        self.assertIsNotNone(front)
        self.assertEqual(front, right)
        # da dritto, quattro frecce nella stessa direzione: giri di 90° e di nuovo al punto di partenza
        snapped = v.rotation.copy()
        for _ in range(4):
            v.turn("left")
            v._finish_turn()
            self.assertIsNotNone(self.frontal_face(v))
        np.testing.assert_allclose(v.rotation, snapped, atol=1e-9)
        v.turn("left")                                        # da dritto: arriva la faccia di sinistra
        np.testing.assert_allclose(v._turn[3], rot_y(90) @ snapped, atol=1e-9)
        v.turn("up")                                          # la freccia nuova chiude la precedente
        v._finish_turn()
        self.assertIsNotNone(self.frontal_face(v))
        v.set_mode("2d")
        self.assertFalse(v.turn("right"))                     # solo nella vista 3D

    def test_pyraminx_and_rotation_pause(self):
        from cstimerpro.ui.puzzle_view import PuzzleView
        v = PuzzleView()
        v.set_puzzle("pyraminx")
        v.configure_spin(True, 30)
        v.configure_turns(0, 3)                              # senza animazione: subito in fondo
        for direction in ("right", "down", "left", "up", "right"):
            self.assertTrue(v.turn(direction), direction)
            self.assertIsNotNone(self.frontal_face(v), direction)
            np.testing.assert_allclose(v.rotation @ v.rotation.T, np.eye(3), atol=1e-9)
        after = v.rotation.copy()
        v._elapsed.restart()
        v._spin()
        np.testing.assert_allclose(v.rotation, after)        # ferma per 3 s
        v.configure_turns(0, 0)                              # 0 s: la rotazione riparte subito
        v.turn("left")
        self.assertLessEqual(v._hold_until, __import__("time").monotonic())


class UiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from test_ui_speed import FakeScrambles, FakeStackmat
        cls.app = QApplication.instance() or QApplication([])
        cls.temp = tempfile.TemporaryDirectory()
        cls.env = patch.dict(os.environ, {"APPDATA": cls.temp.name})
        cls.env.start()
        cls.fake = patch("cstimerpro.ui.main_window.ScrambleManager", FakeScrambles)
        cls.fake.start()
        cls.fake_audio = patch("cstimerpro.ui.main_window.StackmatInput", FakeStackmat)
        cls.fake_audio.start()
        from cstimerpro.model import Store
        from cstimerpro.paths import data_file, settings_file
        from cstimerpro.ui.main_window import MainWindow
        cls.settings = Settings(settings_file())
        cls.store = Store(data_file())
        session = cls.store.current
        rng = np.random.default_rng(5)
        start = datetime.combine(date.today() - timedelta(days=40), dtime(12))
        for i, v in enumerate(rng.integers(12000, 20000, 120)):
            # 100 solve nei giorni passati, le ultime 20 oggi
            when = start + timedelta(hours=9 * i) if i < 100 else datetime.combine(date.today(), dtime(0, 1))
            session.solves.append(Solve(raw=int(v) - (3000 if i >= 100 else 0), date=when.timestamp()))
        cls.win = MainWindow(cls.settings, cls.store)
        cls.win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        cls.win.show()
        cls.app.processEvents()

    @classmethod
    def tearDownClass(cls):
        cls.win.stackmat.shutdown()
        cls.win._save_store_timer.stop()
        cls.win._save_pool.shutdown(wait=True)
        cls.win.hide()
        cls.win.deleteLater()
        cls.app.processEvents()
        cls.fake.stop()
        cls.fake_audio.stop()
        cls.env.stop()
        cls.temp.cleanup()

    def apply(self, key, value):
        self.settings.set(key, value)
        self.win._apply_timer.stop()
        self.win._apply_pending()

    def test_profile_event_change_during_the_page_switch(self):
        import time as _time
        from cstimerpro.ui.profile import ProfileWindow
        win = ProfileWindow(self.win, "summary")
        try:
            end = _time.monotonic() + 15
            while win.data is None and _time.monotonic() < end:
                self.app.processEvents()
            win.show_page("records")
            # per 16 ms c'è lo scheletro: cambiare evento lì non deve far chiudere l'app
            self.assertIs(win.stack.currentWidget(), win._page_skeleton)
            win._event_changed(win.event_combo.currentIndex())
            end = _time.monotonic() + 5
            while "records" not in win.pages and _time.monotonic() < end:
                self.app.processEvents()
            self.assertIs(win.stack.currentWidget(), win.pages["records"])
        finally:
            win.deleteLater()
            self.app.processEvents()

    def test_dashboard_keeps_numpy_arrays(self):
        dash = self.win.dashboard
        dash._activity_signature = None
        counts, days, vals = dash._activity_data()
        self.assertIsInstance(days, np.ndarray)
        self.assertIsInstance(vals, np.ndarray)
        self.assertEqual(days.size, vals.size)
        self.assertGreater(days.size, 0)
        n = days.size
        dash.solve_added(Solve(raw=11000))
        _, days2, vals2 = dash._activity_cache
        if self.store.current.event == dash._activity_signature[2] and self.store.current.is_normal:
            self.assertEqual((days2.size, float(vals2[-1])), (n + 1, 11000.0))
        dash._activity_signature = None

    def test_stats_rows_follow_the_settings(self):
        table = self.win.left.stats
        self.assertEqual(table.kinds, ["single", "mo3", "ao5", "ao12", "ao25", "ao50", "ao100", "ao1000"])
        st = self.store.current.stats
        row = table.kinds.index("ao25")
        self.assertEqual(table.item(row, 0).text(), self.win.left.stats.item(row, 0).text())
        from cstimerpro.timefmt import format_value
        self.assertEqual(table.item(row, 1).text(), format_value(st.best("ao25")[0], False, "."))
        try:
            # × sulla riga di ao50: sparisce; singolo e mo3 non si possono togliere
            table._clicked(table.kinds.index("ao50"), 2)
            self.win._apply_timer.stop()
            self.win._apply_pending()
            self.assertNotIn("ao50", table.kinds)
            self.assertEqual(self.settings["stats_averages"], [5, 12, 25, 100, 1000])
            table._clicked(table.kinds.index("mo3"), 2)
            table._clicked(0, 2)
            self.win._apply_timer.stop()
            self.win._apply_pending()
            self.assertEqual(table.kinds[:2], ["single", "mo3"])
            # una media qualsiasi aggiunta dal +
            self.win.left.averages_changed.emit([5, 12, 42])
            self.win._apply_timer.stop()
            self.win._apply_pending()
            self.assertEqual(table.kinds, ["single", "mo3", "ao5", "ao12", "ao42"])
            self.assertNotEqual(table.item(4, 0).text(), "-")
            # clic su un valore: dettaglio con i tempi esclusi (o nessuno per mo3)
            with patch.object(self.win, "_text_dialog") as dialog:
                self.win.show_stat_details("ao42", "best")
                self.win.show_stat_details("mo3", "current")
            text42 = dialog.call_args_list[0].args[1]
            self.assertEqual(text42.count("("), 1 + 2 * trim_count(42))       # intestazione + esclusi
            self.assertIn("nessun tempo escluso", dialog.call_args_list[1].args[1])
        finally:
            self.apply("stats_averages", list(DEFAULT_AVERAGES))

    def test_hover_shows_the_remove_cross_only_on_removable_rows(self):
        table = self.win.left.stats
        table._set_hover(table.kinds.index("ao12"), True)
        self.assertTrue(table.hover_remove)
        table._set_hover(table.kinds.index("mo3"), True)
        self.assertFalse(table.hover_remove)
        table._set_hover(-1, False)
        self.assertEqual(table.hover_row, -1)

    def test_improvement_card_says_what_it_compares(self):
        try:
            self.apply("improvement_ref", "month")
            text = self.win.dashboard.improvement.text()
            self.assertIn("più veloce", text)
            self.assertIn("ultimi 30 giorni", text)
            self.apply("improvement_ref", "all")
            self.assertIn("media di sempre", self.win.dashboard.improvement.text())
            self.apply("improvement_ref", "prev_day")
            self.assertIn("media del ", self.win.dashboard.improvement.text())
        finally:
            self.apply("improvement_ref", "month")

    def test_solve_word_hides_the_running_time(self):
        from cstimerpro.ui.timer_controller import RUNNING
        try:
            self.apply("input_method", "space")
            self.apply("timer_update", "solve")
            self.apply("hide_while_timing", False)
            timer = self.win.timer
            timer.key_press(Qt.Key.Key_Space, True)
            timer._refresh_hold(timer.t_press + 1.0)
            timer.key_release(Qt.Key.Key_Space, True)
            self.assertEqual(timer.state, RUNNING)
            timer._on_tick()
            self.assertEqual(self.win.timer_display.text, "solve")
            self.assertEqual(self.win.timer_display.raw_text, "")       # niente tempo grezzo accanto
            n = len(self.store.current.solves)
            timer.key_press(Qt.Key.Key_Space, True)
            timer.key_release(Qt.Key.Key_Space, True)
            self.assertEqual(len(self.store.current.solves), n + 1)
            self.assertNotEqual(self.win.timer_display.text, "solve")    # a solve finita il tempo c'è
        finally:
            self.apply("timer_update", "realtime")
            self.apply("hide_while_timing", True)

    def test_trend_line_in_session_charts(self):
        cp = self.win.left.chart_panel.chart
        self.assertTrue(cp.show_trend)
        series = cp.series[0]
        slope, icpt, a, b = cp.trend_fit(series, 0, series.vals.size - 1)
        self.assertEqual((a, b), (0, series.vals.size - 1))
        self.assertLess(slope, 0)                              # le ultime solve sono più veloci
        cp.grab()
        key = cp._base_key
        self.apply("chart_trend", False)
        self.assertFalse(cp.show_trend)
        cp.grab()
        self.assertNotEqual(cp._base_key, key)
        self.apply("chart_trend", True)
        from cstimerpro.ui.session_chart import ChartWindow
        win = ChartWindow(self.win, embedded=True)
        try:
            self.assertTrue(win.chart.show_trend)
            with patch.object(self.settings, "set") as set_:
                win.trend_pill.setChecked(False)
            self.assertFalse(win.chart.show_trend)
            set_.assert_not_called()                           # lo salva chi apre la finestra
        finally:
            win.deleteLater()

    def test_arrow_keys_turn_the_preview(self):
        from PyQt6.QtCore import QEvent
        from PyQt6.QtGui import QKeyEvent

        def press(key, mods=Qt.KeyboardModifier.NoModifier):
            ev = QKeyEvent(QEvent.Type.KeyPress, key, mods)
            with patch.object(self.win, "isActiveWindow", return_value=True), \
                    patch.object(QApplication, "focusWidget", return_value=self.win.central):
                return self.win.eventFilter(self.win.central, ev)

        try:
            self.apply("input_method", "space")
            self.apply("preview_mode", "3d")
            self.win.preview.configure_turns(0, 0)
            self.assertTrue(press(Qt.Key.Key_Right))
            self.assertIsNotNone(ArrowTurnTests.frontal_face(self.win.preview))
            start = self.win.preview.rotation.copy()
            # Ctrl+→ resta il nuovo scramble, non gira il cubo
            with patch.object(self.win, "reroll") as reroll:
                self.assertTrue(press(Qt.Key.Key_Right, Qt.KeyboardModifier.ControlModifier))
            reroll.assert_called_once()
            np.testing.assert_allclose(self.win.preview.rotation, start, atol=1e-9)
            self.apply("preview_arrows", False)
            self.assertFalse(press(Qt.Key.Key_Up))
            np.testing.assert_allclose(self.win.preview.rotation, start, atol=1e-9)
        finally:
            self.apply("preview_arrows", True)

    def test_stackmat_is_detected_while_using_the_timer(self):
        from cstimerpro.ui.timer_controller import RUNNING
        win = self.win
        try:
            self.apply("input_method", "space")
            self.apply("stackmat_auto", True)
            self.assertTrue(win.stackmat.running)               # in ascolto con il metodo "Timer"
            self.assertEqual(win.timer.method, "space")
            win._on_stackmat_status("ok", "Timer collegato")
            self.assertEqual((win.effective_method(), win.timer.method), ("stackmat", "stackmat"))
            win._on_stackmat_status("nosignal", "Segnale perso")
            self.assertEqual(win.timer.method, "space")
            # durante una solve con la barra il metodo non cambia: cambia a timer fermo
            win.timer._set_state(RUNNING)
            win._on_stackmat_status("ok", "Timer collegato")
            self.assertEqual(win.timer.method, "space")
            win.timer.reset()
            self.assertEqual(win.timer.method, "stackmat")
            win._on_stackmat_status("nosignal", "Segnale perso")
            self.apply("stackmat_auto", False)
            self.assertFalse(win.stackmat.running)
            win._on_stackmat_status("ok", "Timer collegato")      # senza rilevamento: si ignora
            self.assertEqual(win.timer.method, "space")
        finally:
            win._on_stackmat_status("off", "Stackmat non attivo")
            self.apply("stackmat_auto", True)

    def test_record_popup_sits_under_the_scramble(self):
        win = self.win
        win.celebrate("Nuovo PB ao5!", ["ao5"])
        self.app.processEvents()
        bar = win.scramble_bar
        bottom = bar.mapTo(win.central, bar.rect().bottomLeft()).y()
        self.assertGreater(win.record_banner.y(), bottom)
        self.assertEqual(win._celebration_kinds, ["ao5"])
        win.record_banner.hide()

    def test_list_averages_open_their_solves(self):
        left = self.win.left
        model = left.model
        row = model.row_of(30)
        with patch.object(self.win, "_text_dialog") as dialog:
            left._on_click(model.index(row, 2))              # colonna ao5
            left._on_click(model.index(row, 3))              # colonna ao12
            left._on_click(model.index(model.row_of(2), 2))  # prima della quinta solve: niente
        self.assertEqual(dialog.call_count, 2)
        text5 = dialog.call_args_list[0].args[1]
        self.assertTrue(text5.startswith("ao5 alla solve 31"))
        self.assertIn("solve 27-31", text5)
        self.assertIn("solve 20-31", dialog.call_args_list[1].args[1])
        self.assertEqual(self.win.detail_index, 2)            # il clic seleziona comunque la solve
        self.assertIsNotNone(model.data(model.index(row, 2), Qt.ItemDataRole.ToolTipRole))

    def test_solve_count_shows_the_total_time(self):
        from cstimerpro.timefmt import format_span
        total = sum(x.raw for x in self.store.current.solves)
        text = self.win.left.count_label.text()
        self.assertIn(format_span(total), text)

    def test_cube_goes_back_to_the_start_view_after_a_solve(self):
        from cstimerpro.ui.puzzle_view import DEFAULT_VIEW, view_matrix
        pv = self.win.preview
        self.apply("preview_mode", "3d")
        pv.drag_by(120, 40)
        start = view_matrix(*DEFAULT_VIEW["cube3"])
        self.win.add_solve(15000, PEN_OK, "R U")
        self.assertIsNotNone(pv._turn)                         # giro morbido, non un salto
        np.testing.assert_allclose(pv._turn[3], start)
        pv._finish_turn()
        np.testing.assert_allclose(pv.rotation, start)
        try:
            self.apply("preview_reset_after_solve", False)
            pv.drag_by(50, 0)
            self.win.add_solve(15000, PEN_OK, "R U")
            self.assertIsNone(pv._turn)
        finally:
            self.apply("preview_reset_after_solve", True)

    def test_goals_follow_event_and_session(self):
        from cstimerpro.progress import new_goal
        data = self.win.personal.data
        cur = self.store.current
        saved = list(data["goals"])
        try:
            data["goals"] = [new_goal("tutti", 3600), new_goal("evento", 3600, event=cur.event),
                             new_goal("sessione", 3600, event=cur.event, session=cur.id),
                             new_goal("altra sessione", 3600, event=cur.event, session="altra"),
                             new_goal("2x2", 3600, event="222")]
            self.win.dashboard.refresh()
            combo = self.win.dashboard.goal_select
            shown = [combo.itemText(i) for i in range(combo.count())]
            self.assertEqual(shown, ["tutti", "evento", "sessione"])
            from cstimerpro.ui.personal import PersonalDialog
            dlg = PersonalDialog(self.win, 1)
            dlg.list.setCurrentRow(2)
            self.assertEqual(dlg._scope(), (cur.event, cur.id))
            dlg.scope_session.setCurrentIndex(0)                 # da una sessione a tutto l'evento
            with patch.object(self.win.personal, "save"):
                dlg.edit_goal()
            self.assertIsNone(data["goals"][2]["session"])
            dlg.deleteLater()
        finally:
            data["goals"] = saved
            self.win.dashboard.refresh()

    def test_settings_dialog_pages_and_search(self):
        from cstimerpro.settings import SECTIONS
        from cstimerpro.ui.settings_dialog import PAGE_KEYS, SettingsDialog
        dlg = SettingsDialog(self.win)
        try:
            for key in PAGE_KEYS:                              # ogni pagina si costruisce
                dlg.show_page(key)
                self.assertIs(dlg.nav.group.checkedButton(), dlg.nav.buttons[key])
                self.assertEqual(dlg.btn_reset_section.isEnabled(), key in SECTIONS)
            for word, page in (("scala", "scale"), ("ao50", "stats"), ("ispezione", "timer"),
                               ("rispetto al solito", "personal"), ("velocita", "preview")):
                dlg.search.setText(word)
                self.assertIn(page, dlg.nav.visible_keys(), word)
            dlg.search.setText("scala interfaccia")
            self.assertEqual(dlg.nav.visible_keys(), ["scale"])
            self.assertEqual(dlg._current, "scale")
            dlg.search.setText("parola che non esiste")
            self.assertEqual(dlg.nav.visible_keys(), [])
            self.assertFalse(dlg.no_results.isHidden())
            dlg.search.clear()
            self.assertEqual(dlg.nav.visible_keys(), PAGE_KEYS)
            # scala: il riavvio serve solo se cambia
            dlg.show_page("scale")
            self.assertTrue(dlg.scale_restart.isHidden())
            self.settings.set("ui_scale", 125)
            dlg._scale_info()
            self.assertFalse(dlg.scale_restart.isHidden())
            self.assertIn("125%", dlg.scale_info.text())
        finally:
            self.settings.set("ui_scale", 100)
            dlg.deleteLater()
        # ogni chiave delle pagine esiste davvero
        for keys in SECTIONS.values():
            for k in keys:
                name = k.split(".", 1)
                self.assertIn(name[0], DEFAULTS)
                if len(name) == 2:
                    self.assertIn(name[1], DEFAULTS["colors"])


class StartupTests(unittest.TestCase):
    def test_window_appears_only_after_the_first_paint(self):
        from test_ui_speed import FakeScrambles, FakeStackmat
        app = QApplication.instance() or QApplication([])
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {"APPDATA": temp}), \
                patch("cstimerpro.ui.main_window.ScrambleManager", FakeScrambles), \
                patch("cstimerpro.ui.main_window.StackmatInput", FakeStackmat):
            from cstimerpro.model import Store
            from cstimerpro.paths import data_file, settings_file
            from cstimerpro.ui.main_window import MainWindow
            win = MainWindow(Settings(settings_file()), Store(data_file()))
            # costruendo la finestra non deve comparire nessun'altra finestra (prima il riquadro
            # "Il tuo spazio" e le sue schede lampeggiavano come finestrelle bianche)
            stray = [w for w in QApplication.topLevelWidgets() if w.isVisible()]
            self.assertEqual(stray, [])
            win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
            shown = []
            win.show_when_painted(lambda: (shown.append(win.windowOpacity()), win.show()))
            self.assertEqual(shown, [0.0])                  # trasparente mentre compare
            self.assertEqual(win.windowOpacity(), 0.0)
            win.central.repaint()
            app.processEvents()
            # visibile dopo il primo disegno, con la dissolvenza d'avvio (motion.fade_window)
            import time
            deadline = time.monotonic() + 3.0
            while win.windowOpacity() < 1.0 and time.monotonic() < deadline:
                app.processEvents()
                time.sleep(0.01)
            self.assertEqual(win.windowOpacity(), 1.0)
            self.assertIsNone(win.central.on_painted)
            win.stackmat.shutdown()
            win._save_store_timer.stop()
            win._save_pool.shutdown(wait=True)
            win.hide()
            win.deleteLater()
            app.processEvents()


class RestartTests(unittest.TestCase):
    def test_restart_saves_and_starts_a_new_instance(self):
        from test_ui_speed import FakeScrambles, FakeStackmat
        app = QApplication.instance() or QApplication([])
        import time
        from PyQt6.QtCore import QEvent

        class Child:                                   # la nuova istanza: viva finché non è pronta
            def poll(self):
                return None

        spawned = []
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {"APPDATA": temp}), \
                patch("cstimerpro.ui.main_window.ScrambleManager", FakeScrambles), \
                patch("cstimerpro.ui.main_window.StackmatInput", FakeStackmat), \
                patch("cstimerpro.ui.main_window.QProcess.startDetached") as start, \
                patch.object(sys, "argv", ["main.py"]):
            from cstimerpro.model import Store
            from cstimerpro.paths import data_file, settings_file
            from cstimerpro.ui.main_window import READY_FLAG, MainWindow
            settings = Settings(settings_file())
            win = MainWindow(settings, Store(data_file()))
            win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
            win.show()
            app.processEvents()
            settings.set("ui_scale", 90)
            with patch.object(win, "_spawn", lambda args: (spawned.append(args), Child())[1]):
                win.restart_app()
            app.processEvents()
            # la nuova istanza parte con i dati già salvati e sa quale file creare quando è pronta
            self.assertEqual(len(spawned), 1)
            self.assertEqual(spawned[0][0], os.path.abspath(sys.argv[0]))
            ready = [a for a in spawned[0] if a.startswith(READY_FLAG)][0][len(READY_FLAG):]
            with open(settings_file(), encoding="utf-8") as f:
                self.assertEqual(json.load(f)["ui_scale"], 90)    # salvata prima di ripartire
            self.assertTrue(win.isVisible())                    # questa finestra intanto aspetta
            with open(ready, "w", encoding="utf-8") as f:
                f.write("1")
            end = time.monotonic() + 5
            while win.isVisible() and time.monotonic() < end:
                app.processEvents()
                time.sleep(0.005)
            self.assertFalse(win.isVisible())                   # e si chiude quando quella nuova è pronta
            start.assert_not_called()                           # niente riavvio classico
            win.deleteLater()
            app.processEvents()
            app.sendPostedEvents(None, QEvent.Type.DeferredDelete)


if __name__ == "__main__":
    unittest.main()
