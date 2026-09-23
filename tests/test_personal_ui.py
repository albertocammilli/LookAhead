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
