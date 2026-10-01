"""Novità di Look Ahead: nome e cartella dei dati, backup completo, immagine del profilo nel
cerchio, PB2... solo per le medie corte, clic sullo scramble, ombreggiatura del 3D,
modalità concentrazione, grafico piccolo con le medie, stati vuoti.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea).

    py -m unittest tests.test_lookahead
"""

import base64
import json
import math
import os
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from PyQt6.QtCore import QEvent, Qt  # noqa: E402
from PyQt6.QtGui import QColor, QImage  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402


class DataFolderTests(unittest.TestCase):
    def test_old_folder_is_copied_and_paths_follow(self):
        from cstimerpro import APP_NAME, paths
        self.assertEqual(APP_NAME, "Look Ahead")
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {"APPDATA": temp, "XDG_DATA_HOME": temp}):
            old = os.path.join(temp, "CsTimerPro")
            os.makedirs(old)
            with open(os.path.join(old, "avatar.png"), "wb") as f:
                f.write(b"png")
            with open(os.path.join(old, "personal.json"), "w", encoding="utf-8") as f:
                json.dump({"avatar": os.path.join(old, "avatar.png"), "goals": []}, f)
            new = paths.data_dir()
            self.assertEqual(os.path.basename(new), "LookAhead")
            self.assertTrue(os.path.isfile(os.path.join(new, "avatar.png")))
            self.assertTrue(os.path.isdir(old))                       # la vecchia resta come riserva
            with open(os.path.join(new, "personal.json"), encoding="utf-8") as f:
                self.assertEqual(json.load(f)["avatar"], os.path.join(new, "avatar.png"))


class BackupTests(unittest.TestCase):
    def test_backup_round_trip_with_images_and_goals(self):
        from cstimerpro.backup import pack_extras, restore_files, restored_personal
        with tempfile.TemporaryDirectory() as temp:
            avatar = os.path.join(temp, "a.png")
            bg = os.path.join(temp, "sfondo.jpg")
            for path, raw in ((avatar, b"AVATAR"), (bg, b"BACKGROUND")):
                with open(path, "wb") as f:
                    f.write(raw)
            personal = {"name": "Leo", "bio": "", "avatar": avatar, "goals": [{"id": "g1", "text": "sub-10"}]}
            extras = pack_extras(personal, {"bg_image": bg})
            data = json.loads(json.dumps(extras))                     # come nel file
            out = restore_files(data, os.path.join(temp, "ripristino"))
            with open(out["avatar"], "rb") as f:
                self.assertEqual(f.read(), b"AVATAR")
            with open(out["background"], "rb") as f:
                self.assertEqual(f.read(), b"BACKGROUND")
            self.assertTrue(out["background"].endswith(".jpg"))
            restored = restored_personal(data, out["avatar"])
            self.assertEqual(restored["goals"], personal["goals"])
            self.assertEqual(restored["avatar"], out["avatar"])
            self.assertEqual(base64.b64decode(data["files"]["avatar"]["data"]), b"AVATAR")


class SettingsDefaultsTests(unittest.TestCase):
    def test_scramble_click_copies_also_for_old_settings(self):
        from cstimerpro.settings import DEFAULTS, Settings
        self.assertEqual(DEFAULTS["scramble_click"], "copy")
        self.assertEqual(DEFAULTS["notify_rank_kinds"], ["single", "mo3", "ao5", "ao12"])
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "settings.json")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"scramble_click": "none", "settings_version": 2}, f)
            self.assertEqual(Settings(path)["scramble_click"], "copy")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"scramble_click": "none", "settings_version": 2, "defaults_version": 2}, f)
            self.assertEqual(Settings(path)["scramble_click"], "none")   # scelta dopo la novità: resta


class RankKindsTests(unittest.TestCase):
    def test_long_averages_only_notify_the_pb(self):
        from cstimerpro.model import Session, Solve
        from cstimerpro.progress import record_hits
        s = Session(id="s", name="S", event="333")
        rng = np.random.default_rng(1)
        base = time.time() - 100000
        for i in range(120):
            s.solves.append(Solve(raw=int(10000 + rng.integers(0, 4000)), date=base + i))
        s.solves.append(Solve(raw=10400, date=base + 500))
        s.ensure_stats(False)
        st = s.stats
        for kind in ("single", "ao5"):
            st.series(kind)
        full = record_hits([s], s, ["single", "ao5"], ["ever"], rank_max=100)
        limited = record_hits([s], s, ["single", "ao5"], ["ever"], rank_max=100, rank_kinds={"ao5"})
        self.assertFalse(any(k == "single" and m.startswith("PB") and m[2].isdigit() for k, m in limited))
        self.assertGreaterEqual(len(full), len(limited))


class PictureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_profile_picture_fills_a_circle(self):
        from cstimerpro.ui.widgets import circle_pixmap
        with tempfile.TemporaryDirectory() as temp:
            path = os.path.join(temp, "wide.png")
            img = QImage(300, 120, QImage.Format.Format_RGB32)        # rettangolo, non quadrato
            img.fill(QColor("#ff0000"))
            img.save(path)
            pm = circle_pixmap(path, 90, 1.0)
            self.assertEqual((pm.width(), pm.height()), (90, 90))
            out = pm.toImage()
            self.assertEqual(out.pixelColor(2, 2).alpha(), 0)            # angolo fuori dal cerchio
            self.assertEqual(out.pixelColor(45, 45).red(), 255)          # centro pieno
            self.assertEqual(out.pixelColor(45, 3).alpha(), 255)         # riempie fino al bordo
            self.assertIsNone(circle_pixmap(os.path.join(temp, "manca.png"), 90))

    def test_angled_faces_are_a_bit_darker(self):
        from cstimerpro.ui.puzzle_view import SHADE_MIN, face_shade
        facing = face_shade(np.array([0.0, 0.0, 1.0]))
        side = face_shade(np.array([0.8, -0.2, 0.55]) / np.linalg.norm([0.8, -0.2, 0.55]))
        self.assertGreater(facing, side)
        self.assertGreaterEqual(side, SHADE_MIN)                         # appena accennata


class WindowTests(unittest.TestCase):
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
        cls.win.resize(1500, 900)
        cls.win.show()
        cls.app.processEvents()

    @classmethod
    def tearDownClass(cls):
        cls.win.stackmat.shutdown()
        cls.win._save_store_timer.stop()
        cls.win.hide()
        cls.app.processEvents()
        cls.win._save_pool.shutdown(wait=True)
        cls.app.processEvents()
        cls.win.deleteLater()
        cls.app.sendPostedEvents(None, QEvent.Type.DeferredDelete)
        cls.fake.stop()
        cls.fake_audio.stop()
        cls.env.stop()
        cls.temp.cleanup()

    def test_empty_states_then_first_solve(self):
        left = self.win.left
        if not self.win.store.current.solves:
            self.assertFalse(left.empty_hint.isHidden())
            self.assertIn("barra spaziatrice", left.empty_hint.text())
        self.win.add_solve(12000, 0, "R U")
        self.assertTrue(left.empty_hint.isHidden())
        chart_series = left.chart_panel.chart.series[0]
        self.assertEqual(set(chart_series.lines), {"ao5", "ao12"})       # medie nel grafico piccolo

    def test_focus_mode_hides_the_side_columns(self):
        win = self.win
        self.assertFalse(win.settings["focus_mode"])
        win.toggle_focus()
        self.app.processEvents()
        self.assertTrue(win.left_scroll.isHidden())
        self.assertTrue(win.right.isHidden())
        self.assertTrue(win.btn_focus.isChecked())
        self.assertFalse(win.scramble_bar.isHidden())                   # il pulsante per uscire resta
        win.toggle_focus()
        self.app.processEvents()
        self.assertFalse(win.left_scroll.isHidden())
        self.assertFalse(win.btn_focus.isChecked())

    def test_click_on_scramble_copies_it(self):
        win = self.win
        with patch.object(win, "current_scramble", return_value="R U R' U'"):
            win._scramble_clicked()
        self.assertEqual(QApplication.clipboard().text(), "R U R' U'")
        self.assertIn("copia", win.scramble_text.toolTip().lower())

    def test_onboarding_only_without_solves(self):
        win = self.win
        win.add_solve(11000, 0, "R")
        with patch("cstimerpro.ui.onboarding.OnboardingDialog") as dialog:
            win._maybe_onboarding()
        dialog.assert_not_called()
        self.assertTrue(self.settings["onboarding_done"])

    def test_onboarding_pages(self):
        from cstimerpro.ui.onboarding import OnboardingDialog
        dlg = OnboardingDialog(self.win)
        self.assertEqual(dlg.stack.count(), 3)
        dlg._go(1)
        dlg._go(1)
        self.assertEqual(dlg.next.text(), "Inizia")
        dlg._go(1)
        self.assertEqual(dlg.result(), 1)                               # l'ultimo passo chiude
        dlg.deleteLater()


if __name__ == "__main__":
    unittest.main()
