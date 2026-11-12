"""Interfaccia veloce: alone in cache, cubo ruotabile senza limiti, impostazioni
applicate solo dove servono, +2 manuale già compreso nel tempo scritto.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea)."""

import math
import os
import sys
import tempfile
import threading
import time
import unittest
from collections import defaultdict
from contextlib import ExitStack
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


def drain_analysis_pool(timeout: float = 30.0):
    """Aspetta la fine dei calcoli già chiesti al pool delle analisi senza chiuderlo: è
    condiviso con i moduli di test che vengono dopo, e un calcolo chiesto a un pool chiuso
    fa terminare PyQt. Un compito per thread che si aspettano tra loro: partono tutti solo
    quando ogni thread ha finito quello che aveva davanti."""
    from cstimerpro.ui.loading import POOL
    n = POOL._max_workers
    barrier = threading.Barrier(n)
    for future in [POOL.submit(barrier.wait, timeout) for _ in range(n)]:
        future.result()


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
        # appena aperto), poi i thread; il pool delle analisi resta aperto per i moduli dopo
        cls.app.processEvents()
        cls.win._save_pool.shutdown(wait=True)
        drain_analysis_pool()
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
        """Uscendo dalla vista incorporata (dopo F11) la finestra torna normale, ingrandita o a
        schermo intero com'era. Lo stato della finestra è simulato: su una finestra invisibile
        (WA_DontShowOnScreen) Qt annulla l'ingrandimento che segue uno schermo intero."""
        win = self.win
        state = ["normal"]
        flags = {"normal": Qt.WindowState.WindowNoState, "max": Qt.WindowState.WindowMaximized,
                 "full": Qt.WindowState.WindowFullScreen}
        fake = {"windowState": lambda: flags[state[0]],
                "isFullScreen": lambda: state[0] == "full",
                "isMaximized": lambda: state[0] == "max",
                "showNormal": lambda: state.__setitem__(0, "normal"),
                "showMaximized": lambda: state.__setitem__(0, "max"),
                "showFullScreen": lambda: state.__setitem__(0, "full")}
        previous = self.settings["large_view_mode"]
        try:
            self.apply("large_view_mode", "embedded")
            with ExitStack() as stack:
                for name, fn in fake.items():
                    stack.enter_context(patch.object(win, name, fn))
                for start, expected in (("normal", (False, False)), ("max", (False, True)), ("full", (True, False))):
                    state[0] = start
                    win.open_chart()
                    self.assertIsNotNone(win._embedded_view)
                    win.set_view_fullscreen(not win.isFullScreen())           # F11 nella vista
                    self.assertEqual(state[0], "normal" if start == "full" else "full")
                    self.app.processEvents()
                    win._embedded_view.accept()
                    self.app.processEvents()
                    self.assertEqual((win.isFullScreen(), win.isMaximized()), expected, start)
        finally:
            if self.win._embedded_view is not None:
                self.win._return_to_timer()
            self.win.showNormal()
            self.app.processEvents()
            self.apply("large_view_mode", previous)


    # ------------------------------------------------------------------ timer in uso
    def key(self, key, text="", release=False):
        """Tasto alla finestra come se fosse attiva, con il fuoco sulla zona del timer."""
        ev = QKeyEvent(QEvent.Type.KeyRelease if release else QEvent.Type.KeyPress, key,
                       Qt.KeyboardModifier.NoModifier, text)
        with patch.object(self.win, "isActiveWindow", return_value=True), \
                patch.object(QApplication, "focusWidget", return_value=self.win.central):
            return self.win.eventFilter(self.win.central, ev)

    def test_stackmat_signal_lost_mid_solve_waits_for_it(self):
        from cstimerpro.stackmat import StackmatState
        from cstimerpro.ui import timer_controller as tc
        from cstimerpro.ui.timer_controller import IDLE, RUNNING
        win = self.win
        old = {k: self.settings[k] for k in ("input_method", "inspection", "stackmat_auto")}
        session = self.store.current
        n = len(session.solves)
        t0 = time.perf_counter()

        def feed(at, head, ms=0):
            # `at`: secondi dall'inizio del test, come l'istante che il processo dell'audio dà al pacchetto
            win._on_stackmat_state(StackmatState(on=True, time_ms=ms, head=head, running=head == " ",
                                                 stamp=t0 + at))

        def stackmat_toasts(toast):
            return [c.args[0] for c in toast.call_args_list if "Stackmat" in c.args[0]]
        try:
            self.apply("input_method", "space")
            self.apply("inspection", False)
            self.apply("stackmat_auto", True)
            win._on_stackmat_status("ok", "Timer collegato")
            self.assertEqual(win.timer.method, "stackmat")
            feed(0.0, "I")
            feed(0.12, " ", 120)
            self.assertEqual(win.timer.state, RUNNING)
            # segnale perso e tornato durante la solve: il timer continua, nessun avviso, tempo registrato
            with patch.object(win, "show_toast") as toast:
                win._on_stackmat_status("nosignal", "Segnale perso")
                self.assertEqual(win.timer.state, RUNNING)
                win._on_stackmat_status("ok", "Timer collegato")
                feed(3.05, "I", 3000)
            self.assertEqual(stackmat_toasts(toast), [])
            self.assertEqual(len(session.solves), n + 1)
            self.assertEqual(session.solves[-1].raw, 3000)
            # il segnale non torna entro il margine: annullata, con l'avviso, e di nuovo la barra
            feed(10.0, "I")
            feed(10.08, " ", 80)
            self.assertEqual(win.timer.state, RUNNING)
            with patch.object(win, "show_toast") as toast:
                win._on_stackmat_status("nosignal", "Segnale perso")
                self.assertEqual(win.timer.state, RUNNING)
                with patch("cstimerpro.ui.timer_controller.time.perf_counter",
                           return_value=win.timer._sm_lost_at + tc.STACKMAT_GRACE_S + 0.1):
                    win.timer._on_tick()
            self.assertEqual(win.timer.state, IDLE)
            self.assertIn("perso", toast.call_args.args[0])
            self.assertEqual(win.timer.method, "space")
            # il segnale torna con lo Stackmat ancora in corsa: quella solve non si riprende
            win._on_stackmat_status("ok", "Timer collegato")
            feed(19.0, " ", 9000)
            feed(19.1, " ", 9100)
            self.assertEqual(win.timer.state, IDLE)
            feed(19.5, "S", 9500)
            self.assertEqual(len(session.solves), n + 1)
            # azzerato lo Stackmat le solve tornano a contare; Esc annulla quella in corso
            feed(30.0, "I")
            feed(30.05, " ", 50)
            self.assertEqual(win.timer.state, RUNNING)
            self.assertTrue(self.key(Qt.Key.Key_Escape))
            self.assertEqual(win.timer.state, IDLE)
            feed(37.0, "S", 7000)
            self.assertEqual(len(session.solves), n + 1)
            feed(40.0, "I")
            feed(40.05, " ", 50)
            feed(48.05, "S", 8000)
            self.assertEqual(len(session.solves), n + 2)
            self.assertEqual(session.solves[-1].raw, 8000)
            # stop incoerente due volte (oltre il tempo passato dalla partenza): non registrato
            feed(50.0, "I")
            feed(50.05, " ", 50)
            with patch.object(win, "show_toast") as toast:
                feed(51.0, "S", 6000)
                feed(51.1, "S", 6000)
            self.assertEqual(win.timer.state, IDLE)
            self.assertEqual(len(session.solves), n + 2)
            self.assertIn("6.00", toast.call_args.args[0])
        finally:
            win._on_stackmat_status("off", "Stackmat non attivo")
            for k, v in old.items():
                self.apply(k, v)

    def test_dialogs_and_shortcuts_wait_for_the_timer(self):
        from cstimerpro.ui.timer_controller import HOLD, IDLE, RUNNING
        win = self.win
        self.apply("input_method", "space")
        self.apply("inspection", False)
        session = self.store.current
        for _ in range(5):
            win.add_solve(12000, 0, "R U")
        with patch.object(win, "_text_dialog") as dialog, patch.object(win, "_shortcut") as shortcut, \
                patch("cstimerpro.ui.dialogs.get_text") as get_text, \
                patch("cstimerpro.ui.settings_dialog.SettingsDialog") as settings_dialog:
            for state in (HOLD, RUNNING):
                win.timer.state = state
                try:
                    win._chip_clicked(5)
                    win.show_stat_details("ao5", "best")
                    win.left.average_clicked.emit("ao5", len(session.solves) - 1)
                    win.rename_session()
                    win.open_settings()
                    win.btn_focus.click()                   # il pulsante non resta acceso
                    self.assertEqual(win.btn_focus.isChecked(), bool(self.settings["focus_mode"]))
                    if state == HOLD:
                        # durante la preparazione i tasti sono del timer, non scorciatoie
                        ev = QKeyEvent(QEvent.Type.KeyPress, Qt.Key.Key_Comma,
                                       Qt.KeyboardModifier.ControlModifier)
                        with patch.object(win, "isActiveWindow", return_value=True), \
                                patch.object(QApplication, "focusWidget", return_value=win.central):
                            win.eventFilter(win.central, ev)
                finally:
                    win.timer.state = IDLE
            dialog.assert_not_called()
            shortcut.assert_not_called()
            get_text.assert_not_called()
            settings_dialog.assert_not_called()
            win._chip_clicked(5)                            # a riposo si apre
            dialog.assert_called_once()

    def test_alt_tab_and_settings_do_not_leave_the_timer_armed(self):
        from cstimerpro.ui import motion
        from cstimerpro.ui.timer_controller import HOLD, IDLE, INSPECT, INSPECT_HOLD
        win = self.win
        self.apply("input_method", "space")
        self.apply("inspection", False)
        self.assertTrue(self.key(Qt.Key.Key_Space, " "))
        self.assertEqual(win.timer.state, HOLD)
        # un'impostazione che non riguarda il timer non annulla la preparazione
        self.apply("chart_trend", not self.settings["chart_trend"])
        self.assertEqual(win.timer.state, HOLD)
        self.apply("hold_time", 0.5)                        # questa sì, ma a timer fermo
        self.assertEqual(win.timer.state, HOLD)
        self.assertNotEqual(win.timer.hold_time, 0.5)
        win.eventFilter(win, QEvent(QEvent.Type.WindowDeactivate))      # Alt+Tab
        self.assertEqual(win.timer.state, IDLE)
        self.assertFalse(motion._busy)
        self.assertEqual(win.timer.hold_time, 0.5)
        self.apply("hold_time", 0.3)
        # con l'ispezione si perde la barra premuta, non l'ispezione
        self.apply("inspection", True)
        try:
            self.key(Qt.Key.Key_Space, " ")
            self.key(Qt.Key.Key_Space, " ", release=True)
            self.assertEqual(win.timer.state, INSPECT)
            self.key(Qt.Key.Key_Space, " ")
            self.assertEqual(win.timer.state, INSPECT_HOLD)
            win.eventFilter(win, QEvent(QEvent.Type.WindowDeactivate))
            self.assertEqual(win.timer.state, INSPECT)
        finally:
            win.timer.cancel()
            self.apply("inspection", False)

    def test_manual_inspection_penalty_does_not_outlive_its_solve(self):
        win = self.win
        self.apply("input_method", "manual")
        try:
            win._on_manual_inspection(PEN_PLUS2)
            self.assertEqual(win._manual_insp, PEN_PLUS2)
            win._load_session(select_last=False)            # sessione, evento o modalità cambiati
            self.assertIsNone(win._manual_insp)
            session = self.store.current
            win.manual_input.setText("12.00")
            win._manual_submit()
            self.assertEqual(session.solves[-1].penalty, 0)
        finally:
            self.apply("input_method", "space")

    def test_focus_mode_after_large_views_and_in_competition(self):
        from cstimerpro.ui.modes import MODE_COMP, MODE_NORMAL
        win = self.win
        previous = self.settings["large_view_mode"]
        try:
            self.apply("large_view_mode", "embedded")
            self.apply("focus_mode", True)
            self.assertTrue(win.left_scroll.isHidden())
            win.open_chart()
            win._refresh_views()                            # con la vista aperta la concentrazione è sospesa
            self.assertFalse(win.left_scroll.isHidden())
            win._embedded_view.accept()
            self.assertTrue(win.left_scroll.isHidden())     # e torna con il timer
            win._switch_mode(MODE_COMP)
            self.assertFalse(win.focus_on())                # la gara ha la sua disposizione
            self.assertFalse(win.left_scroll.isHidden())
            self.assertTrue(win.btn_focus.isHidden())
            self.key(Qt.Key.Key_F, "f")
            self.assertTrue(self.settings["focus_mode"])
            win._switch_mode(MODE_NORMAL)
            self.assertTrue(win.left_scroll.isHidden())
            self.assertFalse(win.btn_focus.isHidden())
        finally:
            if win._embedded_view is not None:
                win._return_to_timer()
            if win._competition_mode:
                win._switch_mode(MODE_NORMAL)
            self.apply("focus_mode", False)
            self.apply("large_view_mode", previous)

    def test_no_solve_after_the_restart_handover_and_undo_after_restore(self):
        win = self.win
        session = self.store.current
        win.add_solve(15000, 0, "R U")
        n = len(session.solves)
        win.delete_solve(n - 1)
        win.reload_all()                                    # backup ripristinato: niente da annullare
        with patch.object(win, "show_toast") as toast:
            win.undo_delete()
        self.assertEqual(len(session.solves), n - 1)
        toast.assert_called_once()
        win._frozen = True
        try:
            with patch.object(win, "show_toast"):
                win.add_solve(14000, 0, "R U")
            self.assertEqual(len(session.solves), n - 1)
        finally:
            win._frozen = False

    def test_index_column_fits_the_longest_number(self):
        # con i pixel interi a 3 cifre mancava un pixel e Qt scriveva "1…" al posto di "105"
        from PyQt6.QtGui import QStandardItem, QStandardItemModel
        from PyQt6.QtWidgets import QStyleOptionViewItem
        left = self.win.left
        table = left.table
        for n in (9, 99, 105, 999, 4084, 99999):
            left._fit_index_column(n)
            model = QStandardItemModel()
            model.appendRow(QStandardItem(str(n)))
            opt = QStyleOptionViewItem()
            table.initViewItemOption(opt)
            need = table.itemDelegate().sizeHint(opt, model.index(0, 0)).width()
            self.assertGreaterEqual(table.horizontalHeader().sectionSize(0), need, n)

    def test_pb_tops_are_reused_until_a_session_changes(self):
        win = self.win
        session = self.store.current
        for t in (13000, 12500, 12800, 13100, 12900):
            win.add_solve(t, 0, "R U")
        first = win._rank_tops()
        self.assertIs(win._rank_tops()["single"], first["single"])     # niente ricalcolo
        win.add_solve(99000, 0, "R U")                     # nessun PB: stessa classifica
        self.assertIs(win._rank_tops()["single"], first["single"])
        win.add_solve(1000, 0, "R U")                      # nuovo PB
        tops = win._rank_tops()
        self.assertEqual(tops["single"][0, 0], 1000)
        model = win.left.model
        self.assertIn(len(session.solves) - 1, model.pb_single)
        self.assertEqual(model.rank_of("single", len(session.solves) - 1), 1)
        win.set_penalty(len(session.solves) - 1, -1)       # DNF: il PB torna quello di prima
        self.assertNotEqual(win._rank_tops()["single"][0, 0], 1000)
        self.assertNotIn(len(session.solves) - 1, model.pb_single)

if __name__ == "__main__":
    unittest.main()
