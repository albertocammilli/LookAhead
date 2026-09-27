"""Riavvio senza far sparire la finestra: salvataggio prima di avviare la nuova istanza,
finestrella d'attesa, chiusura solo quando la nuova istanza si è disegnata (file di pronto)
e riavvio classico se la nuova istanza muore. Nessuna finestra visibile, APPDATA temporanea.

    py -m unittest tests.test_restart
"""

import json
import os
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from PyQt6.QtCore import QEvent, Qt  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402

from cstimerpro.settings import Settings  # noqa: E402


def wait_until(app, cond, timeout=10.0):
    end = time.monotonic() + timeout
    while not cond():
        if time.monotonic() > end:
            raise AssertionError("condizione mai verificata")
        app.processEvents()
        time.sleep(0.005)


class FakeChild:
    """Al posto del processo della nuova istanza: `poll` dice se è ancora viva."""

    def __init__(self, exit_code=None):
        self.exit_code = exit_code

    def poll(self):
        return self.exit_code


class RestartTests(unittest.TestCase):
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

    @classmethod
    def tearDownClass(cls):
        cls.app.processEvents()
        for p in reversed(cls.patches):
            p.stop()
        cls.temp.cleanup()

    def make_window(self):
        from cstimerpro.model import Store
        from cstimerpro.paths import data_file, settings_file
        from cstimerpro.ui.main_window import MainWindow
        self.settings = Settings(settings_file())
        self.store = Store(data_file())
        win = MainWindow(self.settings, self.store)
        win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        win.show()
        self.app.processEvents()
        self.addCleanup(self.destroy, win)
        return win

    def destroy(self, win):
        self.app.processEvents()
        win.stackmat.shutdown()
        win._save_store_timer.stop()
        win._save_pool.shutdown(wait=True)
        win.hide()
        win.deleteLater()
        self.app.processEvents()
        self.app.sendPostedEvents(None, QEvent.Type.DeferredDelete)

    def test_handover_saves_first_and_closes_only_when_the_new_instance_is_painted(self):
        from cstimerpro.paths import data_file, settings_file
        from cstimerpro.ui.main_window import READY_FLAG
        win = self.make_window()
        self.settings.set("ui_scale", 75)                 # salvataggio ancora in coda
        spawned = []

        def spawn(args):
            spawned.append(args)
            return FakeChild()

        with patch.object(win, "_spawn", spawn), \
                patch("cstimerpro.ui.main_window.QProcess.startDetached") as detached, \
                patch.object(win.settings, "save", wraps=win.settings.save) as save_settings, \
                patch.object(win.store, "save", wraps=win.store.save) as save_store:
            with patch.object(sys, "argv", ["main.py"]):      # sotto unittest argv[0] non è main.py
                win.restart_app()
            # impostazioni e sessioni scritte prima di avviare la nuova istanza
            with open(settings_file(), encoding="utf-8") as f:
                self.assertEqual(json.load(f)["ui_scale"], 75)
            self.assertTrue(os.path.exists(data_file()))
            self.assertEqual(len(spawned), 1)
            flags = [a for a in spawned[0] if a.startswith(READY_FLAG)]
            self.assertEqual(len(flags), 1)
            ready = flags[0][len(READY_FLAG):]
            self.assertTrue(spawned[0][0].endswith("main.py"))
            # finestrella d'attesa, finestra ancora aperta e ferma: niente scritture
            box = win._handover[2]
            self.assertTrue(box.isVisible())
            self.assertTrue(win.isVisible())
            win._schedule_store_save()
            win._save_store()
            win._save_settings()
            # la nuova istanza si disegna e crea il file: questa finestra si chiude da sola,
            # senza riavvio classico e senza riscrivere nulla
            with open(ready, "w", encoding="utf-8") as f:
                f.write("1")
            wait_until(self.app, lambda: not win.isVisible())
            self.assertTrue(win._handed_over)
            self.assertIsNone(win._handover)
            self.assertFalse(box.isVisible())
            self.assertFalse(os.path.exists(ready))
            detached.assert_not_called()
            self.assertEqual(save_settings.call_count, 1)
            self.assertEqual(save_store.call_count, 1)

    def test_dead_new_instance_falls_back_to_the_classic_restart(self):
        win = self.make_window()
        with patch.object(win, "_spawn", lambda args: FakeChild(exit_code=1)), \
                patch("cstimerpro.ui.main_window.QProcess.startDetached", return_value=(True, 0)) as detached:
            win.restart_app()
            wait_until(self.app, lambda: not win.isVisible())
            self.assertFalse(win._handed_over)
            detached.assert_called_once()
            args = detached.call_args.args[1]
            self.assertFalse(any(a.startswith("--ready-file=") for a in args))

    def test_restart_is_ignored_while_timing(self):
        from cstimerpro.ui.timer_controller import RUNNING
        win = self.make_window()
        with patch.object(win, "_spawn") as spawn, patch.object(win.timer, "state", RUNNING):
            win.restart_app()
        spawn.assert_not_called()
        self.assertTrue(win.isVisible())

    def test_new_instance_writes_the_ready_file_when_painted(self):
        win = self.make_window()
        path = os.path.join(self.temp.name, "x.ready")
        win.ready_file = path
        win._reveal()
        self.assertTrue(os.path.exists(path))
        self.assertEqual(win.ready_file, "")

    def test_spawn_uses_qprocess_and_reports_whether_the_child_is_alive(self):
        # come sempre con QProcess.startDetached (un processo senza console farebbe aprire
        # terminali ai suoi figli); poll come in subprocess
        from cstimerpro.ui.main_window import MainWindow
        with patch("cstimerpro.ui.main_window.QProcess.startDetached", return_value=(True, 4242)) as start, \
                patch("cstimerpro.ui.main_window.process_alive", side_effect=[True, False]) as alive:
            child = MainWindow._spawn(["main.py", "--ready-file=x"])
            self.assertEqual(start.call_args.args, (sys.executable, ["main.py", "--ready-file=x"]))
            self.assertIsNone(child.poll())
            self.assertEqual(child.poll(), 1)
            self.assertEqual(alive.call_args.args, (4242,))
        with patch("cstimerpro.ui.main_window.QProcess.startDetached", return_value=(False, 0)):
            with self.assertRaises(OSError):
                MainWindow._spawn(["main.py"])
        # il processo di questo test è vivo, un pid impossibile no
        from cstimerpro.ui.main_window import process_alive
        self.assertTrue(process_alive(os.getpid()))
        self.assertFalse(process_alive(2 ** 22 + 1))

    def test_launch_args_drop_the_old_ready_flag(self):
        from cstimerpro.ui.main_window import MainWindow
        with patch.object(sys, "argv", ["main.py", "--ready-file=old"]):
            args = MainWindow._launch_args(["--ready-file=new"])
        self.assertEqual([a for a in args if a.startswith("--ready-file=")], ["--ready-file=new"])
        self.assertTrue(args[0].endswith("main.py"))


if __name__ == "__main__":
    unittest.main()
