"""Pannello sinistro: selettore sessione, statistiche e lista dei tempi."""

from __future__ import annotations

import math

from PyQt6.QtCore import QAbstractTableModel, QEvent, QModelIndex, QRectF, QSize, Qt, pyqtSignal
from PyQt6.QtGui import QAction, QColor, QFont
from PyQt6.QtWidgets import (QAbstractItemView, QComboBox, QHBoxLayout, QHeaderView, QInputDialog, QLabel,
                             QMenu, QSizePolicy, QStyledItemDelegate, QTableView, QTableWidget,
                             QTableWidgetItem, QToolButton, QVBoxLayout, QWidget)

from ..events import get_event
from ..settings import AVERAGE_MAX, AVERAGE_MIN, DEFAULT_AVERAGES
from ..stats import pb_set
from ..timefmt import format_solve, format_span, format_value
from .icons import ui_icon
from .session_chart import ChartPanel
from .widgets import panel

INDEX_COLUMN_PADDING = 18        # margini della cella (QSS: 6 px per lato) più quelli dello stile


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
        self._bold = QFont()
        self._bold.setWeight(QFont.Weight.DemiBold)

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
        self.pb_single = pb_set(st.vals)
        self.pb_ao5 = pb_set(st.series("ao5"))
        self.pb_ao12 = pb_set(st.series("ao12"))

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
            return format_value(self.session.stats.avg_at(n, i), self.millis, self.sep)
        if role == Qt.ItemDataRole.TextAlignmentRole:
            return int(Qt.AlignmentFlag.AlignCenter)
        if role == Qt.ItemDataRole.ForegroundRole and self.highlight_pb:
            if (col == 1 and i in self.pb_single) or (col == 2 and i in self.pb_ao5) \
                    or (col == 3 and i in self.pb_ao12):
                return self.pb_color
        if role == Qt.ItemDataRole.FontRole and col == 1:
            return self._bold
        if role == Qt.ItemDataRole.ToolTipRole and col == 1:
            s = self.session.solves[i]
            return s.comment or None
        if role == Qt.ItemDataRole.ToolTipRole and col >= 2:
            n = 5 if col == 2 else 12
            if i + 1 >= n:
                return f"Clic: i tempi che compongono la ao{n} (solve {i - n + 2}-{i + 1})"
        return None


FIXED_KINDS = ("single", "mo3")               # righe che non si possono togliere
SUGGESTED_AVERAGES = (5, 12, 25, 50, 100, 200, 500, 1000)
REMOVE_COLUMN_WIDTH = 24
STATS_ROW_HEIGHT = 25


def stat_kinds(averages) -> list[str]:
    """Righe della tabella: singolo, mo3 e le medie scelte (aoN) in ordine."""
    return list(FIXED_KINDS) + [f"ao{n}" for n in sorted(averages)]


class _RemoveDelegate(QStyledItemDelegate):
    """Ultima colonna: la × per togliere la media, visibile solo sulla riga sotto il mouse."""

    def __init__(self, table: "StatsTable"):
        super().__init__(table)
        self.table = table

    def paint(self, painter, option, index):
        super().paint(painter, option, index)
        t = self.table
        r = index.row()
        if r != t.hover_row or not t.removable(r) or t.close_pixmaps is None:
            return
        pm = t.close_pixmaps[1 if t.hover_remove else 0]
        side = 12
        rect = option.rect
        painter.drawPixmap(QRectF(rect.center().x() - side / 2 + 1, rect.center().y() - side / 2 + 1,
                                  side, side).toRect(), pm)


class StatsTable(QTableWidget):
    """Tabella attuale / migliore: singolo, mo3 e le medie scelte (ao5, ao12, ao25...).
    Il + nell'intestazione dell'ultima colonna aggiunge una media; passando sopra a una
    media compare la × per toglierla. Singolo e mo3 restano sempre."""
    cell_activated = pyqtSignal(str, str)        # riga ("single"/"ao5"...), colonna ("current"/"best")
    remove_requested = pyqtSignal(str)           # "ao50"
    add_requested = pyqtSignal()

    def __init__(self, parent=None):
        super().__init__(0, 3, parent)
        self.setObjectName("Stats")
        self.kinds: list[str] = []
        self.hover_row = -1
        self.hover_remove = False
        self.close_pixmaps = None
        self.setHorizontalHeaderLabels(["attuale", "migliore", ""])
        hh = self.horizontalHeader()
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        hh.setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        hh.setSectionResizeMode(2, QHeaderView.ResizeMode.Fixed)
        hh.resizeSection(2, REMOVE_COLUMN_WIDTH)
        self.setItemDelegateForColumn(2, _RemoveDelegate(self))
        self.verticalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Fixed)
        self.verticalHeader().setDefaultSectionSize(STATS_ROW_HEIGHT)
        self.verticalHeader().setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self.verticalHeader().setStyleSheet("QHeaderView::section { border: none; padding-left: 4px; }")
        # + sopra la colonna delle ×: aggiunge una media
        self.add_button = QToolButton(hh)
        self.add_button.setProperty("ghost", True)
        self.add_button.setProperty("iconOnly", True)
        self.add_button.setFixedSize(22, 22)
        self.add_button.setIconSize(QSize(12, 12))
        self.add_button.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.add_button.setCursor(Qt.CursorShape.PointingHandCursor)
        self.add_button.setToolTip("Aggiungi una media (aoN)")
        self.add_button.clicked.connect(self.add_requested.emit)
        hh.sectionResized.connect(lambda *_: self._place_add_button())
        hh.geometriesChanged.connect(self._place_add_button)
        self.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setShowGrid(False)
        self.setAlternatingRowColors(False)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setMouseTracking(True)
        self.viewport().setMouseTracking(True)
        self.viewport().installEventFilter(self)
        self.verticalHeader().setMouseTracking(True)
        self.verticalHeader().viewport().installEventFilter(self)
        self.cellClicked.connect(self._clicked)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.set_kinds(stat_kinds(DEFAULT_AVERAGES))
        self.setToolTip("Clic su un valore per vedere i tempi che lo compongono")

    def set_icon_color(self, muted: str, danger: str = "#ff5c6c"):
        self.close_pixmaps = (ui_icon("close", muted).pixmap(24, 24), ui_icon("close", danger).pixmap(24, 24))
        self.add_button.setIcon(ui_icon("plus", muted))
        self.viewport().update()

    def _place_add_button(self):
        hh = self.horizontalHeader()
        x = hh.sectionViewportPosition(2) + (hh.sectionSize(2) - self.add_button.width()) // 2
        self.add_button.move(max(0, x), max(0, (hh.height() - self.add_button.height()) // 2))

    def resizeEvent(self, e):
        super().resizeEvent(e)
        self._place_add_button()

    def removable(self, row: int) -> bool:
        return 0 <= row < len(self.kinds) and self.kinds[row] not in FIXED_KINDS

    def set_kinds(self, kinds: list[str]):
        if kinds == self.kinds:
            return
        self.kinds = list(kinds)
        self.setRowCount(len(kinds))
        self.setVerticalHeaderLabels(["singolo" if k == "single" else k for k in kinds])
        for r, kind in enumerate(kinds):
            for c in range(3):
                it = QTableWidgetItem("-" if c < 2 else "")
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                if c == 2 and kind not in FIXED_KINDS:
                    it.setToolTip(f"Togli {kind} dalle statistiche")
                self.setItem(r, c, it)
        self._set_hover(-1, False)
        self._fit_height()

    def _fit_height(self):
        h = self.horizontalHeader().sizeHint().height() + self.verticalHeader().defaultSectionSize() * self.rowCount() + 4
        self.setFixedHeight(h)

    # -- passaggio del mouse --------------------------------------------------------
    def _set_hover(self, row: int, on_remove: bool):
        on_remove = on_remove and self.removable(row)
        if (row, on_remove) == (self.hover_row, self.hover_remove):
            return
        old = self.hover_row
        self.hover_row, self.hover_remove = row, on_remove
        for r in {old, row}:
            if 0 <= r < self.rowCount():
                self.viewport().update(self.visualRect(self.model().index(r, 2)))

    def eventFilter(self, obj, ev):
        t = ev.type()
        if t == QEvent.Type.MouseMove:
            y = ev.position().toPoint().y()
            if obj is self.viewport():
                self._set_hover(self.rowAt(y), self.columnAt(ev.position().toPoint().x()) == 2)
            else:
                self._set_hover(self.verticalHeader().logicalIndexAt(y), False)
        elif t == QEvent.Type.Leave:
            self._set_hover(-1, False)
        return super().eventFilter(obj, ev)

    def leaveEvent(self, e):
        self._set_hover(-1, False)
        super().leaveEvent(e)

    def _clicked(self, r: int, c: int):
        if not 0 <= r < len(self.kinds):
            return
        if c == 2:
            if self.removable(r):
                self.remove_requested.emit(self.kinds[r])
            return
        self.cell_activated.emit(self.kinds[r], ("current", "best")[c])

    def update_stats(self, stats, millis, sep, pb_color: QColor, kinds: list[str] | None = None):
        if kinds is not None:
            self.set_kinds(kinds)
        text_color = self.palette().text().color()
        for r, kind in enumerate(self.kinds):
            cur = stats.current(kind)
            best = stats.best(kind)[0]
            self.item(r, 0).setText(format_value(cur, millis, sep))
            it = self.item(r, 1)
            it.setText(format_value(best, millis, sep))
            f = it.font()
            f.setWeight(QFont.Weight.DemiBold)
            it.setFont(f)
            # attuale uguale al migliore: evidenziato
            same = (not math.isnan(cur) and not math.isinf(cur) and cur == best)
            self.item(r, 0).setForeground(pb_color if same else text_color)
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
    averages_changed = pyqtSignal(list)         # nuove medie (aoN) della tabella
    average_clicked = pyqtSignal(str, int)      # "ao5"/"ao12", indice della solve in cui termina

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
        self.stats.remove_requested.connect(self._remove_average)
        self.stats.add_requested.connect(self._add_average_menu)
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

    # -- medie della tabella ---------------------------------------------------------------
    def averages(self) -> list[int]:
        return [int(k[2:]) for k in self.stats.kinds if k.startswith("ao")]

    def _remove_average(self, kind: str):
        self.averages_changed.emit([n for n in self.averages() if f"ao{n}" != kind])

    def _add_average_menu(self):
        current = set(self.averages())
        m = QMenu(self)
        for n in SUGGESTED_AVERAGES:
            if n not in current:
                m.addAction(f"ao{n}", lambda k=n: self.averages_changed.emit(sorted(current | {k})))
        if m.actions():
            m.addSeparator()
        m.addAction("Altro numero di solve...", self._add_custom_average)
        if current != set(DEFAULT_AVERAGES):
            m.addSeparator()
            m.addAction("Ripristina le medie predefinite",
                        lambda: self.averages_changed.emit(list(DEFAULT_AVERAGES)))
        b = self.stats.add_button
        m.exec(b.mapToGlobal(b.rect().bottomLeft()))

    def _add_custom_average(self):
        n, ok = QInputDialog.getInt(
            self, "Nuova media", "Numero di solve della media (aoN).\nFino a ao12 si escludono il tempo "
                                 "migliore e il peggiore, oltre il 5% più veloce e il 5% più lento.",
            50, AVERAGE_MIN, AVERAGE_MAX)
        if ok:
            self.averages_changed.emit(sorted(set(self.averages()) | {int(n)}))

    def set_icons(self, color: str):
        self.stats.set_icon_color(color)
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
        count = f"{n} solve" if n != 1 else "1 solve"
        total = self.model.session.stats.raw_total() if self.model.session and n else 0
        self.count_label.setText(f"{count}  ·  {format_span(total)}" if n else count)
        self.count_label.setToolTip("Tempo passato a risolvere: somma dei tempi del timer di tutte le solve "
                                    "della sessione (DNF compresi, senza i +2)")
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
        i = self.model.solve_index(index.row())
        self.solve_selected.emit(i)
        if index.column() in (2, 3):
            # come nella tabella delle statistiche: i tempi della media che termina qui
            n = 5 if index.column() == 2 else 12
            if i + 1 >= n:
                self.average_clicked.emit(f"ao{n}", i)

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
