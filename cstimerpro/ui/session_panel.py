"""Pannello sinistro: selettore sessione, statistiche e lista dei tempi."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math

import numpy as np
from PyQt6.QtCore import QAbstractTableModel, QEasingCurve, QEvent, QModelIndex, QRectF, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QAction, QColor, QFont, QFontMetricsF, QPainter, QPalette
from PyQt6.QtWidgets import (QAbstractItemView, QApplication, QComboBox, QHBoxLayout, QHeaderView,
                             QLabel, QLineEdit, QMenu, QPushButton, QSizePolicy, QStyle, QStyledItemDelegate,
                             QStyleOptionViewItem, QTableView, QTableWidget, QTableWidgetItem, QToolButton,
                             QVBoxLayout, QWidget)

from .. import APP_NAME
from ..events import get_event
from ..search import matching, parse_query
from ..settings import AVERAGE_MAX, AVERAGE_MIN, DEFAULT_AVERAGES
from ..stats import pb_set, ranks_of
from ..timefmt import format_solve, format_span, format_value
from . import motion
from .icons import ui_icon
from .session_chart import ChartPanel
from .training import CaseTable
from .widgets import panel

INDEX_COLUMN_PADDING = 18        # margini della cella (QSS: 6 px per lato) più quelli dello stile


RANK_ROLE = Qt.ItemDataRole.UserRole        # etichetta "PB", "PB2"... della cella
RANK_KINDS = {1: "single", 2: "ao5", 3: "ao12"}  # colonna -> classifica


def rank_label(rank: int) -> str | None:
    return None if rank <= 0 else "PB" if rank == 1 else f"PB{rank}"


class SolveListModel(QAbstractTableModel):
    """Lista dei tempi della sessione, eventualmente filtrata dalla ricerca. Accanto a tempo,
    ao5 e ao12 l'etichetta della classifica attuale dei PB (PB, PB2... fino a PBn)."""
    HEADERS = ["#", tr('tempo'), "ao5", "ao12"]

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
        self.query = None                          # ricerca attiva (search.Query) o None
        self.rank_sessions = None
        self.visible: np.ndarray | None = None     # indici delle solve trovate, in ordine
        self.rank_tops: dict[str, np.ndarray] = {}  # tipo -> migliori valori dell'ambito
        self.ranks: dict[str, np.ndarray] = {}
        # calcoli già fatti, riconosciuti dagli array da cui vengono: le statistiche non
        # modificano mai un array sul posto, quindi stesso oggetto = stessi valori
        self._pb_cache: dict[str, tuple] = {}      # serie -> (array, record, minimo)
        self._ranks_src: dict[str, tuple] = {}     # tipo -> (serie, migliori valori)
        self._bold = QFont()
        self._bold.setWeight(QFont.Weight.DemiBold)
        self._reset_on_append = False
        self.flash_solve: int | None = None       # solve appena aggiunta (riga che si accende)
        self.flash_level = 0.0

    def set_session(self, session):
        self.beginResetModel()
        self.session = session
        self._compute()
        self.endResetModel()

    def attach(self, session):
        """Sessione nuova senza calcoli: record, ricerca e posizioni li fa il `refresh` che
        segue (con una ricerca attiva la si ripasserebbe due volte)."""
        self.beginResetModel()
        self.session = session
        self.visible = None
        self.endResetModel()

    def refresh(self):
        self.beginResetModel()
        self._compute()
        self.endResetModel()

    def set_query(self, query):
        self.query = None if query is None or query.empty else query
        self.refresh()

    def set_rank_tops(self, tops: dict[str, np.ndarray], compute: bool = True):
        """Migliori valori (classifica dei PB) dell'ambito: sessione o tutto l'evento.
        `compute=False` quando segue comunque un `refresh`."""
        self.rank_tops = tops
        if compute:
            self._compute_ranks()

    def begin_append(self):
        # con una ricerca attiva la nuova solve può comparire o no: si rifà la lista
        self._reset_on_append = self.query is not None
        if self._reset_on_append:
            self.beginResetModel()
            return
        row = 0 if self.newest_first else self.rowCount()
        self.beginInsertRows(QModelIndex(), row, row)

    def end_append(self):
        self._compute()
        if self._reset_on_append:
            self.endResetModel()
        else:
            self.endInsertRows()

    def _compute(self):
        self.pb_single, self.pb_ao5, self.pb_ao12 = set(), set(), set()
        self.visible = None
        if not self.session:
            return
        st = self.session.stats
        # indici in cui singolo, ao5 e ao12 hanno battuto il record precedente (numpy)
        self.pb_single = self._pbs("single", st.vals)
        self.pb_ao5 = self._pbs("ao5", st.series("ao5"))
        self.pb_ao12 = self._pbs("ao12", st.series("ao12"))
        if self.query is not None:
            self.visible = matching(self.session, self.query, self.millis, self.rank_sessions)
        self._compute_ranks()

    def _pbs(self, name: str, arr: np.ndarray) -> set[int]:
        """Record progressivi di una serie. Con una solve in più in fondo (stessi valori
        prima) basta guardare l'ultimo valore invece di ripassare tutta la sessione."""
        hit = self._pb_cache.get(name)
        if hit is not None:
            old, pbs, low = hit
            if old is arr:
                return pbs
            if arr.size == old.size + 1 and np.array_equal(arr[:-1], old, equal_nan=True):
                v = float(arr[-1])
                if math.isfinite(v) and v < low:
                    pbs, low = pbs | {arr.size - 1}, v
                self._pb_cache[name] = (arr, pbs, low)
                return pbs
        pbs = pb_set(arr)
        finite = arr[np.isfinite(arr)]
        self._pb_cache[name] = (arr, pbs, float(finite.min()) if finite.size else math.inf)
        return pbs

    def _compute_ranks(self):
        if not self.session:
            self.ranks, self._ranks_src = {}, {}
            return
        st = self.session.stats
        ranks, src = {}, {}
        for kind, top in self.rank_tops.items():
            series = st.series(kind)
            old = self._ranks_src.get(kind)
            if old is not None and old[0] is series and old[1] is top:
                ranks[kind] = self.ranks[kind]          # niente è cambiato
            else:
                ranks[kind] = ranks_of(series, st.dates, top)
            src[kind] = (series, top)
        self.ranks, self._ranks_src = ranks, src

    def rank_of(self, kind: str, i: int) -> int:
        r = self.ranks.get(kind)
        return int(r[i]) if r is not None and 0 <= i < r.size else 0

    def total(self) -> int:
        return len(self.session.solves) if self.session else 0

    def rowCount(self, parent=QModelIndex()):
        if not self.session:
            return 0
        return int(self.visible.size) if self.visible is not None else len(self.session.solves)

    def columnCount(self, parent=QModelIndex()):
        return 4

    def solve_index(self, row: int) -> int:
        n = self.rowCount()
        pos = n - 1 - row if self.newest_first else row
        return int(self.visible[pos]) if self.visible is not None else pos

    def row_of(self, solve_index: int) -> int:
        """Riga della solve (-1 se la ricerca la nasconde)."""
        pos = solve_index
        if self.visible is not None:
            pos = int(np.searchsorted(self.visible, solve_index))
            if pos >= self.visible.size or self.visible[pos] != solve_index:
                return -1
        n = self.rowCount()
        return n - 1 - pos if self.newest_first else pos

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
                # l'asterisco segna le solve con qualcosa scritto: commento o ricostruzione
                return txt + (" *" if s.comment or s.recon else "")
            n = 5 if col == 2 else 12
            return format_value(self.session.stats.avg_at(n, i), self.millis, self.sep)
        if role == RANK_ROLE and col in RANK_KINDS:
            return rank_label(self.rank_of(RANK_KINDS[col], i))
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
            tip = s.comment + (("\n" if s.comment else "") + tr('Con ricostruzione') if s.recon else "")
            return tip or None
        if role == Qt.ItemDataRole.ToolTipRole and col >= 2:
            n = 5 if col == 2 else 12
            if i + 1 >= n:
                return tr('Clic: i tempi che compongono la ao{0} (solve {1}-{2})', f'{n}', f'{i - n + 2}', f'{i + 1}')
        return None


class RankDelegate(QStyledItemDelegate):
    """Cella con l'etichetta della classifica (PB, PB2...) a destra del valore."""

    def __init__(self, parent, model: SolveListModel):
        super().__init__(parent)
        self.model = model

    def paint(self, painter, option, index):
        tag = index.data(RANK_ROLE)
        if not tag:
            super().paint(painter, option, index)
            self._paint_flash(painter, option, index)
            return
        opt = QStyleOptionViewItem(option)
        self.initStyleOption(opt, index)
        text = opt.text
        opt.text = ""
        style = opt.widget.style() if opt.widget else QApplication.style()
        style.drawControl(QStyle.ControlElement.CE_ItemViewItem, opt, painter, opt.widget)
        painter.save()
        small = QFont(opt.font)
        small.setPointSizeF(max(6.5, small.pointSizeF() - 2.5))
        small.setBold(True)
        fm_small = QFontMetricsF(small)
        tag_w = fm_small.horizontalAdvance(tag) + 8
        r = QRectF(opt.rect)
        tag_rect = QRectF(r.right() - tag_w - 3, r.center().y() - fm_small.height() / 2 - 1, tag_w,
                          fm_small.height() + 2)
        text_rect = QRectF(r.left(), r.top(), r.width() - tag_w - 4, r.height())
        fg = index.data(Qt.ItemDataRole.ForegroundRole)
        painter.setFont(opt.font)
        painter.setPen(fg if isinstance(fg, QColor) else opt.palette.color(QPalette.ColorRole.Text))
        painter.drawText(text_rect, int(Qt.AlignmentFlag.AlignCenter), text)
        pb = QColor(self.model.pb_color)
        fill = QColor(pb)
        fill.setAlphaF(0.18)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(fill)
        painter.drawRoundedRect(tag_rect, 4, 4)
        painter.setFont(small)
        painter.setPen(pb)
        painter.drawText(tag_rect, int(Qt.AlignmentFlag.AlignCenter), tag)
        painter.restore()
        self._paint_flash(painter, option, index)

    def _paint_flash(self, painter, option, index):
        """Solve appena aggiunta: un velo dell'accento che si spegne (SessionPanel.flash_solve)."""
        m = self.model
        if m.flash_level <= 0.0 or m.flash_solve is None or m.solve_index(index.row()) != m.flash_solve:
            return
        color = QColor(motion.STYLE["accent"])
        color.setAlphaF(0.35 * m.flash_level)
        painter.fillRect(option.rect, color)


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


class _FlashDelegate(QStyledItemDelegate):
    """Valori appena cambiati (attuale, migliore): un velo dell'accento che si spegne."""

    def __init__(self, table: "StatsTable"):
        super().__init__(table)
        self.table = table

    def paint(self, painter, option, index):
        super().paint(painter, option, index)
        t = self.table
        if t.flash_level <= 0.0 or (index.row(), index.column()) not in t.flash_cells:
            return
        color = QColor(motion.STYLE["accent"])
        color.setAlphaF(0.30 * t.flash_level)
        painter.save()
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(color)
        painter.drawRoundedRect(QRectF(option.rect).adjusted(3, 2, -3, -2), 5, 5)
        painter.restore()


class GuardedCombo(QComboBox):
    """Combobox che apre l'elenco solo se `can_open()` lo permette (non durante la solve)."""

    def __init__(self, can_open, parent=None):
        super().__init__(parent)
        self.can_open = can_open

    def showPopup(self):
        if self.can_open():
            super().showPopup()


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
        self.setHorizontalHeaderLabels([tr('attuale'), tr('migliore'), ""])
        hh = self.horizontalHeader()
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        hh.setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        hh.setSectionResizeMode(2, QHeaderView.ResizeMode.Fixed)
        hh.resizeSection(2, REMOVE_COLUMN_WIDTH)
        self.setItemDelegateForColumn(2, _RemoveDelegate(self))
        self.flash_cells: set[tuple[int, int]] = set()     # valori cambiati con l'ultima solve
        self.flash_level = 0.0
        flash = _FlashDelegate(self)
        self.setItemDelegateForColumn(0, flash)
        self.setItemDelegateForColumn(1, flash)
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
        self.add_button.setToolTip(tr('Aggiungi una media (aoN)'))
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
        self.setToolTip(tr('Clic su un valore per vedere i tempi che lo compongono'))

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
        self.setVerticalHeaderLabels([tr('singolo') if k == "single" else k for k in kinds])
        for r, kind in enumerate(kinds):
            for c in range(3):
                it = QTableWidgetItem("-" if c < 2 else "")
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                if c == 2 and kind not in FIXED_KINDS:
                    it.setToolTip(tr('Togli {0} dalle statistiche', f'{kind}'))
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
        same_rows = kinds is None or list(kinds) == self.kinds
        if kinds is not None:
            self.set_kinds(kinds)
        text_color = self.palette().text().color()
        changed = set()
        for r, kind in enumerate(self.kinds):
            cur = stats.current(kind)
            best = stats.best(kind)[0]
            for c, text in ((0, format_value(cur, millis, sep)), (1, format_value(best, millis, sep))):
                if self.item(r, c).text() != text:
                    changed.add((r, c))
                    self.item(r, c).setText(text)
            it = self.item(r, 1)
            f = it.font()
            f.setWeight(QFont.Weight.DemiBold)
            it.setFont(f)
            # attuale uguale al migliore: evidenziato
            same = (not math.isnan(cur) and not math.isinf(cur) and cur == best)
            self.item(r, 0).setForeground(pb_color if same else text_color)
        self._fit_height()
        if changed and same_rows and self.isVisible():
            self._flash(changed)

    def _flash(self, cells: set[tuple[int, int]]):
        self.flash_cells = cells

        def step(v):
            self.flash_level = v
            self.viewport().update()
        motion.tween(self, 1000, step, key="flash", start=1.0, end=0.0, curve=QEasingCurve.Type.InQuad)


class SessionPanel(QWidget):
    """Colonna sinistra: marchio, controlli (evento, sessione, metodo, modalità),
    statistiche (o le medie dei casi nell'Algorithm trainer), ricerca e lista dei
    tempi. Il main window inserisce i propri widget negli slot `header` e `controls`.
    `can_interact` (dal main window) dice se si possono aprire menu ed elenchi: durante
    la solve un menu aperto si prenderebbe il tasto che ferma il timer."""
    session_selected = pyqtSignal(str)
    new_session = pyqtSignal()
    manage_sessions = pyqtSignal()
    rename_session = pyqtSignal()
    delete_session = pyqtSignal()
    history_requested = pyqtSignal()
    solve_selected = pyqtSignal(int)            # indice nella sessione
    stats_cell = pyqtSignal(str, str)
    penalty_request = pyqtSignal(int, int)      # indice, penalità
    delete_request = pyqtSignal(int)
    copy_request = pyqtSignal(int, str)
    averages_changed = pyqtSignal(list)         # nuove medie (aoN) della tabella
    average_clicked = pyqtSignal(str, int)      # "ao5"/"ao12", indice della solve in cui termina

    def __init__(self, parent=None):
        super().__init__(parent)
        self.can_interact = lambda: True
        self._session_rows: tuple | None = None     # sessioni nell'elenco (id, nome, evento)
        self._session_tips: list[str] = []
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
        brand = QLabel(APP_NAME)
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
        self.combo = GuardedCombo(lambda: self.can_interact())
        self.combo.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.combo.setIconSize(QSize(18, 18))
        self.combo.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.combo.setToolTip(tr('Scegli una sessione: evento e allenamento si aggiornano automaticamente'))
        self.combo.activated.connect(lambda i: self.session_selected.emit(self.combo.itemData(i)))
        row.addWidget(self.combo, 1)
        self.btn_menu = QToolButton()
        self.btn_menu.setProperty("ghost", True)
        self.btn_menu.setToolTip(tr('Gestisci sessioni'))
        self.btn_menu.setFixedSize(32, 32)
        self.btn_menu.setIconSize(QSize(16, 16))
        self.btn_menu.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        menu = self.session_menu = QMenu(self.btn_menu)
        self.act_new = menu.addAction(tr('Nuova sessione...\tCtrl+N'), self.new_session.emit)
        self.act_rename = menu.addAction(tr('Rinomina sessione...'), self.rename_session.emit)
        self.act_manage = menu.addAction(tr('Ordina e gestisci sessioni...'), self.manage_sessions.emit)
        self.act_history = menu.addAction(tr('Storico delle gare...'), self.history_requested.emit)
        menu.addSeparator()
        self.act_delete = menu.addAction(tr('Elimina sessione...'), self.delete_session.emit)
        self.btn_menu.clicked.connect(self._show_session_menu)
        row.addWidget(self.btn_menu)
        cap = QLabel(tr('SESSIONE'))
        cap.setProperty("heading", True)
        self.controls.addSpacing(2)
        self.session_caption = cap
        self.controls.addWidget(cap)
        self.controls.addLayout(row)
        lay.addWidget(top)

        # statistiche
        stats_panel = self.stats_panel = panel()
        sl = QVBoxLayout(stats_panel)
        sl.setContentsMargins(12, 10, 12, 10)
        sl.setSpacing(6)
        srow = QHBoxLayout()
        sh = self.stats_heading = QLabel(tr('STATISTICHE'))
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
        sl.addStretch(1)                # in una scheda il riquadro si allunga: la tabella resta in alto
        lay.addWidget(stats_panel)

        # "Algorithm trainer" è già nel pulsante acceso e nella barra sopra lo scramble
        self.case_panel, self.case_table = self._extra_panel(tr('MEDIE DEI CASI'), CaseTable())
        lay.addWidget(self.case_panel)
        self.competition_panel = panel()
        competition_layout = QVBoxLayout(self.competition_panel)
        head = QLabel(tr('GARA'))
        head.setProperty("heading", True)
        competition_layout.addWidget(head)
        self.competition_info = QLabel()
        self.competition_info.setWordWrap(True)
        self.competition_info.setTextFormat(Qt.TextFormat.PlainText)
        competition_layout.addWidget(self.competition_info)
        self.btn_history = QPushButton(tr('Storico delle gare…'))
        self.btn_history.clicked.connect(self.history_requested.emit)
        competition_layout.addWidget(self.btn_history)
        self.competition_panel.hide()
        lay.addWidget(self.competition_panel)

        # lista tempi
        list_panel = self.list_panel = panel()
        ll = QVBoxLayout(list_panel)
        ll.setContentsMargins(8, 10, 8, 8)
        ll.setSpacing(4)
        lrow = QHBoxLayout()
        lrow.setContentsMargins(4, 0, 4, 0)
        lh = self.list_heading = QLabel(tr('TEMPI'))
        lh.setProperty("heading", True)
        lrow.addWidget(lh)
        lrow.addStretch(1)
        self.count_label = QLabel()
        self.count_label.setProperty("hint", True)
        lrow.addWidget(self.count_label)
        ll.addLayout(lrow)
        self.search = QLineEdit()
        self.search.setPlaceholderText(tr('Cerca: pb, pb2, *, <12, dnf...'))
        self.search.setClearButtonEnabled(True)
        self.search.setToolTip(
            tr('Le condizioni si sommano:\n- parole o "frasi tra virgolette": nel commento\n- <12, >15, <=9.5: tempi; 10-12: da 10.00 a 12.00; 12: tutti i 12.xx\n- 21/09, 21/09/2026, 21/09-23/09, oggi, ieri: date\n- dnf, +2: penalità\n- pb, pb2, ao5:pb, ao12:pb2: classifica PB nell\'ambito impostato\n- *: commento o ricostruzione; comment:*, recon:*: campo compilato\n- clean: senza penalità; last:7d: ultimi 7 giorni\n- case:Ua: caso; scramble:"R U R\'": sequenza nello scramble\nCtrl+F per cercare, Esc per tornare al timer.'))
        self._search_timer = QTimer(self, singleShot=True, interval=150,
                                    timeout=lambda: self._apply_search())
        self.search.textChanged.connect(lambda _: self._search_timer.start())
        ll.addWidget(self.search)
        self.model = SolveListModel(self)
        self.table = QTableView()
        self.table.setModel(self.model)
        delegate = RankDelegate(self.table, self.model)
        for c in (0, *RANK_KINDS):                # anche "#": la riga nuova si accende tutta
            self.table.setItemDelegateForColumn(c, delegate)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.table.verticalHeader().setVisible(False)
        self.table.verticalHeader().setDefaultSectionSize(27)
        self.table.setShowGrid(False)
        self.table.setAlternatingRowColors(True)
        self.table.setMouseTracking(True)
        # la lista resta leggibile (almeno 5 righe): se lo spazio manca ancora scorre la colonna;
        # quanto spazio le tocca lo decide la disposizione adattiva della finestra
        self.table.setMinimumHeight(5 * 27 + 30)
        self._compact = False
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
        # lista vuota: il messaggio sta al centro della lista e dice come cominciare
        self.empty_hint = QLabel(self.table.viewport())
        self.empty_hint.setProperty("emptyState", True)
        self.empty_hint.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.empty_hint.setWordWrap(True)
        self.empty_hint.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        self._set_empty_text()
        self.table.viewport().installEventFilter(self)
        lay.addWidget(list_panel, 1)

        # andamento della sessione
        self.chart_panel = ChartPanel()
        lay.addWidget(self.chart_panel)
        self.competition_spacer = QWidget()
        self.competition_spacer.hide()
        lay.addWidget(self.competition_spacer, 1)

    def set_compact(self, on: bool):
        """Finestra bassa: alla lista bastano 4 righe."""
        if on != self._compact:
            self._compact = on
            self.table.setMinimumHeight((4 if on else 5) * 27 + 30)

    @staticmethod
    def _extra_panel(title: str, table) -> tuple:
        box = panel()
        bl = QVBoxLayout(box)
        bl.setContentsMargins(12, 10, 12, 10)
        bl.setSpacing(6)
        head = QLabel(title)
        head.setProperty("heading", True)
        bl.addWidget(head)
        bl.addWidget(table)
        box.heading = head
        box.hide()
        return box, table

    # -- ricerca ---------------------------------------------------------------------------
    def _apply_search(self):
        self.model.set_query(parse_query(self.search.text()))
        self._update_count()
        self._set_empty_text()
        self.empty_hint.setVisible(self.model.rowCount() == 0)

    def _set_empty_text(self):
        if self.model.query is not None:
            self.empty_hint.setTextFormat(Qt.TextFormat.PlainText)
            self.empty_hint.setText(tr('Nessun tempo trovato'))
        else:
            self.empty_hint.setTextFormat(Qt.TextFormat.RichText)
            self.empty_hint.setText(f"<b>{tr('Nessun tempo in questa sessione')}</b><br>"
                                    f"<span style='font-size:small'>{tr('Tieni premuta la barra spaziatrice, rilascia e risolvi: la prima solve comparirà qui.')}</span>")

    def eventFilter(self, obj, ev):
        if obj is self.table.viewport() and ev.type() in (QEvent.Type.Resize, QEvent.Type.Show):
            self.empty_hint.setGeometry(obj.rect().adjusted(12, 0, -12, 0))
        return super().eventFilter(obj, ev)

    def _update_count(self):
        n = self.model.total()
        count = tr('{0} solve', f'{n}') if n != 1 else "1 solve"
        if self.model.query is not None:
            self.count_label.setText(tr('{0} di {1}', f'{self.model.rowCount()}', f'{n}'))
            return
        total = self.model.session.stats.raw_total() if self.model.session and n else 0
        self.count_label.setText(f"{count}  ·  {format_span(total)}" if n else count)

    # -- medie della tabella ---------------------------------------------------------------
    def averages(self) -> list[int]:
        return [int(k[2:]) for k in self.stats.kinds if k.startswith("ao")]

    def _remove_average(self, kind: str):
        self.averages_changed.emit([n for n in self.averages() if f"ao{n}" != kind])

    def _add_average_menu(self):
        if not self.can_interact():
            return
        current = set(self.averages())
        m = QMenu(self)
        for n in SUGGESTED_AVERAGES:
            if n not in current:
                m.addAction(f"ao{n}", lambda k=n: self.averages_changed.emit(sorted(current | {k})))
        if m.actions():
            m.addSeparator()
        m.addAction(tr('Altro numero di solve...'), self._add_custom_average)
        if current != set(DEFAULT_AVERAGES):
            m.addSeparator()
            m.addAction(tr('Ripristina le medie predefinite'),
                        lambda: self.averages_changed.emit(list(DEFAULT_AVERAGES)))
        b = self.stats.add_button
        m.exec(b.mapToGlobal(b.rect().bottomLeft()))

    def _add_custom_average(self):
        from .dialogs import get_int
        n, ok = get_int(
            self, tr('Nuova media'), tr('Numero di solve'), 50, AVERAGE_MIN, AVERAGE_MAX,
            tr('Fino a ao12 si escludono il tempo migliore e il peggiore, oltre il 5% più veloce e il 5% più lento.'),
            icon="chart", prefix="ao", ok_text=tr('Aggiungi'))
        if ok:
            self.averages_changed.emit(sorted(set(self.averages()) | {int(n)}))

    def set_icons(self, color: str):
        self.stats.set_icon_color(color)
        self.btn_menu.setIcon(ui_icon("dots", color))
        self.act_new.setIcon(ui_icon("plus", color))
        self.act_rename.setIcon(ui_icon("pencil", color))
        self.act_manage.setIcon(ui_icon("sort", color))
        self.act_history.setIcon(ui_icon("trophy", color))
        self.act_delete.setIcon(ui_icon("trash", color))

    def _show_session_menu(self):
        if self.can_interact():
            self.session_menu.exec(self.btn_menu.mapToGlobal(self.btn_menu.rect().bottomLeft()))

    def set_sessions(self, sessions, current_id):
        """Elenco delle sessioni: si rifà solo se cambiano sessioni, nomi o eventi (dopo
        ogni solve cambia al più il numero di tempi nei suggerimenti)."""
        rows = tuple((s.id, s.name, s.event) for s in sessions)
        tips = [tr('{0} ({1}, {2} tempi)', f'{s.name}', f'{get_event(s.event).name}', f'{len(s.solves)}')
                for s in sessions]
        self.combo.blockSignals(True)
        if rows != self._session_rows:
            self._session_rows = rows
            self.combo.clear()
            for s, tip in zip(sessions, tips):
                ev = get_event(s.event)
                label = s.name if s.name.endswith(f"({ev.short_name})") else f"{s.name} · {ev.short_name}"
                self.combo.addItem(label, s.id)
                self.combo.setItemData(self.combo.count() - 1, tip, Qt.ItemDataRole.ToolTipRole)
        else:
            for i, (old, tip) in enumerate(zip(self._session_tips, tips)):
                if old != tip:
                    self.combo.setItemData(i, tip, Qt.ItemDataRole.ToolTipRole)
        self._session_tips = tips
        idx = self.combo.findData(current_id)
        if idx >= 0 and idx != self.combo.currentIndex():
            self.combo.setCurrentIndex(idx)
        self.combo.blockSignals(False)
        self._update_count()
        self.count_label.setToolTip(tr('Tempo passato a risolvere: somma dei tempi del timer di tutte le solve della sessione (DNF compresi, senza i +2)'))
        self.empty_hint.setVisible(self.model.rowCount() == 0)
        self._fit_index_column(self.model.total())

    def _fit_index_column(self, n: int):
        """Colonna "#" larga quanto il numero più lungo, calcolata dalle cifre: con la cifra più
        larga e in virgola mobile, arrotondando per eccesso (con i pixel interi a 3 cifre mancava
        un pixel e Qt scriveva "1…" al posto di "105")."""
        digits = max(2, len(str(max(n, 1))))
        fm = QFontMetricsF(self.table.font())
        widest = max(fm.horizontalAdvance(d) for d in "0123456789")
        width = math.ceil(widest * digits) + INDEX_COLUMN_PADDING + 1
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

    def flash_solve(self, solve_index: int | None):
        """La riga della solve appena aggiunta si accende e sfuma."""
        if solve_index is None or not motion.active():
            return
        m = self.model
        m.flash_solve = solve_index

        def step(v):
            m.flash_level = v
            self.table.viewport().update()
        motion.tween(self.table, 1100, step, key="flash", start=1.0, end=0.0, curve=QEasingCurve.Type.InQuad)

    def select_solve(self, solve_index: int | None):
        row = -1 if solve_index is None or solve_index < 0 else self.model.row_of(solve_index)
        if row < 0 or row >= self.model.rowCount():
            self.table.clearSelection()
            return
        self.table.selectRow(row)
        self.table.scrollTo(self.model.index(row, 0))

    def _context_menu(self, pos):
        index = self.table.indexAt(pos)
        if not index.isValid() or not self.can_interact():
            return
        i = self.model.solve_index(index.row())
        self.solve_selected.emit(i)
        m = QMenu(self)
        for label, pen in ((tr('Nessuna penalità'), 0), ("+2", 2000), ("DNF", -1)):
            a = QAction(label, m)
            a.triggered.connect(lambda _=False, p=pen: self.penalty_request.emit(i, p))
            m.addAction(a)
        m.addSeparator()
        for label, what in ((tr('Copia tempo'), "time"), (tr('Copia scramble'), "scramble")):
            a = QAction(label, m)
            a.triggered.connect(lambda _=False, w=what: self.copy_request.emit(i, w))
            m.addAction(a)
        m.addSeparator()
        a = QAction(tr('Elimina solve...'), m)
        a.triggered.connect(lambda: self.delete_request.emit(i))
        m.addAction(a)
        m.exec(self.table.viewport().mapToGlobal(pos))
