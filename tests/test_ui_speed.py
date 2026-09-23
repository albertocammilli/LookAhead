"""Interfaccia veloce: alone in cache, cubo ruotabile senza limiti, impostazioni
applicate solo dove servono, +2 manuale già compreso nel tempo scritto.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea)."""

import math
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from PyQt6.QtCore import QObject, Qt, pyqtSignal  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402

from cstimerpro.events import EVENTS  # noqa: E402
from cstimerpro.timefmt import PEN_PLUS2  # noqa: E402
from cstimerpro.ui.puzzle_view import DEFAULT_VIEW, PuzzleView, view_matrix  # noqa: E402
from cstimerpro.ui.widgets import TimerDisplay, exp_blur  # noqa: E402


class FakeScrambles(QObject):
    """Al posto del generatore vero: niente processo e niente tabelle."""
    changed = pyqtSignal(str)
    status = pyqtSignal(str)
    error = pyqtSignal(str)

    def __init__(self, *args, **kwargs):
        super().__init__()
        self.current = {e: "R U R' U'" for e in EVENTS}

    def get(self, event):
        return self.current[event]

    def next(self, event):
        pass

    def previous(self, event):
        return False

    def has_previous(self, event):
        return False

    def set_priority(self, event):
        pass

    def warm_all(self):
        pass

    def shutdown(self):
        pass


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
        cls.win._save_pool.shutdown(wait=True)
        cls.win.hide()
        cls.win.deleteLater()
        cls.app.processEvents()
        cls.fake.stop()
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


if __name__ == "__main__":
    unittest.main()
