"""Mattoni delle pagine del Profilo: riquadri, tabelle, intestazioni dei grafici e righe
che si dispongono secondo la larghezza."""

from __future__ import annotations

import math
from datetime import date

from PyQt6.QtCore import Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QFont
from PyQt6.QtWidgets import (QAbstractItemView, QBoxLayout, QFrame, QGridLayout, QHeaderView, QLabel,
                             QScrollArea, QSizePolicy, QTableWidget, QTableWidgetItem, QVBoxLayout, QWidget)

from .. import analysis as A
from ..timefmt import format_span
from .charts import ChartTheme, fmt_count
from .widgets import panel


def span_text(ms: float) -> str:
    """Durata nei riepiloghi: ore e minuti, "0 s" se non c'è ancora tempo."""
    return format_span(ms if ms and math.isfinite(ms) else 0, seconds=False)


def day_text(ordinal: int, weekday: bool = True) -> str:
    d = date.fromordinal(ordinal)
    wd = f"{A.WEEKDAYS[d.weekday()]} " if weekday else ""
    return f"{wd}{d.day} {A.MONTHS[d.month - 1]} {d.year}"


def plural(n: int, one: str, many: str) -> str:
    return f"{fmt_count(n)} {one if n == 1 else many}"


def heading(text: str) -> QLabel:
    lab = QLabel(text)
    lab.setProperty("heading", True)
    lab.setWordWrap(True)
    return lab


def title_label(text: str, delta: float = 6) -> QLabel:
    lab = QLabel(text)
    f = lab.font()
    f.setPointSizeF(f.pointSizeF() + delta)
    f.setWeight(QFont.Weight.Bold)
    lab.setFont(f)
    return lab


def make_table(headers: list[str]) -> QTableWidget:
    t = QTableWidget(0, len(headers))
    t.setHorizontalHeaderLabels(headers)
    t.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    t.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
    t.setFocusPolicy(Qt.FocusPolicy.NoFocus)
    t.verticalHeader().setVisible(False)
    t.verticalHeader().setDefaultSectionSize(26)
    t.setShowGrid(False)
    t.setAlternatingRowColors(True)
    t.setWordWrap(False)
    t.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAsNeeded)
    # Le tabelle con molte colonne restano leggibili anche in una finestra ridotta.
    t.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAsNeeded)
    hh = t.horizontalHeader()
    hh.setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
    hh.setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
    hh.setMinimumSectionSize(60)
    return t


def fill_table(t: QTableWidget, rows: list[list], max_visible: int | None = 14, colors: dict | None = None,
               bold_cols: tuple = ()):
    """rows: liste di stringhe; colors: {(riga, colonna): QColor}."""
    t.setRowCount(len(rows))
    bold = QFont(t.font())
    bold.setWeight(QFont.Weight.DemiBold)
    for r, row in enumerate(rows):
        for c, val in enumerate(row):
            it = QTableWidgetItem(str(val))
            it.setTextAlignment(int((Qt.AlignmentFlag.AlignLeft if c == 0 else Qt.AlignmentFlag.AlignCenter)
                                    | Qt.AlignmentFlag.AlignVCenter))
            if colors and (r, c) in colors:
                it.setForeground(colors[(r, c)])
            if c in bold_cols:
                it.setFont(bold)
            t.setItem(r, c, it)
    n = len(rows) if max_visible is None else min(len(rows), max_visible)
    t.setFixedHeight(t.horizontalHeader().sizeHint().height() + 26 * max(n, 1) + 6)


class StatTile(QFrame):
    """Riquadro con etichetta, valore grande, variazione colorata e nota."""
    clicked = pyqtSignal()

    def __init__(self, caption: str, big: int = 9, parent=None):
        super().__init__(parent)
        self.setProperty("panel", True)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(14, 11, 14, 12)
        lay.setSpacing(2)
        self.caption = heading(caption)
        lay.addWidget(self.caption)
        self.value = QLabel("-")
        f = self.value.font()
        f.setPointSizeF(f.pointSizeF() + big)
        f.setWeight(QFont.Weight.DemiBold)
        self.value.setFont(f)
        lay.addWidget(self.value)
        self.delta = QLabel()
        self.delta.setTextFormat(Qt.TextFormat.RichText)
        lay.addWidget(self.delta)
        self.sub = QLabel()
        self.sub.setProperty("hint", True)
        self.sub.setWordWrap(True)
        lay.addWidget(self.sub)
        lay.addStretch(1)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)

    def set(self, value: str, delta: str = "", good: bool | None = None, sub: str = "",
            theme: ChartTheme | None = None, caption: str | None = None):
        if caption is not None:
            self.caption.setText(caption)
        self.value.setText(value)
        if delta and theme is not None:
            color = theme.muted if good is None else (theme.good if good else theme.bad)
            self.delta.setText(f"<span style='color:{color.name()}; font-weight:600'>{delta}</span>")
        else:
            self.delta.setText(delta)
        self.delta.setVisible(bool(delta))
        self.sub.setText(sub)
        self.sub.setVisible(bool(sub))

    def set_selected(self, on: bool, theme: ChartTheme):
        if on:
            self.setStyleSheet(f"QFrame[panel='true'] {{ border: 1px solid {theme.accent.name()}; }}")
        else:
            self.setStyleSheet("")

    def mouseReleaseEvent(self, e):
        self.clicked.emit()
        super().mouseReleaseEvent(e)


class ChartHeading(QWidget):
    def __init__(self, title: str, extra: QWidget | None = None):
        super().__init__()
        self.label = heading(title)
        self.extra = extra
        self.row = QBoxLayout(QBoxLayout.Direction.LeftToRight, self)
        self.row.setContentsMargins(0, 0, 0, 0)
        self.row.setSpacing(6)
        # il titolo prende lo spazio libero: un'etichetta che va a capo, accanto a uno
        # spazio elastico, verrebbe ristretta alla larghezza minima (tre righe per tre parole)
        self.row.addWidget(self.label, 1)
        if extra is not None:
            self.row.addWidget(extra)
        self.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Preferred)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if self.extra is None:
            return
        need = self.label.sizeHint().width() + self.extra.sizeHint().width() + 16
        direction = (QBoxLayout.Direction.TopToBottom if self.width() < need else
                     QBoxLayout.Direction.LeftToRight)
        if self.row.direction() != direction:
            self.row.setDirection(direction)


def chart_panel(title: str, chart: QWidget, min_h: int = 260, extra: QWidget | None = None) -> QFrame:
    p = panel()
    lay = QVBoxLayout(p)
    lay.setContentsMargins(14, 10, 14, 10)
    lay.setSpacing(6)
    head = ChartHeading(title, extra)
    lay.addWidget(head)
    chart.setMinimumHeight(min_h)
    lay.addWidget(chart, 1)
    p.head = head.label
    return p


def scroll_page() -> tuple[QScrollArea, QVBoxLayout]:
    w = QWidget()
    v = QVBoxLayout(w)
    v.setContentsMargins(0, 0, 10, 12)
    v.setSpacing(14)
    sc = QScrollArea()
    sc.setWidgetResizable(True)
    sc.setWidget(w)
    sc.setFrameShape(QFrame.Shape.NoFrame)
    sc.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
    return sc, v


class ResponsiveRow(QWidget):
    """Dispone card e grafici in righe, senza imporre la larghezza dello schermo intero."""

    def __init__(self, columns: int, min_column_width: int = 210,
                 weights: tuple[int, ...] | None = None, parent=None):
        super().__init__(parent)
        self._widgets: list[QWidget] = []
        self._max_columns = columns
        self._min_column_width = min_column_width
        self._weights = weights or (1,) * columns
        self._columns = 0
        self._reflowing = False
        self._settle_pending = False
        self._grid = QGridLayout(self)
        self._grid.setContentsMargins(0, 0, 0, 0)
        self._grid.setSpacing(12)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)

    def addWidget(self, widget: QWidget):
        self._widgets.append(widget)
        self._reflow(force=True)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self._reflow()
        # Un cambio di colonne può far crescere l'altezza mentre il layout padre
        # assegna le geometrie: riallinea le card anche se il numero di colonne
        # è già quello corretto nel resize annidato.
        self._grid.invalidate()
        self._grid.setGeometry(self.rect())

    def _reflow(self, force: bool = False):
        if self._reflowing:
            return
        width = max(1, self.width())
        count = min(self._max_columns, max(1, (width + 12) // (self._min_column_width + 12)))
        n = len(self._widgets)
        if n > count and count > 2 and n % count == 1:
            count -= 1
        if n > count:
            even_rows = next((c for c in range(count, max(1, count - 2), -1) if n % c == 0), None)
            if even_rows and even_rows > 1:
                count = even_rows
        if not force and count == self._columns:
            return
        self._reflowing = True
        self.setUpdatesEnabled(False)
        try:
            self._columns = count
            for widget in self._widgets:
                self._grid.removeWidget(widget)
            for col in range(self._max_columns):
                self._grid.setColumnStretch(col, self._weights[col] if col < count else 0)
            for i, widget in enumerate(self._widgets):
                self._grid.addWidget(widget, i // count, i % count)
            self._grid.invalidate()
            self._grid.activate()
            self.updateGeometry()
            if self.parentWidget() is not None and self.parentWidget().layout() is not None:
                parent_layout = self.parentWidget().layout()
                parent_layout.invalidate()
                parent_layout.activate()
        finally:
            self._reflowing = False
        if not self._settle_pending:
            self._settle_pending = True
            QTimer.singleShot(0, self._finish_reflow)

    def _finish_reflow(self):
        # Il layout padre ha ora assegnato l'altezza nuova; mostra le card solo
        # dopo averle disposte nel rettangolo definitivo.
        self._settle_pending = False
        self._grid.invalidate()
        self._grid.setGeometry(self.rect())
        self.setUpdatesEnabled(True)
        self.update()


def responsive_row(parent_layout: QVBoxLayout, widgets: list[QWidget],
                   columns: int, min_column_width: int = 210,
                   weights: tuple[int, ...] | None = None) -> ResponsiveRow:
    row = ResponsiveRow(columns, min_column_width, weights)
    for widget in widgets:
        row.addWidget(widget)
    parent_layout.addWidget(row)
    return row
