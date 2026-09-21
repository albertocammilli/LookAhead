"""Pannello sinistro: selettore sessione, statistiche e lista dei tempi."""

from __future__ import annotations

import math

from PyQt6.QtCore import QAbstractTableModel, QModelIndex, QSize, Qt, pyqtSignal
from PyQt6.QtGui import QAction, QColor, QFont
from PyQt6.QtWidgets import (QAbstractItemView, QComboBox, QHBoxLayout, QHeaderView, QLabel,
                             QMenu, QPushButton, QSizePolicy, QTableView, QTableWidget,
                             QTableWidgetItem, QVBoxLayout, QWidget)

from ..events import get_event
from ..stats import AVG_SIZES
from ..timefmt import format_ms, format_solve
from .icons import event_icon, ui_icon
from .widgets import panel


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

    def _compute_pbs(self):
        self.pb_single, self.pb_ao5, self.pb_ao12 = set(), set(), set()
        if not self.session:
            return
        st = self.session.stats
        self.pb_single = st.best_single_indices()
        for n, target in ((5, self.pb_ao5), (12, self.pb_ao12)):
            best = math.inf
            for i, v in enumerate(st.rolling[n].tolist()):
                if not math.isnan(v) and v < best:
                    best = v
                    target.add(i)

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
        self.setHorizontalHeaderLabels(["attuale", "migliore"])
        self.setVerticalHeaderLabels([self.LABELS[r] for r in self.ROWS])
        self.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
        self.verticalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Fixed)
        self.verticalHeader().setDefaultSectionSize(26)
        self.verticalHeader().setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setShowGrid(False)
        self.setAlternatingRowColors(True)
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
    session_selected = pyqtSignal(str)
    new_session = pyqtSignal()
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
        lay.setSpacing(10)

        # sessione
        top = panel()
        tl = QVBoxLayout(top)
        tl.setContentsMargins(12, 10, 12, 10)
        tl.setSpacing(8)
        row = QHBoxLayout()
        row.setSpacing(4)
        hdr = QLabel("SESSIONE")
        hdr.setProperty("heading", True)
        row.addWidget(hdr, 1)
        self.combo = QComboBox()
        self.combo.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.combo.setIconSize(QSize(20, 20))
        self.combo.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.combo.activated.connect(lambda i: self.session_selected.emit(self.combo.itemData(i)))
        self.btn_new = QPushButton()
        self.btn_rename = QPushButton()
        self.btn_delete = QPushButton()
        self.btn_delete.setProperty("danger", True)
        for b, tip, sig in ((self.btn_new, "Nuova sessione", self.new_session),
                            (self.btn_rename, "Rinomina sessione", self.rename_session),
                            (self.btn_delete, "Elimina sessione", self.delete_session)):
            b.setToolTip(tip)
            b.setProperty("iconOnly", True)
            b.setFixedSize(28, 26)
            b.setIconSize(QSize(14, 14))
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.clicked.connect(sig.emit)
            row.addWidget(b)
        tl.addLayout(row)
        tl.addWidget(self.combo)
        lay.addWidget(top)

        # statistiche
        stats_panel = panel()
        sl = QVBoxLayout(stats_panel)
        sl.setContentsMargins(10, 8, 10, 10)
        sl.setSpacing(6)
        sh = QLabel("STATISTICHE")
        sh.setProperty("heading", True)
        sl.addWidget(sh)
        self.stats = StatsTable()
        self.stats.cell_activated.connect(self.stats_cell.emit)
        sl.addWidget(self.stats)
        self.summary = QLabel()
        self.summary.setProperty("muted", True)
        self.summary.setAlignment(Qt.AlignmentFlag.AlignCenter)
        sl.addWidget(self.summary)
        lay.addWidget(stats_panel)

        # lista tempi
        list_panel = panel()
        ll = QVBoxLayout(list_panel)
        ll.setContentsMargins(6, 8, 6, 6)
        ll.setSpacing(4)
        lh = QLabel("TEMPI")
        lh.setProperty("heading", True)
        lh.setContentsMargins(6, 0, 0, 0)
        ll.addWidget(lh)
        self.model = SolveListModel(self)
        self.table = QTableView()
        self.table.setModel(self.model)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.table.verticalHeader().setVisible(False)
        self.table.verticalHeader().setDefaultSectionSize(25)
        self.table.setShowGrid(False)
        self.table.setAlternatingRowColors(True)
        hh = self.table.horizontalHeader()
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
        for c in (1, 2, 3):
            hh.setSectionResizeMode(c, QHeaderView.ResizeMode.Stretch)
        self.table.clicked.connect(self._on_click)
        self.table.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.table.customContextMenuRequested.connect(self._context_menu)
        ll.addWidget(self.table, 1)
        lay.addWidget(list_panel, 1)

    def set_icons(self, color: str):
        self.btn_new.setIcon(ui_icon("plus", color))
        self.btn_rename.setIcon(ui_icon("pencil", color))
        self.btn_delete.setIcon(ui_icon("trash", color))

    def set_sessions(self, sessions, current_id, puzzle_colors=None):
        self.combo.blockSignals(True)
        self.combo.clear()
        for s in sessions:
            ev = get_event(s.event)
            self.combo.addItem(event_icon(s.event, puzzle_colors), s.name, s.id)
            self.combo.setItemData(self.combo.count() - 1, f"{s.name} ({ev.name}, {len(s.solves)} tempi)",
                                   Qt.ItemDataRole.ToolTipRole)
        idx = self.combo.findData(current_id)
        if idx >= 0:
            self.combo.setCurrentIndex(idx)
        self.combo.blockSignals(False)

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
