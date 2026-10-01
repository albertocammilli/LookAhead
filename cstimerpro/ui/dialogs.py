"""Finestre di dialogo nello stile dell'app: intestazione con icona su una pastiglia colorata,
titolo e sottotitolo, contenuto in riquadri, piè di pagina con il pulsante principale a destra.

Sostituiscono QMessageBox, QInputDialog e QProgressDialog (grigi e senza gerarchia) e fanno da
base alle finestre dell'app: `StyledDialog`, `confirm`, `message`, `ask`, `get_text`, `get_int`,
`pick_date`, `BusyDialog`, `AverageDialog` (i tempi di una media)."""

from __future__ import annotations

from cstimerpro.i18n import tr

from PyQt6.QtCore import QDate, QRectF, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QGuiApplication, QLinearGradient, QPainter, QPen, QTextCharFormat
from PyQt6.QtWidgets import (QAbstractItemView, QCalendarWidget, QDialog, QFrame, QGridLayout, QHBoxLayout,
                             QHeaderView, QLabel, QLineEdit, QPlainTextEdit, QPushButton, QSpinBox, QTableWidget,
                             QTableWidgetItem, QToolButton, QVBoxLayout, QWidget)

from .icons import ui_icon
from .theme import ACTIVE, accent_text_color

# pastiglia dell'intestazione: (colore in alto a sinistra, in basso a destra) per tono
TONES = {
    "danger": ("#f0575c", "#c9303a"),
    "warning": ("#f7b538", "#e8830c"),
    "success": ("#3ddc9f", "#12a150"),
}
MESSAGE_KINDS = {"info": ("info", "accent"), "warning": ("alert", "warning"), "error": ("alert", "danger"),
                 "success": ("check", "success")}


def _colors() -> dict:
    return ACTIVE or {"accent": "#5b7cff", "accent2": "#9b4dff", "text": "#e8eaf0", "text_muted": "#8a93a7",
                      "pb": "#f5a524"}


class Badge(QWidget):
    """Icona dell'intestazione su una pastiglia arrotondata con la sfumatura del tono."""

    def __init__(self, icon: str, tone: str = "accent", size: int = 42, parent=None):
        super().__init__(parent)
        self.icon, self.tone = icon, tone
        self.setFixedSize(size, size)

    def paintEvent(self, _):
        c = _colors()
        if self.tone in TONES:
            top, bottom = (QColor(x) for x in TONES[self.tone])
            fg = "#ffffff"
        else:
            top, bottom = QColor(c["accent"]), QColor(c.get("accent2", c["accent"]))
            fg = accent_text_color(c)
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        g = QLinearGradient(r.topLeft(), r.bottomRight())
        g.setColorAt(0.0, top)
        g.setColorAt(1.0, bottom)
        p.setPen(QPen(QColor(255, 255, 255, 40), 1))
        p.setBrush(g)
        p.drawRoundedRect(r, r.width() * 0.3, r.width() * 0.3)
        side = int(self.width() * 0.5)
        pm = ui_icon(self.icon, fg).pixmap(QSize(side * 2, side * 2))
        p.drawPixmap(QRectF((self.width() - side) / 2, (self.height() - side) / 2, side, side), pm,
                     QRectF(pm.rect()))
        p.end()


def hairline() -> QFrame:
    line = QFrame()
    line.setProperty("hairline", True)
    line.setFixedHeight(1)
    return line


def card(parent=None, margins=(14, 12, 14, 12), spacing=8) -> tuple[QFrame, QVBoxLayout]:
    """Riquadro "vetro" come i pannelli della finestra principale."""
    frame = QFrame(parent)
    frame.setProperty("panel", True)
    lay = QVBoxLayout(frame)
    lay.setContentsMargins(*margins)
    lay.setSpacing(spacing)
    return frame, lay


def hint(text: str) -> QLabel:
    lab = QLabel(text)
    lab.setProperty("hint", True)
    lab.setWordWrap(True)
    return lab


class StyledDialog(QDialog):
    """Base delle finestre: intestazione (pastiglia, titolo, sottotitolo, eventuale widget a
    destra), `body` per il contenuto e piè di pagina con `add_button`."""

    def __init__(self, parent, title: str, subtitle: str = "", icon: str = "info", tone: str = "accent",
                 width: int | None = None):
        super().__init__(parent)
        self.setWindowTitle(title)
        if width:
            self.setMinimumWidth(width)
        root = QVBoxLayout(self)
        root.setContentsMargins(22, 20, 22, 16)
        root.setSpacing(14)
        head = QHBoxLayout()
        head.setSpacing(14)
        self.badge = Badge(icon, tone)
        head.addWidget(self.badge, 0, Qt.AlignmentFlag.AlignTop)
        texts = QVBoxLayout()
        texts.setSpacing(2)
        self.title_label = QLabel(title)
        self.title_label.setProperty("dialogTitle", True)
        self.title_label.setWordWrap(True)
        texts.addWidget(self.title_label)
        self.subtitle_label = hint(subtitle)
        self.subtitle_label.setVisible(bool(subtitle))
        texts.addWidget(self.subtitle_label)
        texts.addStretch(1)
        head.addLayout(texts, 1)
        self.head_right = QVBoxLayout()
        self.head_right.setSpacing(0)
        head.addLayout(self.head_right)
        root.addLayout(head)
        self.body = QVBoxLayout()
        self.body.setSpacing(10)
        root.addLayout(self.body, 1)
        root.addWidget(hairline())
        self.footer = QHBoxLayout()
        self.footer.setSpacing(8)
        self.footer.addStretch(1)
        self._left = 0                              # pulsanti a sinistra dello spazio
        root.addLayout(self.footer)

    def set_subtitle(self, text: str):
        self.subtitle_label.setText(text)
        self.subtitle_label.setVisible(bool(text))

    def add_button(self, text: str, role: str = "normal", slot=None, icon: str | None = None,
                   left: bool = False) -> QPushButton:
        """role: primary (sfumatura d'accento), danger (rosso pieno), ghost o normal."""
        b = QPushButton(text)
        b.setCursor(Qt.CursorShape.PointingHandCursor)
        b.setMinimumHeight(34)
        if role == "primary":
            b.setProperty("primary", True)
            b.setDefault(True)
        elif role == "danger":
            b.setProperty("dangerSolid", True)
            b.setDefault(True)
        elif role == "ghost":
            b.setProperty("ghost", True)
            b.setAutoDefault(False)
        else:
            b.setAutoDefault(False)
        b.setMinimumWidth(110 if role in ("primary", "danger") else 88)
        if icon:
            b.setIcon(ui_icon(icon, _colors()["text_muted"] if role in ("normal", "ghost")
                              else ("#ffffff" if role == "danger" else accent_text_color(_colors()))))
            b.setIconSize(QSize(15, 15))
        if slot is not None:
            b.clicked.connect(slot)
        if left:
            self.footer.insertWidget(self._left, b)
            self._left += 1
        else:
            self.footer.addWidget(b)
        return b


# ================================================================================ domande e avvisi
def confirm(parent, title: str, text: str, ok_text: str, *, danger: bool = True, icon: str = "trash",
            cancel_text: str | None = None) -> bool:
    """Conferma di un'azione (di solito distruttiva): True se si sceglie `ok_text`."""
    dlg = StyledDialog(parent, title, "", icon, "danger" if danger else "accent", width=420)
    label = QLabel(text)
    label.setWordWrap(True)
    dlg.body.addWidget(label)
    dlg.add_button(cancel_text or tr('Annulla'), "normal", dlg.reject)
    ok = dlg.add_button(ok_text, "danger" if danger else "primary", dlg.accept)
    ok.setFocus()
    return dlg.exec() == QDialog.DialogCode.Accepted


def ask(parent, title: str, text: str, yes_text: str | None = None, no_text: str | None = None,
        icon: str = "info", tone: str = "accent") -> bool:
    """Domanda sì / no."""
    dlg = StyledDialog(parent, title, "", icon, tone, width=420)
    label = QLabel(text)
    label.setWordWrap(True)
    dlg.body.addWidget(label)
    dlg.add_button(no_text or tr('No'), "normal", dlg.reject)
    yes = dlg.add_button(yes_text or tr('Sì'), "danger" if tone == "danger" else "primary", dlg.accept)
    yes.setFocus()
    return dlg.exec() == QDialog.DialogCode.Accepted


def message(parent, title: str, text: str, kind: str = "info"):
    """Avviso con un solo pulsante: kind = info, success, warning, error."""
    icon, tone = MESSAGE_KINDS.get(kind, MESSAGE_KINDS["info"])
    dlg = StyledDialog(parent, title, "", icon, tone, width=400)
    label = QLabel(text)
    label.setWordWrap(True)
    label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
    dlg.body.addWidget(label)
    dlg.add_button(tr('OK'), "primary", dlg.accept).setFocus()
    dlg.exec()


def get_text(parent, title: str, label: str, value: str = "", subtitle: str = "", icon: str = "pencil",
             ok_text: str | None = None) -> tuple[str, bool]:
    """Una riga di testo (per esempio il nome di una sessione)."""
    dlg = StyledDialog(parent, title, subtitle, icon, width=440)
    frame, lay = card()
    cap = QLabel(label.upper().rstrip(":"))
    cap.setProperty("heading", True)
    lay.addWidget(cap)
    edit = QLineEdit(value)
    edit.selectAll()
    lay.addWidget(edit)
    dlg.body.addWidget(frame)
    dlg.add_button(tr('Annulla'), "normal", dlg.reject)
    dlg.add_button(ok_text or tr('Salva'), "primary", dlg.accept)
    edit.setFocus()
    ok = dlg.exec() == QDialog.DialogCode.Accepted
    return edit.text(), ok


def get_int(parent, title: str, label: str, value: int, lo: int, hi: int, subtitle: str = "",
            icon: str = "plus", prefix: str = "", ok_text: str | None = None) -> tuple[int, bool]:
    """Un numero intero tra `lo` e `hi`."""
    dlg = StyledDialog(parent, title, subtitle, icon, width=460)
    frame, lay = card()
    cap = QLabel(label.upper())
    cap.setProperty("heading", True)
    lay.addWidget(cap)
    spin = QSpinBox()
    spin.setRange(lo, hi)
    spin.setValue(value)
    spin.setPrefix(prefix)
    spin.setMinimumHeight(34)
    lay.addWidget(spin)
    dlg.body.addWidget(frame)
    dlg.add_button(tr('Annulla'), "normal", dlg.reject)
    dlg.add_button(ok_text or tr('OK'), "primary", dlg.accept)
    spin.setFocus()
    spin.selectAll()
    ok = dlg.exec() == QDialog.DialogCode.Accepted
    return spin.value(), ok


def style_calendar(calendar: QCalendarWidget):
    """Calendario nei colori dell'app: frecce disegnate, fine settimana attenuati, intestazione
    dei giorni in grigio, niente griglia."""
    c = _colors()
    calendar.setGridVisible(False)
    calendar.setVerticalHeaderFormat(QCalendarWidget.VerticalHeaderFormat.NoVerticalHeader)
    calendar.setHorizontalHeaderFormat(QCalendarWidget.HorizontalHeaderFormat.ShortDayNames)
    calendar.setMinimumSize(340, 270)
    muted = QTextCharFormat()
    muted.setForeground(QColor(c["text_muted"]))
    for day in (Qt.DayOfWeek.Saturday, Qt.DayOfWeek.Sunday):
        calendar.setWeekdayTextFormat(day, muted)
    header = QTextCharFormat()
    header.setForeground(QColor(c["text_muted"]))
    header.setFontWeight(QFont.Weight.DemiBold)
    calendar.setHeaderTextFormat(header)
    for name, icon in (("qt_calendar_prevmonth", "chevron_left"), ("qt_calendar_nextmonth", "chevron_right")):
        button = calendar.findChild(QToolButton, name)
        if button is not None:
            button.setIcon(ui_icon(icon, c["text"]))
            button.setIconSize(QSize(14, 14))
            button.setCursor(Qt.CursorShape.PointingHandCursor)


def pick_date(parent, title: str, current: QDate, maximum: QDate | None = None, locale=None) -> QDate | None:
    """Scelta di un giorno dal calendario (doppio clic o Invio per confermare)."""
    dlg = StyledDialog(parent, title, tr('Doppio clic su un giorno per sceglierlo subito.'), "calendar", width=420)
    frame, lay = card(margins=(8, 8, 8, 8))
    calendar = QCalendarWidget()
    if locale is not None:
        calendar.setLocale(locale)
    if maximum is not None:
        calendar.setMaximumDate(maximum)
    calendar.setSelectedDate(current)
    style_calendar(calendar)
    calendar.activated.connect(lambda _d: dlg.accept())
    lay.addWidget(calendar)
    dlg.body.addWidget(frame)
    dlg.add_button(tr('Oggi'), "ghost", lambda: calendar.setSelectedDate(QDate.currentDate()), left=True)
    dlg.add_button(tr('Annulla'), "normal", dlg.reject)
    dlg.add_button(tr('Scegli'), "primary", dlg.accept)
    if dlg.exec() == QDialog.DialogCode.Accepted:
        return calendar.selectedDate()
    return None


# ================================================================================ attesa
class _BusyBar(QWidget):
    """Barra indeterminata: un tratto sfumato che scorre (solo mentre è visibile)."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setFixedHeight(6)
        self._phase = 0.0
        self._timer = QTimer(self, interval=16, timeout=self._step)

    def showEvent(self, e):
        super().showEvent(e)
        self._timer.start()

    def hideEvent(self, e):
        self._timer.stop()
        super().hideEvent(e)

    def _step(self):
        self._phase = (self._phase + 0.012) % 1.0
        self.update()

    def paintEvent(self, _):
        c = _colors()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        r = QRectF(self.rect())
        track = QColor(c["text"])
        track.setAlphaF(0.08)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(track)
        p.drawRoundedRect(r, 3, 3)
        w = r.width() * 0.35
        x = -w + (r.width() + w) * self._phase
        seg = QRectF(x, 0, w, r.height()).intersected(r)
        g = QLinearGradient(seg.topLeft(), seg.topRight())
        g.setColorAt(0.0, QColor(c["accent"]))
        g.setColorAt(1.0, QColor(c.get("accent2", c["accent"])))
        p.setBrush(g)
        p.drawRoundedRect(seg, 3, 3)
        p.end()


class BusyDialog(StyledDialog):
    """Attesa di qualcosa che arriva da solo (scramble della gara, riavvio): testo, barra
    che scorre e, volendo, "Annulla"."""

    def __init__(self, parent, title: str, text: str, cancel_text: str | None = None, icon: str = "stopwatch"):
        super().__init__(parent, title, text, icon, width=420)
        self.body.addWidget(_BusyBar())
        if cancel_text:
            self.add_button(cancel_text, "normal", self.reject)
        else:
            # niente pulsanti: la finestra si chiude da sola quando l'attesa finisce
            self.setWindowFlag(Qt.WindowType.WindowCloseButtonHint, False)


# ================================================================================ tempi di una media
class _Tile(QFrame):
    def __init__(self, caption: str, value: str, color: str | None = None):
        super().__init__()
        self.setProperty("panel", True)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(12, 8, 12, 8)
        lay.setSpacing(1)
        cap = QLabel(caption.upper().replace("Σ", "σ"))
        cap.setProperty("heading", True)
        lay.addWidget(cap)
        val = QLabel(value)
        val.setProperty("tileValue", True)
        if color:
            val.setStyleSheet(f"color: {color};")
        lay.addWidget(val)


class AverageDialog(StyledDialog):
    """I tempi che compongono una media: valore grande nell'intestazione, migliore, peggiore e
    deviazione in riquadri, poi la tabella con i tempi esclusi attenuati. Clic su una riga:
    quella solve nel dettaglio della finestra principale."""
    solve_clicked = pyqtSignal(int)             # indice della solve nella sessione

    def __init__(self, parent, detail: dict, copy_text: str, mono_family: str = "Consolas"):
        super().__init__(parent, detail["title"], detail["subtitle"], "chart", width=640)
        self.resize(720, 600)
        c = _colors()
        muted = QColor(c["text_muted"])
        pb = QColor(c.get("pb", "#f5a524"))
        kind = QLabel(detail["kind"].upper())
        kind.setProperty("heading", True)
        kind.setAlignment(Qt.AlignmentFlag.AlignRight)
        value = QLabel(detail["value"])
        value.setProperty("dialogValue", True)
        value.setAlignment(Qt.AlignmentFlag.AlignRight)
        self.head_right.addWidget(kind)
        self.head_right.addWidget(value)
        self.head_right.addStretch(1)

        tiles = QGridLayout()
        tiles.setSpacing(8)
        for i, (caption, text, color) in enumerate(detail["tiles"]):
            tiles.addWidget(_Tile(caption, text, color), 0, i)
        self.body.addLayout(tiles)

        frame, lay = card(margins=(6, 6, 6, 6), spacing=0)
        rows = detail["rows"]
        table = self.table = QTableWidget(len(rows), 4)
        table.setHorizontalHeaderLabels(["#", tr('tempo'), "", "scramble"])
        table.verticalHeader().setVisible(False)
        table.verticalHeader().setDefaultSectionSize(30)
        table.setShowGrid(False)
        table.setAlternatingRowColors(True)
        table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        table.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        table.setCursor(Qt.CursorShape.PointingHandCursor)
        table.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        table.setToolTip(tr('Clic: apri la solve nel dettaglio'))
        hh = table.horizontalHeader()
        for col, mode in ((0, QHeaderView.ResizeMode.ResizeToContents), (1, QHeaderView.ResizeMode.ResizeToContents),
                          (2, QHeaderView.ResizeMode.ResizeToContents), (3, QHeaderView.ResizeMode.Stretch)):
            hh.setSectionResizeMode(col, mode)
        hh.setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        bold = QFont(table.font())
        bold.setWeight(QFont.Weight.DemiBold)
        mono = QFont(mono_family)
        mono.setStyleHint(QFont.StyleHint.Monospace)
        mono.setPointSizeF(max(8.0, table.font().pointSizeF()))
        self._indices = []
        for r, row in enumerate(rows):
            self._indices.append(row["index"])
            num = QTableWidgetItem(str(row["index"] + 1))
            num.setForeground(muted)
            time_item = QTableWidgetItem(row["time"])
            time_item.setFont(bold)
            tag = QTableWidgetItem(row["tag"])
            small = QFont(table.font())
            small.setPointSizeF(max(7.0, small.pointSizeF() - 1))
            small.setBold(True)
            tag.setFont(small)
            scramble = QTableWidgetItem(row["scramble"])
            scramble.setFont(mono)
            scramble.setToolTip(row["scramble"])
            if row["excluded"]:
                for it in (time_item, scramble):
                    it.setForeground(muted)
                tag.setForeground(pb if row["tag_pb"] else muted)
            else:
                scramble.setForeground(QColor(c["text"]))
                tag.setForeground(pb if row["tag_pb"] else muted)
            for col, it in enumerate((num, time_item, tag, scramble)):
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter))
                table.setItem(r, col, it)
        # fino a 12 righe senza scorrere (ao5, ao12); le medie lunghe scorrono
        table.setMinimumHeight(min(len(rows), 12) * 30 + table.horizontalHeader().sizeHint().height() + 4)
        table.cellClicked.connect(lambda r, _c: self.solve_clicked.emit(self._indices[r]))
        table.cellDoubleClicked.connect(lambda _r, _c: self.accept())
        lay.addWidget(table)
        self.body.addWidget(frame, 1)

        def copy():
            QGuiApplication.clipboard().setText(copy_text)
            self._copy.setText(tr('Copiato'))
            self._copy_reset.start()
        self._copy = self.add_button(tr('Copia'), "normal", copy, icon="copy", left=True)
        # timer figlio della finestra: chiudendola prima non resta nulla in sospeso
        self._copy_reset = QTimer(self, singleShot=True, interval=1400,
                                  timeout=lambda: self._copy.setText(tr('Copia')))
        self.add_button(tr('Chiudi'), "primary", self.accept)


class TextDialog(StyledDialog):
    """Testo di sola lettura da leggere o copiare (con l'intestazione dell'app)."""

    def __init__(self, parent, title: str, text: str, mono_family: str = "Consolas", icon: str = "info"):
        super().__init__(parent, title, "", icon, width=560)
        self.resize(620, 460)
        box = QPlainTextEdit(text)
        box.setReadOnly(True)
        box.setProperty("readonly", True)
        f = box.font()
        f.setFamily(mono_family)
        box.setFont(f)
        self.body.addWidget(box, 1)
        self.add_button(tr('Copia'), "normal", lambda: QGuiApplication.clipboard().setText(text), icon="copy",
                        left=True)
        self.add_button(tr('Chiudi'), "primary", self.accept)
