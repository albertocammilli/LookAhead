"""Grafico dell'andamento della sessione: versione piccola sotto la lista dei
tempi e finestra a schermo intero con confronto tra sessioni e statistiche."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math

import numpy as np
from PyQt6.QtCore import QPointF, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QIcon, QPainter, QPen, QPixmap
from PyQt6.QtWidgets import (QAbstractItemView, QBoxLayout, QComboBox, QDialog, QFrame, QHBoxLayout, QHeaderView,
                             QLabel, QPushButton, QScrollArea, QSizePolicy, QSplitter, QTableWidget,
                             QTableWidgetItem, QToolButton, QVBoxLayout, QWidget)

from ..analysis import describe, hist_bins, histogram
from ..events import get_event
from ..model import SessionView
from ..stats import pb_set
from ..timefmt import PEN_PLUS2, format_pct, format_span, format_value
from .charts import DASHES, METRICS, ChartSeries, ChartTheme, HistGroup, HistogramChart, SessionChart, fmt_date
from .icons import ui_icon
from .loading import LatestJob, Skeleton
from .widgets import panel, separate_window_flags, show_full_screen

COMPARE_MAX = 3


def build_series(session, show, style: int, millis: bool, label: str | None = None,
                 with_lines: bool = True) -> ChartSeries:
    """Serie del grafico di una Session (thread dell'interfaccia) o di una SessionView (thread
    di analisi): tutto viene dagli array delle statistiche."""
    st = session.ensure_stats(millis)
    lines = {m: st.series(m) for m in METRICS[1:]} if with_lines else {}
    pb = {"single": pb_set(st.vals)}
    pb.update({m: pb_set(a) for m, a in lines.items()})
    return ChartSeries(key=session.id, label=label or session.name, vals=st.vals, lines=lines, show=set(show),
                       dates=st.dates, plus2=st.pens == PEN_PLUS2, style=style, pb=pb, mean=st.mean(),
                       raws=st.raws.astype(np.float64))


def dot_icon(color: QColor, filled: bool, size: int = 16) -> QIcon:
    pm = QPixmap(size * 2, size * 2)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    if filled:
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(color)
    else:
        p.setPen(QPen(color, 3))
        p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawEllipse(QPointF(size, size), size * 0.42, size * 0.42)
    p.end()
    return QIcon(pm)


def _trend_icon(color: QColor, size: int = 20) -> QPixmap:
    pm = QPixmap(size, size)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.setPen(QPen(color, size * 0.16, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
    p.drawLine(QPointF(size * 0.12, size * 0.35), QPointF(size * 0.88, size * 0.68))
    p.end()
    return pm


class TrendPill(QToolButton):
    """Pillola "tendenza": mostra o nasconde la retta di tendenza dei singoli."""

    def __init__(self, checked: bool, small: bool = False, parent=None):
        super().__init__(parent)
        self.setText(tr('tendenza'))
        self.setCheckable(True)
        self.setChecked(checked)
        self.setProperty("pill", True)
        self.setProperty("small", small)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        self.setIconSize(QSize(10, 10) if small else QSize(12, 12))
        self.setToolTip(tr("Retta di tendenza dei singoli nell'intervallo visibile (regressione lineare, DNF esclusi)"))

    def set_theme(self, theme: ChartTheme):
        ic = QIcon()
        ic.addPixmap(_trend_icon(theme.trend), QIcon.Mode.Normal, QIcon.State.On)
        ic.addPixmap(_trend_icon(theme.alpha(theme.trend, 0.45)), QIcon.Mode.Normal, QIcon.State.Off)
        self.setIcon(ic)


class MetricPills(QWidget):
    """Pulsanti a pillola per scegliere cosa mostrare (tempi, ao5, ao12, ao50, ao100)."""
    changed = pyqtSignal(list)

    def __init__(self, metrics=METRICS, small: bool = False, parent=None):
        super().__init__(parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(3 if small else 5)
        self.buttons: dict[str, QToolButton] = {}
        for m in metrics:
            b = QToolButton()
            b.setText(tr('tempi') if m == "single" else m)
            b.setCheckable(True)
            b.setProperty("pill", True)
            b.setProperty("small", small)
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            b.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
            b.setIconSize(QSize(8, 8) if small else QSize(10, 10))
            b.toggled.connect(self._toggled)
            self.buttons[m] = b
            lay.addWidget(b)
        self._theme = None

    def set_theme(self, theme: ChartTheme):
        self._theme = theme
        for m, b in self.buttons.items():
            ic = QIcon()
            c = theme.metric_color(m)
            if m == "single":
                c = theme.alpha(theme.text, 0.85)
            ic.addPixmap(dot_icon(c, True).pixmap(20, 20), QIcon.Mode.Normal, QIcon.State.On)
            ic.addPixmap(dot_icon(theme.alpha(c, 0.55), False).pixmap(20, 20), QIcon.Mode.Normal, QIcon.State.Off)
            b.setIcon(ic)

    def set_values(self, values):
        for m, b in self.buttons.items():
            b.blockSignals(True)
            b.setChecked(m in values)
            b.blockSignals(False)

    def values(self) -> list[str]:
        return [m for m, b in self.buttons.items() if b.isChecked()]

    def _toggled(self, _):
        self.changed.emit(self.values())


class ChartPanel(QFrame):
    """Pannello sotto la lista dei tempi: grafico piccolo, largo quanto la colonna.
    Solo la linea dei tempi con PB e DNF: medie e statistiche nello schermo intero."""
    expand = pyqtSignal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setProperty("panel", True)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(8, 8, 8, 6)
        lay.setSpacing(4)
        row = QHBoxLayout()
        row.setContentsMargins(4, 0, 0, 0)
        row.setSpacing(4)
        h = QLabel(tr('ANDAMENTO'))
        h.setProperty("heading", True)
        row.addWidget(h)
        row.addStretch(1)
        self.btn_expand = QToolButton()
        self.btn_expand.setProperty("ghost", True)
        self.btn_expand.setFixedSize(26, 26)
        self.btn_expand.setIconSize(QSize(14, 14))
        self.btn_expand.setToolTip(tr('Schermo intero: medie ao5-ao100, statistiche e confronto tra sessioni (anche doppio clic sul grafico, Ctrl+G)'))
        self.btn_expand.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.btn_expand.clicked.connect(self.expand.emit)
        row.addWidget(self.btn_expand)
        lay.addLayout(row)
        self.chart = SessionChart(compact=True)
        self.chart.setFixedHeight(120)
        self._compact = False
        self.chart.setCursor(Qt.CursorShape.PointingHandCursor)
        self.chart.expand_requested.connect(self.expand.emit)
        lay.addWidget(self.chart)
        self.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Fixed)

    def set_compact(self, on: bool):
        """Finestra bassa: grafico meno alto, per lasciare le righe alla lista."""
        if on != self._compact:
            self._compact = on
            self.chart.setFixedHeight(100 if on else 120)

    def set_theme(self, theme: ChartTheme, icon_color: str):
        self.chart.set_theme(theme)
        self.btn_expand.setIcon(ui_icon("expand", icon_color))


# ================================================================================ schermo intero
class StyleSample(QWidget):
    """Campione del tratteggio di una serie (continuo, tratteggiato...)."""

    def __init__(self, style: int, parent=None):
        super().__init__(parent)
        self.style = style
        self.color = QColor("#ffffff")
        self.setFixedSize(30, 18)

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(QPen(self.color, 2.2, DASHES[self.style % 4], Qt.PenCapStyle.RoundCap))
        p.drawLine(QPointF(3, 9), QPointF(27, 9))
        p.end()


class SeriesRow(QWidget):
    changed = pyqtSignal()
    removed = pyqtSignal(object)

    def __init__(self, style: int, sessions: list, current_id: str, primary: bool,
                 parent=None, stacked: bool = False):
        super().__init__(parent)
        self.style = style
        self.primary = primary
        lay = QVBoxLayout(self) if stacked else QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(6 if stacked else 10)
        selector = QHBoxLayout() if stacked else lay
        if stacked:
            selector.setContentsMargins(0, 0, 0, 0)
            selector.setSpacing(10)
        self.sample = StyleSample(style)
        selector.addWidget(self.sample)
        self.sessions = sessions
        if primary:
            s = next(x for x in sessions if x.id == current_id)
            self.session_id = s.id
            lab = QLabel(tr('<b>{0}</b>  ·  sessione attuale', f'{s.name}'))
            if not stacked:
                lab.setFixedWidth(380)
            else:
                lab.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
                lab.setWordWrap(True)
            selector.addWidget(lab, 1 if stacked else 0)
            self.combo = None
        else:
            self.combo = QComboBox()
            if not stacked:
                self.combo.setFixedWidth(380)
            else:
                self.combo.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
            for x in sessions:
                self.combo.addItem(tr('{0}  ·  {1}, {2} tempi', f'{x.name}', f'{get_event(x.event).short_name}', f'{len(x.solves)}'), x.id)
            self.combo.setCurrentIndex(max(0, self.combo.findData(current_id)))
            self.session_id = self.combo.currentData()
            self.combo.currentIndexChanged.connect(self._combo_changed)
            selector.addWidget(self.combo, 1 if stacked else 0)
        self.pills = MetricPills(METRICS)
        self.pills.changed.connect(lambda _: self.changed.emit())
        if stacked:
            lay.addLayout(selector)
            lay.addWidget(self.pills, 0, Qt.AlignmentFlag.AlignLeft)
        else:
            lay.addWidget(self.pills)
            lay.addStretch(1)
        if not primary:
            rm = QToolButton()
            rm.setProperty("ghost", True)
            rm.setToolTip(tr('Togli dal confronto'))
            rm.setFixedSize(28, 28)
            rm.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            rm.clicked.connect(lambda: self.removed.emit(self))
            self.btn_remove = rm
            selector.addWidget(rm)
        else:
            self.btn_remove = None

    def _combo_changed(self, i):
        self.session_id = self.combo.itemData(i)
        self.changed.emit()

    def set_theme(self, theme: ChartTheme, icon_color: str):
        self.sample.color = theme.alpha(theme.text, 0.8)
        self.sample.update()
        self.pills.set_theme(theme)
        if self.btn_remove is not None:
            self.btn_remove.setIcon(ui_icon("close", icon_color))


class ChartWindow(QDialog):
    """Grafico grande: più sessioni sovrapposte, ognuna con le sue serie, e le
    statistiche dell'intervallo visibile."""
    metrics_changed = pyqtSignal(list)
    trend_changed = pyqtSignal(bool)
    solve_clicked = pyqtSignal(int)

    def __init__(self, main, embedded: bool = False):
        # in una finestra separata non ha genitore: così ha il suo pulsante nella barra
        # delle applicazioni e "riduci a icona" funziona come per le altre finestre
        super().__init__(main if embedded else None)
        self._embedded = embedded
        self._chart_area_layout = None              # vista incorporata: grafico e statistiche
        if embedded:
            self.setWindowFlags(Qt.WindowType.Widget)
        else:
            self.setWindowFlags(separate_window_flags())
            self.setWindowIcon(main.windowIcon())
        self.main = main
        s = main.settings
        self.millis, self.sep = s["millis"], s["decimal_sep"]
        self.theme = ChartTheme(s["colors"])
        self.muted = s.color("text_muted")
        self.setWindowTitle(tr('Andamento della sessione'))
        self.store = main.store
        self.primary = self.store.current
        self.rows: list[SeriesRow] = []

        if embedded:
            outer = QVBoxLayout(self)
            outer.setContentsMargins(0, 0, 0, 0)
            self.page_scroll = QScrollArea()
            self.page_scroll.setWidgetResizable(True)
            self.page_scroll.setFrameShape(QFrame.Shape.NoFrame)
            self.page_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
            outer.addWidget(self.page_scroll)
            content = QWidget()
            self.page_scroll.setWidget(content)
            root = QVBoxLayout(content)
        else:
            root = QVBoxLayout(self)
        root.setContentsMargins(18, 14, 18, 14)
        root.setSpacing(12)
        top = QHBoxLayout()
        title = QLabel(tr('Andamento della sessione'))
        f = title.font()
        f.setPointSizeF(f.pointSizeF() + 7)
        f.setWeight(QFont.Weight.Bold)
        title.setFont(f)
        top.addWidget(title)
        self.subtitle = QLabel()
        self.subtitle.setProperty("hint", True)
        if not embedded:
            top.addSpacing(10)
            top.addWidget(self.subtitle, 0, Qt.AlignmentFlag.AlignBottom)
        top.addStretch(1)
        self.btn_full = QPushButton(tr('Schermo intero  (F11)'))
        self.btn_full.setCheckable(True)
        self.btn_full.setChecked(main.isFullScreen() if embedded else False)
        self.btn_full.toggled.connect(self._toggle_full)
        close = QPushButton(tr('Torna al timer  (Esc)') if embedded else tr('Chiudi  (Esc)'))
        close.clicked.connect(self.accept)
        for b in (self.btn_full, close):
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            if not embedded:
                top.addWidget(b)
        root.addLayout(top)
        if embedded:
            self.subtitle.setWordWrap(True)
            root.addWidget(self.subtitle)
            actions = QHBoxLayout()
            actions.addStretch(1)
            actions.addWidget(self.btn_full)
            actions.addWidget(close)
            root.addLayout(actions)

        # sessioni e serie mostrate
        sp = panel()
        self.series_lay = QVBoxLayout(sp)
        self.series_lay.setContentsMargins(14, 10, 14, 10)
        self.series_lay.setSpacing(8)
        head = QLabel(tr('SESSIONI E SERIE MOSTRATE'))
        head.setProperty("heading", True)
        self.series_lay.addWidget(head)
        self.rows_box = QVBoxLayout()
        self.rows_box.setSpacing(6)
        self.series_lay.addLayout(self.rows_box)
        self.btn_add = QPushButton(tr("+  Confronta con un'altra sessione"))
        self.btn_add.setToolTip(tr("Sovrappone un'altra sessione: all'inizio mostra le stesse serie della prima"))
        self.btn_add.clicked.connect(self._add_compare)
        self.btn_add.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        arow = QHBoxLayout()
        arow.addWidget(self.btn_add)
        arow.addStretch(1)
        self.series_lay.addLayout(arow)
        root.addWidget(sp)

        # grafico + statistiche
        split = QSplitter(Qt.Orientation.Horizontal)
        split.setHandleWidth(14)
        split.setChildrenCollapsible(False)
        cp = panel()
        cl = QVBoxLayout(cp)
        cl.setContentsMargins(12, 12, 12, 10)
        cl.setSpacing(6)
        self.chart = SessionChart(compact=False)
        if embedded:
            self.chart.setMinimumHeight(340)
        self.chart.set_theme(self.theme)
        self.chart.set_trend(bool(s["chart_trend"]))
        self.chart.fmt = self._fmt
        self.chart.view_changed.connect(lambda a, b: self._stats_timer.start())
        self.chart.solve_clicked.connect(lambda key, i: self.solve_clicked.emit(i)
                                         if key == self.primary.id else None)
        self.loading = Skeleton()
        if embedded:
            self.loading.setMinimumHeight(340)
        cl.addWidget(self.loading, 1)
        self.chart.hide()
        cl.addWidget(self.chart, 1)
        brow = QHBoxLayout()
        self.range_label = QLabel()
        self.range_label.setProperty("hint", True)
        brow.addWidget(self.range_label)
        brow.addStretch(1)
        self.trend_pill = TrendPill(bool(s["chart_trend"]))
        self.trend_pill.set_theme(self.theme)
        self.trend_pill.toggled.connect(self._trend_toggled)
        brow.addWidget(self.trend_pill)
        hint = QLabel(tr('rotellina: zoom  ·  trascina: sposta  ·  doppio clic: tutto  ·  clic: apri la solve'))
        hint.setProperty("hint", True)
        if not embedded:
            brow.addWidget(hint)
        self.btn_all = QPushButton(tr('Mostra tutto'))
        self.btn_all.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.btn_all.clicked.connect(self.chart.reset_view)
        brow.addWidget(self.btn_all)
        for n in (100, 1000):
            b = QPushButton(tr('Ultime {0}', f'{n}'))
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.clicked.connect(lambda _=False, k=n: self._last(k))
            brow.addWidget(b)
        cl.addLayout(brow)
        if embedded:
            hint.setWordWrap(True)
            cl.addWidget(hint)
        else:
            split.addWidget(cp)

        side = QWidget()
        sl = QVBoxLayout(side)
        sl.setContentsMargins(0, 0, 0, 0)
        sl.setSpacing(12)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(12, 10, 12, 10)
        self.stats_head = QLabel(tr("STATISTICHE DELL'INTERVALLO VISIBILE"))
        self.stats_head.setProperty("heading", True)
        tl.addWidget(self.stats_head)
        self.table = QTableWidget()
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.table.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.table.verticalHeader().setDefaultSectionSize(25)
        self.table.verticalHeader().setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self.table.verticalHeader().setStyleSheet("QHeaderView::section { border: none; padding-left: 4px; }")
        self.table.setShowGrid(False)
        self.table.setWordWrap(False)
        tl.addWidget(self.table, 1)
        sl.addWidget(tp, 3)
        hp = panel()
        hl = QVBoxLayout(hp)
        hl.setContentsMargins(12, 10, 12, 10)
        hh = QLabel(tr('DISTRIBUZIONE DEI TEMPI'))
        hh.setProperty("heading", True)
        hl.addWidget(hh)
        self.hist = HistogramChart()
        self.hist.set_theme(self.theme)
        self.hist.fmt = self._fmt
        hl.addWidget(self.hist, 1)
        sl.addWidget(hp, 2)
        if embedded:
            self.table.setMinimumHeight(410)
            self.hist.setMinimumHeight(220)
            self._chart_side = side
            self._wide_embedded = False
            self._chart_area = QWidget()
            self._chart_area_layout = QBoxLayout(QBoxLayout.Direction.TopToBottom, self._chart_area)
            self._chart_area_layout.setContentsMargins(0, 0, 0, 0)
            self._chart_area_layout.setSpacing(12)
            self._chart_area_layout.addWidget(cp, 1)
            self._chart_area_layout.addWidget(side)
            root.addWidget(self._chart_area)
        else:
            side.setMinimumWidth(400)
            split.addWidget(side)
            split.setStretchFactor(0, 1)
            split.setStretchFactor(1, 0)
            split.setSizes([1100, 460])
            root.addWidget(split, 1)

        self._stats_timer = QTimer(self, singleShot=True, interval=60, timeout=self._update_stats)
        self._series_job = LatestJob(self.loading)
        self._stats_job = LatestJob(self.table)
        self._add_row(self.primary.id, list(s["chart_metrics"]), primary=True)
        if not embedded:
            self.resize(1400, 900)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if self._chart_area_layout is not None:
            self._update_embedded_layout()

    def _update_embedded_layout(self):
        """Le statistiche restano a lato quando c'è spazio per due colonne."""
        wide = self.width() >= 1300
        if wide == self._wide_embedded:
            return
        self._wide_embedded = wide
        self._chart_side.setMinimumWidth(400 if wide else 0)
        self._chart_side.setMaximumWidth(470 if wide else 16777215)
        self._chart_area_layout.setDirection(QBoxLayout.Direction.LeftToRight if wide
                                             else QBoxLayout.Direction.TopToBottom)
        self._chart_area_layout.invalidate()

    # -- serie ---------------------------------------------------------------------
    def _others(self) -> list:
        return [x for x in self.store.sessions if x.id != self.primary.id and x.solves]

    def _add_row(self, sid: str, metrics, primary: bool = False):
        style = 0 if primary else min(set(range(1, COMPARE_MAX + 1)) - {r.style for r in self.rows})
        sessions = self.store.sessions if primary else self._others()
        row = SeriesRow(style, sessions, sid, primary, stacked=self._embedded)
        row.pills.set_values(metrics)
        row.set_theme(self.theme, self.muted)
        row.changed.connect(lambda: self._rows_changed(row))
        row.removed.connect(self._remove_row)
        self.rows.append(row)
        self.rows_box.addWidget(row)
        self._refresh_add()
        self._rebuild(keep_view=not primary)

    def _add_compare(self):
        others = self._others()
        if not others or len(self.rows) > COMPARE_MAX:
            return
        used = {r.session_id for r in self.rows}
        same = [x for x in others if x.event == self.primary.event and x.id not in used]
        pool = same or [x for x in others if x.id not in used] or others
        target = max(pool, key=lambda x: x.used)
        # di default la nuova sessione mostra le stesse serie della prima
        self._add_row(target.id, self.rows[0].pills.values())

    def _remove_row(self, row):
        self.rows.remove(row)
        row.setParent(None)
        row.deleteLater()
        self._refresh_add()
        self._rebuild(keep_view=True)

    def _rows_changed(self, row):
        if row.primary:
            self.metrics_changed.emit(row.pills.values())
        self._rebuild(keep_view=True)

    def _refresh_add(self):
        self.btn_add.setEnabled(len(self.rows) <= COMPARE_MAX and bool(self._others()))

    def _rebuild(self, keep_view: bool):
        millis = self.millis
        requests = []
        for row in self.rows:
            session = self.store.find(row.session_id)
            if session is not None:
                requests.append((SessionView.of(session, millis), row.pills.values(), row.style))
        self.chart.hide()
        self.loading.show()
        self._stats_timer.stop()
        self._stats_job.cancel()
        self.table.setRowCount(0)

        def compute():
            return [build_series(session, metrics, style, millis, session.name)
                    for session, metrics, style in requests]

        def ready(series):
            self.loading.hide()
            self.chart.show()
            self.chart.set_series(series, keep_view=keep_view)
            n = len(self.primary.solves)
            ev = get_event(self.primary.event).name
            self.subtitle.setText(f"{self.primary.name}  ·  {ev}  ·  {n} solve")
            self._update_stats()
        self._series_job.run(compute, ready)

    def _trend_toggled(self, on: bool):
        self.chart.set_trend(on)
        self.trend_changed.emit(on)

    def _last(self, k: int):
        n = self.chart.n
        if n:
            self.chart.set_visible_range(max(0, n - k), n - 1)

    # -- statistiche ---------------------------------------------------------------
    def _fmt(self, v: float) -> str:
        return format_value(v, self.millis, self.sep)

    def _update_stats(self):
        series = self.chart.series
        if not series:
            return
        i0, i1 = self.chart.visible_range()
        n_all = self.chart.n
        whole = i0 <= 0 and i1 >= n_all - 1
        self.range_label.setText(tr('Solve {0}–{1} di {2}', f'{i0 + 1}', f'{i1 + 1}', f'{n_all}') + (tr('  (tutte)') if whole else ""))
        self.stats_head.setText(tr('STATISTICHE DI TUTTA LA SESSIONE') if whole and len(series) == 1
                                else tr("STATISTICHE DELL'INTERVALLO VISIBILE"))
        millis = self.millis
        # i valori vecchi restano finché arrivano i nuovi: durante lo zoom la tabella non lampeggia

        def compute():
            descs = []
            for cs in series:
                a, b = i0, min(i1, cs.vals.size - 1)
                if b < a:
                    descs.append(None)
                    continue
                sl = slice(a, b + 1)
                descs.append(describe(cs.vals[sl], millis, cs.raws[sl],
                                      np.where(cs.plus2[sl], PEN_PLUS2, 0), cs.dates[sl]))
            return descs
        self._stats_job.run(compute, lambda descs: self._render_stats(descs, series, i0, i1))

    def _render_stats(self, descs, series, i0, i1):
        F = self._fmt
        # terzo elemento facoltativo: True = valore in grassetto (le migliori)
        rows: list[tuple] = [
            (tr('§Conteggi'), None),
            ("Solve", lambda d: str(d["n"])),
            (tr('Riuscite'), lambda d: f"{d['ok']}  ({format_pct(d['success'])})"),
            ("DNF", lambda d: str(d["dnf"])),
            ("+2", lambda d: str(d["plus2"])),
            (tr('§Tempi'), None),
            (tr('Migliore'), lambda d: F(d["best"]), True),
            (tr('Peggiore'), lambda d: F(d["worst"])),
            (tr('Media (mean)'), lambda d: F(d["mean"])),
            (tr('Media con esclusione 5%'), lambda d: F(d["avg"])),
            (tr('Mediana'), lambda d: F(d["median"])),
            (tr('Deviazione standard (σ)'), lambda d: F(d["sd"])),
            (tr('Coeff. di variazione'), lambda d: format_pct(d["cv"])),
            (tr('Costanza (±10% mediana)'), lambda d: format_pct(d["consistency"])),
            (tr('10° percentile'), lambda d: F(d["p10"])),
            (tr('1° quartile'), lambda d: F(d["q1"])),
            (tr('3° quartile'), lambda d: F(d["q3"])),
            (tr('90° percentile'), lambda d: F(d["p90"])),
            (tr('§Medie migliori'), None),
        ]
        for k in ("mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"):
            rows.append((tr('{0} migliore', f'{k}'), lambda d, k=k: F(d[f"{k}_best"]), True))
        rows.append((tr('§Medie attuali (fine intervallo)'), None))
        for k in ("ao5", "ao12", "ao50", "ao100"):
            rows.append((tr('{0} attuale', f'{k}'), lambda d, k=k: F(d[f"{k}_cur"])))
        rows += [
            (tr('§Progressi'), None),
            (tr('Tendenza ogni 100 solve'), lambda d: self._trend(d["trend"])),
            (tr('Prima metà → seconda metà'), lambda d: (f"{F(d['first_half'])} → {F(d['second_half'])}"
                                                     if math.isfinite(d["first_half"]) else "-")),
            ("§Sub-X", None),
        ]
        prim = next((d for d in descs if d is not None), None)
        for x, _ in (prim["subx"] if prim else []):
            label = "sub-" + (f"{x / 1000:g}".replace(".", self.sep) if x < 60000 else self._fmt(x))

            def sub(d, x=x):
                vs = d.get("_ok")
                return "-" if vs is None else f"{int((vs < x).sum())}  ({format_pct((vs < x).mean() * 100)})"
            rows.append((label, sub))
        rows += [
            (tr('§Tempo'), None),
            (tr('Tempo passato a risolvere'), lambda d: format_span(d["total_time"])),
            (tr('Prima solve'), lambda d: fmt_date(d["start"])),
            (tr('Ultima solve'), lambda d: fmt_date(d["end"])),
        ]
        for cs, d in zip(series, descs):
            if d is not None:
                v = cs.vals[i0:min(i1, cs.vals.size - 1) + 1]
                d["_ok"] = v[np.isfinite(v)]
        self.table.clear()
        self.table.setRowCount(len(rows))
        self.table.setColumnCount(len(series))
        self.table.setHorizontalHeaderLabels([cs.label for cs in series])
        self.table.setVerticalHeaderLabels([r[0].lstrip("§") for r in rows])
        hdr = self.table.horizontalHeader()
        for c in range(len(series)):
            hdr.setSectionResizeMode(c, QHeaderView.ResizeMode.Stretch)
        bold = QFont(self.table.font())
        bold.setWeight(QFont.Weight.DemiBold)
        for r, (label, fn, *best) in enumerate(rows):
            vh = self.table.verticalHeaderItem(r)
            if fn is None:
                vh.setForeground(self.theme.muted)
                f = QFont(bold)
                f.setPointSizeF(max(7.0, f.pointSizeF() - 1.5))
                vh.setFont(f)
                continue
            for c, d in enumerate(descs):
                it = QTableWidgetItem("-" if d is None else fn(d))
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                if best and best[0]:
                    it.setFont(bold)
                self.table.setItem(r, c, it)
        # istogramma
        vals = [cs.vals[i0:min(i1, cs.vals.size - 1) + 1] for cs in series]
        edges = hist_bins(vals)
        groups = []
        for k, (cs, v) in enumerate(zip(series, vals)):
            color = self.theme.accent if k == 0 else self.theme.series_color(k)
            groups.append(HistGroup(cs.label, color, histogram(v, edges), int(np.isfinite(v).sum())))
        markers = []
        if prim is not None:
            markers = [(tr('media'), prim["mean"], self.theme.alpha(self.theme.text, 0.85)),
                       (tr('mediana'), prim["median"], self.theme.pb)]
        self.hist.set_data(edges, groups, percent=len(groups) > 1, markers=markers)

    def _trend(self, v: float) -> str:
        if not math.isfinite(v):
            return "-"
        sign = "−" if v < 0 else "+"
        word = tr('più veloce') if v < 0 else tr('più lento')
        return f"{sign}{self._fmt(abs(v))} ({word})"

    # -- finestra ---------------------------------------------------------------------
    def sync_fullscreen(self):
        """Allinea il pulsante allo stato della finestra principale incorporante."""
        if self._embedded:
            self.btn_full.blockSignals(True)
            self.btn_full.setChecked(self.main.isFullScreen())
            self.btn_full.blockSignals(False)

    def _toggle_full(self, on: bool):
        if self._embedded:
            self.main.set_view_fullscreen(on)
            return
        if on:
            show_full_screen(self)
        else:
            self.showMaximized()

    def keyPressEvent(self, e):
        if e.key() == Qt.Key.Key_F11:
            self.btn_full.toggle()
            return
        super().keyPressEvent(e)
