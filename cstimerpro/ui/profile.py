"""Profilo: riepilogo del periodo (giorno/settimana/mese/anno), record personali
con storico, andamento nel tempo, confronto tra periodi e attività."""

from __future__ import annotations

import math
from datetime import date, datetime, timedelta

import numpy as np
from PyQt6.QtCore import QDate, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QPixmap
from PyQt6.QtWidgets import (QAbstractItemView, QBoxLayout, QComboBox, QDateEdit, QDialog, QFrame, QGridLayout,
                             QHBoxLayout, QHeaderView, QLabel, QPushButton, QScrollArea, QSizePolicy,
                             QStackedWidget, QTableWidget, QTableWidgetItem, QToolButton, QVBoxLayout,
                             QWidget)

from .. import analysis as A
from ..events import EVENT_ORDER, get_event
from ..progress import STREAK_LEVELS, streak_state
from ..timefmt import PEN_PLUS2
from .charts import (BarChart, CalendarHeatmap, ChartSeries, ChartTheme, HistGroup, HistogramChart,
                     SessionChart, TimeLineChart, TimeSeries, fmt_count, fmt_date, fmt_trend)
from .icons import event_icon, ui_icon
from .personal import Flame
from .session_chart import MetricPills, TrendPill, progressive_pb
from .stage import Segmented
from .widgets import panel, separate_window_flags, show_full_screen

PAGES = [("summary", "Riepilogo", "dashboard"), ("records", "Record", "trophy"),
         ("trend", "Andamento", "chart"), ("compare", "Confronto", "sort"), ("activity", "Attività", "calendar")]


# ================================================================================ utilità
def pct(v: float, digits: int = 1, sign: bool = False) -> str:
    if v is None or not math.isfinite(v):
        return "-"
    s = f"{abs(v):.{digits}f}".replace(".", ",")
    if sign:
        s = ("+" if v > 0 else "−" if v < 0 else "") + s
    return s + "%"


def span_text(ms: float) -> str:
    if not ms or not math.isfinite(ms):
        return "0 min"
    mins = int(ms // 60000)
    h, m = divmod(mins, 60)
    if h:
        return f"{h} h {m:02d} min"
    return f"{m} min" if m else f"{int(ms // 1000)} s"


def day_text(ordinal: int, weekday: bool = True) -> str:
    d = date.fromordinal(ordinal)
    wd = f"{A.WEEKDAYS[d.weekday()]} " if weekday else ""
    return f"{wd}{d.day} {A.MONTHS[d.month - 1]} {d.year}"


def plural(n: int, one: str, many: str) -> str:
    return f"{fmt_count(n)} {one if n == 1 else many}"


MAIN_KINDS = ("single", "mo3", "ao5", "ao12")          # i record "da gara"
LONG_KINDS = ("ao50", "ao100", "ao1000")               # medie lunghe: migliorano a piccoli passi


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


# ================================================================================ finestra
class ProfileWindow(QDialog):
    def __init__(self, main, page: str = "records", embedded: bool = False):
        # finestra separata senza genitore: pulsante suo nella barra delle applicazioni
        super().__init__(main if embedded else None)
        self.main = main
        self.embedded = embedded
        if embedded:
            self.setWindowFlags(Qt.WindowType.Widget)
            self.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Ignored)
        else:
            self.setWindowFlags(separate_window_flags())
            self.setWindowIcon(main.windowIcon())
        s = main.settings
        self.millis, self.sep = s["millis"], s["decimal_sep"]
        self.theme = ChartTheme(s["colors"])
        self.muted = s.color("text_muted")
        self.setWindowTitle("Profilo")
        from .loading import Skeleton, POOL, snapshot, profile_data
        if not embedded:
            self.resize(1360, 900)
        self._requested_page = page
        self._shell = QVBoxLayout(self)
        self._shell.setContentsMargins(0, 0, 0, 0)
        self._skeleton = Skeleton()
        self._shell.addWidget(self._skeleton)
        self._cache_key = (main.data_revision, self.millis,
                           tuple((id(v), v.name, len(v.solves)) for v in main.store.sessions))
        cached = getattr(main, '_profile_cache', None)
        self._poll = QTimer(self, interval=25, timeout=self._loaded)
        if cached and cached[0] == self._cache_key:
            self._future = None
            self._cached = cached[1]
        else:
            self._future = None
            self._cached = None
        QTimer.singleShot(0, self._start_loading)
        self.finished.connect(lambda _: self._poll.stop())

    def _start_loading(self):
        from .loading import POOL, snapshot, profile_data
        if self._cached is None:
            self._future = POOL.submit(profile_data, snapshot(self.main.store.sessions), self.millis)
        self._poll.start()

    def _loaded(self):
        if self._future is not None and not self._future.done():
            return
        self._poll.stop()
        try:
            result = self._future.result() if self._future is not None else self._cached
        except Exception as e:
            label = QLabel('Impossibile caricare i dati: ' + str(e))
            label.setWordWrap(True)
            self._shell.addWidget(label)
            self._skeleton.hide()
            return
        self.main._profile_cache = (self._cache_key, result)
        self.data, self.pbs = result
        self._skeleton.hide()
        self._skeleton.deleteLater()
        self._populate()

    def _populate(self):
        main = self.main
        s = main.settings
        page = self._requested_page
        self.events = [e for e in EVENT_ORDER if e in self.data]
        cur = main.store.current.event
        self.event = cur if cur in self.events else (self.events[0] if self.events else cur)

        content = QWidget()
        self._shell.addWidget(content)
        root = QVBoxLayout(content)
        root.setContentsMargins(12, 10, 12, 10)
        root.setSpacing(9)
        root.addWidget(self._header())
        nav_host = QWidget()
        self._nav_grid = QGridLayout(nav_host)
        self._nav_grid.setContentsMargins(0, 0, 0, 0)
        self._nav_grid.setSpacing(6)
        self.nav = Segmented(PAGES)
        self.nav.set_icon_colors(self.muted, s.color("text"))
        for b in self.nav.buttons.values():
            b.setMinimumWidth(0)
        self.nav.changed.connect(self.show_page)
        self._event_host = QWidget()
        event_row = QHBoxLayout(self._event_host)
        event_row.setContentsMargins(0, 0, 0, 0)
        self.event_label = QLabel("Evento")
        self.event_label.setProperty("hint", True)
        event_row.addWidget(self.event_label)
        self.event_combo = QComboBox()
        self.event_combo.setIconSize(QSize(20, 20))
        cols = main._icon_colors()
        for e in self.events:
            self.event_combo.addItem(event_icon(e, cols), get_event(e).name, e)
        self.event_combo.setCurrentIndex(max(0, self.event_combo.findData(self.event)))
        self.event_combo.setMinimumWidth(160)
        self.event_combo.currentIndexChanged.connect(self._event_changed)
        event_row.addWidget(self.event_combo)
        event_row.addStretch(1)
        root.addWidget(nav_host)
        self.stack = QStackedWidget()
        root.addWidget(self.stack, 1)
        self.pages = {}
        self._factories = dict(summary=SummaryPage, records=RecordsPage, trend=TrendPage,
                               compare=ComparePage, activity=ActivityPage)
        # niente resize qui: la finestra è già ingrandita o a schermo intero (lo annullerebbe)
        self.show_page(page)
        self._layout_shell()

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if hasattr(self, '_nav_grid'):
            self._layout_shell()

    def _layout_shell(self):
        """Intestazione e navigazione tornano su una riga nello spazio ampio."""
        wide = self.width() >= 1220
        if getattr(self, '_header_wide', None) != wide:
            self._header_wide = wide
            parts = [self._header_intro, self._header_actions]
            if self._header_facts is not None:
                parts.append(self._header_facts)
            for part in parts:
                self._header_grid.removeWidget(part)
            if wide:
                self._header_grid.addWidget(self._header_intro, 0, 0)
                if self._header_facts is not None:
                    self._header_grid.addWidget(self._header_facts, 0, 1)
                self._header_grid.addWidget(self._header_actions, 0, 2)
                for col, stretch in enumerate((3, 5, 3)):
                    self._header_grid.setColumnStretch(col, stretch)
            else:
                self._header_grid.addWidget(self._header_intro, 0, 0)
                self._header_grid.addWidget(self._header_actions, 0, 1)
                if self._header_facts is not None:
                    self._header_grid.addWidget(self._header_facts, 1, 0, 1, 2)
                self._header_grid.setColumnStretch(0, 1)
                self._header_grid.setColumnStretch(1, 0)
                self._header_grid.setColumnStretch(2, 0)
        nav_wide = self.width() >= 1100
        if getattr(self, '_nav_wide', None) != nav_wide:
            self._nav_wide = nav_wide
            self._nav_grid.removeWidget(self.nav)
            self._nav_grid.removeWidget(self._event_host)
            self._nav_grid.addWidget(self.nav, 0, 0)
            if nav_wide:
                self._nav_grid.addWidget(self._event_host, 0, 1)
            else:
                self._nav_grid.addWidget(self._event_host, 1, 0)
            self._nav_grid.setColumnStretch(0, 1)
            self._nav_grid.setColumnStretch(1, 0)

    # -- intestazione ---------------------------------------------------------------
    def _header(self) -> QFrame:
        p = panel()
        self._header_grid = QGridLayout(p)
        self._header_grid.setContentsMargins(12, 8, 12, 8)
        self._header_grid.setSpacing(8)
        self._header_intro = QWidget()
        intro = QHBoxLayout(self._header_intro)
        intro.setContentsMargins(0, 0, 0, 0)
        intro.setSpacing(10)
        avatar = QLabel()
        avatar.setFixedSize(44, 44)
        c = self.theme
        avatar.setStyleSheet(f"background: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 {c.accent.name()}, "
                             f"stop:1 {c.accent2.name()}); border-radius: 22px;")
        avatar.setPixmap(ui_icon("user", "#ffffff").pixmap(28, 28))
        avatar.setAlignment(Qt.AlignmentFlag.AlignCenter)
        intro.addWidget(avatar)
        col = QVBoxLayout()
        col.setSpacing(0)
        self.profile_name = title_label(self.main.personal.data['name'] or 'Il tuo profilo', 5)
        self.profile_name.setTextFormat(Qt.TextFormat.PlainText)
        col.addWidget(self.profile_name)
        self.profile_bio = QLabel(self.main.personal.data['bio'])
        self.profile_bio.setTextFormat(Qt.TextFormat.PlainText)
        self.profile_bio.setWordWrap(True)
        col.addWidget(self.profile_bio)
        self.profile_avatar = avatar
        self._update_personal_header()
        all_ed = self.data["all"]
        if all_ed.n:
            first = fmt_date(float(all_ed.dates.min()))
            st = A.streaks(set(all_ed.days.tolist()), date.today().toordinal())
            sub = QLabel(f"Cubi dal {first}  ·  {len(self.events)} eventi  ·  serie più lunga {st['longest']} giorni")
        else:
            sub = QLabel("Ancora nessuna solve registrata")
        sub.setProperty("hint", True)
        sub.setWordWrap(True)
        col.addWidget(sub)
        intro.addLayout(col, 1)
        self._header_facts = None
        if all_ed.n:
            st = A.streaks(set(all_ed.days.tolist()), date.today().toordinal())
            facts = [("SOLVE", fmt_count(all_ed.n)),
                     ("TEMPO DI CUBO", span_text(float(all_ed.raws.sum()))),
                     ("GIORNI ATTIVI", fmt_count(len(set(all_ed.days.tolist())))),
                     ("SERIE ATTUALE", f"{st['current']} g")]
            fact_cards = []
            for cap, val in facts:
                box = QWidget()
                box_lay = QVBoxLayout(box)
                box_lay.setContentsMargins(0, 0, 0, 0)
                box_lay.setSpacing(0)
                box_lay.addWidget(heading(cap))
                box_lay.addWidget(title_label(val, 3))
                fact_cards.append(box)
            self._header_facts = ResponsiveRow(4, 125)
            for fact in fact_cards:
                self._header_facts.addWidget(fact)
        self._header_actions = QWidget()
        actions = QHBoxLayout(self._header_actions)
        actions.setContentsMargins(0, 0, 0, 0)
        actions.setSpacing(8)
        actions.addStretch(1)
        personal = QPushButton('Modifica profilo · Obiettivi')
        personal.clicked.connect(self._edit_personal)
        actions.addWidget(personal)
        close = QPushButton("Torna al timer" if self.embedded else "Chiudi")
        close.clicked.connect(self.accept)
        close.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        actions.addWidget(close)
        return p

    def _update_personal_header(self):
        data = self.main.personal.data
        self.profile_name.setText(data['name'] or 'Il tuo profilo')
        self.profile_bio.setText(data['bio'])
        self.profile_bio.setVisible(bool(data['bio']))
        pixmap = QPixmap(data['avatar'])
        if not pixmap.isNull():
            self.profile_avatar.setPixmap(pixmap.scaled(44, 44, Qt.AspectRatioMode.KeepAspectRatio,
                                                       Qt.TransformationMode.SmoothTransformation))
        else:
            self.profile_avatar.setPixmap(ui_icon('user', '#ffffff').pixmap(28, 28))

    def _edit_personal(self):
        from .personal import PersonalDialog
        # figlia del profilo: resta sopra alla finestra del profilo
        PersonalDialog(self.main, parent=self).exec()
        self._update_personal_header()

    def keyPressEvent(self, e):
        if e.key() == Qt.Key.Key_F11:
            if self.embedded:
                self.main.set_view_fullscreen(not self.main.isFullScreen())
            elif self.isFullScreen():
                self.showMaximized()
            else:
                show_full_screen(self)
            return
        super().keyPressEvent(e)

    def _ensure_page(self, key):
        if key not in self.pages:
            self.pages[key] = self._factories[key](self)
            self.stack.addWidget(self.pages[key])
        return self.pages[key]

    # -- navigazione ------------------------------------------------------------------
    def show_page(self, key: str):
        self._ensure_page(key)
        self.nav.set_value(key)
        self.stack.setCurrentWidget(self.pages[key])
        self.pages[key].refresh()

    def _event_changed(self, i: int):
        self.event = self.event_combo.itemData(i)
        self.stack.currentWidget().refresh()

    def show_day(self, ordinal: int):
        self._ensure_page("summary").set_period("day", datetime.combine(date.fromordinal(ordinal), datetime.min.time()))
        self.show_page("summary")

    # -- formattazione ----------------------------------------------------------------
    def fmt(self, v: float) -> str:
        from .session_panel import fmt_value
        return fmt_value(v, self.millis, self.sep)

    def ed(self, event: str | None = None) -> A.EventData | None:
        return self.data.get(event or self.event)

    def session_name(self, ed: A.EventData, idx: int) -> str:
        return ed.sessions[idx].name if 0 <= idx < len(ed.sessions) else "-"


# ================================================================================ riepilogo del periodo
class SummaryPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        self.kind = "month"
        self.start = A.period_start("month", datetime.now())
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        ctrl_host = QWidget()
        ctrl = QBoxLayout(QBoxLayout.Direction.TopToBottom, ctrl_host)
        ctrl.setContentsMargins(0, 0, 0, 0)
        ctrl.setSpacing(8)
        self._ctrl_layout = ctrl
        period_row = QHBoxLayout()
        self.seg = Segmented([("day", "Giorno", None), ("week", "Settimana", None), ("month", "Mese", None),
                              ("year", "Anno", None)], compact=True)
        for b in self.seg.buttons.values():
            b.setMinimumWidth(0)
        self.seg.set_value(self.kind)
        self.seg.changed.connect(self._switch_kind)
        ctrl.addWidget(self.seg)
        self.btn_prev = QToolButton()
        self.btn_next = QToolButton()
        for b, txt, d in ((self.btn_prev, "‹", -1), (self.btn_next, "›", 1)):
            b.setText(txt)
            b.setFixedSize(38, 34)
            f = b.font()
            f.setPointSizeF(f.pointSizeF() + 6)
            b.setFont(f)
            b.setToolTip("Periodo precedente" if d < 0 else "Periodo successivo")
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.clicked.connect(lambda _=False, k=d: self.set_period(self.kind, A.shift_period(self.kind, self.start, k)))
        period_row.addWidget(self.btn_prev)
        self.period_label = title_label("", 3)
        self.period_label.setMinimumWidth(0)
        self.period_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        period_row.addWidget(self.period_label, 1)
        period_row.addWidget(self.btn_next)
        today = QPushButton("Oggi")
        today.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        today.clicked.connect(lambda: self.set_period(self.kind, A.period_start(self.kind, datetime.now())))
        period_row.addWidget(today)
        ctrl.addLayout(period_row)
        outer.addWidget(ctrl_host)
        outer.addSpacing(8)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)

        # frasi di riepilogo
        hp = panel()
        hl = QVBoxLayout(hp)
        hl.setContentsMargins(20, 16, 20, 16)
        hl.setSpacing(6)
        self.lead = title_label("", 5)
        hl.addWidget(self.lead)
        self.bullets = QLabel()
        self.bullets.setTextFormat(Qt.TextFormat.RichText)
        self.bullets.setWordWrap(True)
        f = self.bullets.font()
        f.setPointSizeF(f.pointSizeF() + 1.5)
        self.bullets.setFont(f)
        hl.addWidget(self.bullets)
        v.addWidget(hp)

        self.t_solves = StatTile("SOLVE")
        self.t_time = StatTile("TEMPO DI CUBO")
        self.t_days = StatTile("GIORNI ATTIVI")
        self.t_pb = StatTile("RECORD BATTUTI")
        self.t_mean = StatTile("MEDIA")
        responsive_row(v, [self.t_solves, self.t_time, self.t_days, self.t_pb, self.t_mean], 5, 150)

        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        tl.addWidget(heading("PER EVENTO"))
        self.ev_table = make_table(["Evento", "Solve", "Media", "Mediana", "σ", "Singolo", "ao5", "ao12",
                                    "vs solito", "PB"])
        tl.addWidget(self.ev_table)
        tl.addStretch(1)
        self.activity = BarChart()
        self.activity.set_theme(win.theme)
        responsive_row(v, [tp, chart_panel("ATTIVITÀ NEL PERIODO", self.activity, 220)], 2, 425)

        self.hist = HistogramChart()
        self.hist.set_theme(win.theme)
        self.hist.fmt = win.fmt
        self.hist_panel = chart_panel("DISTRIBUZIONE: PERIODO E SOLITO", self.hist, 250)
        pp = panel()
        pl = QVBoxLayout(pp)
        pl.setContentsMargins(14, 10, 14, 12)
        pl.addWidget(heading("RECORD BATTUTI NEL PERIODO"))
        self.pb_table = make_table(["Evento", "Categoria", "Record", "Prima del periodo", "Guadagno", "Volte",
                                    "Ultimo"])
        pl.addWidget(self.pb_table)
        self.pb_empty = QLabel("Nessun nuovo record in questo periodo.")
        self.pb_empty.setProperty("hint", True)
        pl.addWidget(self.pb_empty)
        pl.addStretch(1)
        responsive_row(v, [self.hist_panel, pp], 2, 425)
        v.addStretch(1)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        direction = (QBoxLayout.Direction.LeftToRight if self.width() >= 1100 else
                     QBoxLayout.Direction.TopToBottom)
        if self._ctrl_layout.direction() != direction:
            self._ctrl_layout.setDirection(direction)

    @staticmethod
    def _pb_count(pbs) -> str:
        n_main = sum(1 for r in pbs if r.kind in MAIN_KINDS)
        n_long = len(pbs) - n_main
        if not pbs:
            return "-"
        return f"{n_main}" + (f" (+{n_long})" if n_long else "")

    def _switch_kind(self, kind: str):
        # si resta sul periodo che contiene oggi, se era quello mostrato
        now = datetime.now()
        cur = self.start <= now < A.shift_period(self.kind, self.start, 1)
        self.set_period(kind, now if cur else self.start)

    def set_period(self, kind: str, start: datetime):
        self.kind = kind
        self.start = A.period_start(kind, start)
        self.seg.set_value(kind)
        self.refresh()

    def refresh(self):
        win = self.win
        th = win.theme
        F = win.fmt
        from .loading import run_latest
        data, kind, start, millis = win.data, self.kind, self.start, win.millis
        self.lead.setText('')
        self.bullets.setText('')
        run_latest(self, lambda: A.period_report(data, kind, start, millis), self._render_report)

    def _render_report(self, rep):
        win = self.win
        th = win.theme
        F = win.fmt
        now = datetime.now()
        self.btn_next.setEnabled(rep["end"] <= now)
        label = rep["label"]
        self.period_label.setText(label[:1].upper() + label[1:])
        cur = rep["is_current"]
        lead = {"day": "Oggi hai", "week": "Questa settimana hai", "month": "Questo mese hai",
                "year": "Quest'anno hai"}[self.kind] if cur else {
            "day": f"Il {self.start.day} {A.MONTHS[self.start.month - 1]} hai",
            "week": f"Nella settimana {label} hai", "month": f"A {label} hai", "year": f"Nel {label} hai"}[self.kind]
        if self.kind == "day" and self.start.date() == (now - timedelta(days=1)).date():
            lead = "Ieri hai"
        evs = rep["events"]
        main_ev = win.event if win.event in evs and evs[win.event]["n"] else A.main_event(rep)
        b = []
        acc = th.text.name()
        good, bad = th.good.name(), th.bad.name()

        def B(x):
            return f"<b style='color:{acc}'>{x}</b>"

        if rep["n"] == 0:
            self.lead.setText(lead.replace(" hai", ":").replace("Oggi:", "Oggi") + " nessuna solve")
            msg = "Nessuna solve in questo periodo."
            if rep["prev_n"]:
                msg += f" Nel periodo precedente ({rep['prev_label']}) ne avevi fatte {fmt_count(rep['prev_n'])}."
            self.bullets.setText(msg)
        else:
            self.lead.setText(lead + ":")
            line = f"fatto {B(fmt_count(rep['n']) + ' solve')}"
            if self.kind != "day":
                line += f" in {B(str(rep['days_active']) + (' giorno' if rep['days_active'] == 1 else ' giorni'))}"
            line += f", circa {span_text(rep['time'])} di risoluzione"
            if rep["prev_n"]:
                ch = (rep["n"] - rep["prev_n"]) / rep["prev_n"] * 100
                col = good if ch >= 0 else bad
                line += (f" (<span style='color:{col}'>{pct(ch, 0, sign=True)}</span> rispetto a "
                         f"{rep['prev_label']})")
            b.append(line)
            for ev in [e for e in EVENT_ORDER if e in evs]:
                p = evs[ev]
                name = get_event(ev).name
                pbs = p["pbs"]
                if pbs:
                    by_kind = {}
                    for rec in pbs:
                        by_kind.setdefault(rec.kind, []).append(rec)

                    def parts(kinds):
                        out = []
                        for k in kinds:
                            if k in by_kind:
                                n = len(by_kind[k])
                                lab = "singolo" if k == "single" else k
                                out.append(f"{lab} {B(F(by_kind[k][-1].value))}" + (f" ({n} volte)" if n > 1 else ""))
                        return out
                    main = parts(MAIN_KINDS)
                    n_main = sum(len(by_kind.get(k, [])) for k in MAIN_KINDS)
                    n_long = sum(len(by_kind.get(k, [])) for k in LONG_KINDS)
                    if main:
                        line = (f"migliorato il PB {B(plural(n_main, 'volta', 'volte'))} sul {name}: "
                                + ", ".join(main))
                        if n_long:
                            line += f"; medie lunghe migliorate {plural(n_long, 'volta', 'volte')} (" \
                                    + ", ".join(parts(LONG_KINDS)) + ")"
                    else:
                        line = (f"migliorato le medie lunghe sul {name} {B(plural(n_long, 'volta', 'volte'))}: "
                                + ", ".join(parts(LONG_KINDS)))
                    b.append(line)
            for ev in [e for e in EVENT_ORDER if e in evs]:
                p = evs[ev]
                d = p["describe"]
                if d["ok"] < 5:
                    continue
                name = get_event(ev).name
                line = f"sul {name} una media di {B(F(d['mean']))}"
                if math.isfinite(p["vs_base"]):
                    better = p["vs_base"] >= 0
                    col = good if better else bad
                    line += (f", <span style='color:{col}; font-weight:600'>{pct(p['vs_base'])} "
                             f"{'meglio' if better else 'peggio'}</span> del solito ({F(p['base_mean'])})")
                    if p["below_base"]:
                        line += (f"; {B(fmt_count(p['below_base']) + ' solve')} sotto la tua media abituale "
                                 f"({pct(p['below_base'] / max(1, d['ok']) * 100, 0)})")
                b.append(line)
                if math.isfinite(p["sd_vs_base"]) and abs(p["sd_vs_base"]) >= 3 and d["ok"] >= 10:
                    reg = p["sd_vs_base"] > 0
                    b.append(f"sul {name} sei stato {B(pct(abs(p['sd_vs_base']), 0))} "
                             f"{'più costante' if reg else 'meno costante'} del solito (σ {F(d['sd'])} contro "
                             f"{F(p['base_sd'])})")
            if rep["busiest_day"] and self.kind != "day":
                o, n = rep["busiest_day"]
                b.append(f"giornata più attiva: {B(day_text(o))} con {fmt_count(n)} solve")
            dnf = sum(p["describe"]["dnf"] for p in evs.values())
            p2 = sum(p["describe"]["plus2"] for p in evs.values())
            if dnf or p2:
                b.append(f"DNF: {dnf} ({pct(dnf / rep['n'] * 100)}), +2: {p2}")
            if cur and rep["streak"] >= 2:
                b.append(f"una serie di {B(str(rep['streak']) + ' giorni')} consecutivi con almeno una solve")
            self.bullets.setText("<ul style='margin-left:-18px; line-height:150%'>"
                                 + "".join(f"<li style='margin-bottom:4px'>{x}</li>" for x in b) + "</ul>")

        # riquadri
        prev_n = rep["prev_n"]
        d_n = (rep["n"] - prev_n) / prev_n * 100 if prev_n else math.nan
        self.t_solves.set(fmt_count(rep["n"]), f"{pct(d_n, 0, sign=True)} vs periodo precedente"
                          if prev_n else "", None if not prev_n else d_n >= 0, f"prima: {fmt_count(prev_n)}", th)
        self.t_time.set(span_text(rep["time"]), "", None, f"prima: {span_text(rep['prev_time'])}", th)
        n_days = (rep["end"] - rep["start"]).days
        self.t_days.set(f"{rep['days_active']} / {n_days}" if self.kind != "day" else
                        ("sì" if rep["days_active"] else "no"), "", None,
                        plural(rep["sessions"], "sessione usata", "sessioni usate"), th)
        all_pbs = [r for p in evs.values() for r in p["pbs"]]
        n_main = sum(1 for r in all_pbs if r.kind in MAIN_KINDS)
        n_long = len(all_pbs) - n_main
        kinds = sorted({r.kind for r in all_pbs if r.kind in MAIN_KINDS}, key=A.PB_KINDS.index)
        sub = ", ".join(A.KIND_LABELS[k] for k in kinds) or "singolo, mo3, ao5, ao12: nessuno"
        if n_long:
            sub += f"  ·  più {n_long} sulle medie lunghe"
        self.t_pb.set(fmt_count(n_main), "", None, sub, th, caption="RECORD BATTUTI")
        if main_ev and main_ev in evs:
            p = evs[main_ev]
            d = p["describe"]
            vs = p["vs_base"]
            self.t_mean.set(F(d["mean"]), (f"{pct(vs)} {'meglio' if vs >= 0 else 'peggio'} del solito"
                                           if math.isfinite(vs) else ""), None if not math.isfinite(vs) else vs >= 0,
                            f"solito {F(p['base_mean'])}" if math.isfinite(p["base_mean"]) else "", th,
                            caption=f"MEDIA {get_event(main_ev).short_name.upper()}")
        else:
            self.t_mean.set("-", "", None, "", th, caption="MEDIA")

        # tabella per evento
        rows, colors = [], {}
        for ev in [e for e in EVENT_ORDER if e in evs]:
            p = evs[ev]
            d = p["describe"]
            if p["n"] == 0:
                continue
            vs = p["vs_base"]
            r = len(rows)
            if d["ok"] < 5:
                vs = math.nan
            rows.append([get_event(ev).short_name, fmt_count(p["n"]), F(d["mean"]), F(d["median"]), F(d["sd"]),
                         F(d["best"]), F(p["ao5_best"]), F(p["ao12_best"]),
                         pct(vs, 1, sign=True) if math.isfinite(vs) else "-", self._pb_count(p["pbs"])])
            if math.isfinite(vs):
                colors[(r, 8)] = th.good if vs >= 0 else th.bad
            if any(x.kind == "single" for x in p["pbs"]):
                colors[(r, 5)] = th.pb
        fill_table(self.ev_table, rows or [["Nessuna solve", "", "", "", "", "", "", "", "", ""]], colors=colors,
                   bold_cols=(2,))

        # attività
        labels = rep["activity_labels"]
        titles = None
        if self.kind == "day":
            titles = [f"ore {h}:00–{h}:59" for h in range(24)]
        elif self.kind in ("week", "month"):
            titles = [day_text((self.start + timedelta(days=i)).toordinal()) for i in range(len(labels))]
        else:
            titles = [f"{A.MONTHS[i]} {self.start.year}" for i in range(12)]
        self.activity.set_data(labels, rep["activity"], th.accent, titles=titles)

        # distribuzione dell'evento principale: periodo contro il solito
        ed = win.ed(main_ev) if main_ev else None
        if ed is not None:
            s_ts, e_ts = rep["start"].timestamp(), rep["end"].timestamp()
            cur_v = ed.vals[ed.mask(s_ts, e_ts)]
            b_ts = (rep["start"] - timedelta(days=A.BASELINE_DAYS[self.kind])).timestamp()
            base_m = ed.mask(b_ts, s_ts)
            if int(np.isfinite(ed.vals[base_m]).sum()) < A.BASELINE_MIN:
                base_m = ed.dates < s_ts
            base_v = ed.vals[base_m]
            edges = A.hist_bins([cur_v, base_v])
            groups = [HistGroup("periodo", th.accent, A.histogram(cur_v, edges), int(np.isfinite(cur_v).sum()))]
            if np.isfinite(base_v).any():
                groups.append(HistGroup("solito", th.alpha(th.muted, 0.75), A.histogram(base_v, edges),
                                        int(np.isfinite(base_v).sum())))
            ok = cur_v[np.isfinite(cur_v)]
            markers = [("media periodo", float(ok.mean()), th.text)] if ok.size else []
            self.hist.set_data(edges, groups, percent=True, markers=markers)
            self.hist_panel.head.setText(
                f"DISTRIBUZIONE {get_event(main_ev).short_name.upper()}: PERIODO E SOLITO")
        else:
            self.hist.set_data(np.zeros(0), [])

        # record battuti: una riga per evento e categoria (le medie lunghe migliorano a piccoli passi)
        rows, colors = [], {}
        for ev in [e for e in EVENT_ORDER if e in evs]:
            by_kind = {}
            for r in evs[ev]["pbs"]:
                by_kind.setdefault(r.kind, []).append(r)
            for k in A.PB_KINDS:
                recs = by_kind.get(k)
                if not recs:
                    continue
                first, last = recs[0], recs[-1]
                gain = first.prev - last.value if math.isfinite(first.prev) else math.nan
                rows.append([get_event(ev).short_name, A.KIND_LABELS[k], F(last.value),
                             F(first.prev) if math.isfinite(first.prev) else "primo",
                             ("−" + F(gain)) if math.isfinite(gain) else "-", str(len(recs)),
                             fmt_date(last.date, True)])
                colors[(len(rows) - 1, 2)] = th.pb
        self.pb_empty.setVisible(not rows)
        self.pb_table.setVisible(bool(rows))
        if rows:
            fill_table(self.pb_table, rows, max_visible=9, colors=colors, bold_cols=(2,))


# ================================================================================ record
class RecordsPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        self.kind = "single"
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        sc, v = scroll_page()
        outer.addWidget(sc)
        self.cards: dict[str, StatTile] = {}
        for i, k in enumerate(A.PB_KINDS):
            t = StatTile(A.KIND_LABELS[k].upper(), big=17)
            t.setCursor(Qt.CursorShape.PointingHandCursor)
            t.setToolTip("Clic per vedere lo storico di questo record")
            t.clicked.connect(lambda k=k: self.select(k))
            self.cards[k] = t
        self.total = StatTile("SOLVE TOTALI", big=17)
        responsive_row(v, [*self.cards.values(), self.total], 4, 205)
        self.chart = TimeLineChart()
        self.chart.set_theme(win.theme)
        self.chart.fmt = win.fmt
        self.chart_panel = chart_panel("STORICO", self.chart, 320)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        self.table_head = heading("STORICO DEI RECORD")
        tl.addWidget(self.table_head)
        self.table = make_table(["Data", "Tempo", "Miglioramento", "Sessione", "Solve"])
        tl.addWidget(self.table, 1)
        responsive_row(v, [self.chart_panel, tp], 2, 425)
        ap = panel()
        al = QVBoxLayout(ap)
        al.setContentsMargins(14, 10, 14, 12)
        al.addWidget(heading("RECORD DI TUTTI GLI EVENTI"))
        self.all_table = make_table(["Evento", "Singolo", "mo3", "ao5", "ao12", "ao50", "ao100", "ao1000", "Solve"])
        al.addWidget(self.all_table)
        v.addWidget(ap)
        v.addStretch(1)

    def select(self, kind: str):
        self.kind = kind
        self.refresh()

    def refresh(self):
        win = self.win
        th = win.theme
        F = win.fmt
        ed = win.ed()
        pbs = win.pbs.get(win.event, {})
        now = datetime.now().timestamp()
        for k, t in self.cards.items():
            recs = pbs.get(k, [])
            t.set_selected(k == self.kind, th)
            if not recs:
                need = "" if k == "single" else f"servono {k[2:]} solve di fila in una sessione"
                t.set("-", "", None, need, th)
                continue
            r = recs[-1]
            days = int((now - r.date) // 86400)
            ago = "oggi" if days == 0 else ("ieri" if days == 1 else f"{days} giorni fa")
            t.set(F(r.value), f"{fmt_date(r.date)}  ·  {ago}", None,
                  f"{win.session_name(ed, r.session)}, solve {r.pos + 1}  ·  migliorato {len(recs)} "
                  f"{'volta' if len(recs) == 1 else 'volte'}", th)
            t.value.setStyleSheet(f"color: {th.pb.name()};")
        if ed is not None:
            d_ok = int(np.isfinite(ed.vals).sum())
            self.total.set(fmt_count(ed.n), f"{fmt_count(ed.n - d_ok)} DNF", None,
                           f"{span_text(float(ed.raws.sum()))} di risoluzione  ·  "
                           + plural(len([s for s in ed.sessions if s.solves]), "sessione", "sessioni"), th)
        recs = pbs.get(self.kind, [])
        label = A.KIND_LABELS[self.kind]
        self.chart_panel.head.setText(f"STORICO {label.upper()}  ·  {get_event(win.event).name.upper()}")
        self.table_head.setText(f"STORICO {label.upper()}: {len(recs)} RECORD")
        notes = []
        for r in recs:
            gain = r.prev - r.value
            notes.append((f"migliorato di {F(gain)}\n" if math.isfinite(gain) else "primo record\n")
                         + f"{win.session_name(ed, r.session)}, solve {r.pos + 1}")
        series = [TimeSeries(label, th.pb, np.array([r.date for r in recs]), np.array([r.value for r in recs]),
                             "step", notes)] if recs else []
        self.chart.set_series(series, x_end=now, robust=False)
        rows, colors = [], {}
        for r in reversed(recs):
            gain = r.prev - r.value
            rows.append([fmt_date(r.date, True), F(r.value), ("−" + F(gain)) if math.isfinite(gain) else "primo",
                         win.session_name(ed, r.session), str(r.pos + 1)])
            colors[(len(rows) - 1, 1)] = th.pb
        fill_table(self.table, rows or [["-", "", "", "", ""]], max_visible=11, colors=colors, bold_cols=(1,))
        # tutti gli eventi
        rows = []
        for ev in win.events:
            h = win.pbs.get(ev, {})
            rows.append([get_event(ev).name] + [F(h[k][-1].value) if h.get(k) else "-" for k in A.PB_KINDS]
                        + [fmt_count(win.data[ev].n)])
        fill_table(self.all_table, rows, max_visible=None, bold_cols=(1,))


# ================================================================================ andamento
class TrendPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        self.kind = "month"
        self._group_cache = {}
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        ctrl = QHBoxLayout()
        ctrl.addWidget(QLabel("Raggruppa per"))
        self.seg = Segmented([("week", "Settimana", None), ("month", "Mese", None), ("year", "Anno", None)],
                             compact=True)
        for b in self.seg.buttons.values():
            b.setMinimumWidth(0)
        self.seg.set_value(self.kind)
        self.seg.changed.connect(self._set_kind)
        ctrl.addWidget(self.seg)
        ctrl.addStretch(1)
        outer.addLayout(ctrl)
        outer.addSpacing(8)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)
        self.t_recent = StatTile("MEDIA ULTIMI 30 GIORNI")
        self.t_slope = StatTile("TENDENZA (ULTIMI 6 MESI)")
        self.t_best = StatTile("PERIODO MIGLIORE")
        self.t_year = StatTile("ULTIMI 12 MESI")
        responsive_row(v, [self.t_recent, self.t_slope, self.t_best, self.t_year], 4, 190)
        self.means = TimeLineChart()
        self.means.set_theme(win.theme)
        self.means.fmt = win.fmt
        trend_on = bool(win.main.settings["chart_trend"])
        self.means_trend = TrendPill(trend_on, small=True)
        self.means_trend.set_theme(win.theme)
        self.means_trend.setToolTip("Retta di tendenza della media per periodo "
                                    "(regressione pesata sul numero di solve)")
        self.means_trend.toggled.connect(self._trend_toggled)
        self.means_panel = chart_panel("MEDIA, MEDIANA E MIGLIOR SINGOLO PER PERIODO", self.means, 300,
                                       self.means_trend)
        v.addWidget(self.means_panel)
        self.rolling = SessionChart(compact=False)
        self.rolling.set_theme(win.theme)
        self.rolling.fmt = win.fmt
        self.rolling_pills = MetricPills(small=True)
        self.rolling_pills.set_theme(win.theme)
        self.rolling_pills.set_values(["ao50", "ao100"])
        self.rolling_pills.changed.connect(lambda _: self._refresh_rolling())
        self.rolling.set_trend(trend_on)
        self.rolling_trend = TrendPill(trend_on, small=True)
        self.rolling_trend.set_theme(win.theme)
        self.rolling_trend.toggled.connect(self._trend_toggled)
        self.rolling_pills.layout().addWidget(self.rolling_trend)
        self.rolling.setToolTip("Tutte le solve dell'evento in ordine di data. Rotellina: zoom, trascina: sposta, "
                                "doppio clic: tutto")
        rolling_panel = chart_panel("PROGRESSI SOLVE DOPO SOLVE", self.rolling, 280, self.rolling_pills)
        self.counts = BarChart()
        self.counts.set_theme(win.theme)
        self.counts_panel = chart_panel("SOLVE PER PERIODO", self.counts, 260)
        responsive_row(v, [rolling_panel, self.counts_panel], 2, 425)
        self.hist = HistogramChart()
        self.hist.set_theme(win.theme)
        self.hist.fmt = win.fmt
        self.hist_panel = chart_panel("DISTRIBUZIONE DEI TEMPI PER ANNO", self.hist, 280)
        v.addWidget(self.hist_panel)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        self.table_head = heading("DETTAGLIO PER PERIODO")
        tl.addWidget(self.table_head)
        self.table = make_table(["Periodo", "Solve", "Media", "Δ media", "Mediana", "σ", "Singolo", "ao5",
                                 "ao12", "ao100", "Tempo"])
        tl.addWidget(self.table)
        v.addWidget(tp)
        v.addStretch(1)

    def _set_kind(self, k: str):
        self.kind = k
        self.refresh()

    def _trend_toggled(self, on: bool):
        # un'unica scelta per i due grafici (e per quelli della sessione)
        for pill in (self.means_trend, self.rolling_trend):
            pill.blockSignals(True)
            pill.setChecked(on)
            pill.blockSignals(False)
        self.rolling.set_trend(on)
        self.win.main.settings.set("chart_trend", on)
        self._refresh_means()

    def _refresh_rolling(self, reset: bool = False):
        """Tutte le solve dell'evento in fila (medie calcolate dentro ogni sessione)."""
        ed = self.win.ed()
        if ed is None:
            return
        lines = {k: ed.avgs[k] for k in ("ao5", "ao12", "ao50", "ao100")}
        pb = {"single": progressive_pb(ed.vals)}
        pb.update({k: progressive_pb(a) for k, a in lines.items()})
        s = ChartSeries(key=ed.event, label=get_event(ed.event).name, vals=ed.vals, lines=lines,
                        show=set(self.rolling_pills.values()), dates=ed.dates, plus2=ed.pens == PEN_PLUS2, pb=pb)
        key = (ed.event, self.kind)
        self.rolling.set_series([s], keep_view=not reset and getattr(self, "_rolling_key", None) == key)
        self._rolling_key = key

    def _refresh_means(self):
        """Media, mediana e miglior singolo per periodo (la linea si interrompe dove mancano
        periodi), con la retta di tendenza delle medie."""
        win = self.win
        th = win.theme
        ed = win.ed()
        if ed is None:
            return
        rows = self._group_rows(ed, self.kind)
        xs = np.array([r["mid"] for r in rows])
        means = np.array([r["mean"] for r in rows])
        gap = {"week": 11, "month": 45, "year": 550}[self.kind] * 86400
        series = [
            TimeSeries("media", th.accent, xs, means, "line+dots",
                       [f"{fmt_count(r['n'])} solve  ·  {self._period_name(r)}" for r in rows], 2.4, gap),
            TimeSeries("mediana", th.palette[2], xs, np.array([r["median"] for r in rows]), "line",
                       [self._period_name(r) for r in rows], 1.6, gap),
            TimeSeries("miglior singolo", th.pb, xs, np.array([r["best"] for r in rows]), "dots",
                       [self._period_name(r) for r in rows]),
        ]
        if self.means_trend.isChecked() and rows:
            # pesi: radice del numero di solve (una media su tante solve è più affidabile)
            fit = A.linear_trend(xs, means, weights=np.sqrt([max(1, r["ok"]) for r in rows]), min_points=3)
            if fit is not None:
                slope, icpt = fit
                period_s, unit = {"week": (7 * 86400, "a settimana"), "month": (30.44 * 86400, "al mese"),
                                  "year": (365.25 * 86400, "all'anno")}[self.kind]
                ok = np.isfinite(means)
                ends = np.array([xs[ok].min(), xs[ok].max()])
                label = f"tendenza {fmt_trend(slope * period_s, win.fmt)} {unit}"
                series.append(TimeSeries(label, th.trend, ends, icpt + slope * ends, "line",
                                         ["retta della media, pesata sul numero di solve"] * 2, 2.0,
                                         pen_style=Qt.PenStyle.DashLine))
        self.means.set_series(series)

    def _period_name(self, row: dict) -> str:
        st = row["start"]
        if self.kind == "week":
            return A.period_label("week", st)
        if self.kind == "month":
            return f"{A.MONTHS[st.month - 1]} {st.year}"
        return str(st.year)

    def _group_rows(self, ed: A.EventData, kind: str) -> list[dict]:
        # I dati del profilo sono uno snapshot: cambiar evento usa un EventData diverso.
        key = (id(ed), kind, self.win.millis)
        if key not in self._group_cache:
            self._group_cache[key] = A.group_stats(ed, kind, self.win.millis)
        return self._group_cache[key]

    def refresh(self):
        win = self.win
        th = win.theme
        F = win.fmt
        ed = win.ed()
        if ed is None:
            return
        rows = self._group_rows(ed, self.kind)
        now = datetime.now()
        # riquadri
        m30 = ed.mask((now - timedelta(days=30)).timestamp(), now.timestamp() + 1)
        m60 = ed.mask((now - timedelta(days=60)).timestamp(), (now - timedelta(days=30)).timestamp())
        a, b = ed.vals[m30], ed.vals[m60]
        a, b = a[np.isfinite(a)], b[np.isfinite(b)]
        if a.size:
            if b.size:
                ch = (b.mean() - a.mean()) / b.mean() * 100
                self.t_recent.set(F(a.mean()), f"{pct(ch)} {'meglio' if ch >= 0 else 'peggio'} dei 30 giorni prima",
                                  ch >= 0, f"{fmt_count(a.size)} solve  ·  prima {F(b.mean())}", th)
            else:
                self.t_recent.set(F(a.mean()), "", None, f"{fmt_count(a.size)} solve", th)
        else:
            last = ed.dates.max()
            self.t_recent.set("-", "", None, f"ultima solve il {fmt_date(float(last))}", th)
        monthly = self._group_rows(ed, "month")
        slope = A.monthly_slope(monthly)
        if math.isfinite(slope):
            self.t_slope.set(("−" if slope < 0 else "+") + F(abs(slope)) + " al mese",
                             "stai migliorando" if slope < 0 else "stai rallentando", slope < 0,
                             "regressione sulle medie mensili (almeno 10 solve al mese)", th)
        else:
            self.t_slope.set("-", "", None, "servono almeno 3 mesi con 10 solve", th)
        good_rows = [r for r in rows if r["ok"] >= (30 if self.kind != "week" else 15)]
        if good_rows:
            best = min(good_rows, key=lambda r: r["mean"])
            self.t_best.set(F(best["mean"]), self._period_name(best), None,
                            f"media su {fmt_count(best['n'])} solve", th)
        else:
            self.t_best.set("-", "", None, "pochi dati per periodo", th)
        y12 = ed.mask((now - timedelta(days=365)).timestamp(), now.timestamp() + 1)
        y24 = ed.mask((now - timedelta(days=730)).timestamp(), (now - timedelta(days=365)).timestamp())
        c, d = ed.vals[y12], ed.vals[y24]
        c, d = c[np.isfinite(c)], d[np.isfinite(d)]
        if c.size:
            if d.size:
                ch = (d.mean() - c.mean()) / d.mean() * 100
                self.t_year.set(F(c.mean()), f"{pct(ch)} {'meglio' if ch >= 0 else 'peggio'} dell'anno prima",
                                ch >= 0, f"{fmt_count(c.size)} solve  ·  anno prima {F(d.mean())}", th)
            else:
                self.t_year.set(F(c.mean()), "", None, f"{fmt_count(c.size)} solve", th)
        else:
            self.t_year.set("-", "", None, "nessuna solve negli ultimi 12 mesi", th)
        self._refresh_means()
        self._refresh_rolling(reset=True)
        # solve per periodo: anche i periodi vuoti, così l'asse del tempo resta continuo
        by_key = {r["key"]: r for r in rows}
        keys = []
        if rows:
            k0, k1 = rows[0]["key"], rows[-1]["key"]
            keys = list(range(k0, k1 + 1, 7 if self.kind == "week" else 1))
        names, short, counts, extra = [], [], [], []
        for k in keys:
            st = A.key_start(self.kind, k)
            r = by_key.get(k)
            names.append(self._period_name({"start": st}))
            short.append(str(st.year) if self.kind == "year" else
                         (f"{A.MONTHS_SHORT[st.month - 1]} {st.year % 100:02d}" if self.kind == "month"
                          else f"{st.day}/{st.month}"))
            counts.append(r["n"] if r else 0)
            extra.append(f"media {F(r['mean'])}" if r else "nessuna solve")
        self.counts.set_data(short, counts, th.accent, titles=names, extra=extra)
        self.counts_panel.head.setText(
            {"week": "SOLVE PER SETTIMANA", "month": "SOLVE PER MESE", "year": "SOLVE PER ANNO"}[self.kind])
        # distribuzione per anno
        years = sorted(set(date.fromordinal(int(o)).year for o in ed.days.tolist()))
        groups_v = []
        for y in years:
            m = ed.mask(datetime(y, 1, 1).timestamp(), datetime(y + 1, 1, 1).timestamp())
            v = ed.vals[m]
            if np.isfinite(v).sum() >= 30:
                groups_v.append((str(y), v))
        groups_v = groups_v[-4:]
        if groups_v:
            edges = A.hist_bins([v for _, v in groups_v])
            cols = [th.alpha(th.muted, 0.8), th.palette[1], th.palette[2], th.accent][-len(groups_v):]
            groups = [HistGroup(y, c, A.histogram(v, edges), int(np.isfinite(v).sum()))
                      for (y, v), c in zip(groups_v, cols)]
            self.hist.set_data(edges, groups, percent=True)
        else:
            self.hist.set_data(np.zeros(0), [])
        # tabella
        trows, colors = [], {}
        prev_mean = None
        tab = []
        for r in rows:
            dm = (r["mean"] - prev_mean) if prev_mean is not None and math.isfinite(r["mean"]) else math.nan
            tab.append((r, dm))
            if math.isfinite(r["mean"]):
                prev_mean = r["mean"]
        for r, dm in reversed(tab):
            trows.append([self._period_name(r), fmt_count(r["n"]), F(r["mean"]),
                          (("−" if dm < 0 else "+") + F(abs(dm))) if math.isfinite(dm) else "-",
                          F(r["median"]), F(r["sd"]), F(r["best"]), F(r["ao5_best"]), F(r["ao12_best"]),
                          F(r["ao100_best"]), span_text(r["time"])])
            if math.isfinite(dm):
                colors[(len(trows) - 1, 3)] = th.good if dm < 0 else th.bad
        self.table_head.setText(f"DETTAGLIO PER {'SETTIMANA' if self.kind == 'week' else 'MESE' if self.kind == 'month' else 'ANNO'}")
        fill_table(self.table, trows, max_visible=16, colors=colors, bold_cols=(2,))


# ================================================================================ confronto tra periodi
PRESETS = [("last7", "Ultimi 7 giorni"), ("last30", "Ultimi 30 giorni"), ("last90", "Ultimi 90 giorni"),
           ("week", "Questa settimana"), ("prevweek", "Settimana scorsa"), ("month", "Questo mese"),
           ("prevmonth", "Mese scorso"), ("year", "Quest'anno"), ("prevyear", "Anno scorso"),
           ("all", "Tutto lo storico"), ("custom", "Personalizzato")]


def preset_range(key: str, first: date) -> tuple[date, date]:
    """Intervallo di giorni (inclusi) di una scelta rapida."""
    today = date.today()
    if key.startswith("last"):
        n = int(key[4:])
        return today - timedelta(days=n - 1), today
    if key in ("week", "prevweek"):
        mon = today - timedelta(days=today.weekday())
        if key == "prevweek":
            return mon - timedelta(days=7), mon - timedelta(days=1)
        return mon, today
    if key in ("month", "prevmonth"):
        m0 = today.replace(day=1)
        if key == "prevmonth":
            prev_end = m0 - timedelta(days=1)
            return prev_end.replace(day=1), prev_end
        return m0, today
    if key in ("year", "prevyear"):
        y0 = today.replace(month=1, day=1)
        if key == "prevyear":
            return y0.replace(year=today.year - 1), y0 - timedelta(days=1)
        return y0, today
    return first, today


class CalendarButton(QPushButton):
    dateChanged = pyqtSignal(QDate)

    def __init__(self):
        super().__init__()
        self._date = QDate.currentDate()
        self.setDate(self._date)
        self.clicked.connect(self.pick)

    def date(self):
        return self._date

    def setDate(self, value):
        changed = value != self._date
        self._date = value
        d = value.toPyDate()
        self.setText(f'{d.day} {A.MONTHS_SHORT[d.month-1]} {d.year}  ▾')
        if changed:
            self.dateChanged.emit(value)

    def pick(self):
        from PyQt6.QtWidgets import QCalendarWidget, QDialogButtonBox
        from PyQt6.QtCore import QLocale
        dlg = QDialog(self)
        dlg.setWindowTitle('Scegli il giorno')
        lay = QVBoxLayout(dlg)
        calendar = QCalendarWidget()
        calendar.setLocale(QLocale('it_IT'))
        calendar.setSelectedDate(self._date)
        calendar.setGridVisible(False)
        calendar.setVerticalHeaderFormat(QCalendarWidget.VerticalHeaderFormat.NoVerticalHeader)
        lay.addWidget(calendar)
        today = QPushButton('Oggi')
        today.clicked.connect(lambda: calendar.setSelectedDate(QDate.currentDate()))
        lay.addWidget(today)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        buttons.accepted.connect(dlg.accept)
        buttons.rejected.connect(dlg.reject)
        calendar.activated.connect(lambda _: dlg.accept())
        lay.addWidget(buttons)
        if dlg.exec():
            self.setDate(calendar.selectedDate())


class PeriodPicker(QFrame):
    changed = pyqtSignal()

    def __init__(self, title: str, color: QColor, preset: str, first: date, allow_prev: bool = False):
        super().__init__()
        self.setProperty("panel", True)
        self.first = first
        lay = QBoxLayout(QBoxLayout.Direction.TopToBottom, self)
        lay.setContentsMargins(12, 8, 12, 8)
        lay.setSpacing(5)
        self._picker_layout = lay
        upper = QHBoxLayout()
        upper.setSpacing(8)
        sw = QLabel()
        sw.setFixedSize(12, 12)
        sw.setStyleSheet(f"background: {color.name()}; border-radius: 3px;")
        upper.addWidget(sw)
        t = QLabel(f"<b>{title}</b>")
        upper.addWidget(t)
        self.combo = QComboBox()
        if allow_prev:
            self.combo.addItem("Periodo precedente di A (stessa durata)", "prev")
        for k, lab in PRESETS:
            self.combo.addItem(lab, k)
        self.combo.setCurrentIndex(max(0, self.combo.findData(preset)))
        upper.addWidget(self.combo, 1)
        lay.addLayout(upper)
        dates = QHBoxLayout()
        dates.setSpacing(8)
        dates.addWidget(QLabel("dal"))
        self.d0 = CalendarButton()
        self.d1 = CalendarButton()
        for d in (self.d0, self.d1):
            d.setMinimumWidth(110)
        dates.addWidget(self.d0)
        dates.addWidget(QLabel("al"))
        dates.addWidget(self.d1)
        dates.addStretch(1)
        lay.addLayout(dates)
        self._loading = False
        self.combo.currentIndexChanged.connect(self._preset)
        self.d0.dateChanged.connect(self._manual)
        self.d1.dateChanged.connect(self._manual)
        self.ref: tuple[date, date] | None = None

    def resizeEvent(self, event):
        super().resizeEvent(event)
        direction = (QBoxLayout.Direction.LeftToRight if self.width() >= 900 else
                     QBoxLayout.Direction.TopToBottom)
        if self._picker_layout.direction() != direction:
            self._picker_layout.setDirection(direction)

    def set_reference(self, ref: tuple[date, date]):
        self.ref = ref
        if self.combo.currentData() == "prev":
            self._preset()

    def _preset(self, *_):
        key = self.combo.currentData()
        if key == "custom":
            return
        if key == "prev":
            if self.ref is None:
                return
            a, b = self.ref
            n = (b - a).days + 1
            rng = (a - timedelta(days=n), a - timedelta(days=1))
        else:
            rng = preset_range(key, self.first)
        self._loading = True
        self.d0.setDate(QDate(rng[0].year, rng[0].month, rng[0].day))
        self.d1.setDate(QDate(rng[1].year, rng[1].month, rng[1].day))
        self._loading = False
        self.changed.emit()

    def _manual(self, *_):
        if self._loading:
            return
        if self.d0.date() > self.d1.date():
            self._loading = True
            if self.sender() is self.d0:
                self.d1.setDate(self.d0.date())
            else:
                self.d0.setDate(self.d1.date())
            self._loading = False
        self.combo.blockSignals(True)
        self.combo.setCurrentIndex(self.combo.findData("custom"))
        self.combo.blockSignals(False)
        self.changed.emit()

    def range(self) -> tuple[date, date]:
        a, b = self.d0.date().toPyDate(), self.d1.date().toPyDate()
        return (a, b) if a <= b else (b, a)

    def label(self) -> str:
        a, b = self.range()
        return f"{a.day} {A.MONTHS_SHORT[a.month - 1]} {a.year} – {b.day} {A.MONTHS_SHORT[b.month - 1]} {b.year}"


class ComparePage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        th = win.theme
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(8)
        first = date.fromordinal(int(win.data["all"].days.min())) if win.data["all"].n else date.today()
        self.col_a, self.col_b = th.accent, th.palette[1]
        self.pa = PeriodPicker("Periodo A", self.col_a, "month", first)
        self.pb = PeriodPicker("Periodo B", self.col_b, "prevmonth", first, allow_prev=True)
        outer.addWidget(self.pa)
        outer.addWidget(self.pb)
        self.pa.changed.connect(self._a_changed)
        self.pb.changed.connect(self.refresh)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)
        self.tiles = {}
        for key, cap in (("mean", "MEDIA"), ("median", "MEDIANA"), ("best", "MIGLIOR SINGOLO"),
                         ("ao5_best", "MIGLIOR AO5"), ("ao12_best", "MIGLIOR AO12"), ("sd", "COSTANZA (σ)")):
            t = StatTile(cap)
            self.tiles[key] = t
        responsive_row(v, list(self.tiles.values()), 6, 170)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        tl.addWidget(heading("CONFRONTO COMPLETO"))
        self.empty = QLabel()
        self.empty.setProperty("hint", True)
        self.empty.setWordWrap(True)
        tl.addWidget(self.empty)
        self.table = make_table(["", "A", "B", "Differenza"])
        tl.addWidget(self.table)
        tl.addStretch(1)
        self.hist = HistogramChart()
        self.hist.set_theme(th)
        self.hist.fmt = win.fmt
        responsive_row(v, [tp, chart_panel("DISTRIBUZIONE A CONFRONTO (% DELLE SOLVE)", self.hist, 380)], 2, 425)
        v.addStretch(1)
        self.pa._preset()
        self.pb.set_reference(self.pa.range())
        self.pb._preset()

    def _a_changed(self):
        self.pb.set_reference(self.pa.range())
        self.refresh()

    def _mask(self, ed: A.EventData, rng: tuple[date, date]):
        s = datetime.combine(rng[0], datetime.min.time()).timestamp()
        e = datetime.combine(rng[1] + timedelta(days=1), datetime.min.time()).timestamp()
        return ed.mask(s, e)

    def refresh(self):
        win = self.win
        th = win.theme
        F = win.fmt
        ed = win.ed()
        if ed is None:
            return
        ra, rb = self.pa.range(), self.pb.range()
        ma, mb = self._mask(ed, ra), self._mask(ed, rb)

        def desc(m):
            d = A.describe(ed.vals[m], win.millis, ed.raws[m], ed.pens[m], ed.dates[m])
            for k in ("ao5", "ao12", "ao100"):
                r = ed.avgs[k][m]
                r = r[np.isfinite(r)]
                d[f"{k}_best"] = float(r.min()) if r.size else math.nan
            d["days"] = len(set(ed.days[m].tolist()))
            return d
        from .loading import run_latest
        self.table.setRowCount(0)
        run_latest(self, lambda: (desc(ma), desc(mb)),
                   lambda result: self._render_comparison(result, ed, ma, mb))

    def _render_comparison(self, result, ed, ma, mb):
        win = self.win
        th = win.theme
        F = win.fmt
        da, db = result
        miss = [n for n, d in (("A", da), ("B", db)) if d["n"] == 0]
        self.empty.setText(f"Nessuna solve di {get_event(win.event).name} nel periodo {' e nel periodo '.join(miss)}: "
                           "scegli altre date." if miss else "")
        self.empty.setVisible(bool(miss))

        def delta_time(a, b):
            if not (math.isfinite(a) and math.isfinite(b)) or b == 0:
                return "", None
            ch = (b - a) / b * 100
            return f"{('−' if a < b else '+')}{F(abs(a - b))}  ({pct(ch)} {'meglio' if ch >= 0 else 'peggio'})", ch >= 0

        for key, t in self.tiles.items():
            a, b = da[key], db[key]
            txt, good = delta_time(a, b)
            t.set(F(a), txt, good, f"B: {F(b)}", th)
        rows = [("Solve", fmt_count(da["n"]), fmt_count(db["n"]), None),
                ("Giorni attivi", str(da["days"]), str(db["days"]), None),
                ("DNF", f"{da['dnf']} ({pct(100 - da['success']) if da['n'] else '-'})",
                 f"{db['dnf']} ({pct(100 - db['success']) if db['n'] else '-'})", None),
                ("+2", str(da["plus2"]), str(db["plus2"]), None)]
        for key, lab in (("best", "Miglior singolo"), ("worst", "Peggior singolo"), ("mean", "Media"),
                         ("avg", "Media con esclusione 5%"), ("median", "Mediana"), ("sd", "Deviazione standard"),
                         ("q1", "1° quartile"), ("q3", "3° quartile"), ("ao5_best", "Miglior ao5"),
                         ("ao12_best", "Miglior ao12"), ("ao100_best", "Miglior ao100")):
            rows.append((lab, F(da[key]), F(db[key]), delta_time(da[key], db[key])))
        rows.append(("Coeff. di variazione", pct(da["cv"]), pct(db["cv"]), None))
        rows.append(("Costanza (±10% mediana)", pct(da["consistency"], 0), pct(db["consistency"], 0), None))
        rows.append(("Tempo di risoluzione", span_text(da["total_time"]), span_text(db["total_time"]), None))
        ok_a = ed.vals[ma][np.isfinite(ed.vals[ma])]
        ok_b = ed.vals[mb][np.isfinite(ed.vals[mb])]
        both = np.concatenate([ok_a, ok_b]) if ok_a.size + ok_b.size else np.zeros(0)
        for x in A.subx_thresholds(both):
            lab = "sub-" + (f"{x / 1000:g}".replace(".", win.sep) if x < 60000 else F(x))
            fa = (ok_a < x).mean() * 100 if ok_a.size else math.nan
            fb = (ok_b < x).mean() * 100 if ok_b.size else math.nan
            d = (f"{('+' if fa >= fb else '−')}{pct(abs(fa - fb), 0).rstrip('%')} punti", fa >= fb) \
                if math.isfinite(fa) and math.isfinite(fb) else None
            rows.append((lab, pct(fa, 0), pct(fb, 0), d))
        trows, colors = [], {}
        for i, (lab, a, b, d) in enumerate(rows):
            txt, good = d if d else ("", None)
            trows.append([lab, a, b, txt])
            if good is not None:
                colors[(i, 3)] = th.good if good else th.bad
        fill_table(self.table, trows, max_visible=None, colors=colors, bold_cols=(1,))
        va, vb = ed.vals[ma], ed.vals[mb]
        edges = A.hist_bins([va, vb])
        self.hist.set_data(edges, [HistGroup(f"A · {self.pa.label()}", self.col_a, A.histogram(va, edges), ok_a.size),
                                   HistGroup(f"B · {self.pb.label()}", self.col_b, A.histogram(vb, edges), ok_b.size)],
                           percent=True)


# ================================================================================ attività
class ActivityPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        ctrl = QHBoxLayout()
        ctrl.addWidget(QLabel("Periodo"))
        self.year = QComboBox()
        self.year.addItem("Ultimi 12 mesi", 0)
        all_ed = win.data["all"]
        years = sorted({date.fromordinal(int(o)).year for o in all_ed.days.tolist()}, reverse=True)
        for y in years:
            self.year.addItem(str(y), y)
        self.year.currentIndexChanged.connect(lambda _: self.refresh())
        self.year.setMinimumWidth(160)
        ctrl.addWidget(self.year)
        ctrl.addStretch(1)
        outer.addLayout(ctrl)
        outer.addSpacing(8)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)
        hp = panel()
        hl = QVBoxLayout(hp)
        hl.setContentsMargins(16, 12, 16, 12)
        self.heat_head = heading("ATTIVITÀ")
        hl.addWidget(self.heat_head)
        self.heat = CalendarHeatmap()
        self.heat.set_theme(win.theme)
        self.heat.setToolTip("")
        self.heat.day_clicked.connect(win.show_day)
        hl.addWidget(self.heat)
        hint = QLabel("Clic su un giorno per aprirne il riepilogo.")
        hint.setProperty("hint", True)
        hl.addWidget(hint)
        streak_panel = panel()
        streak_layout = QVBoxLayout(streak_panel)
        streak_layout.setContentsMargins(16, 12, 16, 12)
        streak_layout.setSpacing(8)
        streak_layout.addWidget(heading("SERIE ATTUALE"))
        streak_layout.addStretch(1)
        streak_row = QHBoxLayout()
        streak_row.setSpacing(10)
        self.streak_flame = Flame()
        self.streak_flame.setFixedSize(96, 96)
        self.streak_flame.animations = bool(win.main.settings["streak_animation"])
        streak_row.addWidget(self.streak_flame)
        streak_text = QVBoxLayout()
        streak_text.setSpacing(4)
        streak_text.addStretch(1)
        self.streak_days = title_label("0 giorni", 11)
        streak_text.addWidget(self.streak_days)
        self.streak_next = QLabel()
        self.streak_next.setProperty("hint", True)
        self.streak_next.setWordWrap(True)
        streak_text.addWidget(self.streak_next)
        streak_text.addStretch(1)
        streak_row.addLayout(streak_text, 1)
        streak_layout.addLayout(streak_row)
        streak_layout.addStretch(1)
        responsive_row(v, [hp, streak_panel], 2, 510, (3, 1))
        self.t = {k: StatTile(c) for k, c in (("n", "SOLVE"), ("days", "GIORNI ATTIVI"),
                                               ("long", "SERIE PIÙ LUNGA"), ("avg", "SOLVE PER GIORNO ATTIVO"),
                                               ("top", "GIORNO RECORD"))}
        responsive_row(v, list(self.t.values()), 5, 150)
        self.by_wd = BarChart()
        self.by_hour = BarChart()
        for c in (self.by_wd, self.by_hour):
            c.set_theme(win.theme)
        responsive_row(v, [chart_panel("SOLVE PER GIORNO DELLA SETTIMANA", self.by_wd, 220),
                           chart_panel("SOLVE PER ORA DEL GIORNO", self.by_hour, 220)], 2, 425)
        self.perf_wd = BarChart()
        self.perf_hour = BarChart()
        for c in (self.perf_wd, self.perf_hour):
            c.set_theme(win.theme)
        self.perf_wd_panel = chart_panel("RENDIMENTO PER GIORNO", self.perf_wd, 220)
        self.perf_hour_panel = chart_panel("RENDIMENTO PER ORA", self.perf_hour, 220)
        responsive_row(v, [self.perf_wd_panel, self.perf_hour_panel], 2, 425)
        note = QLabel("Rendimento: quanto sei più veloce (verde) o più lento (rosso) rispetto alla tua ao100 del "
                      "momento, così i progressi nel tempo non falsano il confronto. Le barre mancanti hanno meno "
                      "di 15 solve.")
        note.setProperty("hint", True)
        note.setWordWrap(True)
        v.addWidget(note)
        v.addStretch(1)

    def refresh(self):
        win = self.win
        th = win.theme
        all_ed = win.data["all"]
        y = self.year.currentData()
        today = date.today()
        if y:
            first, last = date(y, 1, 1), date(y, 12, 31)
        else:
            first, last = today - timedelta(days=364), today
        counts = A.daily_counts(all_ed)
        # dettaglio per evento nel tooltip
        details = {}
        o0, o1 = first.toordinal(), last.toordinal()
        for ev in win.events:
            for o, n in A.daily_counts(win.data[ev]).items():
                if o0 <= o <= o1:
                    details.setdefault(o, []).append(f"{get_event(ev).short_name}\t{n}")
        self.heat.set_data(counts, first, last, {o: "\n".join(v) for o, v in details.items()})
        sel = {o: n for o, n in counts.items() if o0 <= o <= o1}
        total = sum(sel.values())
        self.heat_head.setText(f"ATTIVITÀ  ·  {fmt_count(total)} SOLVE "
                               + ("NEGLI ULTIMI 12 MESI" if not y else f"NEL {y}"))
        st = A.streaks(set(counts), today.toordinal())
        length, active, color = streak_state(counts, today)
        self.streak_flame.active = active
        self.streak_flame.color = QColor(color)
        self.streak_flame.update()
        self.streak_flame.setToolTip(("Streak attiva · clic per animare" if self.streak_flame.animations else
                                      "Streak attiva") if active else "Una solve oggi per accendere la fiamma")
        self.streak_days.setText(plural(length, "giorno", "giorni"))
        next_level = next((n for n, _ in STREAK_LEVELS if n > length), None)
        if next_level is None:
            note = "Colore massimo raggiunto"
        else:
            remaining = next_level - length
            next_color = "primo" if length == 0 else "prossimo"
            note = (f"{'Manca' if remaining == 1 else 'Mancano'} "
                    f"{plural(remaining, 'giorno', 'giorni')} al {next_color} colore")
        if not active:
            note = "Una solve oggi per accendere la fiamma.\n" + note
        self.streak_next.setText(note)
        self.t["n"].set(fmt_count(total), "", None, "tutti gli eventi", th)
        span_days = (min(last, today) - first).days + 1
        self.t["days"].set(fmt_count(len(sel)), "", None, f"su {span_days} giorni ({pct(len(sel) / max(1, span_days) * 100, 0)})", th)
        le = st["longest_end"]
        self.t["long"].set(f"{st['longest']} g", "", None,
                           f"fino al {day_text(le, False)}" if le else "", th)
        self.t["avg"].set(f"{total / len(sel):.0f}" if sel else "-", "", None, "media nei giorni con almeno una solve", th)
        if sel:
            o, n = max(sel.items(), key=lambda kv: kv[1])
            self.t["top"].set(fmt_count(n), "", None, day_text(o), th)
        else:
            self.t["top"].set("-", "", None, "", th)
        # distribuzione per giorno e ora (tutti gli eventi, periodo scelto)
        m = (all_ed.days >= o0) & (all_ed.days <= o1)
        wd = np.bincount(all_ed.weekdays[m], minlength=7)[:7] if m.any() else np.zeros(7, int)
        hr = np.bincount(all_ed.hours[m], minlength=24)[:24] if m.any() else np.zeros(24, int)
        self.by_wd.set_data(A.WEEKDAYS_SHORT, wd.tolist(), th.accent, titles=[w.capitalize() for w in A.WEEKDAYS])
        self.by_hour.set_data([str(h) for h in range(24)], hr.tolist(), th.accent,
                              titles=[f"ore {h}:00–{h}:59" for h in range(24)])
        # rendimento dell'evento scelto (tutto lo storico)
        ed = win.ed()
        name = get_event(win.event).short_name.upper()
        self.perf_wd_panel.head.setText(f"RENDIMENTO PER GIORNO  ·  {name}")
        self.perf_hour_panel.head.setText(f"RENDIMENTO PER ORA  ·  {name}")
        if ed is not None:
            rw = A.relative_performance(ed, ed.weekdays, 7)
            rh = A.relative_performance(ed, ed.hours, 24)
            self.perf_wd.set_data(A.WEEKDAYS_SHORT, [r[0] for r in rw], diverging=True, unit="%",
                                  value_fmt=lambda v: f"{v:.1f}".replace(".", ","),
                                  titles=[w.capitalize() for w in A.WEEKDAYS],
                                  extra=[f"{fmt_count(r[1])} solve" for r in rw])
            self.perf_hour.set_data([str(h) for h in range(24)], [r[0] for r in rh], diverging=True, unit="%",
                                    value_fmt=lambda v: f"{v:.1f}".replace(".", ","),
                                    titles=[f"ore {h}:00–{h}:59" for h in range(24)],
                                    extra=[f"{fmt_count(r[1])} solve" for r in rh])
