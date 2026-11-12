"""Interfaccia delle funzioni nuove: modalità (tempi divisi, allenamento casi, gara, sfida),
annulla dell'eliminazione, +2 che si toglie con lo stesso pulsante, ricerca, classifica dei PB
nella lista, medie cliccabili, percentuali, notifiche, riproduzione della ricostruzione,
anteprima dei nuovi puzzle, obiettivi misurabili e frasi del Riepilogo.
Nessuna finestra visibile e nessun dato reale (APPDATA temporanea).

    py -m unittest tests.test_modes_ui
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

from PyQt6.QtCore import QEvent, Qt  # noqa: E402
from PyQt6.QtGui import QColor, QKeyEvent  # noqa: E402
from PyQt6.QtWidgets import QAbstractButton, QApplication, QPushButton  # noqa: E402

from cstimerpro.model import KIND_TRAINING, Solve  # noqa: E402
from cstimerpro.settings import Settings  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_pct  # noqa: E402
from cstimerpro.ui.modes import MODE_COMP, MODE_NORMAL, MODE_TRAINING  # noqa: E402


def wait_until(app, cond, timeout=15.0):
    end = time.monotonic() + timeout
    while not cond():
        if time.monotonic() > end:
            raise AssertionError("condizione mai verificata")
        app.processEvents()
        time.sleep(0.005)


def key(k, mods=Qt.KeyboardModifier.NoModifier):
    return QKeyEvent(QEvent.Type.KeyPress, k, mods)


class ModesUiTests(unittest.TestCase):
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
        cls.store = Store(data_file())
        rng = np.random.default_rng(8)
        start = datetime.combine(date.today() - timedelta(days=30), dtime(12))
        for i, v in enumerate(rng.integers(12000, 20000, 80)):
            cls.store.current.solves.append(Solve(int(v), date=(start + timedelta(hours=8 * i)).timestamp()))
        cls.win = MainWindow(cls.settings, cls.store)
        cls.win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        cls.win.show()
        cls.app.processEvents()
        cls.normal = cls.store.current

    @classmethod
    def tearDownClass(cls):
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

    def setUp(self):
        self.assertIs(self.store.current, self.normal)       # ogni test parte dalla sessione normale

    def tearDown(self):
        win = self.win
        if win.round is not None:
            win.round = None
            win._set_round_ui(False)
        if self.store.current is not self.normal or win.current_mode() != MODE_NORMAL:
            win.change_mode(MODE_NORMAL)
        self.assertIs(self.store.current, self.normal)

    def apply(self, k, value):
        self.settings.set(k, value)
        self.win._apply_timer.stop()
        self.win._apply_pending()

    def solve_with_timer(self, presses=1):
        """Una solve con la barra: `presses` pressioni durante la solve (una per fase)."""
        timer = self.win.timer
        timer.key_press(Qt.Key.Key_Space, True)
        timer._refresh_hold(timer.t_press + 1.0)
        timer.key_release(Qt.Key.Key_Space, True)
        for _ in range(presses):
            time.sleep(0.02)
            timer.key_press(Qt.Key.Key_Space, True)
            timer.key_release(Qt.Key.Key_Space, True)

    # ------------------------------------------------------------------ barra in alto, medie, percentuali
    def test_summary_button_is_gone_but_ctrl_d_stays(self):
        self.assertFalse(hasattr(self.win, "btn_summary"))
        tips = [b.toolTip() for b in self.win.findChildren(QAbstractButton)]
        self.assertFalse([t for t in tips if t.startswith("Riepilogo")])
        with patch.object(self.win, "open_profile") as opened:
            self.assertTrue(self.win._shortcut(key(Qt.Key.Key_D, Qt.KeyboardModifier.ControlModifier)))
        opened.assert_called_once_with("summary")

    def test_average_chips_show_their_times(self):
        n = len(self.normal.solves)
        with patch.object(self.win, "_text_dialog") as dialog:
            self.win.chip_ao5.clicked.emit()
            self.win.chip_ao12.clicked.emit()
        self.assertEqual(dialog.call_count, 2)
        ao5_text = dialog.call_args_list[0].args[1]
        self.assertIn(f"solve {n - 4}", ao5_text.replace("-", " "))
        self.assertEqual(ao5_text.count("("), 1 + 2)                    # intestazione + migliore e peggiore

    def test_percentages_without_decimals_by_default(self):
        self.assertEqual(format_pct(83.333), "83%")
        try:
            self.apply("pct_decimals", True)
            self.assertEqual(format_pct(83.333), "83,33%")
        finally:
            self.apply("pct_decimals", False)
        self.assertEqual(format_pct(83.333), "83%")

    # ------------------------------------------------------------------ classifica dei PB
    def test_pb_ranks_in_the_list_and_in_the_detail(self):
        from cstimerpro.ui.session_panel import RANK_ROLE
        model = self.win.left.model
        vals = self.normal.stats.vals
        order = [int(i) for i in np.argsort(vals, kind="stable")]
        best, third = order[0], order[2]
        self.assertLess(vals[order[1]], vals[third])                  # niente pareggi nei dati di prova

        def tag(i, col=1):
            return model.data(model.index(model.row_of(i), col), RANK_ROLE)

        self.assertEqual(tag(best), "PB")
        self.assertEqual(tag(third), "PB3")
        self.assertIsNone(tag(order[10]))
        ao5 = self.normal.stats.series("ao5")
        self.assertEqual(tag(int(np.nanargmin(np.where(np.isfinite(ao5), ao5, np.inf))), 2), "PB")
        self.win.show_detail(best)
        self.assertIn("PB singolo", self.win.detail.tags.text())
        try:
            self.apply("pb_rank_max", 2)
            self.assertIsNone(tag(third))
        finally:
            self.apply("pb_rank_max", 5)
        # un'altra sessione dello stesso evento con un tempo migliore: il PB non è più qui...
        other = self.store.new_session("333")
        other.add_solve(Solve(1000))
        self.store.current_id = self.normal.id
        try:
            self.win._refresh_views()
            self.assertEqual(tag(best), "PB2")
            # ...a meno di confrontare solo con la sessione
            self.apply("notify_session_only", True)
            self.assertEqual(tag(best), "PB")
        finally:
            self.apply("notify_session_only", False)
            self.store.delete_session(other.id)
            self.store.current_id = self.normal.id
            self.win._load_session()

    def test_records_and_goals_share_one_notice(self):
        from cstimerpro.progress import new_measurable_goal
        goal = new_measurable_goal("count", "333", None, time.time() - 1, "duration", 3600, count=1)
        self.win.personal.data["goals"].append(goal)
        shown = []
        try:
            with patch.object(self.win, "celebrate", side_effect=lambda text, kinds=None: shown.append(text)), \
                    patch.object(self.win.personal, "save"):
                self.win.add_solve(500, PEN_OK, "R U")                   # PB e obiettivo insieme
            self.assertEqual(len(shown), 1)
            self.assertIn("Nuovo PB singolo!", shown[0])
            self.assertIn("Obiettivo raggiunto!", shown[0])
            self.assertTrue(goal["done"])
        finally:
            self.win.personal.data["goals"].remove(goal)
            self.win.delete_solve(len(self.normal.solves) - 1)

    # ------------------------------------------------------------------ eliminazione e penalità
    def test_undo_and_redo_of_a_deletion(self):
        s = self.normal
        n = len(s.solves)
        victim = s.solves[5]
        self.win.delete_solve(5)
        self.assertEqual(len(s.solves), n - 1)
        self.assertEqual(self.win.toast.button.text(), "Annulla")
        self.assertTrue(self.win._shortcut(key(Qt.Key.Key_Z, Qt.KeyboardModifier.ControlModifier)))
        self.assertIs(s.solves[5], victim)
        self.assertEqual(self.win.left.model.rowCount(), n)
        self.win.redo_delete()                                         # Ctrl+Y
        self.assertEqual(len(s.solves), n - 1)
        self.assertNotIn(victim, s.solves)
        self.win.undo_delete()
        self.assertIs(s.solves[5], victim)
        # le statistiche sono quelle di un ricalcolo completo
        from cstimerpro.stats import SessionStats
        fresh = SessionStats()
        fresh.recompute(s.solves, False)
        np.testing.assert_array_equal(s.stats.series("ao12"), fresh.series("ao12"))

    def test_plus2_is_removed_by_the_same_button(self):
        s = self.normal
        i = len(s.solves) - 1
        self.win.show_detail(i)
        button = self.win.detail.btn_plus2
        button.click()
        self.assertEqual(s.solves[i].penalty, PEN_PLUS2)
        self.assertTrue(button.isChecked())
        button.click()
        self.assertEqual(s.solves[i].penalty, PEN_OK)
        self.assertFalse(button.isChecked())
        self.win.detail.btn_dnf.click()
        self.assertEqual(s.solves[i].penalty, PEN_DNF)
        self.win.detail.btn_dnf.click()
        self.assertEqual(s.solves[i].penalty, PEN_OK)

    # ------------------------------------------------------------------ ricerca
    def test_search_filters_only_the_list(self):
        left = self.win.left
        s = self.normal
        n = len(s.solves)
        s.solves[3].comment = "Cross perfetta"
        try:
            left.search.setText("<14")
            left._search_timer.stop()
            left._apply_search()
            expected = int((s.stats.vals < 14000).sum())
            self.assertEqual(left.model.rowCount(), expected)
            self.assertEqual(left.count_label.text(), f"{expected} di {n}")
            self.assertEqual(left.stats.item(0, 0).text() != "", True)
            left.search.setText("perfetta")
            left._apply_search()
            self.assertEqual(left.model.rowCount(), 1)
            self.assertEqual(left.model.solve_index(0), 3)
            self.assertEqual(left.model.row_of(4), -1)
            left.search.setText("parola che non c'è")
            left._apply_search()
            self.assertFalse(left.empty_hint.isHidden())
            self.assertEqual(left.empty_hint.text(), "Nessun tempo trovato")
        finally:
            s.solves[3].comment = ""
            left.search.clear()
            left._apply_search()
        self.assertEqual(left.model.rowCount(), n)

    # ------------------------------------------------------------------ tempi divisi
    def test_mode_bar_rebuilds_buttons_only_when_they_change(self):
        from PyQt6.QtGui import QIcon
        from PyQt6.QtWidgets import QPushButton
        from cstimerpro.ui.modes import ModeBar
        bar = ModeBar()
        bar.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        calls = []
        bar.show_mode(QIcon(), "uno", [("Fasi...", calls.append)])
        first = bar.findChildren(QPushButton)
        bar.show_mode(QIcon(), "due", [("Fasi...", calls.append)])        # a ogni solve: stessi pulsanti
        self.assertEqual(bar.findChildren(QPushButton), first)
        self.assertEqual(bar.text.text(), "due")
        bar.show_mode(QIcon(), "tre", [("Abbandona", calls.append)])
        self.assertTrue(first[0].isHidden())                                  # il vecchio sparisce subito
        self.app.processEvents()                                              # il nuovo si mostra in coda
        visible = [b for b in bar.findChildren(QPushButton) if not b.isHidden()]
        self.assertEqual([b.text() for b in visible], ["Abbandona"])
        bar.deleteLater()

    def test_training_mode(self):
        from cstimerpro.cases import CASES, case_channel
        from cstimerpro.ui.training import CasePickerDialog

        def pick(dlg):
            self.assertEqual(dlg.set_, "oll")                           # 3x3: si parte dall'OLL
            dlg.sets.set_value("pll")
            dlg._show_set("pll")
            dlg._tiles["pll_Ua"].setChecked(True)
            dlg._tiles["pll_H"].setChecked(True)
            self.assertEqual(dlg.count.text(), "2 casi scelti")
            return 1

        win = self.win
        with patch.object(CasePickerDialog, "exec", pick), patch.object(win, "celebrate") as celebrate:
            win.change_mode(MODE_TRAINING)
            s = self.store.current
            self.assertEqual((s.kind, s.training["set"], sorted(s.training["cases"])),
                             (KIND_TRAINING, "pll", ["pll_H", "pll_Ua"]))
            self.assertEqual(s.name, "Algorithm trainer PLL (3x3)")
            first = win.current_case()
            self.assertIn(first, ("pll_H", "pll_Ua"))
            self.assertEqual(win.current_channel(),
                             case_channel(first, self.settings["training_top"], self.settings["training_front"]))
            self.assertNotIn(CASES[first].name, win.mode_bar.text.text())   # il nome solo a timer fermo
            win.timer.started.emit()
            win.timer.finished.emit(4000, PEN_OK)
            self.assertEqual(s.solves[-1].case, first)
            self.assertIn(f"ultimo: <b>{CASES[first].name}</b>", win.mode_bar.text.text())
            win.left.case_table.toggle.click()                      # le righe si fanno a tabella aperta
            self.assertEqual(win.left.case_table.table.topLevelItemCount(), 21)
            win.left.case_table.toggle.click()
            # "tutti prima di ripetere": il secondo caso è l'altro
            self.assertEqual({first, win.current_case()}, {"pll_H", "pll_Ua"})
            celebrate.assert_not_called()                           # niente record nell'allenamento
        self.assertEqual(win.left.model.rank_tops, {})
        win.change_mode(MODE_NORMAL)
        self.assertEqual(self.win.left.model.rank_tops["single"].shape[1], 5)
        # si torna all'allenamento usato più di recente (PLL), senza richiedere i casi
        with patch.object(CasePickerDialog, "exec", side_effect=AssertionError("non serve")):
            win.change_mode(MODE_TRAINING)
        self.assertIs(self.store.current, s)

    def test_training_needs_a_trainable_event(self):
        """Dal Pyraminx (senza casi da allenare) l'Algorithm trainer apre quello del 3x3."""
        from cstimerpro.ui.training import CasePickerDialog
        before = {s.id for s in self.store.sessions}
        self.win.change_event("pyram")
        try:
            # la finestra dei casi (se serve) non si apre davvero
            with patch.object(CasePickerDialog, "exec", return_value=1):
                self.win.change_mode(MODE_TRAINING)
            self.assertEqual(self.store.current.kind, KIND_TRAINING)
            self.assertEqual(self.win.current_event().id, "333")
        finally:
            self.store.current_id = self.normal.id
            for s in list(self.store.sessions):
                if s.id not in before:
                    self.store.delete_session(s.id)
            self.win._load_session()

    def test_all_sessions_and_optional_event_filter(self):
        other = self.store.new_session("222", "Altro cubo")
        trainer = self.store.new_session("333", kind=KIND_TRAINING,
                                         training={"set": "oll", "cases": ["oll_27"]})
        try:
            self.win.switch_session(self.normal.id)
            combo = self.win.left.combo
            self.assertGreaterEqual(combo.findData(other.id), 0)
            self.assertGreaterEqual(combo.findData(trainer.id), 0)
            self.win.switch_session(other.id)
            self.assertEqual(self.win.event_combo.currentData(), "222")
            self.win.switch_session(trainer.id)
            self.assertEqual(self.win.current_mode(), MODE_TRAINING)
            self.assertEqual(self.win.event_combo.currentData(), "333")
            self.apply("sessions_filter_event", True)
            self.assertEqual(combo.findData(other.id), -1)
            self.assertGreaterEqual(combo.findData(self.normal.id), 0)
            self.apply("sessions_filter_event", False)
            self.assertGreaterEqual(combo.findData(other.id), 0)
            self.win.switch_session(self.normal.id)
            self.assertFalse(self.win.btn_training.isChecked())
        finally:
            self.apply("sessions_filter_event", False)
            self.store.delete_session(other.id)
            self.store.delete_session(trainer.id)
            self.store.current_id = self.normal.id
            self.win._load_session()

    def test_case_table_uses_equal_weights_and_excludes_dnf(self):
        from cstimerpro.model import Session
        from cstimerpro.ui.training import CaseTable
        s = Session("Trainer", "333", kind=KIND_TRAINING, training={"set": "pll"})
        s.solves = [Solve(1000, case="pll_H") for _ in range(9)]
        s.solves += [Solve(1000, PEN_PLUS2, case="pll_Ua"), Solve(1000, PEN_DNF, case="pll_Z")]
        s.ensure_stats(False)
        table = CaseTable()
        try:
            table.update_cases(s, False, ".")
            self.assertEqual(table.baseline, 2000)
            self.assertIn("2/21 casi", table.summary.text())
            self.assertIn("−50%", table.summary.text())
            self.assertIn("+50%", table.summary.text())
            self.assertTrue(table.table.isHidden())
            table.toggle.click()
            self.assertFalse(table.table.isHidden())
            self.assertEqual(table.table.topLevelItemCount(), 21)
            s.set_penalty(9, PEN_OK)
            table.update_cases(s, False, ".")
            self.assertEqual(table.baseline, 1000)
        finally:
            table.deleteLater()

    def test_training_scramble_orientation(self):
        """Bianco sopra e verde davanti (predefiniti): canale "case:<caso>@v2-white-green" e
        anteprima con quei colori; altri colori: canale a parte (stesse mosse, strato risolto
        sempre sotto), anteprima e testo della barra aggiornati subito."""
        from cstimerpro.ui.training import training_face_colors
        win = self.win
        trainer = self.store.new_session("333", kind=KIND_TRAINING, training={"set": "zbll", "cases": ["zbll_T1_3"]})
        try:
            self.store.current_id = trainer.id
            win._load_session()
            self.assertEqual((self.settings["training_top"], self.settings["training_front"]), ("white", "green"))
            self.assertEqual(win.current_channel(), "case:zbll_T1_3@v2-white-green")
            self.assertEqual(win.preview_colors(), training_face_colors(self.settings))
            self.assertIn("bianco sopra, verde davanti", win.mode_bar.text.text().lower())
            self.apply("training_top", "yellow")
            self.assertEqual(win.current_channel(), "case:zbll_T1_3@v2-yellow-green")
            self.assertEqual(win.preview_colors(), training_face_colors(self.settings))
            self.assertIn("giallo sopra", win.mode_bar.text.text().lower())
            win.left.case_table.toggle.click()
            self.assertEqual(win.left.case_table.table.topLevelItemCount(), 493)
            win.left.case_table.toggle.click()
        finally:
            self.apply("training_top", "white")
            self.store.delete_session(trainer.id)
            self.store.current_id = self.normal.id
            self.win._load_session()

    def test_case_picker_with_large_sets(self):
        """ZBLL: gruppi chiusi, disegni fatti solo all'apertura; caselle di gruppo e sottogruppo."""
        from cstimerpro.events import EVENTS
        from cstimerpro.ui.training import CasePickerDialog, training_face_colors
        dlg = CasePickerDialog(self.win, EVENTS["333"], "zbll", ["zbll_T1_1"], {},
                               training_face_colors(self.settings), "#111111")
        try:
            self.assertEqual(dlg._tiles, {})                                    # niente disegni finché è chiuso
            self.assertEqual(dlg.count.text(), "1 caso scelto")
            group_t = next(c for c, name, _ids in dlg._checks if name == "T")
            self.assertEqual(group_t.checkState(), Qt.CheckState.PartiallyChecked)
            self.assertEqual(group_t.text(), "T  (1/72)")
            group_t.click()                                                     # tutto il gruppo
            self.assertEqual(len(dlg.selection()), 72)
            arrow = dlg.scroll.widget().findChildren(QAbstractButton)[0]
            arrow.click()                                                       # apre T: 72 disegni
            self.assertEqual(len(dlg._tiles), 72)
            self.assertTrue(all(t.isChecked() for t in dlg._tiles.values()))
            sub = next(c for c, name, _ids in dlg._checks if name == "T2")
            sub.click()                                                         # toglie il sottogruppo T2
            self.assertEqual(len(dlg.selection()), 60)
            self.assertFalse(dlg._tiles["zbll_T2_5"].isChecked())
            dlg._tiles["zbll_T2_5"].setChecked(True)
            self.assertEqual(dlg.count.text(), "61 casi scelti")
            self.assertEqual(dlg.selection()[:2], ["zbll_T1_1", "zbll_T1_2"])  # nell'ordine del set
            dlg.sets.set_value("coll")
            dlg._show_set("coll")                                               # set piccolo: tutto aperto
            self.assertEqual(len(dlg._tiles), 42)
            self.assertEqual(dlg.selection(), [])
            dlg._show_set("zbll")
            self.assertEqual(len(dlg.selection()), 61)                          # la scelta di ogni set resta
        finally:
            dlg.deleteLater()

    def test_case_drawings(self):
        """Ogni tipo di disegno (vista dall'alto, EG con lo strato sotto, ZBLS con lo slot) si fa."""
        from PyQt6.QtGui import QColor
        from cstimerpro.ui.training import case_pixmap, training_face_colors
        colors = [QColor(c) for c in training_face_colors(self.settings)]
        for cid in ("oll_27", "pll_Ua", "coll_S_B", "zbll_T1_3", "zbls_3_2", "cll_S_B", "eg1_S_1", "eg2_PBL_Adj"):
            img = case_pixmap(cid, 84, colors, QColor("#111111")).toImage()
            self.assertEqual(img.pixelColor(img.width() // 2, img.height() // 2).alpha(), 255, cid)

    def test_competition_page_has_no_sessions_and_preserves_context(self):
        win = self.win
        ids = [s.id for s in self.store.sessions]
        n = len(self.normal.solves)
        win.btn_competition.click()
        self.assertEqual(win.current_mode(), MODE_COMP)
        self.assertIsNone(win.round)
        self.assertTrue(win.left.combo.isHidden())
        self.assertTrue(win.left.stats_panel.isHidden())
        self.assertTrue(win.chips.isHidden())
        self.assertTrue(win.right.isHidden())
        self.assertFalse(win.left.competition_panel.isHidden())
        win.change_event("222")
        self.assertEqual(win.current_event().id, "222")
        self.assertEqual([s.id for s in self.store.sessions], ids)
        self.assertIs(self.store.current, self.normal)
        win.manual_input.setText("12.34")
        win._manual_submit()
        win.add_solve(12340, PEN_OK, "R U")
        self.assertEqual(len(self.normal.solves), n)
        self.apply("chart_show", True)
        self.assertTrue(win.left.chart_panel.isHidden())
        win.leave_mode()
        self.assertEqual(win.current_event().id, "333")
        self.assertIs(self.store.current, self.normal)
        self.assertFalse(win.left.combo.isHidden())

    def test_non_wca_menu_and_white_cross_orientation(self):
        from PyQt6.QtWidgets import QMenu
        win = self.win
        def choose(menu, _pos):
            submenu = next(a.menu() for a in menu.actions() if a.text() == "Non WCA events")
            self.assertEqual(len(submenu.actions()), 4)
            return next(a for a in submenu.actions() if "LSLL" in a.text())
        before = set(s.id for s in self.store.sessions)
        try:
            with patch.object(QMenu, "exec", choose):
                win.event_combo.showPopup()
            self.assertEqual(win.current_event().id, "333lsls")
            self.assertEqual(win.current_channel(), "333lsls")
            colors = win.preview_colors()
            self.assertEqual(colors[3], self.settings.puzzle_color("cube_U"))
            self.assertEqual(colors[2], self.settings.puzzle_color("cube_F"))
            self.assertEqual(colors[4], self.settings.puzzle_color("cube_R"))
            self.assertIn("verde-rosso", win.mode_bar.text.text())
        finally:
            self.store.current_id = self.normal.id
            for s in list(self.store.sessions):
                if s.id not in before:
                    self.store.delete_session(s.id)
            win._load_session()

    # ------------------------------------------------------------------ gara e sfida
    def run_round(self, times, penalties=None):
        """Tentativi confermati come il giudice (con la penalità data)."""
        from cstimerpro.ui.competition import AttemptDialog, RoundResultDialog
        penalties = penalties or {}
        shown = []

        def confirm(dlg):
            if dlg.attempt_index in penalties:
                dlg._set_penalty(penalties[dlg.attempt_index])
            dlg.accept()
            return 1

        def result(dlg):
            shown.append(dlg)
            return 1

        with patch.object(AttemptDialog, "exec", confirm), patch.object(RoundResultDialog, "exec", result):
            for k, t in enumerate(times):
                if self.win.round is None:
                    break
                AttemptDialog.attempt_index = k
                self.win._on_timer_finished(t, PEN_OK)
                self.app.processEvents()
        return shown

    def setup_values(self, limit="10:00", cutoff="", target=""):
        from cstimerpro.ui.competition import CompetitionSetupDialog

        def fill(dlg):
            dlg.cutoff.setText(cutoff)
            dlg.limit.setText(limit)
            dlg.target.setText(target)
            dlg._accept()
            return dlg.result()

        return patch.object(CompetitionSetupDialog, "exec", fill)

    def test_competition_round(self):
        win = self.win
        n_before = len(self.normal.solves)
        with self.setup_values(target="13.00"):
            win.start_competition()
        rnd = win.round
        self.assertIsNotNone(rnd)
        self.assertEqual(win.current_mode(), MODE_COMP)
        self.assertTrue(win.timer.inspection)                         # ispezione obbligatoria
        self.assertFalse(win.event_combo.isEnabled())
        self.assertEqual(win.current_scramble(), "R U R' U' 0")
        results = self.run_round([12000, 13000, 11000, 14000], {1: PEN_PLUS2})
        self.assertEqual(results, [])
        self.assertEqual(win.current_scramble(), "R U R' U' 4")
        text = win.mode_bar.text.text()
        self.assertIn("BPA", text)
        self.assertIn("per l'obiettivo 13.00", text)
        results = self.run_round([12500])
        self.assertIsNone(win.round)
        self.assertEqual(len(results), 1)
        rnd = win.comp_store.rounds[-1]
        self.assertEqual([a.value for a in rnd.attempts], [12000, 15000, 11000, 14000, 12500])
        self.assertIn("media 12.83", results[0].line)
        self.assertEqual(len(self.normal.solves), n_before)           # le gare non entrano nelle sessioni
        self.assertEqual(win.current_mode(), MODE_COMP)
        self.assertTrue(win.event_combo.isEnabled())

    def test_competition_cutoff_and_time_limit(self):
        with self.setup_values(cutoff="12.00", limit="20.00"):
            self.win.start_competition()
        shown = self.run_round([25000, 13000, 1000])
        self.assertIsNone(self.win.round)                             # fermato dal cutoff dopo 2
        rnd = self.win.comp_store.rounds[-1]
        self.assertEqual(len(rnd.attempts), 2)
        self.assertTrue(rnd.attempts[0].over_limit)
        self.assertIn("migliore 13.00", shown[0].line)

    def test_extra_scramble_and_abandon(self):
        from cstimerpro.ui.competition import AttemptDialog
        from cstimerpro.ui.timer_controller import IDLE, RUNNING
        win = self.win
        with self.setup_values():
            win.start_competition()

        def labels():
            self.app.processEvents()                                  # i pulsanti nuovi si mostrano in coda
            return [b.text() for b in win.mode_bar.buttons.findChildren(QPushButton) if not b.isHidden()]
        # il pulsante c'è prima di partire, non nella conferma del tempo
        self.assertEqual(labels(), ["Scramble sbagliato (riserva 2)", "Abbandona turno"])
        with patch.object(win, "_confirm", return_value=False):
            self.assertFalse(win.use_extra_scramble())              # annullato: lo scramble resta
        self.assertEqual(win.current_scramble(), "R U R' U' 0")
        win.timer.state = RUNNING                                    # durante la solve non si cambia
        with patch.object(win, "_confirm", side_effect=AssertionError("nessuna finestra in corsa")):
            self.assertFalse(win.use_extra_scramble())
        win.timer.state = IDLE
        with patch.object(win, "_confirm", return_value=True):
            self.assertTrue(win.use_extra_scramble())
        self.app.processEvents()
        self.assertEqual(win.round.current_label(), "E1")
        self.assertEqual(win.current_scramble(), "R U R' U' 5")
        self.assertEqual(win.round.attempts, [])                     # nessun tentativo consumato
        self.assertEqual(labels(), ["Scramble sbagliato (riserva 1)", "Abbandona turno"])
        dialogs = []
        with patch.object(AttemptDialog, "exec", lambda dlg: dialogs.append(dlg) or 1):
            win._on_timer_finished(10000, PEN_OK)
            self.app.processEvents()
        self.assertFalse(hasattr(dialogs[0], "redo"))
        self.assertFalse(any("sbagliato" in b.text().lower() for b in dialogs[0].findChildren(QPushButton)))
        self.assertEqual(win.round.attempts[0].extra, "E1")
        self.assertEqual(win.current_scramble(), "R U R' U' 1")       # poi si torna agli scramble normali
        with patch.object(win, "_confirm", return_value=True):
            self.assertTrue(win.use_extra_scramble())
        self.app.processEvents()
        self.assertEqual(win.round.current_label(), "E2")
        self.assertEqual(labels(), ["Abbandona turno"])              # riserve finite: niente pulsante
        self.assertFalse(win.use_extra_scramble())
        n = len(self.win.comp_store.rounds)
        with patch.object(self.win, "_confirm", return_value=True):
            self.assertTrue(self.win.abandon_round())
        self.assertIsNone(self.win.round)
        self.assertEqual(len(self.win.comp_store.rounds), n)          # abbandonata: niente storico

    def test_dnf_without_a_time(self):
        """Pulsante DNF accanto allo scramble: con lo Stackmat, se il timer non parte, non c'è
        un tempo a cui dare il DNF. Registra un DNF senza tempo sullo scramble corrente."""
        from cstimerpro.timefmt import PEN_DNF
        from cstimerpro.ui.competition import AttemptDialog
        from cstimerpro.ui.timer_controller import IDLE, RUNNING
        win, s = self.win, self.normal
        n = len(s.solves)
        scramble = win.current_scramble()
        self.assertTrue(win.btn_dnf.isEnabled())
        win.timer.state = RUNNING                                    # durante la solve non fa niente
        self.assertFalse(win.add_dnf())
        win.timer.state = IDLE
        self.assertEqual(len(s.solves), n)
        try:
            win.btn_dnf.click()
            self.assertEqual(len(s.solves), n + 1)
            solve = s.solves[-1]
            self.assertEqual((solve.raw, solve.penalty, solve.scramble), (0, PEN_DNF, scramble))
            self.assertEqual(win.detail.time_label.text(), "DNF")
            self.assertEqual(win.detail.raw_label.text(), "DNF senza tempo")
            # togliere il DNF lascerebbe uno 0.00: resta DNF, e non diventa un record
            for pen in (PEN_OK, PEN_PLUS2):
                win.set_penalty(len(s.solves) - 1, pen)
                self.assertEqual(s.solves[-1].penalty, PEN_DNF)
            self.assertTrue(win.detail.btn_dnf.isChecked())
            self.assertNotIn(len(s.solves) - 1, win.left.model.pb_single)
        finally:
            while len(s.solves) > n:
                win.delete_solve(len(s.solves) - 1)
        # in gara: è il tentativo, da confermare, e resta DNF
        with self.setup_values():
            win.start_competition()
        dialogs = []
        with patch.object(AttemptDialog, "exec", lambda dlg: dialogs.append(dlg) or 1):
            self.assertTrue(win.add_dnf())
            self.app.processEvents()
        self.assertEqual([b.isEnabled() for b in dialogs[0].group.buttons()], [False, False, True])
        self.assertEqual(win.round.attempts[0].penalty, PEN_DNF)
        self.assertEqual(len(s.solves), n)

    def test_manual_inspection_in_competition(self):
        from cstimerpro.ui.timer_controller import IDLE, INSPECT
        self.apply("input_method", "manual")
        try:
            with self.setup_values():
                self.win.start_competition()
            timer = self.win.timer
            self.assertTrue(timer.key_press(Qt.Key.Key_Space, True))      # SPAZIO: parte l'ispezione
            self.assertEqual(timer.state, INSPECT)
            timer.t_insp -= 16                                             # oltre i 15 secondi
            self.assertTrue(timer.key_press(Qt.Key.Key_Space, True))      # SPAZIO: parte la solve
            self.assertEqual(timer.state, IDLE)
            self.assertEqual(self.win._manual_insp, PEN_PLUS2)
            self.win.manual_input.setText("12.34")
            from cstimerpro.ui.competition import AttemptDialog
            seen = []
            with patch.object(AttemptDialog, "exec", lambda dlg: seen.append(dlg.attempt) or dlg.accept() or 1):
                self.win._manual_submit()
                self.app.processEvents()
            self.assertEqual((seen[0].raw, seen[0].penalty), (12340, PEN_PLUS2))
        finally:
            self.apply("input_method", "space")

    def test_manual_inspection_outside_competition(self):
        from cstimerpro.ui.timer_controller import INSPECT
        self.apply("input_method", "manual")
        self.apply("inspection", True)
        s = self.normal
        n = len(s.solves)
        try:
            timer = self.win.timer
            self.assertTrue(timer.key_press(Qt.Key.Key_Space, True))
            self.assertEqual(timer.state, INSPECT)
            self.assertEqual(self.win.stage.mode, "display")              # il conto alla rovescia
            timer.t_insp -= 16
            timer.key_press(Qt.Key.Key_Space, True)
            self.assertEqual(self.win.stage.mode, "manual")
            self.win.manual_input.setText("10.00")
            self.win._manual_submit()
            self.assertEqual((s.solves[-1].raw, s.solves[-1].penalty), (10000, PEN_PLUS2))
            self.assertIsNone(self.win._manual_insp)
            self.win.manual_input.setText("11.00")                         # senza ispezione: nessuna penalità
            self.win._manual_submit()
            self.assertEqual(s.solves[-1].penalty, PEN_OK)
        finally:
            del s.solves[n:]
            self.win._load_session()
            self.apply("inspection", False)
            self.apply("input_method", "space")

    def test_scorecard_export(self):
        from cstimerpro import competition as K
        from cstimerpro.ui.competition import HistoryDialog, export_scorecard
        rnd = K.Round("x", time.time(), "333", "ao5", "Gara di casa", "Finale", "Anna", 0, 600_000,
                      [K.Attempt(v, 0, "R U R' U'", 0.0) for v in (11000, 12000, 13000, 14000, 15000)])
        with tempfile.TemporaryDirectory() as temp:
            for ext in ("pdf", "png"):
                path = os.path.join(temp, f"risultato.{ext}")
                export_scorecard(rnd, path)
                self.assertGreater(os.path.getsize(path), 1000)
        store = K.CompetitionStore(os.path.join(self.temp.name, "storico.json"))
        store.add_round(rnd)
        dlg = HistoryDialog(None, store, ".")
        self.assertEqual(dlg.table.item(0, 5).text(), "13.00")
        dlg.deleteLater()

    # ------------------------------------------------------------------ eventi nuovi e anteprima
    def test_new_events(self):
        win = self.win
        try:
            for event in ("444", "minx", "sq1", "clock"):
                win.change_event(event)
                self.assertEqual(self.store.current.event, event)
                self.assertEqual(win.preview.kind, {"444": "cube4", "minx": "megaminx"}.get(event, event))
                win.timer.started.emit()
                win.timer.finished.emit(60000, PEN_OK)
                self.assertEqual(len(self.store.current.solves), 1)
                self.assertEqual(self.store.current.name.split(" (")[1], {
                    "444": "4x4)", "minx": "Megaminx)", "sq1": "Square-1)", "clock": "Clock)"}[event])
        finally:
            win.change_event("333")

    def test_preview_of_every_puzzle(self):
        from cstimerpro.ui.puzzle_view import PuzzleView
        samples = {"cube4": "Rw U2 3Fw' L", "megaminx": "R++ D-- U\nR-- D++ U'", "sq1": "(1,0) / (-3,3) / (3,0) /",
                   "clock": "UR1+ DR2- DL3+ UL4- U5+ R6+ D0+ L1- ALL2+ y2 U3+ R4- D5+ L6+ ALL1-",
                   "cube3": "R U", "cube2": "R U", "pyraminx": "U l", "skewb": "R U"}
        for kind, scramble in samples.items():
            view = PuzzleView()
            view.resize(220, 180)
            view.set_puzzle(kind)
            view.set_colors(self.settings.puzzle_face_colors(kind), self.settings.puzzle_color("puzzle_body"))
            view.set_scramble(scramble)
            for mode in ("2d", "3d"):
                view.set_mode(mode)
                img = view.grab().toImage()
                colors = {img.pixel(x, y) for x in range(0, 220, 7) for y in range(0, 180, 7)}
                self.assertGreater(len(colors), 4, (kind, mode))
            if kind in ("cube4", "megaminx", "sq1"):
                view.set_mode("3d")
                view.set_layer_turn({"cube4": "Rw", "megaminx": "R++", "sq1": "/"}[kind], 0.5)
                view.grab()
            view.deleteLater()

    def test_replay_stays_on_the_solved_puzzle(self):
        from cstimerpro.puzzles.notation import parse
        from cstimerpro.ui.replay import ReplayWindow
        alg = parse("U R // primo\nU' R'", "cube3")
        w = ReplayWindow(None, "cube3", "R' U' R U", alg, 4.0, self.settings.puzzle_face_colors("cube3"),
                         "#111111", "#888888", "prova")
        w._forward()
        self.assertEqual(w.index, 1)
        w._back()
        w.speed.setValue(15)
        w._toggle()
        wait_until(self.app, lambda: not w.playing, 5)
        self.assertEqual(w.index, 4)                                  # alla fine resta risolto
        self.assertIn("mossa 4 di 4", w.moves_label.text())
        w._toggle()                                                    # da capo
        self.assertEqual(w.index, 0)
        self.assertTrue(w.playing)
        w._toggle()
        self.assertFalse(w.playing)
        w.deleteLater()

    def test_reconstruction_in_the_detail(self):
        s = self.normal
        i = len(s.solves) - 1
        solve = s.solves[i]
        old = (solve.scramble, solve.recon)
        solve.scramble = "R U"
        try:
            self.win.show_detail(i)
            self.win.detail.recon_box.setPlainText("U' // cross\nR'")
            info = self.win.detail.recon_info.text()
            self.assertIn("<b>2</b> mosse (STM)", info)
            self.assertIn("cross: 1", info)
            self.assertTrue(self.win.detail.btn_replay.isEnabled())
            self.assertEqual(solve.recon, "U' // cross\nR'")
            self.win.detail.recon_box.setPlainText("U")
            self.assertIn("non risolve lo scramble", self.win.detail.recon_info.text())
            self.win.detail.recon_box.setPlainText("U Q")
            self.assertFalse(self.win.detail.btn_replay.isEnabled())
        finally:
            solve.scramble, solve.recon = old
            self.win._refresh_detail()

    # ------------------------------------------------------------------ obiettivi e profilo
    def test_measurable_goal_dialog_and_card(self):
        from cstimerpro.ui.personal import PersonalDialog
        data = self.win.personal.data
        saved = list(data["goals"])
        dlg = PersonalDialog(self.win, 1)
        try:
            dlg.kind.setCurrentIndex(dlg.kind.findData("record"))
            self.assertFalse(dlg.metric.isHidden())
            self.assertTrue(dlg.text.isHidden())
            dlg.metric.setCurrentIndex(dlg.metric.findData("ao5"))
            dlg.target.setText("9")
            dlg.period.setCurrentIndex(dlg.period.findData("week"))
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            goal = data["goals"][-1]
            self.assertEqual((goal["kind"], goal["metric"], goal["target"], goal["period"]),
                             ("record", "ao5", 9000.0, "week"))
            self.assertEqual(goal["text"], "ao5 sotto 9.00 (questa settimana)")
            best_ao5 = self.normal.stats.best("ao5")[0]
            self.assertEqual(goal["start"], best_ao5)
            self.assertIn("ancora nessuno", dlg.clock_label.text())
            card = self.win.dashboard
            card.goal_select.setCurrentIndex(card.goal_select.findData(goal["id"]))
            self.assertFalse(card.goal_bar.isHidden())
            self.assertEqual(card.goal_bar.value(), 0)
            dlg.kind.setCurrentIndex(dlg.kind.findData("count"))
            dlg.metric.setCurrentIndex(dlg.metric.findData("single"))     # il menu vale anche per "più volte"
            dlg.count.setValue(3)
            dlg.target.setText("")
            dlg.period.setCurrentIndex(dlg.period.findData("duration"))
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            self.assertEqual(data["goals"][-1]["text"], "3 solve")
            with patch("cstimerpro.ui.personal.message") as warning:
                dlg.kind.setCurrentIndex(dlg.kind.findData("record"))
                dlg.target.setText("abc")
                dlg.add_goal()
            warning.assert_called_once()
        finally:
            data["goals"][:] = saved
            dlg.deleteLater()
            self.win.dashboard.refresh()

    def test_tracked_goal_kinds_and_archive(self):
        from cstimerpro.progress import new_measurable_goal
        from cstimerpro.ui.personal import PersonalDialog, goal_bar_color
        data = self.win.personal.data
        saved = list(data["goals"])
        dlg = PersonalDialog(self.win, 1)
        try:
            dlg.kind.setCurrentIndex(dlg.kind.findData("count"))
            dlg.metric.setCurrentIndex(dlg.metric.findData("custom"))
            self.assertFalse(dlg.custom_n.isHidden())
            dlg.custom_n.setValue(7)
            dlg.count.setValue(4)
            dlg.target.setText("20")
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            self.assertEqual(data["goals"][-1]["text"], "4 ao7 sotto 20.00")
            dlg.kind.setCurrentIndex(dlg.kind.findData("daily"))
            self.assertTrue(dlg.metric.isHidden())
            self.assertFalse(dlg.daily.isHidden())
            dlg.count.setValue(30)
            dlg.target.setText("")
            dlg.days.setValue(5)
            dlg.consecutive.setChecked(True)
            dlg.period.setCurrentIndex(dlg.period.findData("duration"))
            dlg.unit.setCurrentIndex(dlg.unit.findData(86400))
            dlg.duration.setValue(10)
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            daily = data["goals"][-1]
            self.assertEqual((daily["kind"], daily["days"], daily["consecutive"]), ("daily", 5, True))
            self.assertEqual(daily["text"], "30 solve al giorno per 5 giorni di fila")
            dlg.kind.setCurrentIndex(dlg.kind.findData("streak"))
            dlg.count.setValue(5)
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            self.assertEqual(data["goals"][-1]["text"], "5 solve di fila senza DNF")
            # scelto dalla lista, il modulo torna a mostrarne i valori
            dlg.list.setCurrentRow(dlg.list.count() - 2)
            self.assertEqual((dlg.kind.currentData(), dlg.days.value()), ("daily", 5))
            # i completati passano nell'archivio, con il tempo impiegato; quelli non raggiunti
            # restano al loro posto, con la scritta e la × che li manda in archivio
            now = time.time()
            done = new_measurable_goal("count", None, None, now - 400, "duration", 1000, count=1)
            done.update(done=True, completed=now - 150)
            old = new_measurable_goal("count", None, None, now - 400, "duration", 100, count=99)
            closed = new_measurable_goal("count", None, None, now - 400, "duration", 100, count=98)
            closed["archived"] = True                                 # già chiuso con la ×
            data["goals"] += [done, old, closed]
            dlg.reload()
            ids = lambda lst: [lst.item(i).data(Qt.ItemDataRole.UserRole) for i in range(lst.count())]
            self.assertNotIn(done["id"], ids(dlg.list))
            self.assertIn(old["id"], ids(dlg.list))
            self.assertEqual(set(ids(dlg.archive)), {done["id"], closed["id"]})
            self.assertEqual(dlg.tabs.tabText(2), "Archivio (2)")
            row = dlg.archive.itemWidget(dlg.archive.item(ids(dlg.archive).index(done["id"])))
            self.assertIn("in 4 min", row.detail.text())
            self.assertIn(f"avanzato il {format_pct(75)} del tempo", row.detail.text())
            missed = dlg.list.itemWidget(dlg.list.item(ids(dlg.list).index(old["id"])))
            self.assertEqual(missed.right.text(), "Obiettivo non raggiunto")
            self.assertIsNotNone(missed.close_btn)
            active = dlg.list.itemWidget(dlg.list.item(0))
            self.assertIsNone(active.close_btn)                       # la × solo su quelli non raggiunti
            dlg.tick()                                                # il secondo che passa non la cancella
            self.assertEqual(missed.right.text(), "Obiettivo non raggiunto")
            self.assertNotEqual(active.right.text(), "Obiettivo non raggiunto")
            # anche nel riquadro "Il tuo spazio": resta lì, con la scritta e la ×
            dash = self.win.dashboard
            dash.refresh()
            combo = dash.goal_select
            self.assertEqual(combo.findData(closed["id"]), -1)
            combo.setCurrentIndex(combo.findData(old["id"]))
            self.assertEqual(dash.remaining.text(), "Obiettivo non raggiunto")
            self.assertFalse(dash.goal_dismiss.isHidden())
            combo.setCurrentIndex(0)
            self.assertTrue(dash.goal_dismiss.isHidden())             # su uno in corso non c'è
            combo.setCurrentIndex(combo.findData(old["id"]))
            with patch.object(self.win.personal, "save") as save:
                dash.goal_dismiss.click()
            save.assert_called_once()
            self.assertTrue(old["archived"])
            self.assertEqual(combo.findData(old["id"]), -1)
            self.assertIn(old, data["goals"])                         # non eliminato: è nell'archivio
            # la × della lista fa lo stesso
            old.pop("archived")
            dlg.reload()
            missed = dlg.list.itemWidget(dlg.list.item(ids(dlg.list).index(old["id"])))
            with patch.object(self.win.personal, "save"):
                missed.close_btn.click()
            self.assertNotIn(old["id"], ids(dlg.list))
            self.assertEqual(set(ids(dlg.archive)), {done["id"], closed["id"], old["id"]})
            row = dlg.archive.itemWidget(dlg.archive.item(ids(dlg.archive).index(old["id"])))
            self.assertIn("Scaduto il", row.detail.text())
            dlg.archive.setCurrentRow(ids(dlg.archive).index(old["id"]))
            with patch.object(self.win.personal, "save"):
                dlg.retry_goal()
            self.assertIn(old["id"], ids(dlg.list))
            self.assertNotIn("archived", old)                         # di nuovo in corso
            self.assertAlmostEqual(old["deadline"] - old["created"], 100, places=3)
            # la barra si scalda verso il verde avvicinandosi al traguardo
            s = self.win.settings
            self.assertEqual(goal_bar_color(0, s), QColor(s.color("accent")).name())
            self.assertEqual(goal_bar_color(1, s), QColor(s.color("timer_ready")).name())
        finally:
            data["goals"][:] = saved
            dlg.deleteLater()
            self.win.dashboard.refresh()

    def test_pb_and_success_goals_from_the_dialog(self):
        from cstimerpro.ui.personal import PersonalDialog
        data = self.win.personal.data
        saved = list(data["goals"])
        dlg = PersonalDialog(self.win, 1)
        try:
            dlg.kind.setCurrentIndex(dlg.kind.findData("pb"))
            self.assertTrue(dlg.target.isHidden())                        # il tempo da battere è il PB
            self.assertTrue(dlg.count.isHidden())
            dlg.metric.setCurrentIndex(dlg.metric.findData("ao12"))
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            goal = data["goals"][-1]
            pb = self.normal.stats.best("ao12")[0]
            self.assertEqual((goal["kind"], goal["target"]), ("pb", pb))
            self.assertGreater(goal["start"], pb)                          # la barra parte dal valore tipico
            dlg.kind.setCurrentIndex(dlg.kind.findData("success"))
            self.assertFalse(dlg.pct.isHidden())
            dlg.count.setValue(10)
            dlg.pct.setValue(70)
            dlg.target.setText("")
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            self.assertEqual(data["goals"][-1]["text"], "70% di solve riuscite su 10 tentativi")
            self.assertIn("0 / 10 tentativi fatti", dlg.clock_label.text())
            dlg.kind.setCurrentIndex(dlg.kind.findData("daymean"))
            self.assertFalse(dlg.daily.isHidden())
            with patch("cstimerpro.ui.personal.message") as warning:
                dlg.add_goal()                                             # senza tempo: non si può
            warning.assert_called_once()
        finally:
            data["goals"][:] = saved
            dlg.deleteLater()
            self.win.dashboard.refresh()

    def test_reconstruction_marks_the_solve_in_the_list(self):
        s = self.normal
        i = len(s.solves) - 1
        solve = s.solves[i]
        old = (solve.comment, solve.recon)
        solve.comment = solve.recon = ""
        model = self.win.left.model
        try:
            self.win.show_detail(i)
            index = model.index(model.row_of(i), 1)
            self.assertFalse(model.data(index).endswith(" *"))
            self.win.detail.recon_box.setPlainText("R U R' U'")
            self.assertTrue(model.data(index).endswith(" *"))
            self.assertEqual(model.data(index, Qt.ItemDataRole.ToolTipRole), "Con ricostruzione")
            self.win.detail.recon_box.setPlainText("")
            self.assertFalse(model.data(index).endswith(" *"))
        finally:
            solve.comment, solve.recon = old
            self.win._refresh_detail()

    def test_record_age_counts_calendar_days(self):
        from cstimerpro.ui.profile_pages import ago_text
        today = date(2026, 11, 10)
        at = lambda *a: datetime(*a).timestamp()
        self.assertEqual(ago_text(at(2026, 11, 10, 0, 5), today), "oggi")
        self.assertEqual(ago_text(at(2026, 11, 9, 23, 50), today), "ieri")      # meno di 24 ore fa, ma ieri
        self.assertEqual(ago_text(at(2026, 11, 9, 0, 1), today), "ieri")
        self.assertEqual(ago_text(at(2026, 11, 7, 12), today), "3 giorni fa")
        self.assertEqual(ago_text(at(2026, 11, 11, 12), today), "oggi")         # orologio spostato: mai negativo

    def test_summary_page_shows_what_the_data_say(self):
        from cstimerpro.ui.profile import ProfileWindow
        win = ProfileWindow(self.win, "summary")
        try:
            wait_until(self.app, lambda: "summary" in win.pages and win.pages["summary"].insights.text() != "")
            page = win.pages["summary"]
            self.assertIn("COSA DICONO I TUOI DATI", page.insights_head.text())
            # 80 solve di prova, senza abitudini evidenti: nessuna abitudine inventata. Le frasi
            # sui progressi sono fatti del periodo (quota di sub-X, mese migliore) e con queste
            # solve, messe a partire da 30 giorni fa, in certi giorni del mese compaiono davvero:
            # il test non deve dipendere dalla data
            text = page.insights.text()
            self.assertNotIn("QUANDO VAI MEGLIO", text)
            self.assertNotIn("FATICA E RISCALDAMENTO", text)
            if "PROGRESSI E PREVISIONI" not in text:
                self.assertIn("Servono più solve", text)
            # senza nessuna frase: l'avviso, non un riquadro vuoto
            page._render_insights([])
            self.assertIn("Servono più solve", page.insights.text())
        finally:
            win.deleteLater()
            self.app.processEvents()

    # ------------------------------------------------------------------ impostazioni
    def test_settings_pages_for_the_new_options(self):
        from cstimerpro.ui.settings_dialog import SettingsDialog
        dlg = SettingsDialog(self.win)
        try:
            for word, page in (("classifica dei pb", "notify"), ("percentuali", "format"),
                               ("prossimo caso", "modes"), ("storico delle gare", "modes")):
                dlg.search.setText(word)
                self.assertIn(page, dlg.nav.visible_keys(), word)
            dlg.search.clear()
            dlg.show_page("modes")
            dlg.show_page("preview")
            dlg.show_page("keys")
            dlg.show_page("format")
            texts = " ".join(w.text() for w in dlg.findChildren(QAbstractButton))
            self.assertNotIn("Chiedi conferma", texts)
        finally:
            dlg.deleteLater()


if __name__ == "__main__":
    unittest.main()
