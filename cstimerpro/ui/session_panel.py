"""Pannello sinistro: selettore sessione, statistiche e lista dei tempi."""

from __future__ import annotations

import math

from PyQt6.QtCore import QAbstractTableModel, QModelIndex, QSize, Qt, pyqtSignal
from PyQt6.QtGui import QAction, QColor, QFont
from PyQt6.QtWidgets import (QAbstractItemView, QComboBox, QHBoxLayout, QHeaderView, QLabel,
                             QMenu, QSizePolicy, QTableView, QTableWidget, QTableWidgetItem,
                             QToolButton, QVBoxLayout, QWidget)

from ..events import get_event
from ..stats import AVG_SIZES
from ..timefmt import format_ms, format_solve
from .icons import ui_icon
from .session_chart import ChartPanel, progressive_pb
from .widgets import panel


INDEX_COLUMN_PADDING = 18        # margini della cella (QSS: 6 px per lato) più quelli dello stile


def fmt_value(v: float, millis: bool, sep: str) -> str:
    if v is None or (isinstance(v, float) and math.isnan(v)):
        return "-"
    if math.isinf(v):
        return "DNF"
    return format_ms(int(v), millis, sep)


class SolveListModel(QAbstractTableModel):
    HEADERS = ["#", "tempo", "ao5", "ao12"]

    def __init__(self, parent=None):
        super().__init__(parent)
        self.session = None
        self.millis = False
        self.sep = "."
        self.newest_first = True
        self.highlight_pb = True
        self.pb_color = QColor("#f5a524")
        self.pb_single: set[int] = set()
        self.pb_ao5: set[int] = set()
        self.pb_ao12: set[int] = set()

    def set_session(self, session):
        self.beginResetModel()
        self.session = session
        self._compute_pbs()
        self.endResetModel()

    def refresh(self):
        self.beginResetModel()
        self._compute_pbs()
        self.endResetModel()

    def begin_append(self):
        row = 0 if self.newest_first else self.rowCount()
        self.beginInsertRows(QModelIndex(), row, row)

    def end_append(self):
        self._compute_pbs()
        self.endInsertRows()

    def _compute_pbs(self):
        self.pb_single, self.pb_ao5, self.pb_ao12 = set(), set(), set()
        if not self.session:
            return
        st = self.session.stats
        # indici in cui singolo, ao5 e ao12 hanno battuto il record precedente (numpy)
        self.pb_single = progressive_pb(st.vals)
        self.pb_ao5 = progressive_pb(st.rolling[5])
        self.pb_ao12 = progressive_pb(st.rolling[12])

    def rowCount(self, parent=QModelIndex()):
        return len(self.session.solves) if self.session else 0

    def columnCount(self, parent=QModelIndex()):
        return 4

    def solve_index(self, row: int) -> int:
        n = self.rowCount()
        return n - 1 - row if self.newest_first else row

    def row_of(self, solve_index: int) -> int:
        n = self.rowCount()
        return n - 1 - solve_index if self.newest_first else solve_index

    def headerData(self, section, orientation, role=Qt.ItemDataRole.DisplayRole):
        if orientation == Qt.Orientation.Horizontal and role == Qt.ItemDataRole.DisplayRole:
            return self.HEADERS[section]
        if role == Qt.ItemDataRole.TextAlignmentRole:
            return int(Qt.AlignmentFlag.AlignCenter)
        return None

    def data(self, index, role=Qt.ItemDataRole.DisplayRole):
        if not index.isValid() or not self.session:
            return None
        i = self.solve_index(index.row())
        col = index.column()
        if role == Qt.ItemDataRole.DisplayRole:
            if col == 0:
                return str(i + 1)
            if col == 1:
                s = self.session.solves[i]
                txt = format_solve(s.raw, s.penalty, self.millis, self.sep)
                return txt + (" *" if s.comment else "")
            n = 5 if col == 2 else 12
            return fmt_value(self.session.stats.avg_at(n, i), self.millis, self.sep)
        if role == Qt.ItemDataRole.TextAlignmentRole:
            return int(Qt.AlignmentFlag.AlignCenter)
        if role == Qt.ItemDataRole.ForegroundRole and self.highlight_pb:
            if (col == 1 and i in self.pb_single) or (col == 2 and i in self.pb_ao5) \
                    or (col == 3 and i in self.pb_ao12):
                return self.pb_color
        if role == Qt.ItemDataRole.FontRole and col == 1:
            f = QFont()
            f.setWeight(QFont.Weight.DemiBold)
            return f
        if role == Qt.ItemDataRole.ToolTipRole and col == 1:
            s = self.session.solves[i]
            return s.comment or None
        return None


class StatsTable(QTableWidget):
    """Tabella attuale / migliore per singolo, ao5, ao12, ao100, ao1000."""
    cell_activated = pyqtSignal(str, str)        # riga ("single"/"ao5"...), colonna ("current"/"best")

    ROWS = ["single"] + [f"ao{n}" for n in AVG_SIZES]
    LABELS = {"single": "singolo", "ao5": "ao5", "ao12": "ao12", "ao100": "ao100", "ao1000": "ao1000"}

    def __init__(self, parent=None):
        super().__init__(len(self.ROWS), 2, parent)
        self.setObjectName("Stats")
        self.setHorizontalHeaderLabels(["attuale", "migliore"])
        self.setVerticalHeaderLabels([self.LABELS[r] for r in self.ROWS])
        self.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
        self.verticalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Fixed)
        self.verticalHeader().setDefaultSectionSize(27)
        self.verticalHeader().setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self.verticalHeader().setStyleSheet("QHeaderView::section { border: none; padding-left: 4px; }")
        self.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setShowGrid(False)
        self.setAlternatingRowColors(False)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.cellClicked.connect(lambda r, c: self.cell_activated.emit(self.ROWS[r], ("current", "best")[c]))
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        for r in range(self.rowCount()):
            for c in range(2):
                it = QTableWidgetItem("-")
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                self.setItem(r, c, it)
        self._fit_height()
        self.setToolTip("Clic su un valore per vedere i tempi che lo compongono")

    def _fit_height(self):
        h = self.horizontalHeader().sizeHint().height() + self.verticalHeader().defaultSectionSize() * self.rowCount() + 4
        self.setFixedHeight(h)

    def update_stats(self, stats, millis, sep, pb_color: QColor):
        vals = [(stats.single_current(), stats.single_best()[0])]
        for n in AVG_SIZES:
            vals.append((stats.avg_current(n), stats.avg_best(n)[0]))
        for r, (cur, best) in enumerate(vals):
            self.item(r, 0).setText(fmt_value(cur, millis, sep))
            it = self.item(r, 1)
            it.setText(fmt_value(best, millis, sep))
            f = it.font()
            f.setWeight(QFont.Weight.DemiBold)
            it.setFont(f)
            # attuale uguale al migliore: evidenziato
            same = (not math.isnan(cur) and not math.isinf(cur) and cur == best)
            self.item(r, 0).setForeground(pb_color if same else self.palette().text().color())
        self._fit_height()


class SessionPanel(QWidget):
    """Colonna sinistra: marchio, controlli (evento, sessione, metodo),
    statistiche e lista dei tempi. Il main window inserisce i propri widget
    negli slot `header` e `controls`."""
    session_selected = pyqtSignal(str)
    new_session = pyqtSignal()
    manage_sessions = pyqtSignal()
    rename_session = pyqtSignal()
    delete_session = pyqtSignal()
    solve_selected = pyqtSignal(int)            # indice nella sessione
    stats_cell = pyqtSignal(str, str)
    penalty_request = pyqtSignal(int, int)      # indice, penalità
    delete_request = pyqtSignal(int)
    copy_request = pyqtSignal(int, str)

    def __init__(self, parent=None):
        super().__init__(parent)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(12)

        # intestazione (marchio + impostazioni)
        self.header = QHBoxLayout()
        self.header.setContentsMargins(6, 2, 2, 2)
        self.header.setSpacing(8)
        self.brand_icon = QLabel()
        self.brand_icon.setFixedSize(24, 24)
        self.header.addWidget(self.brand_icon)
        brand = QLabel("csTimer Pro")
        brand.setProperty("brand", True)
        self.header.addWidget(brand)
        self.header.addStretch(1)
        lay.addLayout(self.header)

        # controlli: evento, sessione, metodo di inserimento
        top = panel()
        self.controls = QVBoxLayout(top)
        self.controls.setContentsMargins(12, 12, 12, 12)
        self.controls.setSpacing(8)
        row = QHBoxLayout()
        row.setSpacing(6)
        self.combo = QComboBox()
        self.combo.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.combo.setIconSize(QSize(18, 18))
        self.combo.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.combo.setToolTip("Sessioni dell'evento selezionato")
        self.combo.activated.connect(lambda i: self.session_selected.emit(self.combo.itemData(i)))
        row.addWidget(self.combo, 1)
        self.btn_menu = QToolButton()
        self.btn_menu.setProperty("ghost", True)
        self.btn_menu.setToolTip("Gestisci sessioni")
        self.btn_menu.setFixedSize(32, 32)
        self.btn_menu.setIconSize(QSize(16, 16))
        self.btn_menu.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.btn_menu.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        menu = QMenu(self.btn_menu)
        self.act_new = menu.addAction("Nuova sessione...\tCtrl+N", self.new_session.emit)
        self.act_rename = menu.addAction("Rinomina sessione...", self.rename_session.emit)
        self.act_manage = menu.addAction("Ordina e gestisci sessioni...", self.manage_sessions.emit)
        menu.addSeparator()
        self.act_delete = menu.addAction("Elimina sessione...", self.delete_session.emit)
        self.btn_menu.setMenu(menu)
        row.addWidget(self.btn_menu)
        self.session_row = row
        cap = QLabel("SESSIONE")
        cap.setProperty("heading", True)
        self.controls.addSpacing(2)
        self.controls.addWidget(cap)
        self.controls.addLayout(row)
        lay.addWidget(top)

        # statistiche
        stats_panel = panel()
        sl = QVBoxLayout(stats_panel)
        sl.setContentsMargins(12, 10, 12, 10)
        sl.setSpacing(6)
        srow = QHBoxLayout()
        sh = QLabel("STATISTICHE")
        sh.setProperty("heading", True)
        srow.addWidget(sh)
        srow.addStretch(1)
        self.summary = QLabel()
        self.summary.setProperty("hint", True)
        srow.addWidget(self.summary)
        sl.addLayout(srow)
        self.stats = StatsTable()
        self.stats.cell_activated.connect(self.stats_cell.emit)
        sl.addWidget(self.stats)
        lay.addWidget(stats_panel)

        # lista tempi
        list_panel = panel()
        ll = QVBoxLayout(list_panel)
        ll.setContentsMargins(8, 10, 8, 8)
        ll.setSpacing(4)
        lrow = QHBoxLayout()
        lrow.setContentsMargins(4, 0, 4, 0)
        lh = QLabel("TEMPI")
        lh.setProperty("heading", True)
        lrow.addWidget(lh)
        lrow.addStretch(1)
        self.count_label = QLabel()
        self.count_label.setProperty("hint", True)
        lrow.addWidget(self.count_label)
        ll.addLayout(lrow)
        self.model = SolveListModel(self)
        self.table = QTableView()
        self.table.setModel(self.model)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.table.verticalHeader().setVisible(False)
        self.table.verticalHeader().setDefaultSectionSize(27)
        self.table.setShowGrid(False)
        self.table.setAlternatingRowColors(True)
        self.table.setMouseTracking(True)
        hh = self.table.horizontalHeader()
        # larghezza fissa calcolata dalle cifre (_fit_index_column): ResizeToContents
        # rileggeva fino a 1000 righe a ogni aggiornamento della lista (~80 ms a solve)
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.Fixed)
        for c in (1, 2, 3):
            hh.setSectionResizeMode(c, QHeaderView.ResizeMode.Stretch)
        self.table.clicked.connect(self._on_click)
        self.table.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.table.customContextMenuRequested.connect(self._context_menu)
        ll.addWidget(self.table, 1)
        self.empty_hint = QLabel("Nessun tempo in questa sessione")
        self.empty_hint.setProperty("hint", True)
        self.empty_hint.setAlignment(Qt.AlignmentFlag.AlignCenter)
        ll.addWidget(self.empty_hint)
        lay.addWidget(list_panel, 1)

        # andamento della sessione
        self.chart_panel = ChartPanel()
        lay.addWidget(self.chart_panel)

    def set_icons(self, color: str):
        self.btn_menu.setIcon(ui_icon("dots", color))
        self.act_new.setIcon(ui_icon("plus", color))
        self.act_rename.setIcon(ui_icon("pencil", color))
        self.act_manage.setIcon(ui_icon("sort", color))
        self.act_delete.setIcon(ui_icon("trash", color))

    def set_sessions(self, sessions, current_id, puzzle_colors=None):
        self.combo.blockSignals(True)
        self.combo.clear()
        for s in sessions:
            ev = get_event(s.event)
            self.combo.addItem(s.name, s.id)
            self.combo.setItemData(self.combo.count() - 1, f"{s.name} ({ev.name}, {len(s.solves)} tempi)",
                                   Qt.ItemDataRole.ToolTipRole)
        idx = self.combo.findData(current_id)
        if idx >= 0:
            self.combo.setCurrentIndex(idx)
        self.combo.blockSignals(False)
        n = self.model.rowCount()
        self.count_label.setText(f"{n} solve" if n != 1 else "1 solve")
        self.empty_hint.setVisible(n == 0)
        self._fit_index_column(n)

    def _fit_index_column(self, n: int):
        """Colonna "#" larga quanto il numero più lungo, calcolata dalle cifre."""
        digits = max(2, len(str(max(n, 1))))
        width = self.table.fontMetrics().horizontalAdvance("8" * digits) + INDEX_COLUMN_PADDING
        hh = self.table.horizontalHeader()
        if hh.sectionSize(0) != width:
            hh.resizeSection(0, width)

    def _on_click(self, index):
        self.solve_selected.emit(self.model.solve_index(index.row()))

    def select_solve(self, solve_index: int | None):
        if solve_index is None or solve_index < 0 or solve_index >= self.model.rowCount():
            self.table.clearSelection()
            return
        row = self.model.row_of(solve_index)
        self.table.selectRow(row)
        self.table.scrollTo(self.model.index(row, 0))

    def _context_menu(self, pos):
        index = self.table.indexAt(pos)
        if not index.isValid():
            return
        i = self.model.solve_index(index.row())
        self.solve_selected.emit(i)
        m = QMenu(self)
        for label, pen in (("Nessuna penalità", 0), ("+2", 2000), ("DNF", -1)):
            a = QAction(label, m)
            a.triggered.connect(lambda _=False, p=pen: self.penalty_request.emit(i, p))
            m.addAction(a)
        m.addSeparator()
        for label, what in (("Copia tempo", "time"), ("Copia scramble", "scramble")):
            a = QAction(label, m)
            a.triggered.connect(lambda _=False, w=what: self.copy_request.emit(i, w))
            m.addAction(a)
        m.addSeparator()
        a = QAction("Elimina solve...", m)
        a.triggered.connect(lambda: self.delete_request.emit(i))
        m.addAction(a)
        m.exec(self.table.viewport().mapToGlobal(pos))
