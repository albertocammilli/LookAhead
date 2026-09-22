"""Il trascinamento del grafico grande non ridisegna ogni punto a ogni movimento."""

import unittest

import numpy as np
from PyQt6.QtCore import QEvent, QPoint, QPointF, Qt
from PyQt6.QtGui import QMouseEvent, QWheelEvent
from PyQt6.QtTest import QTest
from PyQt6.QtWidgets import QApplication

from cstimerpro.ui.charts import ChartSeries, ChartTheme, DEFAULT_THEME_COLORS, SessionChart


def mouse(chart, kind, x, y, button, buttons):
    event = QMouseEvent(kind, QPointF(x, y), button, buttons,
                        Qt.KeyboardModifier.NoModifier)
    QApplication.sendEvent(chart, event)


def wheel(chart, x, y, delta):
    position = QPointF(x, y)
    event = QWheelEvent(position, position, QPoint(0, 0), QPoint(0, delta),
                        Qt.MouseButton.NoButton, Qt.KeyboardModifier.NoModifier,
                        Qt.ScrollPhase.ScrollUpdate, False)
    QApplication.sendEvent(chart, event)


class ChartPanTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_large_pan_draws_only_after_pause_or_release(self):
        chart = SessionChart()
        chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        chart.setFixedSize(900, 430)
        chart.set_series([ChartSeries('a', 'Sessione',
                                      np.linspace(12000, 18000, 1600),
                                      show={'single'})], keep_view=False)
        chart.set_visible_range(300, 1299)
        chart.show()
        self.app.processEvents()
        old_key = chart._base_key
        self.assertIsNotNone(old_key)
        x, y = round(chart._R.center().x()), round(chart._R.center().y())
        views = []
        chart.view_changed.connect(lambda a, b: views.append((a, b)))

        mouse(chart, QEvent.Type.MouseButtonPress, x, y,
              Qt.MouseButton.LeftButton, Qt.MouseButton.LeftButton)
        for delta in (12, 24, 36, 48):
            mouse(chart, QEvent.Type.MouseMove, x - delta, y,
                  Qt.MouseButton.NoButton, Qt.MouseButton.LeftButton)
            self.app.processEvents()
            self.assertTrue(chart._preview_active)
            self.assertEqual(chart._base_key, old_key)
            self.assertEqual(views, [])

        QTest.qWait(190)
        self.app.processEvents()
        self.assertFalse(chart._preview_active)
        self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views, [chart.visible_range()])

        mouse(chart, QEvent.Type.MouseMove, x - 60, y,
              Qt.MouseButton.NoButton, Qt.MouseButton.LeftButton)
        self.app.processEvents()
        self.assertTrue(chart._preview_active)
        mouse(chart, QEvent.Type.MouseButtonRelease, x - 60, y,
              Qt.MouseButton.LeftButton, Qt.MouseButton.NoButton)
        self.app.processEvents()
        self.assertFalse(chart._preview_active)
        self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views[-1], chart.visible_range())
        chart.close()

    def test_wheel_zoom_waits_for_last_tick_and_ignores_zero_delta(self):
        chart = SessionChart()
        chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        chart.setFixedSize(900, 430)
        chart.set_series([ChartSeries('a', 'Sessione',
                                      np.linspace(12000, 18000, 5000),
                                      show={'single'})], keep_view=False)
        chart.set_visible_range(900, 3900)
        chart.show()
        self.app.processEvents()
        old_key = chart._base_key
        x, y = round(chart._R.center().x()), round(chart._R.center().y())
        views = []
        chart.view_changed.connect(lambda a, b: views.append((a, b)))

        for offset in (0, 12, 24):
            wheel(chart, x + offset, y, 120)
            self.app.processEvents()
            self.assertTrue(chart._preview_active)
            self.assertEqual(chart._base_key, old_key)
            self.assertEqual(chart._preview_pos.x(), x + offset)
            self.assertEqual(views, [])

        before_zero = chart.cur_view()
        wheel(chart, x + 40, y, 0)
        self.app.processEvents()
        self.assertTrue(chart._preview_active)
        self.assertEqual(chart.cur_view(), before_zero)
        self.assertEqual(chart._base_key, old_key)
        self.assertEqual(chart._preview_pos.x(), x + 40)
        self.assertEqual(views, [])

        QTest.qWait(190)
        self.app.processEvents()
        self.assertFalse(chart._preview_active)
        self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views, [chart.visible_range()])

        chart.set_visible_range(500, 800)
        self.app.processEvents()
        views.clear()
        wheel(chart, x, y, -120)
        self.app.processEvents()
        self.assertFalse(chart._preview_active)
        self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views, [chart.visible_range()])
        chart.close()

    def test_wheel_transition_and_wheel_during_drag(self):
        chart = SessionChart()
        chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        chart.setFixedSize(900, 430)
        chart.set_series([ChartSeries('a', 'Sessione',
                                      np.linspace(12000, 18000, 5000),
                                      show={'single'})], keep_view=False)
        chart.set_visible_range(1200, 2399)
        chart.show()
        self.app.processEvents()
        x, y = round(chart._R.center().x()), round(chart._R.center().y())
        views = []
        chart.view_changed.connect(lambda a, b: views.append((a, b)))

        for _ in range(3):
            wheel(chart, x, y, 120)
            self.app.processEvents()
            self.assertTrue(chart._preview_active)
            self.assertEqual(views, [])
        wheel(chart, x, y, 120)
        self.app.processEvents()
        self.assertFalse(chart._preview_active)
        self.assertFalse(chart._preview_timer.isActive())
        self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views, [chart.visible_range()])
        QTest.qWait(190)
        self.assertEqual(len(views), 1)

        chart.set_visible_range(900, 3900)
        self.app.processEvents()
        views.clear()
        mouse(chart, QEvent.Type.MouseButtonPress, x, y,
              Qt.MouseButton.LeftButton, Qt.MouseButton.LeftButton)
        mouse(chart, QEvent.Type.MouseMove, x - 40, y,
              Qt.MouseButton.NoButton, Qt.MouseButton.LeftButton)
        self.app.processEvents()
        self.assertTrue(chart._preview_active)
        wheel(chart, x - 40, y, 120)
        self.app.processEvents()
        after_wheel = chart.cur_view()
        self.assertTrue(chart._preview_active)
        self.assertEqual(views, [])
        mouse(chart, QEvent.Type.MouseMove, x - 60, y,
              Qt.MouseButton.NoButton, Qt.MouseButton.LeftButton)
        self.app.processEvents()
        expected_shift = 20 / chart._R.width() * (after_wheel[1] - after_wheel[0])
        self.assertAlmostEqual(chart.cur_view()[0], after_wheel[0] + expected_shift)
        mouse(chart, QEvent.Type.MouseButtonRelease, x - 60, y,
              Qt.MouseButton.LeftButton, Qt.MouseButton.NoButton)
        self.app.processEvents()
        self.assertFalse(chart._preview_active)
        self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views, [chart.visible_range()])
        chart.close()

    def test_preview_cancellation_commits_range_on_theme_series_and_resize(self):
        chart = SessionChart()
        chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        chart.setFixedSize(900, 430)
        values = np.linspace(12000, 18000, 5000)
        chart.set_series([ChartSeries('a', 'Sessione', values,
                                      show={'single'})], keep_view=False)
        chart.set_visible_range(900, 3900)
        chart.show()
        self.app.processEvents()
        views = []
        chart.view_changed.connect(lambda a, b: views.append((a, b)))

        for operation in ('theme', 'series', 'resize'):
            chart.set_visible_range(900, 3900)
            self.app.processEvents()
            views.clear()
            x, y = round(chart._R.center().x()), round(chart._R.center().y())
            wheel(chart, x, y, 120)
            self.app.processEvents()
            self.assertTrue(chart._preview_active)
            self.assertEqual(views, [])

            if operation == 'theme':
                colors = dict(DEFAULT_THEME_COLORS)
                colors['accent'] = '#b379fa'
                chart.set_theme(ChartTheme(colors))
            elif operation == 'series':
                chart.set_series([ChartSeries('a', 'Sessione', values + 100,
                                              show={'single'})])
            else:
                chart.setFixedSize(920, 450)
            self.app.processEvents()
            self.assertFalse(chart._preview_active, operation)
            self.assertFalse(chart._preview_timer.isActive())
            self.assertEqual(chart._base_key[5], chart.cur_view())
            self.assertEqual(views, [chart.visible_range()])
            QTest.qWait(170)
            self.assertEqual(len(views), 1)
        chart.close()


if __name__ == '__main__':
    unittest.main()
