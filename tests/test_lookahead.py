"""Novità di Look Ahead: nome e cartella dei dati, backup completo, immagine del profilo nel
cerchio, PB2... solo per le medie corte, clic sullo scramble, ombreggiatura del 3D,
modalità concentrazione, grafico piccolo con le medie, stati vuoti.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea).

    py -m unittest tests.test_lookahead
"""

import base64
import copy
import json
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

    def test_competitions_in_the_backup_and_older_backups(self):
        from cstimerpro.backup import backup_counts, competition_count, pack_extras, restored_personal
        comps = {"rounds": [{"id": "r1"}, {"id": "r2"}], "limits": {"333": [0, 600_000]}}
        extras = json.loads(json.dumps(pack_extras({"name": "", "goals": []}, {}, comps)))
        self.assertEqual(extras["competitions"], comps)
        self.assertEqual(competition_count(extras), 2)
        # versioni precedenti: nessuna gara nel backup (restano quelle attuali)
        self.assertNotIn("competitions", pack_extras({"goals": []}, {}))
        self.assertIsNone(competition_count({"format": "cstimerpro", "sessions": []}))
        self.assertIsNone(competition_count({"competitions": "x"}))
        # profilo vecchio o incompleto: le chiavi che mancano tornano quelle di un profilo nuovo
        self.assertEqual(restored_personal({"personal": {"name": "Leo"}}, None),
                         {"name": "Leo", "bio": "", "goals": [], "avatar": "", "goals_version": 2})
        self.assertEqual(restored_personal({"personal": {"goals": "x", "bio": 5}}, "a.png")["goals"], [])
        self.assertIsNone(restored_personal({"sessions": []}, None))
        # immagini troppo grandi: fuori dal backup, e segnalate
        with tempfile.TemporaryDirectory() as temp, patch("cstimerpro.backup.MAX_IMAGE_BYTES", 2 ** 20):
            from cstimerpro.backup import oversized_images
            big, small = os.path.join(temp, "grande.png"), os.path.join(temp, "piccola.jpg")
            for path, size in ((big, 2 ** 20 + 1), (small, 100)):
                with open(path, "wb") as f:
                    f.write(b"x" * size)
            extras = pack_extras({"avatar": big}, {"bg_image": small})
            self.assertEqual(set(extras["files"]), {"background"})
            self.assertEqual(oversized_images({"avatar": big}, {"bg_image": small}), [("avatar", 2)])
            self.assertEqual(oversized_images({"avatar": small}, {"bg_image": big}), [("background", 2)])
            self.assertEqual(oversized_images({"avatar": os.path.join(temp, "manca.png")}, None), [])
        # conteggi della domanda di conferma anche con un file strano
        self.assertEqual(backup_counts({"sessions": [{"solves": [[1], [2]]}, {"solves": [[3]]}]}), (2, 3))
        self.assertEqual(backup_counts({"sessions": [5, {"solves": "x"}, {}]}), (3, 0))
        self.assertEqual(backup_counts({"sessions": {"a": 1}}), (0, 0))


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

    def test_restore_backups_of_every_version(self):
        """Backup delle prime versioni (solo sessioni), di quelle con profilo e immagini ma
        senza gare, e di adesso: si sostituisce quello che c'è nel file, il resto resta."""
        from cstimerpro.competition import Round
        from cstimerpro.model import FORMAT
        from cstimerpro.ui import settings_dialog as sd
        win = self.win
        before = (win.store.to_data(), copy.deepcopy(win.personal.data), win.comp_store.to_data())

        def put_back():
            win.store.replace_with(before[0])
            win.personal.data.clear()
            win.personal.data.update(before[1])
            win.comp_store.replace_with(before[2])
            win.reload_all()
        self.addCleanup(put_back)
        win.personal.data.update(name="Prima")
        win.comp_store.rounds = [Round("r0", 1.0, "333", "ao5", "Gara di prima", "", "", 0, 600_000, [])]
        path = os.path.join(self.temp.name, "backup.json")
        dlg = sd.SettingsDialog(win)

        def restore(data):
            with open(path, "w", encoding="utf-8") as f:
                json.dump(data, f)
            texts = []
            with patch.object(sd.QFileDialog, "getOpenFileName", return_value=(path, "")), \
                    patch.object(sd, "confirm", side_effect=lambda _p, _t, text, *a, **k: texts.append(text) or True), \
                    patch.object(sd, "ask", return_value=False), \
                    patch.object(sd, "message", side_effect=lambda _p, _t, text, *a, **k: texts.append(text)):
                dlg._import_backup()
            return texts

        old = {"format": FORMAT, "version": 1, "current": "s1",
               "sessions": [{"id": "s1", "name": "Vecchia", "event": "333",
                             "solves": [[12340, 0, "R U", 1.6e9, ""], [9870, 2000, "F", 1.6e9 + 60, "ok"]]}]}
        try:
            # 1) solo sessioni: profilo e gare restano
            texts = restore(old)
            self.assertIn("2 tempi", texts[0])
            self.assertIn("Le gare attuali restano", texts[0])
            self.assertEqual(texts[-1], "Backup ripristinato.")
            self.assertEqual([s.name for s in win.store.sessions], ["Vecchia"])
            self.assertEqual([(x.raw, x.penalty) for x in win.store.current.solves], [(12340, 0), (9870, 2000)])
            self.assertEqual((win.personal.data["name"], [r.id for r in win.comp_store.rounds]), ("Prima", ["r0"]))
            # 2) con impostazioni e profilo ma senza gare: cambia il profilo, le gare restano
            texts = restore(dict(old, settings={"millis": True},
                                 personal={"name": "Dopo", "bio": "", "avatar": "", "goals": []}, files={}))
            self.assertIn("profilo", texts[0])
            self.assertEqual((win.personal.data["name"], win.personal.data["goals"]), ("Dopo", []))
            self.assertEqual([r.id for r in win.comp_store.rounds], ["r0"])
            # 3) di adesso: anche le gare
            new = Round("r1", 2.0, "222", "ao5", "Gara nuova", "Finale", "", 0, 30_000, [])
            texts = restore(dict(old, personal={"name": "Dopo"}, files={},
                                 competitions={"rounds": [new.to_json()], "limits": {"222": [0, 30_000]}}))
            self.assertIn("Anche le gare vengono sostituite (1 nel backup)", texts[0])
            self.assertEqual([r.id for r in win.comp_store.rounds], ["r1"])
            self.assertEqual(win.comp_store.limits_for("222"), (0, 30_000))
            # 4) gare rovinate nel backup: restano quelle di prima, e lo si dice
            texts = restore(dict(old, competitions={"rounds": [{"id": 1}]}))
            self.assertIn("non si leggono", texts[-1])
            self.assertEqual([r.id for r in win.comp_store.rounds], ["r1"])
            # l'export di adesso contiene tutto, gare comprese, e si ripristina tale e quale
            out = os.path.join(self.temp.name, "export.json")
            with patch.object(sd.QFileDialog, "getSaveFileName", return_value=(out, "")), \
                    patch.object(sd, "message"):
                dlg._export()
            with open(out, encoding="utf-8") as f:
                data = json.load(f)
            self.assertLessEqual({"sessions", "settings", "personal", "files", "competitions"}, set(data))
            self.assertEqual(data["competitions"], win.comp_store.to_data())
            win.comp_store.rounds = []
            restore(data)
            self.assertEqual(win.comp_store.to_data(), data["competitions"])
            self.assertEqual(win.store.to_data()["sessions"], data["sessions"])
            # un'immagine troppo grande: il backup si fa lo stesso, con un avviso che la nomina
            bg = os.path.join(self.temp.name, "sfondo.png")
            with open(bg, "wb") as f:
                f.write(b"x" * 300)
            shown = []
            with patch.object(sd.QFileDialog, "getSaveFileName", return_value=(out, "")), \
                    patch.object(sd, "message", side_effect=lambda _p, _t, text, kind="info": shown.append((text, kind))), \
                    patch.object(sd, "MAX_IMAGE_BYTES", 200), patch("cstimerpro.backup.MAX_IMAGE_BYTES", 200), \
                    patch.dict(win.settings.values, {"bg_image": bg}):
                dlg._export()
            self.assertEqual(shown[-1][1], "warning")
            self.assertIn("immagine di sfondo (1 MB)", shown[-1][0])
            with open(out, encoding="utf-8") as f:
                self.assertNotIn("background", json.load(f)["files"])
        finally:
            dlg.close()
            dlg.deleteLater()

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
