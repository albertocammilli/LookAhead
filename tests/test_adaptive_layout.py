"""Disposizione adattiva della finestra principale, anteprime cliccabili del tuo spazio e
finestra Impostazioni stretta con la ricerca che porta alla voce trovata.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea).

    py -m unittest tests.test_adaptive_layout
"""

import os
import sys
import tempfile
import time
import unittest
from datetime import date, datetime, time as dtime, timedelta
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from PyQt6.QtCore import QEvent, QPoint, Qt  # noqa: E402
from PyQt6.QtGui import QKeyEvent  # noqa: E402
from PyQt6.QtTest import QTest  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402

from cstimerpro.model import Solve  # noqa: E402
from cstimerpro.settings import Settings  # noqa: E402
from cstimerpro.ui.responsive import CENTER_MAX, WIDE_MIN, plan_side, side_widths  # noqa: E402

# altezze tipiche dei blocchi (font 10 pt, scala 100%); "detail" è il dettaglio intero
H = dict(head=299, captions=46, stats=283, chart=166, times=250, detail=511, space=340, tabbar=40, gap=12)


def wait_until(app, cond, timeout=15.0):
    end = time.monotonic() + timeout
    while not cond():
        if time.monotonic() > end:
            raise AssertionError("condizione mai verificata")
        app.processEvents()
        time.sleep(0.005)


class PlanTests(unittest.TestCase):
    def test_big_monitor_keeps_everything_stacked(self):
        plan = plan_side(2524, 1341, H)
        self.assertEqual(plan.columns, 3)
        self.assertEqual(plan.left, ("stats", "times", "chart"))
        self.assertEqual(plan.right, ("detail", "space"))
        self.assertFalse(plan.compact)
        self.assertEqual(plan.tabs(), ())

    def test_full_hd_window_keeps_the_chart_under_the_list(self):
        # 1920x1080 non ingrandita: le statistiche non ci stanno sopra la lista e passano a
        # destra, in una scheda sotto il dettaglio intero insieme a "Il tuo spazio"; il
        # grafico piccolo resta a sinistra, sotto la lista
        plan = plan_side(1884, 1000, H)
        self.assertEqual(plan.left, ("times", "chart"))
        self.assertEqual(plan.right[0], "detail")
        self.assertEqual([k for k, _b in plan.tabs()], ["stats", "space"])

    def test_small_monitor_keeps_the_list_on_the_left(self):
        # 1366x768 ingrandita: lista e grafico a sinistra; a destra sotto il dettaglio intero
        # non resta una scheda utile, quindi tutto in schede con il dettaglio per primo
        plan = plan_side(1330, 669, H)
        self.assertEqual(plan.columns, 3)
        self.assertEqual(plan.left, ("times", "chart"))
        self.assertEqual([k for k, _b in plan.tabs()], ["detail", "stats", "space"])
        self.assertTrue(plan.compact)

    def test_medium_window_puts_the_rest_under_the_whole_detail(self):
        # 1440x860 (la finestra predefinita): dettaglio intero e, sotto, una scheda alta abbastanza
        plan = plan_side(1404, 824, H)
        self.assertEqual(plan.left, ("times", "chart"))
        self.assertEqual(plan.right[0], "detail")
        self.assertEqual([k for k, _b in plan.tabs()], ["stats", "space"])
        # più bassa: la scheda sotto il dettaglio non servirebbe a nulla, tutto in schede
        plan = plan_side(1404, 700, H)
        self.assertEqual([k for k, _b in plan.tabs()], ["detail", "stats", "space"])

    def test_chart_under_the_list_and_detail_never_cut(self):
        for w, h in ((2524, 1341), (1884, 1000), (1330, 669), (1300, 900), (1404, 824), (1785, 882)):
            plan = plan_side(w, h, H)
            self.assertEqual(plan.left[plan.left.index("times") + 1], "chart", (w, h))
            first = plan.right[0]
            if isinstance(first, tuple):
                self.assertEqual(first[1][0][0], "detail", (w, h))
                continue
            self.assertEqual(first, "detail", (w, h))
            # sotto il dettaglio intero i blocchi impilati solo se ci stanno davvero
            rest = plan.right[1:]
            if all(isinstance(r, str) for r in rest):
                need = sum(H[r] for r in rest) + H["gap"] * (len(rest) - 1)
                self.assertGreaterEqual(h - H["detail"] - H["gap"], need, (w, h))

    def test_narrow_window_has_one_side_column_with_tabs(self):
        plan = plan_side(964, 604, H)
        self.assertEqual(plan.columns, 2)
        self.assertEqual(plan.right, ())
        self.assertEqual([k for k, _b in plan.tabs()], ["times", "stats", "detail", "space"])
        # alla finestra minima lista e grafico non stanno nella stessa scheda: il grafico
        # resta, nella scheda delle statistiche
        self.assertIn("chart", dict(plan.tabs())["stats"])
        # con più altezza il grafico sta sotto la lista, nella scheda dei tempi
        tall = plan_side(964, 900, H)
        self.assertEqual(dict(tall.tabs())["times"], ("times", "chart"))
        self.assertEqual(dict(tall.tabs())["stats"], ("stats",))

    def test_side_widths(self):
        # sinistra: quella scelta dall'utente; destra: cresce con la finestra
        small = side_widths(3, 1330, 260, 0.19)
        big = side_widths(3, 2524, 260, 0.19)
        self.assertEqual((small[0], big[0]), (260, 260))
        self.assertEqual(small[1], 290)                  # sul monitor piccolo come prima
        self.assertGreater(big[1], small[1])
        self.assertGreater(2524 - sum(big), CENTER_MAX)
        self.assertGreaterEqual(1330 - sum(small), 700)
        self.assertEqual(side_widths(3, 1330, 300, 0.19)[0], 300)
        one, none = side_widths(2, 964, 260, 0.19)
        self.assertEqual((one, none), (260, 0))
        self.assertLess(964, WIDE_MIN)


class AdaptiveWindowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from test_ui_speed import FakeScrambles, FakeStackmat
        cls.app = QApplication.instance() or QApplication([])
        cls.temp = tempfile.TemporaryDirectory()
        cls.patches = [patch.dict(os.environ, {"APPDATA": cls.temp.name}),
                       patch("cstimerpro.ui.main_window.ScrambleManager", FakeScrambles),
                       patch("cstimerpro.ui.main_window.StackmatInput", FakeStackmat),
                       patch("cstimerpro.settings.windows_prefers_light", return_value=False)]
        for p in cls.patches:
            p.start()
        from cstimerpro.model import Store
        from cstimerpro.paths import data_file, settings_file
        from cstimerpro.ui.main_window import MainWindow
        cls.settings = Settings(settings_file())
        cls.settings.values["large_view_mode"] = "embedded"
        cls.store = Store(data_file())
        rng = np.random.default_rng(3)
        start = datetime.combine(date.today() - timedelta(days=20), dtime(12))
        for i, v in enumerate(rng.integers(12000, 20000, 60)):
            cls.store.current.solves.append(Solve(int(v), date=(start + timedelta(hours=8 * i)).timestamp()))
        cls.win = MainWindow(cls.settings, cls.store)
        cls.win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        cls.win.show()
        cls.app.processEvents()

    @classmethod
    def tearDownClass(cls):
        # prima gli eventi in coda (caricamento del Profilo aperto dal test); il pool dei
        # calcoli resta aperto: lo usano i test che vengono dopo
        cls.app.processEvents()
        cls.win.stackmat.shutdown()
        cls.win._save_store_timer.stop()
        cls.win._save_pool.shutdown(wait=True)
        cls.win.hide()
        cls.win.deleteLater()
        cls.app.processEvents()
        cls.app.sendPostedEvents(None, QEvent.Type.DeferredDelete)
        for p in reversed(cls.patches):
            p.stop()
        cls.temp.cleanup()

    def size(self, w, h):
        self.win.setMinimumSize(0, 0)
        self.win.resize(w, h)
        for _ in range(4):
            self.app.processEvents()

    def tearDown(self):
        if self.win._embedded_view is not None:
            self.win._return_to_timer()
            self.app.processEvents()

    def test_narrow_window_puts_list_detail_and_space_in_tabs(self):
        win = self.win
        self.size(1000, 640)
        self.assertEqual(win._side_plan.columns, 2)
        self.assertFalse(win.right.isVisible())
        tabs = win.side_tabs
        self.assertEqual(tabs.visible_keys(), ["times", "stats", "detail", "space"])
        self.assertEqual(tabs.current, "times")
        self.assertTrue(win.left.list_panel.isVisible())
        # il tempo resta la parte più larga; la colonna sinistra è quella di sempre
        sizes = win.splitter.sizes()
        self.assertGreater(sizes[1], sizes[0] + 250)
        self.assertEqual(sizes[0], max(win.left_scroll.minimumSizeHint().width(),
                                       int(self.settings["sidebar_width"])))
        # un clic su un tempo apre la scheda della solve con quella solve
        index = win.left.model.index(3, 1)
        win.left.table.clicked.emit(index)
        self.assertEqual(tabs.current, "detail")
        self.assertTrue(win.detail.frame.isVisible())
        self.assertEqual(win.detail_index, win.left.model.solve_index(3))
        tabs.select("times")

    def test_small_monitor_shows_the_list_and_moves_statistics(self):
        win = self.win
        self.size(1366, 705)
        plan = win._side_plan
        self.assertEqual(plan.columns, 3)
        self.assertTrue(win.right.isVisible())
        self.assertTrue(win.left.list_panel.isVisible())
        # la lista si vede dentro la finestra, con almeno 4 righe (finestra bassa), e il
        # grafico piccolo sta sotto di lei, a sinistra, tutto dentro la finestra
        table = win.left.table
        bottom = table.mapTo(win, table.rect().bottomLeft()).y()
        self.assertLessEqual(bottom, win.height())
        self.assertGreaterEqual(table.viewport().height(), 4 * 27)
        chart = win.left.chart_panel
        self.assertTrue(win.left.isAncestorOf(chart) and chart.isVisible())
        self.assertGreater(chart.mapTo(win, chart.rect().topLeft()).y(), bottom)
        self.assertLessEqual(chart.mapTo(win, chart.rect().bottomLeft()).y(), win.height())
        # statistiche e "Il tuo spazio" in schede a destra, dietro al dettaglio intero
        self.assertTrue(win.right.isAncestorOf(win.left.stats_panel))
        self.assertTrue(win.right.isAncestorOf(win.dashboard))
        self.assertEqual(win.side_tabs.visible_keys(), ["detail", "stats", "space"])
        frame = win.detail.frame
        self.assertTrue(frame.isVisible())
        self.assertGreaterEqual(frame.height(), frame.sizeHint().height())
        self.assertLessEqual(frame.mapTo(win, frame.rect().bottomLeft()).y(), win.height())
        # finestra bassa: niente didascalie EVENTO e SESSIONE
        self.assertFalse(win.event_caption.isVisible())
        self.assertFalse(win.left.session_caption.isVisible())
        # colonna sinistra larga come l'ha lasciata l'utente
        self.assertEqual(win.splitter.sizes()[0], max(win.left_scroll.minimumSizeHint().width(),
                                                      int(self.settings["sidebar_width"])))

    def test_small_screen_at_75_percent_keeps_the_detail_whole(self):
        # lo schermo 1366x768 con la scala al 75%: 1821x918 logici. Lista e grafico a
        # sinistra, dettaglio intero a destra con statistiche e "Il tuo spazio" in schede sotto
        win = self.win
        self.size(1821, 918)
        plan = win._side_plan
        self.assertEqual(plan.left, ("times", "chart"))
        self.assertEqual(plan.right[0], "detail")
        self.assertEqual(win.side_tabs.visible_keys(), ["stats", "space"])
        frame = win.detail.frame
        self.assertTrue(frame.isVisible())
        self.assertGreaterEqual(frame.height(), frame.sizeHint().height())
        tabs = win.side_tabs
        self.assertGreaterEqual(tabs.mapTo(win, tabs.rect().topLeft()).y(),
                                frame.mapTo(win, frame.rect().bottomLeft()).y())
        self.assertLessEqual(tabs.mapTo(win, tabs.rect().bottomLeft()).y(), win.height())
        # la lista ha spazio e le didascalie sono al loro posto
        self.assertGreaterEqual(win.left.table.viewport().height(), 8 * 27)
        self.assertTrue(win.event_caption.isVisible())
        self.assertTrue(win.left.session_caption.isVisible())
        # scegliere un'altra solve non sposta i blocchi
        win.left.table.clicked.emit(win.left.model.index(2, 1))
        for _ in range(4):
            self.app.processEvents()
        self.assertEqual(win._side_plan, plan)

    def test_big_monitor_widens_side_columns_and_limits_the_timer_area(self):
        win = self.win
        self.size(1366, 705)
        small = win.splitter.sizes()
        self.size(2560, 1377)
        big = win.splitter.sizes()
        self.assertEqual(win._side_plan.tabs(), ())
        self.assertEqual(big[0], small[0])               # la sinistra non cambia
        self.assertGreater(big[2], small[2] + 100)
        center = win.scramble_bar.parentWidget()
        self.assertLessEqual(center.width(), CENTER_MAX)
        self.assertGreater(center.width(), CENTER_MAX - 40)
        # da qui la finestra si stringe ancora (il limite non alza il minimo)
        self.size(1000, 640)
        self.assertEqual(win.width(), 1000)
        self.size(2560, 1377)
        # dettaglio e il tuo spazio uno sotto l'altro, senza schede
        self.assertTrue(win.detail.frame.isVisible())
        self.assertTrue(win.dashboard.isVisible())
        self.assertFalse(win.side_tabs.isVisible())

    def test_activity_card_opens_profile_activity_with_the_selected_event(self):
        win = self.win
        self.size(1366, 705)
        self.app.processEvents()
        card = win.dashboard.cards["activity"]
        self.assertEqual(card.cursor().shape(), Qt.CursorShape.PointingHandCursor)
        from cstimerpro.ui.profile import ProfileWindow
        QTest.mouseClick(card, Qt.MouseButton.LeftButton, pos=QPoint(card.width() // 2, card.height() // 2))
        wait_until(self.app, lambda: isinstance(win._embedded_view, ProfileWindow)
                   and win._embedded_view.data is not None and "activity" in win._embedded_view.pages)
        view = win._embedded_view
        self.assertEqual(view.nav.buttons["activity"].isChecked(), True)
        self.assertEqual(view.event, win.store.current.event)

    def test_other_preview_cards_open_their_views(self):
        win = self.win
        with patch.object(win, "open_profile") as opened:
            for key, page in (("streak", "activity"), ("improvement", "summary")):
                card = win.dashboard.cards[key]
                caption = card.layout().itemAt(0).widget()
                QTest.mouseClick(caption, Qt.MouseButton.LeftButton)
                self.assertEqual(opened.call_args.args[0], page)
            self.assertEqual(opened.call_args.kwargs["day"], date.today().toordinal())
        with patch.object(win.dashboard, "open_personal") as personal:
            card = win.dashboard.cards["goal"]
            QTest.mouseClick(card, Qt.MouseButton.LeftButton, pos=QPoint(4, 4))
            personal.assert_called_once_with(1)
        # la fiamma tiene il suo clic: anima, non apre il Profilo
        with patch.object(win, "open_profile") as opened:
            QTest.mouseClick(win.dashboard.flame, Qt.MouseButton.LeftButton)
            opened.assert_not_called()

    def test_settings_dialog_fits_a_narrow_window(self):
        from cstimerpro.ui.settings_dialog import PAGE_KEYS, SettingsDialog
        dlg = SettingsDialog(self.win)
        dlg.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        dlg.show()
        dlg.resize(800, 540)
        self.app.processEvents()
        self.assertFalse(dlg.side_host.isVisible())
        self.assertTrue(dlg.nav_combo.isVisible())
        for key in PAGE_KEYS:
            dlg.show_page(key)
            self.app.processEvents()
            sc = dlg.stack.currentWidget()
            self.assertLessEqual(sc.widget().minimumSizeHint().width(), sc.viewport().width(), key)
        # il menu delle pagine cambia pagina
        i = dlg.nav_combo.findData("scale")
        dlg.nav_combo.activated.emit(i)
        self.assertEqual(dlg._current, "scale")
        # la ricerca porta alla voce: pagina aperta, controllo evidenziato e in vista
        dlg.search.setText("ao50")
        self.app.processEvents()
        self.assertTrue(dlg._hits)
        page, widget = dlg._hits[dlg._hit]
        self.assertEqual(dlg._current, page)
        self.assertTrue(widget.property("found"))
        sc = dlg.stack.currentWidget()
        pos = widget.mapTo(sc.viewport(), QPoint(0, 0)).y()
        self.assertTrue(0 <= pos < sc.viewport().height())
        # Invio passa alla voce successiva senza chiudere la finestra
        first = dlg._hit
        QApplication.sendEvent(dlg.search, QKeyEvent(QEvent.Type.KeyPress, Qt.Key.Key_Return,
                                                     Qt.KeyboardModifier.NoModifier))
        self.assertTrue(dlg.isVisible())
        self.assertEqual(dlg._hit, (first + 1) % len(dlg._hits))
        dlg.search.clear()
        self.assertFalse(dlg._marked)
        # finestra larga: di nuovo la colonna delle pagine
        dlg.resize(1100, 720)
        self.app.processEvents()
        self.assertTrue(dlg.side_host.isVisible())
        self.assertFalse(dlg.top_bar.isVisible())
        dlg.close()
        dlg.deleteLater()
        self.app.processEvents()


if __name__ == "__main__":
    unittest.main()
