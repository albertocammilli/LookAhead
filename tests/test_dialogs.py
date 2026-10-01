"""Finestre di dialogo nello stile dell'app (ui/dialogs.py): conferme, domande, testo e numeri,
calendario, attesa, tempi di una media. Nessuna finestra visibile.

    py -m unittest tests.test_dialogs
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from PyQt6.QtCore import QDate, QTimer  # noqa: E402
from PyQt6.QtWidgets import QApplication, QDialog, QLineEdit, QPushButton, QSpinBox  # noqa: E402

from cstimerpro.ui import dialogs  # noqa: E402


def answer(action):
    """Alla prossima finestra modale: `action(finestra)` (poi il valore di ritorno è il suo)."""
    def run():
        w = QApplication.activeModalWidget()
        if w is None:
            QTimer.singleShot(10, run)
            return
        action(w)
    QTimer.singleShot(0, run)


def click(text):
    """Clic sul pulsante con quel testo (frase italiana, tradotta come nell'app). Se non c'è
    la finestra si chiude: un'eccezione qui, dentro un timer di Qt, chiuderebbe il processo."""
    from cstimerpro.i18n import tr

    def act(w):
        target = next((b for b in w.findChildren(QPushButton) if b.text() in (text, tr(text))), None)
        if target is None:
            w.reject()
        else:
            target.click()
    return act


class DialogTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_confirm_and_ask(self):
        answer(click("Elimina"))
        self.assertTrue(dialogs.confirm(None, "Elimina sessione", "Sicuro?", "Elimina"))
        answer(click("Annulla"))
        self.assertFalse(dialogs.confirm(None, "Elimina sessione", "Sicuro?", "Elimina"))
        answer(click("Sì"))
        self.assertTrue(dialogs.ask(None, "Ripristino", "Anche le impostazioni?"))
        answer(lambda w: w.reject())
        self.assertFalse(dialogs.ask(None, "Ripristino", "Anche le impostazioni?"))

    def test_confirm_uses_the_danger_style(self):
        def check(w):
            ok = next(b for b in w.findChildren(QPushButton) if b.text() == "Elimina")
            self.assertTrue(ok.property("dangerSolid"))
            self.assertEqual(w.badge.tone, "danger")
            w.reject()
        answer(check)
        dialogs.confirm(None, "Elimina", "Sicuro?", "Elimina")

    def test_text_and_number(self):
        def fill(w):
            w.findChild(QLineEdit).setText("Allenamento OH")
            click("Salva")(w)
        answer(fill)
        self.assertEqual(dialogs.get_text(None, "Rinomina", "Nuovo nome:", "Sessione 1"), ("Allenamento OH", True))

        def number(w):
            w.findChild(QSpinBox).setValue(250)
            click("Aggiungi")(w)
        answer(number)
        self.assertEqual(dialogs.get_int(None, "Nuova media", "Solve", 50, 3, 1000, ok_text="Aggiungi"), (250, True))

    def test_pick_date(self):
        day = QDate(2026, 9, 12)
        answer(click("Scegli"))
        self.assertEqual(dialogs.pick_date(None, "Giorno", day), day)
        answer(click("Annulla"))
        self.assertIsNone(dialogs.pick_date(None, "Giorno", day))

    def test_message_kinds(self):
        for kind, tone in (("success", "success"), ("error", "danger"), ("info", "accent")):
            def check(w, tone=tone):
                self.assertEqual(w.badge.tone, tone)
                w.accept()
            answer(check)
            dialogs.message(None, "Titolo", "Testo", kind)

    def test_average_dialog_rows_open_the_solve(self):
        detail = {"kind": "ao5", "title": "ao5 attuale", "value": "11.20", "subtitle": "Solve 1–5",
                  "tiles": [("Migliore", "10.00", None)],
                  "rows": [{"index": i, "time": t, "scramble": "R U", "excluded": ex, "tag": "", "tag_pb": False}
                           for i, (t, ex) in enumerate((("(10.00)", True), ("11.00", False), ("11.20", False),
                                                        ("11.40", False), ("(13.00)", True)))]}
        dlg = dialogs.AverageDialog(None, detail, "testo da copiare")
        seen = []
        dlg.solve_clicked.connect(seen.append)
        self.assertEqual(dlg.table.rowCount(), 5)
        dlg.table.cellClicked.emit(3, 1)
        self.assertEqual(seen, [3])
        dlg._copy.click()
        self.assertEqual(QApplication.clipboard().text(), "testo da copiare")
        dlg.deleteLater()

    def test_busy_dialog_closes_from_outside(self):
        box = dialogs.BusyDialog(None, "3x3", "Preparazione...", "Annulla")
        QTimer.singleShot(30, box.accept)
        self.assertEqual(box.exec(), QDialog.DialogCode.Accepted)


class CompetitionDialogTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_plus_two_over_the_time_limit_is_dnf(self):
        from cstimerpro.timefmt import PEN_OK, PEN_PLUS2
        from cstimerpro.ui.competition import AttemptDialog, RoundController
        rnd = RoundController("333", ["R"] * 5, ["U"] * 2, 0, 20000, "Gara", "Primo turno", "Io")
        attempt = rnd.make_attempt(18500, PEN_OK)
        self.assertFalse(attempt.over_limit)
        dlg = AttemptDialog(None, rnd, attempt, False, ".")
        dlg._set_penalty(PEN_PLUS2)                  # 18.50 + 2 = 20.50: oltre il limite di 20
        self.assertTrue(attempt.over_limit)
        self.assertEqual(dlg.time.text(), "DNF")
        dlg._set_penalty(PEN_OK)
        self.assertFalse(attempt.over_limit)
        self.assertNotEqual(dlg.time.text(), "DNF")
        dlg.deleteLater()

    def test_scorecard_pdf_on_an_unwritable_path_raises(self):
        import tempfile
        from cstimerpro import competition as K
        from cstimerpro.ui.competition import export_scorecard
        rnd = K.Round(K.new_round_id(), 0.0, "333", "ao5", "Gara", "Primo turno", "Io", 0, 0,
                      [K.Attempt(v, 0, "R U", 0.0) for v in (11000, 12000, 13000, 14000, 15000)])
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(OSError):
                export_scorecard(rnd, os.path.join(temp, "manca", "foglio.pdf"))
            path = os.path.join(temp, "foglio.pdf")
            export_scorecard(rnd, path)
            self.assertGreater(os.path.getsize(path), 0)


class NoStockDialogsTests(unittest.TestCase):
    def test_no_qmessagebox_or_qinputdialog_left(self):
        root = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "cstimerpro", "ui")
        for name in os.listdir(root):
            if name.endswith(".py") and name not in ("dialogs.py", "theme.py"):
                with open(os.path.join(root, name), encoding="utf-8-sig") as f:
                    text = f.read()
                for stock in ("QMessageBox", "QInputDialog", "QProgressDialog", "QDialogButtonBox"):
                    self.assertNotIn(stock, text, f"{stock} in {name}")


if __name__ == "__main__":
    unittest.main()
