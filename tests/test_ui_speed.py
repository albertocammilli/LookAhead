"""Interfaccia veloce: alone in cache, cubo ruotabile senza limiti, impostazioni
applicate solo dove servono, +2 manuale già compreso nel tempo scritto.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea)."""

import math
import os
import sys
import tempfile
import unittest
from collections import defaultdict
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from PyQt6.QtCore import QEvent, QObject, Qt, pyqtSignal  # noqa: E402
from PyQt6.QtGui import QKeyEvent  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402

from cstimerpro.timefmt import PEN_PLUS2  # noqa: E402
from cstimerpro.ui.puzzle_view import DEFAULT_VIEW, PuzzleView, view_matrix  # noqa: E402
from cstimerpro.ui.widgets import TimerDisplay, exp_blur  # noqa: E402


class FakeScrambles(QObject):
    """Al posto del generatore vero: niente processo e niente tabelle. Ogni canale (evento
    o caso dell'allenamento) ha sempre uno scramble pronto; `served` conta quelli usati."""
    changed = pyqtSignal(str)
    status = pyqtSignal(str)
    error = pyqtSignal(str)
    SCRAMBLE = "R U R' U'"

    def __init__(self, *args, **kwargs):
        super().__init__()
        self.current = defaultdict(lambda: self.SCRAMBLE)
        self.served = defaultdict(int)
        self.prefetched = []

    def get(self, channel):
        return self.current[channel]

    def next(self, channel, record_history=True):
        self.served[channel] += 1
        self.changed.emit(channel)

    def previous(self, channel):
        return False

    def has_previous(self, channel):
        return False

    def set_priority(self, channel):
        pass

    def prefetch(self, channel):
        self.prefetched.append(channel)

    def reserve(self, channel, n, callback):
        callback([f"{self.SCRAMBLE} {i}" for i in range(n)])

    def cancel_reservations(self):
        pass

    def warm_all(self):
        pass

    def shutdown(self):
        pass


class FakeStackmat(QObject):
    """Al posto dell'ingresso audio vero: nessun processo e nessun microfono."""
    state = pyqtSignal(object)
    level = pyqtSignal(float)
    status = pyqtSignal(str, str)

    def __init__(self, *args, **kwargs):
        super().__init__()
        self.running = False
        self.starts = 0

    def start(self, *args):
        self.running = True
        self.starts += 1

    def stop(self):
        self.running = False

    def shutdown(self):
        self.running = False


class WidgetTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_exp_blur_is_symmetric_with_qt_decay(self):
        img = np.zeros((61, 301))
        img[30, 150] = 1.0
        out = exp_blur(img, 20.0)
        row = out[30]
        self.assertAlmostEqual(row[150 - 12], row[150 + 12], places=6)
        # a distanza "raggio" un punto pieno scende a 2/255, come in qt_blurImage
        self.assertAlmostEqual(row[170] / row[150], 2 / 255, places=4)
        self.assertTrue(np.all(np.diff(row[150:]) <= 0))

    def test_glow_is_reused_until_the_time_changes(self):
        d = TimerDisplay()
        d.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        d.resize(600, 300)
        d.set_text("12.34", "#ffffff")
        d.set_glow("#3ff08b")
        d.grab()
        first = d._glow_image
        self.assertIsNotNone(first)
        d.grab()
        self.assertIs(d._glow_image, first)
        d.set_text("12.35")
        d.grab()
        self.assertIsNot(d._glow_image, first)
        d.set_glow(None)
        self.assertIsNone(d.glow)

    def test_running_time_repaints_only_the_changed_digits(self):
        d = TimerDisplay()
        d.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        d.resize(1200, 500)
        d.set_text("12.34", "#ffffff")
        rects = []
        original = TimerDisplay.update

        def spy(widget, *args):
            rects.append(args[0] if args else None)
            return original(widget, *args)

        with patch.object(TimerDisplay, "update", spy):
            d.set_text("12.35")                  # cambia solo l'ultima cifra
            d.set_text("12.35")                  # nessun cambiamento: niente ridisegno
            d.set_text("12.4")                   # lunghezza diversa: tutto il display
        self.assertEqual(len(rects), 2)
        part = rects[0]
        self.assertIsNotNone(part)
        self.assertLess(part.width(), d.width() / 3)
        px, x, cells = d._layout()
        self.assertGreaterEqual(part.right(), int(x + sum(cells[:4])))
        self.assertIsNone(rects[1])

    def test_cube_rotates_past_the_vertical_without_limits(self):
        v = PuzzleView()
        v.set_puzzle("cube3")
        # 300 px verso il basso = 180°: il cubo si capovolge (prima si fermava a 89°)
        for _ in range(30):
            v.drag_by(0, 10)
        up = v.rotation @ np.array([0.0, 1.0, 0.0])
        self.assertLess(up[1], -0.8)
        np.testing.assert_allclose(v.rotation @ v.rotation.T, np.eye(3), atol=1e-9)
        # e continua fino al giro completo
        for _ in range(30):
            v.drag_by(0, 10)
        np.testing.assert_allclose(v.rotation, view_matrix(*DEFAULT_VIEW["cube3"]), atol=1e-6)
        v.drag_by(123, -45)
        v.reset_view()
        np.testing.assert_allclose(v.rotation, view_matrix(*DEFAULT_VIEW["cube3"]))

    def test_spin_turns_around_the_cube_axis_and_pauses(self):
        v = PuzzleView()
        v.set_puzzle("cube3")
        before = v.rotation @ np.array([0.0, 1.0, 0.0])
        v._elapsed.restart()
        v._spin()
        after = v.rotation @ np.array([0.0, 1.0, 0.0])
        np.testing.assert_allclose(before, after, atol=1e-6)      # l'asse U-D non si muove
        v.configure_spin(True, 6)
        v.pause_spin(True)
        self.assertFalse(v._spin_timer.isActive())


class MainWindowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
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
        from cstimerpro.settings import Settings
        from cstimerpro.ui.main_window import MainWindow
        cls.settings = Settings(settings_file())
        cls.store = Store(data_file())
        cls.win = MainWindow(cls.settings, cls.store)
        cls.win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        cls.win.show()
        cls.app.processEvents()

    @classmethod
    def tearDownClass(cls):
        cls.win.stackmat.shutdown()
        cls.win._save_store_timer.stop()
        cls.win.hide()
        # prima gli eventi ancora in coda (per esempio l'avvio del caricamento di un Profilo
        # appena aperto), poi i thread: un calcolo chiesto a pool chiuso fa terminare PyQt
        cls.app.processEvents()
        cls.win._save_pool.shutdown(wait=True)
        from cstimerpro.ui.loading import POOL
        POOL.shutdown(wait=True)
        cls.app.processEvents()
        cls.win.deleteLater()
        cls.app.sendPostedEvents(None, QEvent.Type.DeferredDelete)
        cls.fake.stop()
        cls.fake_audio.stop()
        cls.env.stop()
        cls.temp.cleanup()

    def apply(self, key, value):
        self.settings.set(key, value)
        self.win._apply_timer.stop()
        self.win._apply_pending()

    def stylesheet_calls(self, key, value):
        calls = []
        original = QApplication.setStyleSheet

        def spy(app, sheet):
            calls.append(len(sheet))
            return original(app, sheet)

        with patch.object(QApplication, "setStyleSheet", spy):
            self.apply(key, value)
        return len(calls)

    def test_method_switch_does_not_rebuild_the_stylesheet(self):
        self.assertEqual(self.stylesheet_calls("input_method", "space"), 0)
        self.assertEqual(self.stylesheet_calls("input_method", "manual"), 0)
        self.assertEqual(self.win.stage.mode, "manual")
        self.assertEqual(self.stylesheet_calls("timer_size", 90), 0)
        self.assertEqual(self.stylesheet_calls("corner_radius", 12), 1)

    def test_manual_plus_two_already_includes_the_penalty(self):
        self.apply("input_method", "manual")
        session = self.store.current
        n = len(session.solves)
        self.win.manual_input.setText("16.48+")
        self.win._manual_submit()
        self.assertEqual(len(session.solves), n + 1)
        solve = session.solves[-1]
        self.assertEqual((solve.raw, solve.penalty), (14480, PEN_PLUS2))
        self.assertEqual(self.win.manual_raw.text(), "14.48")
        self.assertTrue(self.win.detail.time_label.text().startswith("16.48"))
        self.assertTrue(math.isclose(session.stats.vals[-1], 16480))

    def test_large_views_return_to_timer_and_isolate_its_keys(self):
        from cstimerpro.ui.timer_controller import IDLE

        previous = self.settings["large_view_mode"]
        try:
            self.apply("large_view_mode", "embedded")
            self.win.open_chart()
            chart = self.win._embedded_view
            self.assertIsNotNone(chart)
            self.assertFalse(chart.isWindow())
            self.assertIs(self.win.view_stack.currentWidget(), self.win._embedded_host)

            # Il filtro globale del timer non deve intercettare la barra nella pagina grafico.
            with patch.object(self.win, "isActiveWindow", return_value=True), \
                    patch.object(QApplication, "focusWidget", return_value=chart):
                space = QKeyEvent(QEvent.Type.KeyPress, Qt.Key.Key_Space,
                                  Qt.KeyboardModifier.NoModifier, " ")
                self.assertFalse(self.win.eventFilter(chart, space))
                self.assertEqual(self.win.timer.state, IDLE)
                escape = QKeyEvent(QEvent.Type.KeyPress, Qt.Key.Key_Escape,
                                   Qt.KeyboardModifier.NoModifier)
                self.assertTrue(self.win.eventFilter(chart, escape))
            self.assertIsNone(self.win._embedded_view)
            self.assertIs(self.win.view_stack.currentWidget(), self.win.central)

            self.win.open_profile("summary")
            profile = self.win._embedded_view
            self.assertIsNotNone(profile)
            self.assertFalse(profile.isWindow())
            self.win.open_profile("activity")
            self.assertIs(self.win._embedded_view, profile)
            self.assertEqual(profile._requested_page, "activity")
            profile.accept()
            self.assertIsNone(self.win._embedded_view)
            self.assertIs(self.win.view_stack.currentWidget(), self.win.central)
        finally:
            if self.win._embedded_view is not None:
                self.win._return_to_timer()
            self.apply("large_view_mode", previous)

    def test_large_views_can_still_open_in_separate_windows(self):
        from cstimerpro.ui.profile import ProfileWindow
        from cstimerpro.ui.session_chart import ChartWindow

        previous = self.settings["large_view_mode"]
        try:
            self.apply("large_view_mode", "window")
            with patch("cstimerpro.ui.main_window.show_maximized") as shown, \
                    patch("cstimerpro.ui.main_window.show_full_screen") as full, \
                    patch.object(ChartWindow, "exec", return_value=0) as chart_exec, \
                    patch.object(ProfileWindow, "exec", return_value=0) as profile_exec:
                self.win.open_chart()
                self.win.open_profile("records")
            # finestre ingrandite con la normale barra del titolo, non a schermo intero
            self.assertEqual(shown.call_count, 2)
            self.assertEqual(full.call_count, 0)
            for call in shown.call_args_list:
                view = call.args[0]
                flags = view.windowFlags()
                self.assertIsNone(view.parent())            # pulsante suo nella barra delle applicazioni
                self.assertTrue(flags & Qt.WindowType.WindowMinimizeButtonHint)
                self.assertTrue(flags & Qt.WindowType.WindowMaximizeButtonHint)
                self.assertTrue(flags & Qt.WindowType.WindowCloseButtonHint)
                self.assertFalse(flags & Qt.WindowType.FramelessWindowHint)
            chart_exec.assert_called_once_with()
            profile_exec.assert_called_once_with()
            self.assertIsNone(self.win._embedded_view)
            self.assertIs(self.win.view_stack.currentWidget(), self.win.central)
        finally:
            self.apply("large_view_mode", previous)

    def test_embedded_view_preserves_the_main_window_state(self):
        previous = self.settings["large_view_mode"]
        try:
            self.apply("large_view_mode", "embedded")
            for show, expected in ((self.win.showNormal, (False, False)),
                                   (self.win.showMaximized, (False, True)),
                                   (self.win.showFullScreen, (True, False))):
                show()
                self.app.processEvents()
                self.win.open_chart()
                self.assertIsNotNone(self.win._embedded_view)
                self.win.set_view_fullscreen(not self.win.isFullScreen())
                self.app.processEvents()
                self.win._embedded_view.accept()
                self.app.processEvents()
                self.assertEqual((self.win.isFullScreen(), self.win.isMaximized()), expected)
        finally:
            if self.win._embedded_view is not None:
                self.win._return_to_timer()
            self.win.showNormal()
            self.app.processEvents()
            self.apply("large_view_mode", previous)


if __name__ == "__main__":
    unittest.main()
