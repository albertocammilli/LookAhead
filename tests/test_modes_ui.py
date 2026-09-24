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
from PyQt6.QtGui import QKeyEvent  # noqa: E402
from PyQt6.QtWidgets import QAbstractButton, QApplication, QPlainTextEdit  # noqa: E402

from cstimerpro.model import KIND_NORMAL, KIND_PHASES, KIND_TRAINING, Solve  # noqa: E402
from cstimerpro.settings import Settings  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_pct  # noqa: E402
from cstimerpro.ui.modes import MODE_CHALLENGE, MODE_COMP, MODE_NORMAL, MODE_PHASES, MODE_TRAINING  # noqa: E402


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
        if self.store.current is not self.normal:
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
    def test_phases_mode(self):
        win = self.win
        with patch.object(win, "celebrate") as celebrate:
            win.change_mode(MODE_PHASES)
            s = self.store.current
            self.assertEqual((s.kind, s.phases), (KIND_PHASES, ["Cross", "F2L", "OLL", "PLL"]))
            self.assertEqual(win.mode_combo.currentData(), MODE_PHASES)
            self.assertFalse(win.mode_bar.isHidden())
            self.assertIn("Cross → F2L → OLL → PLL", win.mode_bar.text.text())
            self.assertEqual(win.timer.phases, 4)
            # inserimento manuale: la durata di ogni fase
            self.apply("input_method", "manual")
            try:
                self.assertEqual(win.manual_input.placeholderText(), "Cross F2L OLL PLL")
                self.assertEqual(win.stage.manual_chars, 19)                  # "1.82 5.20 2.10 3.05"
                win.manual_input.setText("1.82 5.20 2.10")
                win._manual_submit()
                self.assertEqual(len(s.solves), 0)                     # tre fasi su quattro: non valido
                win.manual_input.setText("2.00 8.00 5.00 5.00")
                win._manual_submit()
                self.assertEqual((s.solves[-1].raw, s.solves[-1].splits), (20000, [2000, 8000, 5000, 5000]))
                celebrate.assert_not_called()
                win.manual_input.setText("182 720 500 500")                 # interi: centesimi
                win._manual_submit()
                # record solo dentro la sessione: 19.02 non è un PB dell'evento, ma della sessione sì
                celebrate.assert_called_once()
                self.assertEqual(celebrate.call_args.args[0], "Nuovo PB singolo della sessione!")
            finally:
                self.apply("input_method", "space")
            # con la barra: una pressione per fase, l'ultima ferma il timer
            self.solve_with_timer(presses=4)
            solve = s.solves[-1]
            self.assertEqual(len(solve.splits), 4)
            self.assertEqual(sum(solve.splits), solve.raw)
            self.assertFalse(win.left.phase_panel.isHidden())
            self.assertEqual(win.left.phase_table.rowCount(), 4)
            self.assertFalse(win.detail.phase_bar.isHidden())
        self.assertEqual(self.normal.stats.count(), 80)             # la sessione normale non cambia
        win.change_mode(MODE_NORMAL)
        self.assertEqual(win.manual_input.placeholderText(), "tempo")
        self.assertEqual(win.stage.manual_chars, 7)
        win.change_mode(MODE_PHASES)                                 # si riapre la stessa sessione a fasi
        self.assertIs(self.store.current, s)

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

    def test_phases_dialog(self):
        from cstimerpro.ui.phases import PhasesDialog
        dlg = PhasesDialog(self.win, "333", ["Cross", "F2L", "OLL", "PLL"], locked_count=True)
        self.assertEqual(dlg.preset.currentData(), ["Cross", "F2L", "OLL", "PLL"])
        dlg.preset.setCurrentIndex(1)                                # Cross · F2L · LSLL
        self.assertEqual(dlg.names(), ["Cross", "F2L", "LSLL"])
        dlg._accept()
        self.assertIn("4 fasi", dlg.error.text())                    # con solve il numero non cambia
        dlg.preset.setCurrentIndex(dlg.preset.count() - 1)           # nomi liberi
        dlg.custom.setText("Croce, Coppie, Orientamento, Permutazione")
        dlg._accept()
        self.assertEqual(dlg.result(), 1)
        dlg.deleteLater()

    # ------------------------------------------------------------------ allenamento casi
    def test_training_mode(self):
        from cstimerpro.cases import CASES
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
            self.assertEqual(s.name, "Allenamento PLL (3x3)")
            first = win.current_case()
            self.assertIn(first, ("pll_H", "pll_Ua"))
            self.assertEqual(win.current_channel(), f"case:{first}")
            self.assertNotIn(CASES[first].name, win.mode_bar.text.text())   # il nome solo a timer fermo
            win.timer.started.emit()
            win.timer.finished.emit(4000, PEN_OK, None)
            self.assertEqual(s.solves[-1].case, first)
            self.assertIn(f"ultimo: <b>{CASES[first].name}</b>", win.mode_bar.text.text())
            self.assertEqual(win.left.case_table.rowCount(), 1)
            # "tutti prima di ripetere": il secondo caso è l'altro
            self.assertEqual({first, win.current_case()}, {"pll_H", "pll_Ua"})
            celebrate.assert_not_called()                           # niente record nell'allenamento
        self.assertEqual(win.left.model.rank_tops, {})
        win.change_mode(MODE_NORMAL)
        self.assertEqual(self.win.left.model.rank_tops["single"].size, 5)
        # si torna all'allenamento usato più di recente (PLL), senza richiedere i casi
        with patch.object(CasePickerDialog, "exec", side_effect=AssertionError("non serve")):
            win.change_mode(MODE_TRAINING)
        self.assertIs(self.store.current, s)

    def test_training_needs_a_trainable_event(self):
        self.win.change_event("pyram")
        try:
            with patch.object(self.win, "show_toast") as toast:
                self.win.change_mode(MODE_TRAINING)
            self.assertIn("allenamento", toast.call_args.args[0].lower())
            self.assertEqual(self.store.current.kind, KIND_NORMAL)
        finally:
            self.win.change_event("333")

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
                self.win._on_timer_finished(t, PEN_OK, None)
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
            win.change_mode(MODE_COMP)
        rnd = win.round
        self.assertIsNotNone(rnd)
        self.assertEqual(win.mode_combo.currentData(), MODE_COMP)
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
        self.assertEqual(win.current_mode(), MODE_NORMAL)
        self.assertTrue(win.event_combo.isEnabled())

    def test_competition_cutoff_and_time_limit(self):
        with self.setup_values(cutoff="12.00", limit="20.00"):
            self.win.change_mode(MODE_COMP)
        shown = self.run_round([25000, 13000, 1000])
        self.assertIsNone(self.win.round)                             # fermato dal cutoff dopo 2
        rnd = self.win.comp_store.rounds[-1]
        self.assertEqual(len(rnd.attempts), 2)
        self.assertTrue(rnd.attempts[0].over_limit)
        self.assertIn("migliore 13.00", shown[0].line)

    def test_extra_scramble_and_abandon(self):
        from cstimerpro.ui.competition import AttemptDialog
        with self.setup_values():
            self.win.change_mode(MODE_COMP)
        with patch.object(AttemptDialog, "exec", lambda dlg: dlg._redo() or 1):
            self.win._on_timer_finished(9000, PEN_OK, None)
            self.app.processEvents()
        self.assertEqual(self.win.round.current_label(), "E1")
        self.assertEqual(self.win.current_scramble(), "R U R' U' 5")
        self.run_round([10000])
        self.assertEqual(self.win.round.attempts[0].extra, "E1")
        n = len(self.win.comp_store.rounds)
        with patch.object(self.win, "_confirm", return_value=True):
            self.assertTrue(self.win.abandon_round())
        self.assertIsNone(self.win.round)
        self.assertEqual(len(self.win.comp_store.rounds), n)          # abbandonata: niente storico

    def test_manual_inspection_in_competition(self):
        from cstimerpro.ui.timer_controller import IDLE, INSPECT
        self.apply("input_method", "manual")
        try:
            with self.setup_values():
                self.win.change_mode(MODE_COMP)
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

    def test_challenge_create_and_join(self):
        from cstimerpro import competition as K
        from cstimerpro.ui.competition import ChallengeCodeDialog, ChallengeDialog
        codes = []

        def remember(dlg):
            codes.append(dlg.findChild(QPlainTextEdit).toPlainText())
            return 1

        with patch.object(ChallengeDialog, "exec", lambda dlg: dlg._done(("create", "Anna")) or 1), \
                patch.object(ChallengeCodeDialog, "exec", remember), self.setup_values():
            self.win.change_mode(MODE_CHALLENGE)
        self.assertEqual(self.win.current_mode(), MODE_CHALLENGE)
        challenge = K.read_challenge(codes[0])
        self.assertEqual(challenge["s"], [f"R U R' U' {i}" for i in range(5)])
        self.assertEqual(challenge["n"], "Anna")
        shown = self.run_round([10000, 11000, 12000, 13000, 14000])
        rnd = self.win.comp_store.rounds[-1]
        self.assertEqual(rnd.challenge, challenge["id"])
        self.assertIn(challenge["id"], self.win.comp_store.challenges)
        # il risultato di un altro concorrente si confronta
        from cstimerpro.ui.competition import ChallengeCompare
        page = ChallengeCompare(None, rnd, self.win.comp_store, ".")
        other = K.result_code(challenge["id"], "333", "Bruno", [K.Attempt(9000, 0, "", 0.0)] * 5)
        page.input.setPlainText(other + "\nnon un codice")
        page._add()
        self.assertIn("Aggiunti 1", page.status.text())
        self.assertEqual(page.table.columnCount(), 2)
        self.assertTrue(page.table.horizontalHeaderItem(0).text().endswith("Bruno"))
        page.deleteLater()
        self.assertTrue(shown)
        # chi riceve il codice gioca con gli stessi scramble
        with patch.object(ChallengeDialog, "exec", lambda dlg: dlg.code.setPlainText(codes[0]) or dlg._join() or 1), \
                self.setup_values():
            self.win.change_mode(MODE_CHALLENGE)
        self.assertEqual(self.win.current_scramble(), challenge["s"][0])
        with patch.object(self.win, "_confirm", return_value=True):
            self.win.change_mode(MODE_NORMAL)
        self.assertIsNone(self.win.round)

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
                win.timer.finished.emit(60000, PEN_OK, None)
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
            dlg.count.setValue(3)
            dlg.target.setText("")
            dlg.period.setCurrentIndex(dlg.period.findData("duration"))
            with patch.object(self.win.personal, "save"):
                dlg.add_goal()
            self.assertEqual(data["goals"][-1]["text"], "3 solve")
            with patch("cstimerpro.ui.personal.QMessageBox.warning") as warning:
                dlg.kind.setCurrentIndex(dlg.kind.findData("record"))
                dlg.target.setText("abc")
                dlg.add_goal()
            warning.assert_called_once()
        finally:
            data["goals"][:] = saved
            dlg.deleteLater()
            self.win.dashboard.refresh()

    def test_summary_page_shows_what_the_data_say(self):
        from cstimerpro.ui.profile import ProfileWindow
        win = ProfileWindow(self.win, "summary")
        try:
            wait_until(self.app, lambda: "summary" in win.pages and win.pages["summary"].insights.text() != "")
            page = win.pages["summary"]
            self.assertIn("COSA DICONO I TUOI DATI", page.insights_head.text())
            # 80 solve di prova, senza abitudini evidenti: nessuna frase inventata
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
