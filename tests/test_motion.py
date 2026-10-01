"""Animazioni (ui/motion.py): arrivano sempre allo stato finale, si fermano durante la solve,
indicatore che scorre, stato dei pulsanti, avvisi che sfumano, grafici che compaiono.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea).

    py -m unittest tests.test_motion
"""

import os
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from PyQt6.QtCore import QEvent, QPointF, Qt  # noqa: E402
from PyQt6.QtGui import QEnterEvent, QMouseEvent  # noqa: E402
from PyQt6.QtWidgets import QApplication, QProgressBar, QPushButton, QWidget  # noqa: E402

from cstimerpro.ui import motion  # noqa: E402


def pump_until(app, cond, timeout=3.0):
    deadline = time.monotonic() + timeout
    while not cond() and time.monotonic() < deadline:
        app.processEvents()
        time.sleep(0.005)
    return cond()


class MotionCoreTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        motion.set_busy(False)
        motion.configure(True, 100)

    def tearDown(self):
        motion.set_busy(False)
        motion.configure(True, 100)

    def test_tween_reaches_the_end_and_calls_done(self):
        owner = QWidget()
        seen, done = [], []
        motion.tween(owner, 60, seen.append, lambda: done.append(True))
        self.assertEqual(seen[0], 0.0)                       # valore iniziale subito
        self.assertTrue(pump_until(self.app, lambda: done))
        self.assertEqual(seen[-1], 1.0)

    def test_busy_finishes_running_animations_and_skips_new_ones(self):
        owner = QWidget()
        seen, done = [], []
        motion.tween(owner, 5000, seen.append, lambda: done.append(True))
        self.assertTrue(motion.running(owner))
        motion.set_busy(True)                                 # la barra viene premuta
        self.assertEqual((seen[-1], done), (1.0, [True]))
        self.assertFalse(motion.running(owner))
        # durante la solve: niente animazione, solo il valore finale
        later = []
        self.assertIsNone(motion.tween(owner, 5000, later.append, start=0.0, end=0.5))
        self.assertEqual(later, [0.5])

    def test_disabled_animations_apply_the_final_state(self):
        motion.configure(False, 100)
        bar = QProgressBar()
        bar.setRange(0, 1000)
        from cstimerpro.settings import DEFAULTS

        class S:
            def color(self, key):
                return DEFAULTS["colors"][key]
        from cstimerpro.ui.personal import paint_goal_bar
        paint_goal_bar(bar, 0.4, S())
        self.assertEqual(bar.value(), 400)

    def test_same_key_restarts_from_the_end_of_the_previous(self):
        owner = QWidget()
        done = []
        motion.tween(owner, 5000, lambda v: None, lambda: done.append("a"), key="k")
        motion.tween(owner, 5000, lambda v: None, lambda: done.append("b"), key="k")
        self.assertEqual(done, ["a"])                          # la prima portata alla fine
        motion.stop(owner, "k")
        self.assertEqual(done, ["a", "b"])

    def test_segmented_indicator_slides_to_the_checked_button(self):
        from cstimerpro.ui.stage import Segmented
        seg = Segmented([("a", "Uno", None), ("b", "Due", None), ("c", "Tre", None)])
        seg.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        seg.resize(300, 40)
        seg.set_value("a")
        seg.show()
        self.app.processEvents()
        start = seg.indicator.current()
        seg.set_value("c")
        self.assertTrue(motion.running(seg, "indicator"))
        mid = seg.indicator.current()
        self.assertLessEqual(mid.x(), seg.buttons["c"].geometry().x())
        self.assertTrue(pump_until(self.app, lambda: not motion.running(seg, "indicator")))
        end = seg.indicator.current()
        self.assertEqual(end.x(), seg.buttons["c"].geometry().x())
        self.assertLess(start.x(), end.x())
        seg.hide()

    def test_button_state_layer_fades_in_on_hover(self):
        motion.install(self.app)
        b = QPushButton("Prova")
        b.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        b.resize(120, 34)
        b.show()
        self.app.processEvents()
        pos = QPointF(10, 10)
        QApplication.sendEvent(b, QEnterEvent(pos, pos, pos))
        layer = b._motion_layer
        self.assertTrue(pump_until(self.app, lambda: layer.hover == 1.0))
        press = QMouseEvent(QEvent.Type.MouseButtonPress, pos, pos, Qt.MouseButton.LeftButton,
                            Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier)
        QApplication.sendEvent(b, press)
        self.assertIsNotNone(layer.ripple)                    # l'onda del clic parte
        self.assertTrue(pump_until(self.app, lambda: layer.ripple is None))
        QApplication.sendEvent(b, QEvent(QEvent.Type.Leave))
        self.assertTrue(pump_until(self.app, lambda: layer.hover == 0.0))
        self.assertTrue(layer.testAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents))
        b.hide()

    def test_enter_removes_its_opacity_effect(self):
        w = QWidget()
        w.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        w.resize(100, 100)
        w.show()
        motion.enter(w, dy=10, ms=60)
        self.assertIsNotNone(w.graphicsEffect())
        self.assertTrue(pump_until(self.app, lambda: w.graphicsEffect() is None))
        motion.enter(w, dy=10, ms=5000)
        motion.set_busy(True)
        self.assertIsNone(w.graphicsEffect())                 # alla fine subito, anche l'effetto
        w.hide()

    def test_charts_play_their_intro(self):
        import numpy as np
        from cstimerpro.ui.charts import BarChart, ChartSeries, SessionChart
        bar = BarChart()
        bar.set_data(["a", "b"], [3, 5])
        self.assertLess(bar.intro, 1.0)
        self.assertTrue(pump_until(self.app, lambda: bar.intro == 1.0))
        chart = SessionChart(compact=True)
        chart.resize(300, 120)
        chart.set_series([ChartSeries("s", "s", np.array([12000.0, 11000.0]))], keep_view=False)
        self.assertLess(chart.intro, 1.0)
        chart.grab()                                          # disegno durante la comparsa
        self.assertTrue(pump_until(self.app, lambda: chart.intro == 1.0))
        chart.grab()
        chart.set_series([ChartSeries("s", "s", np.array([12000.0, 11000.0, 10000.0]))])
        self.assertIsNotNone(chart._pulse)                    # la solve nuova pulsa
        chart.grab()
        self.assertTrue(pump_until(self.app, lambda: chart._pulse is None and chart._fade_from is None))


class MainWindowMotionTests(unittest.TestCase):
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
        from cstimerpro.settings import Settings
        from cstimerpro.ui.main_window import MainWindow
        cls.settings = Settings(settings_file())
        cls.win = MainWindow(cls.settings, Store(data_file()))
        cls.win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        cls.win.show()
        cls.app.processEvents()

    @classmethod
    def tearDownClass(cls):
        motion.set_busy(False)
        cls.win.stackmat.shutdown()
        cls.win._save_store_timer.stop()
        cls.win.hide()
        cls.app.processEvents()
        cls.win._save_pool.shutdown(wait=True)
        # loading.POOL resta aperto: è condiviso con i moduli di test che vengono dopo
        cls.app.processEvents()
        cls.win.deleteLater()
        cls.app.sendPostedEvents(None, QEvent.Type.DeferredDelete)
        cls.fake.stop()
        cls.fake_audio.stop()
        cls.env.stop()
        cls.temp.cleanup()

    def test_holding_the_bar_stops_every_animation(self):
        from cstimerpro.ui.timer_controller import HOLD, IDLE, RUNNING, STOPPED
        win = self.win
        win.show_toast("ciao", 5000)
        self.assertTrue(motion.running(win.toast, "presence"))
        win.timer._set_state(HOLD)
        self.assertFalse(motion.active())
        self.assertFalse(motion.running(win.toast, "presence"))
        self.assertIsNone(win.toast.graphicsEffect())
        win.timer._set_state(RUNNING)
        self.assertFalse(motion.active())
        win.timer._set_state(STOPPED)
        self.assertTrue(motion.active())                      # finita la solve si anima di nuovo
        win.timer._set_state(IDLE)

    def test_solve_flashes_the_new_row_and_the_changed_stats(self):
        win = self.win
        win.add_solve(12345, 0, "R U")
        win.add_solve(11111, 0, "R U")
        m = win.left.model
        self.assertEqual(m.flash_solve, len(win.store.current.solves) - 1)
        self.assertGreater(m.flash_level, 0.0)
        self.assertTrue(pump_until(self.app, lambda: m.flash_level == 0.0))

    def test_mode_switch_morphs_and_cleans_up(self):
        from cstimerpro.ui.modes import MODE_COMP, MODE_NORMAL
        from cstimerpro.ui.motion import _Snapshot
        win = self.win
        win.change_mode(MODE_COMP)
        self.assertTrue(win._competition_mode)                # il cambio è già avvenuto
        snaps = win.central.findChildren(_Snapshot)
        self.assertEqual(len(snaps), 1)                       # la foto di prima sfuma sopra
        self.assertTrue(pump_until(self.app, lambda: not any(s.isVisible() for s in
                                                             win.central.findChildren(_Snapshot))))
        win.change_mode(MODE_NORMAL)
        self.assertFalse(win._competition_mode)
        motion.set_busy(True)                                 # barra premuta: tutto alla fine
        self.assertFalse(any(s.isVisible() for s in win.central.findChildren(_Snapshot)))
        motion.set_busy(False)

    def test_startup_intro_restores_the_brand_icon(self):
        from cstimerpro.ui.intro import StartupIntro
        win = self.win
        win._play_intro()
        self.assertTrue(win.left.brand_icon.pixmap().isNull())   # il logo sta volando
        intro = win.central.findChildren(StartupIntro)[-1]
        intro.grab()                                          # disegno a metà
        self.assertTrue(pump_until(self.app, lambda: not win.left.brand_icon.pixmap().isNull(), 5.0))

    def test_animations_setting_is_quiet_and_applied(self):
        from cstimerpro.ui.main_window import QUIET_KEYS
        self.assertTrue({"animations", "animation_speed"} <= QUIET_KEYS)
        self.settings.set("animations", False)
        self.win._apply_pending()
        self.assertFalse(motion.enabled())
        self.settings.set("animations", True)
        self.win._apply_pending()
        self.assertTrue(motion.enabled())


if __name__ == "__main__":
    unittest.main()
