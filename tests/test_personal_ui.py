"""Regressioni delle nuove interazioni, senza finestre visibili e dati reali."""
import os
import tempfile
import unittest
from unittest.mock import patch
from datetime import date

from PyQt6.QtCore import QDate
from PyQt6.QtWidgets import QApplication
from PyQt6.QtGui import QColor
from cstimerpro.ui.personal import Flame, PersonalData
from cstimerpro.ui.profile_pages import PeriodPicker
from cstimerpro.progress import new_goal, countdown


class PersonalUiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_single_animation_cycle_and_inactive(self):
        flame = Flame()
        self.assertFalse(flame.sprite.isNull())
        flame.play()
        self.assertFalse(flame.clock.isActive())
        flame.active = True
        flame.play()
        self.assertTrue(flame.clock.isActive())
        flame.started -= 3.2
        flame._step()
        self.assertFalse(flame.clock.isActive())
        self.assertEqual(flame.frame, 0)
        flame.animations = False
        flame.play()
        self.assertFalse(flame.clock.isActive())

    def test_activity_flame_loops_only_while_visible(self):
        flame = Flame()
        flame.loop = True
        flame.active = True
        flame.show()
        self.app.processEvents()
        self.assertTrue(flame.clock.isActive())
        flame.started -= 3.2
        flame._step()
        self.assertTrue(flame.clock.isActive())
        self.assertGreater(flame.frame, 0)
        flame.hide()
        self.assertFalse(flame.clock.isActive())
        self.assertEqual(flame.frame, 0)
        flame.show()
        self.assertTrue(flame.clock.isActive())
        flame.hide()

    def test_profile_and_goal_persist_without_resetting_deadline(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'APPDATA': temp}):
            data = PersonalData()
            goal = new_goal('PLL', 7200, now=1000)
            data.data.update(name='Zoè', goals=[goal])
            data.save()
            loaded = PersonalData()
            self.assertEqual(loaded.data['name'], 'Zoè')
            self.assertEqual(loaded.data['goals'][0]['deadline'], 8200)
            self.assertEqual(countdown(loaded.data['goals'][0], 4600), '01:00:00')

    def _goal_dialog(self, temp):
        """PersonalDialog su una finestra finta: impostazioni e sessioni vere, nessuna finestra modale."""
        from types import SimpleNamespace
        from PyQt6.QtWidgets import QWidget
        from cstimerpro.model import Solve, Store
        from cstimerpro.paths import data_file, settings_file
        from cstimerpro.settings import Settings
        from cstimerpro.ui.personal import PersonalDialog

        main = QWidget()
        main.settings = Settings(settings_file())
        main.store = Store(data_file())
        session = main.store.current
        for k, raw in enumerate((15000, 14000, 13000, 16000, 12500)):
            session.add_solve(Solve(raw=raw, date=1_700_000_000 + k))
        main.personal = PersonalData()
        main.dashboard = SimpleNamespace(refresh=lambda: None)
        main.toasts = []
        main.show_toast = main.toasts.append
        return main, PersonalDialog(main, tab=1)

    def test_pb_goal_ignores_the_hidden_time_and_measurable_goals_can_be_edited(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'APPDATA': temp}), \
                patch('cstimerpro.ui.personal.message') as warn:
            main, dlg = self._goal_dialog(temp)
            event = main.store.current.event
            dlg.kind.setCurrentIndex(dlg.kind.findData('pb'))
            dlg.target.setText('abc')                  # testo rimasto da un altro tipo: non conta
            dlg.add_goal()
            warn.assert_not_called()
            goal = main.personal.data['goals'][-1]
            self.assertEqual((goal['kind'], goal['target'], goal['event']), ('pb', 12500, event))
            # "Salva modifiche" su un obiettivo misurabile: misura nuova, stessa scadenza e stesso id
            dlg.list.setCurrentRow(0)
            dlg.kind.setCurrentIndex(dlg.kind.findData('record'))
            dlg.metric.setCurrentIndex(dlg.metric.findData('single'))
            dlg.target.setText('11.5')
            dlg.edit_goal()
            warn.assert_not_called()
            edited = main.personal.data['goals'][-1]
            self.assertEqual((edited['id'], edited['deadline'], edited['created']),
                             (goal['id'], goal['deadline'], goal['created']))
            self.assertEqual((edited['kind'], edited['target']), ('record', 11500))
            self.assertEqual(len(main.toasts), 1)
            # tempo non valido: il motivo arriva all'utente, l'obiettivo resta com'era
            dlg.target.setText('abc')
            dlg.edit_goal()
            warn.assert_called_once()
            self.assertEqual(main.personal.data['goals'][-1], edited)
            dlg.clock.stop()
            dlg.deleteLater()

    def test_calendar_range_is_ordered_and_presets_match(self):
        picker = PeriodPicker('B', QColor('#478cff'), 'prevmonth', date.today())
        picker._preset()
        start, end = picker.range()
        self.assertLess(end, date.today().replace(day=1))
        self.assertEqual(start.day, 1)
        picker.d0.setDate(QDate.currentDate().addDays(2))
        self.assertLessEqual(picker.d0.date(), picker.d1.date())
        picker.d1.setDate(QDate.currentDate().addDays(-4))
        self.assertLessEqual(picker.d0.date(), picker.d1.date())


if __name__ == '__main__':
    unittest.main()
