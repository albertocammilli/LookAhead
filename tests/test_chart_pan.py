"""Zoom e trascinamento del grafico grande: dal vivo se il disegno è veloce,
altrimenti un'anteprima leggera finché il mouse non si ferma."""

import unittest

import numpy as np
from PyQt6.QtCore import QEvent, QPoint, QPointF, Qt
from PyQt6.QtGui import QMouseEvent, QWheelEvent
from PyQt6.QtTest import QTest
from PyQt6.QtWidgets import QApplication

from PyQt6.QtGui import QColor, QImage, QPainter, QPen

from cstimerpro.stats import rolling_average
from cstimerpro.settings import theme_colors
from datetime import datetime

from cstimerpro.ui.charts import (BarChart, ChartSeries, ChartTheme, SessionChart, TimeLineChart, TimeSeries,
                                  _decimate, _polyline, fmt_count)
from cstimerpro.ui.widgets import polygon_xy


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
        chart.preview_after_ms = 0.0      # anteprima sempre attiva oltre 600 punti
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
        chart.preview_after_ms = 0.0      # anteprima sempre attiva oltre 600 punti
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
        chart.preview_after_ms = 0.0      # anteprima sempre attiva oltre 600 punti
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
        chart.preview_after_ms = 0.0      # anteprima sempre attiva oltre 600 punti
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
                colors = theme_colors("dark")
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

    def test_fast_chart_pans_live_and_hover_reuses_image(self):
        rng = np.random.default_rng(4)
        vals = rng.normal(17000, 2500, 5000).clip(9000, None)
        chart = SessionChart()
        chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        chart.setFixedSize(900, 430)
        chart.set_series([ChartSeries('a', 'Sessione', vals, lines={'ao5': rolling_average(vals, 5, False)},
                                      show={'single', 'ao5'})], keep_view=False)
        chart.set_visible_range(900, 3900)
        chart.show()
        self.app.processEvents()
        chart._base_key = None      # il primo disegno del processo carica anche i font
        chart.repaint()
        self.assertLess(chart._render_ms, chart.preview_after_ms)
        x, y = round(chart._R.center().x()), round(chart._R.center().y())
        # il passaggio del mouse non ridisegna il grafico: riusa l'immagine in cache
        image, key = chart._base_image, chart._base_key
        for dx in (0, 30, 60):
            mouse(chart, QEvent.Type.MouseMove, x + dx, y, Qt.MouseButton.NoButton, Qt.MouseButton.NoButton)
            chart.repaint()
            self.assertIs(chart._base_image, image)
            self.assertEqual(chart._base_key, key)
        views = []
        chart.view_changed.connect(lambda a, b: views.append((a, b)))
        mouse(chart, QEvent.Type.MouseButtonPress, x, y, Qt.MouseButton.LeftButton, Qt.MouseButton.LeftButton)
        for delta in (12, 24, 36):
            mouse(chart, QEvent.Type.MouseMove, x - delta, y, Qt.MouseButton.NoButton, Qt.MouseButton.LeftButton)
            chart.repaint()
            self.assertFalse(chart._preview_active)
            self.assertEqual(chart._base_key[5], chart.cur_view())
        self.assertEqual(views[-1], chart.visible_range())
        mouse(chart, QEvent.Type.MouseButtonRelease, x - 36, y, Qt.MouseButton.LeftButton, Qt.MouseButton.NoButton)
        chart.close()

    def test_decimate_keeps_shape(self):
        rng = np.random.default_rng(7)
        xs = np.linspace(0, 99.9, 20000)
        ys = rng.normal(0, 1, xs.size)
        dx, dy = _decimate(xs, ys)
        self.assertLessEqual(dx.size, 4 * 100)
        self.assertTrue(np.all(np.diff(dx) >= 0))
        self.assertEqual((dx[0], dx[-1]), (xs[0], xs[-1]))
        cols = np.floor(xs).astype(int)
        for c in (0, 37, 99):
            m, dm = cols == c, np.floor(dx).astype(int) == c
            self.assertEqual(dy[dm].min(), ys[m].min())
            self.assertEqual(dy[dm].max(), ys[m].max())

    def test_chunked_line_looks_like_single_line(self):
        rng = np.random.default_rng(1)
        xs = np.linspace(10, 590, 400)
        ys = 150 + 100 * np.sin(xs / 25) + rng.normal(0, 3, xs.size)
        pen = QPen(QColor('#3987e5'), 2.0, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap,
                   Qt.PenJoinStyle.RoundJoin)

        def render(chunked):
            img = QImage(600, 300, QImage.Format.Format_ARGB32_Premultiplied)
            img.fill(0)
            p = QPainter(img)
            p.setRenderHint(QPainter.RenderHint.Antialiasing)
            if chunked:
                _polyline(p, xs, ys, pen, dense=False)
            else:
                p.setPen(pen)
                p.drawPolyline(polygon_xy(xs, ys))
            p.end()
            ptr = img.constBits()
            ptr.setsize(img.sizeInBytes())
            return np.frombuffer(ptr, np.uint8).reshape(300, 600, 4)[..., 3].astype(int)

        a, b = render(False), render(True)
        diff = np.abs(a - b)
        self.assertLess(diff.mean(), 0.5)            # stessi pixel accesi
        self.assertLess((diff > 64).mean(), 0.002)   # nessuna differenza visibile


class OtherChartTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_date_ticks_never_fail_and_respect_the_limit(self):
        start = datetime(2026, 1, 3, 15).timestamp()
        for days in (0.5, 3, 20, 70, 75, 76, 200, 400, 900, 2000, 8000):
            for max_n in (1, 2, 3, 5, 12):
                ticks = TimeLineChart._date_ticks(start, start + days * 86400, max_n)
                self.assertLessEqual(len(ticks), max_n, (days, max_n))
                self.assertTrue(all(start <= t <= start + days * 86400 for t, _ in ticks))
        # 70 giorni con poco spazio: prima l'eccezione faceva chiudere l'app
        self.assertTrue(TimeLineChart._date_ticks(start, start + 70 * 86400, 2))

    def test_narrow_timeline_with_a_big_font_paints(self):
        now = datetime(2026, 9, 1).timestamp()
        chart = TimeLineChart()
        chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        font = chart.font()
        font.setPointSizeF(22)
        chart.setFont(font)
        xs = now - np.arange(70)[::-1] * 86400.0
        chart.set_series([TimeSeries('a', QColor('#3987e5'), xs, np.full(70, 12000.0))])
        chart.setFixedSize(240, 170)
        chart.show()
        self.app.processEvents()
        chart.repaint()
        chart.close()

    def test_hover_does_not_redraw_the_cached_drawing(self):
        now = datetime(2026, 9, 1).timestamp()
        rng = np.random.default_rng(3)
        xs = now - np.arange(3000)[::-1] * 3600.0
        line = TimeLineChart()
        line.set_series([TimeSeries('a', QColor('#3987e5'), xs, rng.normal(12000, 900, xs.size), mode='line+dots'),
                         TimeSeries('b', QColor('#d95926'), xs, rng.normal(11000, 900, xs.size), mode='dots')])
        bars = BarChart()
        bars.set_data([str(i) for i in range(1000)], rng.integers(0, 40, 1000).tolist())
        for chart in (line, bars):
            chart.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
            chart.setFixedSize(900, 400)
            chart.intro = 1.0
            motion_stop(chart)
            chart.show()
            self.app.processEvents()
            chart.repaint()
            renders = chart.base_renders
            for dx in (0, 40, 80, 120):
                mouse(chart, QEvent.Type.MouseMove, 200 + dx, 200, Qt.MouseButton.NoButton, Qt.MouseButton.NoButton)
                chart.repaint()
            self.assertEqual(chart.base_renders, renders)
            chart.close()
        # il punto sotto il mouse è il più vicino, come con la ricerca punto per punto
        line.hover = QPointF(450, 200)
        si, k, x, y = line._nearest()
        si_all, _, px, py = line._points
        d = (px - 450) ** 2 + ((py - 200) * 0.35) ** 2
        self.assertAlmostEqual((x - 450) ** 2 + ((y - 200) * 0.35) ** 2, float(d.min()))

    def test_counts_follow_the_language(self):
        from cstimerpro import i18n
        old = i18n.language()
        try:
            i18n.set_language('it')
            self.assertEqual((fmt_count(1234), fmt_count(1.5)), ('1.234', '1,5'))
            i18n.set_language('en')
            self.assertEqual((fmt_count(1234), fmt_count(1.5)), ('1,234', '1.5'))
        finally:
            i18n.set_language(old)


def motion_stop(chart):
    from cstimerpro.ui import motion
    motion.stop(chart, "intro")
    chart.intro = 1.0


if __name__ == '__main__':
    unittest.main()
