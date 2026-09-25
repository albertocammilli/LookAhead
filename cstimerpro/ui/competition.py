"""Modalità gara: turno in corso, finestre di preparazione e di conferma dei
tentativi, foglio del risultato (PDF o PNG), storico delle gare.

Il turno usa gli scramble riservati per lui (5, o 3 per il 3BLD, più 2 di riserva); le
solve non entrano nelle sessioni: finiscono nello storico delle gare."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math
import time
from datetime import datetime

from PyQt6.QtCore import QMarginsF, QObject, QPointF, QRectF, QSizeF, Qt, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QGuiApplication, QImage, QPageSize, QPainter, QPdfWriter, QPen
from PyQt6.QtWidgets import (QAbstractItemView, QButtonGroup, QDialog, QDialogButtonBox, QFileDialog, QFormLayout,
                             QHBoxLayout, QHeaderView, QLabel, QLineEdit, QMenu, QMessageBox,
                             QPushButton, QTableWidget, QTableWidgetItem, QTabWidget, QVBoxLayout, QWidget)

from .. import competition as K
from ..events import get_event
from ..timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_solve, parse_time_text

MONTHS = [tr('gennaio'), tr('febbraio'), tr('marzo'), tr('aprile'), tr('maggio'), tr('giugno'), tr('luglio'), tr('agosto'), tr('settembre'),
          tr('ottobre'), tr('novembre'), tr('dicembre')]


def _date_text(ts: float) -> str:
    d = datetime.fromtimestamp(ts)
    return f"{d.day} {MONTHS[d.month - 1]} {d.year}"


def parse_limit(text: str) -> int | None:
    """"1:00", "90", "10:00" -> ms (vuoto = 0, nessun limite); None se non valido."""
    t = text.strip()
    if not t:
        return 0
    ms = parse_time_text(t if any(ch in t for ch in ".,:") else t + ".", "cs")
    return ms if ms is not None and ms > 0 else None


def limit_text(ms: int) -> str:
    return K.format_result(float(ms)).removesuffix(".00") if ms else ""


# ============================================================================ turno in corso
class RoundController(QObject):
    """Tentativi del turno. `record` registra un tempo appena fatto (da confermare con
    `confirm` o da rifare con uno scramble di riserva con `redo_with_extra`)."""
    changed = pyqtSignal()

    def __init__(self, event: str, scrambles: list[str], extras: list[str], cutoff: int, limit: int,
                 name: str, round_name: str, competitor: str, target: float = math.nan,
                 parent=None, group: str = "", competitor_id: str = ""):
        super().__init__(parent)
        self.event = event
        self.fmt = get_event(event).comp_format
        self.scrambles, self.extras = list(scrambles), list(extras)
        self.cutoff, self.limit = cutoff, limit
        self.name, self.round_name, self.competitor = name, round_name, competitor
        self.target = target
        self.group, self.competitor_id = group, competitor_id
        self.attempts: list[K.Attempt] = []
        self._extra_for: dict[int, int] = {}          # tentativo -> scramble di riserva usato
        self._extras_used = 0
        self.started = time.time()

    # -- stato -----------------------------------------------------------------------
    @property
    def index(self) -> int:
        return len(self.attempts)

    @property
    def total(self) -> int:
        return K.ATTEMPTS[self.fmt]

    def values(self) -> list[float]:
        return [a.value for a in self.attempts]

    @property
    def finished(self) -> bool:
        return K.round_finished(self.fmt, self.values(), self.cutoff)

    def current_scramble(self) -> str | None:
        """Scramble del tentativo da fare (None a turno finito)."""
        if self.finished:
            return None
        if self.index in self._extra_for:
            return self.extras[self._extra_for[self.index]]
        return self.scrambles[self.index]

    def current_label(self) -> str:
        return f"E{self._extra_for[self.index] + 1}" if self.index in self._extra_for else str(self.index + 1)

    def extras_left(self) -> int:
        return len(self.extras) - self._extras_used

    # -- tentativi -----------------------------------------------------------------------
    def make_attempt(self, raw: int, penalty: int) -> K.Attempt:
        over = bool(self.limit) and raw >= self.limit
        extra = f"E{self._extra_for[self.index] + 1}" if self.index in self._extra_for else ""
        return K.Attempt(int(raw), penalty, self.current_scramble(), time.time(), extra, over)

    def confirm(self, attempt: K.Attempt):
        self.attempts.append(attempt)
        self.changed.emit()

    def redo_with_extra(self) -> bool:
        """Scramble sbagliato: il tentativo si rifà con il prossimo scramble di riserva."""
        if not self.extras_left():
            return False
        self._extra_for[self.index] = self._extras_used
        self._extras_used += 1
        self.changed.emit()
        return True

    def to_round(self) -> K.Round:
        return K.Round(K.new_round_id(), self.started, self.event, self.fmt, self.name, self.round_name,
                       self.competitor, self.cutoff, self.limit, list(self.attempts),
                       group=self.group, competitor_id=self.competitor_id)

    # -- testo della barra della modalità ------------------------------------------------------
    def info_html(self, fmt_time) -> str:
        what = tr('Gara')
        parts = [f"<b>{what}</b>", get_event(self.event).name,
                 tr('tentativo <b>{0}</b> di {1}', f'{self.current_label()}', f'{self.total}')]
        if self.cutoff:
            parts.append(tr('cutoff {0}', f'{limit_text(self.cutoff)}'))
        if self.limit:
            parts.append(tr('limite {0}', f'{limit_text(self.limit)}'))
        done = [K.format_result(v) for v in self.values()]
        if done:
            parts.append(tr('tempi: ') + " ".join(done))
        if self.fmt == "ao5" and len(self.attempts) == 4:
            bpa, wpa = K.bpa_wpa(self.values())
            parts.append(f"BPA <b>{K.format_result(bpa)}</b> · WPA <b>{K.format_result(wpa)}</b>")
            if math.isfinite(self.target):
                need = K.needed_for(self.values(), self.target)
                if need is None:
                    parts.append(tr('obiettivo {0} non più raggiungibile', f'{fmt_time(self.target)}'))
                elif math.isinf(need):
                    parts.append(tr('obiettivo {0} già in tasca', f'{fmt_time(self.target)}'))
                else:
                    parts.append(tr("per l'obiettivo {0}: meno di <b>{1}</b>", f'{fmt_time(self.target)}', f'{fmt_time(need)}'))
        return "  ·  ".join(parts)


# ============================================================================ preparazione
class CompetitionSetupDialog(QDialog):
    """Cutoff, tempo limite, nome della gara e del turno, concorrente e obiettivo."""

    def __init__(self, parent, event: str, store: K.CompetitionStore, competitor: str, target_hint: float):
        super().__init__(parent)
        ev = get_event(event)
        self.setWindowTitle(tr('Gara'))
        self.setMinimumWidth(480)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(18, 16, 18, 16)
        title = QLabel(tr('Nuova gara · {0}', f'{ev.name}'))
        f = title.font()
        f.setPointSizeF(f.pointSizeF() + 4)
        f.setBold(True)
        title.setFont(f)
        lay.addWidget(title)
        fmt = tr('migliore di 3, senza ispezione') if ev.comp_format == "bo3" else \
            tr('media di 5 (tolti il migliore e il peggiore), ispezione di 15 secondi')
        info = QLabel(tr('Formato WCA: {0}. Dopo ogni tentativo confermi tempo e penalità, come con il giudice; con uno scramble sbagliato puoi rifarlo con uno dei 2 di riserva.', f'{fmt}'))
        info.setProperty("hint", True)
        info.setWordWrap(True)
        lay.addWidget(info)
        form = QFormLayout()
        cutoff, limit = store.limits_for(event)
        self.cutoff = QLineEdit(limit_text(cutoff))
        self.cutoff.setPlaceholderText(tr('nessuno'))
        self.limit = QLineEdit(limit_text(limit))
        self.limit.setPlaceholderText(tr('nessuno'))
        self.name = QLineEdit(tr('Gara di casa'))
        self.round_name = QLineEdit(tr('Primo turno'))
        self.competitor = QLineEdit(competitor)
        self.group = QLineEdit()
        self.competitor_id = QLineEdit()
        self.group.setPlaceholderText(tr('facoltativo'))
        self.competitor_id.setPlaceholderText(tr('facoltativo'))
        self.target = QLineEdit()
        self.target.setPlaceholderText(tr('facoltativo, es. ') + (limit_text(int(target_hint)) if math.isfinite(target_hint)
                                                              else "12.00"))
        attempts = K.CUTOFF_ATTEMPTS[ev.comp_format]
        form.addRow("Cutoff", self.cutoff)
        form.addRow("", self._hint(tr('Senza un risultato sotto il cutoff nei primi {0} {1} il turno finisce lì.', f'{attempts}', f"{(tr('tentativi') if attempts > 1 else tr('tentativo'))}")))
        form.addRow(tr('Tempo limite'), self.limit)
        form.addRow("", self._hint(tr('Oltre il tempo limite il tentativo è DNF.')))
        form.addRow(tr('Gara'), self.name)
        form.addRow(tr('Turno'), self.round_name)
        form.addRow(tr('Gruppo'), self.group)
        form.addRow(tr('ID concorrente'), self.competitor_id)
        form.addRow(tr('Concorrente'), self.competitor)
        if ev.comp_format == "ao5":
            form.addRow(tr('Obiettivo di media'), self.target)
            form.addRow("", self._hint(tr("Prima dell'ultimo tentativo ti dico il tempo che ti serve (se vuoto, il tuo PB di media).")))
        lay.addLayout(form)
        self.error = QLabel()
        self.error.setStyleSheet("color: #e5484d;")
        lay.addWidget(self.error)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        bb.button(QDialogButtonBox.StandardButton.Ok).setText(tr('Inizia'))
        bb.button(QDialogButtonBox.StandardButton.Cancel).setText(tr('Annulla'))
        bb.accepted.connect(self._accept)
        bb.rejected.connect(self.reject)
        lay.addWidget(bb)
        self.values = None
        self._target_hint = target_hint

    @staticmethod
    def _hint(text: str) -> QLabel:
        lab = QLabel(text)
        lab.setProperty("hint", True)
        lab.setWordWrap(True)
        return lab

    def _accept(self):
        cutoff, limit = parse_limit(self.cutoff.text()), parse_limit(self.limit.text())
        target = parse_limit(self.target.text())
        if cutoff is None or limit is None or target is None:
            self.error.setText(tr('Tempo non valido (es. 1:00, 45, 10:00).'))
            return
        if cutoff and limit and cutoff > limit:
            self.error.setText(tr('Il cutoff non può superare il tempo limite.'))
            return
        self.values = dict(cutoff=cutoff, limit=limit, name=self.name.text().strip() or tr('Gara'),
                           round_name=self.round_name.text().strip() or tr('Primo turno'),
                           competitor=self.competitor.text().strip(),
                           group=self.group.text().strip(), competitor_id=self.competitor_id.text().strip(),
                           target=float(target) if target else self._target_hint)
        self.accept()


# ============================================================================ conferma del tentativo
class AttemptDialog(QDialog):
    """Il tempo appena fatto, come lo legge il giudice: penalità da confermare, oppure
    tentativo da rifare con uno scramble di riserva."""

    def __init__(self, parent, rnd: RoundController, attempt: K.Attempt, millis: bool, sep: str):
        super().__init__(parent)
        self.setWindowTitle(tr('Tentativo {0}', f'{rnd.current_label()}'))
        self.setMinimumWidth(420)
        self.attempt = attempt
        self.redo = False
        self._millis, self._sep = millis, sep
        lay = QVBoxLayout(self)
        lay.setContentsMargins(20, 16, 20, 16)
        lay.setSpacing(10)
        head = QLabel(tr('TENTATIVO {0} DI {1}', f'{rnd.current_label()}', f'{rnd.total}'))
        head.setProperty("heading", True)
        lay.addWidget(head)
        self.time = QLabel()
        f = QFont(self.time.font())
        f.setPointSize(30)
        f.setBold(True)
        self.time.setFont(f)
        lay.addWidget(self.time)
        self.note = QLabel()
        self.note.setProperty("hint", True)
        self.note.setWordWrap(True)
        lay.addWidget(self.note)
        row = QHBoxLayout()
        self.group = QButtonGroup(self)
        for pen, label in ((PEN_OK, tr('Nessuna penalità')), (PEN_PLUS2, "+2"), (PEN_DNF, "DNF")):
            b = QPushButton(label)
            b.setCheckable(True)
            b.setChecked(pen == attempt.penalty)
            b.clicked.connect(lambda _=False, p=pen: self._set_penalty(p))
            self.group.addButton(b)
            row.addWidget(b)
        lay.addLayout(row)
        actions = QHBoxLayout()
        redo = QPushButton(tr('Scramble sbagliato: rifai (riserva {0})', f'{rnd.extras_left()}'))
        redo.setEnabled(rnd.extras_left() > 0)
        redo.clicked.connect(self._redo)
        actions.addWidget(redo)
        actions.addStretch(1)
        ok = QPushButton(tr('Conferma'))
        ok.setProperty("primary", True)
        ok.setDefault(True)
        ok.clicked.connect(self.accept)
        actions.addWidget(ok)
        lay.addLayout(actions)
        self._refresh()

    def _set_penalty(self, pen: int):
        self.attempt.penalty = pen
        self._refresh()

    def _refresh(self):
        a = self.attempt
        self.time.setText("DNF" if a.over_limit else format_solve(a.raw, a.penalty, self._millis, self._sep))
        notes = []
        if a.over_limit:
            notes.append(tr('Oltre il tempo limite: il tentativo è DNF.'))
        if a.penalty != PEN_DNF:
            notes.append(tr('Tempo del timer {0}.', f'{format_solve(a.raw, PEN_OK, self._millis, self._sep)}'))
        self.note.setText(" ".join(notes))

    def _redo(self):
        self.redo = True
        self.accept()


# ============================================================================ foglio del risultato
def paint_scorecard(p: QPainter, rect: QRectF, rnd: K.Round, sep: str = "."):
    """Printable scorecard, matching the supplied ruled form. Coordinates are in 1000 units."""
    p.save()
    p.translate(rect.left(), rect.top())
    p.scale(rect.width() / 1000, rect.height() / (1000 * SCORECARD_RATIO))
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.fillRect(QRectF(0, 0, 1000, 1310), QColor("white"))
    ink, muted = QColor("#111111"), QColor("#777777")
    left, width = 65, 880

    def text(x, y, w, h, value, size=18, bold=False, align=Qt.AlignmentFlag.AlignLeft,
             color=ink, wrap=False, mono=False):
        f = QFont("Consolas" if mono else "Arial")
        f.setPixelSize(size)
        f.setBold(bold)
        flags = int(align | Qt.AlignmentFlag.AlignVCenter)
        if wrap:
            flags |= int(Qt.TextFlag.TextWordWrap)
        # Long names and long puzzle scrambles must remain inside their cells.
        while True:
            p.setFont(f)
            bounds = p.boundingRect(QRectF(x, y, w, 10000), flags, value)
            if (bounds.height() <= h and bounds.width() <= w) or f.pixelSize() <= 9:
                break
            f.setPixelSize(f.pixelSize() - 1)
        p.setPen(color)
        p.drawText(QRectF(x, y, w, h), flags, value)

    def line(x, y, x2, y2, weight=1.6, color=ink):
        p.setPen(QPen(color, weight))
        p.drawLine(QPointF(x, y), QPointF(x2, y2))

    def box(x, y, w, h, weight=1.8):
        p.setPen(QPen(ink, weight))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRect(QRectF(x, y, w, h))

    def field(label, value, x, y, w, label_w):
        text(x, y, label_w, 30, label)
        line(x + label_w, y + 28, x + w, y + 28, 0.9)
        text(x + label_w + 6, y, w - label_w - 8, 27, value, 17)

    text(left, 19, width, 34, "Scorecard", 29, True, Qt.AlignmentFlag.AlignCenter)
    format_name = tr('Media di 5') if rnd.fmt == "ao5" else tr('Migliore di 3')
    text(left, 54, width, 23, tr('Formato: {0}', f'{format_name}'), 16, align=Qt.AlignmentFlag.AlignCenter, color=muted)
    field(tr('Gara'), rnd.name, left, 82, width, 111)
    field(tr('Evento'), get_event(rnd.event).name, left, 121, 396, 63)
    field(tr('Turno'), rnd.round_name, 478, 121, 221, 64)
    field(tr('Gruppo'), rnd.group, 716, 121, 229, 64)
    box(left, 163, 124, 33)
    text(left + 5, 164, 114, 12, "ID", 12, color=muted)
    text(left + 5, 175, 114, 19, rnd.competitor_id, 15)
    box(200, 163, 745, 33)
    text(205, 164, 735, 12, tr('Nome'), 12, color=muted)
    text(205, 175, 735, 19, rnd.competitor, 16)

    x1, x2 = left + 57, 765
    head_y, body_y, body_h = 212, 238, 715
    p.fillRect(QRectF(left, head_y, width, 26), QColor("#eeeeee"))
    box(left, head_y, width, body_h + 26)
    line(left, body_y, left + width, body_y)
    text(left, head_y, 57, 26, "#", 16, True, Qt.AlignmentFlag.AlignCenter)
    text(x1, head_y, x2 - x1, 26, "Scramble", 16, True, Qt.AlignmentFlag.AlignCenter)
    text(x2, head_y, left + width - x2, 26, tr('Risultato'), 16, True, Qt.AlignmentFlag.AlignCenter)
    for x in (x1, x2):
        line(x, body_y, x, body_y + body_h)
    values = rnd.values()
    trimmed = set()
    if rnd.fmt == "ao5" and len(values) == 5:
        order = sorted(range(5), key=lambda i: (values[i], i))
        trimmed = {order[0], order[-1]}

    def attempt_row(label, y, h, attempt=None, trim=False):
        text(left, y, 57, h, label, 22, True, Qt.AlignmentFlag.AlignCenter)
        if attempt is None:
            line(x1 + 8, y + h / 2, x2 - 8, y + h / 2, 0.7, QColor("#cccccc"))
            return
        text(x1 + 10, y + 10, x2 - x1 - 20, h - 20, attempt.scramble, 17, wrap=True, mono=True)
        value = K.format_result(attempt.value, sep)
        if attempt.penalty == PEN_PLUS2 and math.isfinite(attempt.value):
            value += "+"
        if trim:
            value = f"({value})"
        if attempt.extra:
            value += f"  [{attempt.extra}]"
        text(x2 + 6, y + 8, left + width - x2 - 12, h - 16, value, 23, True, Qt.AlignmentFlag.AlignCenter, wrap=True)

    n = K.ATTEMPTS[rnd.fmt]
    row_h = body_h / n
    for i in range(n):
        y = body_y + i * row_h
        if i:
            line(left, y, left + width, y)
        attempt_row(str(i + 1), y, row_h, rnd.attempts[i] if i < len(rnd.attempts) else None, i in trimmed)
    text(left, 956, width, 20, tr('Tentativo extra'), 13, color=muted)
    extras = [a for a in rnd.attempts if a.extra]
    extra_h = 143 / max(1, len(extras))
    box(left, 976, width, 143)
    for x in (x1, x2):
        line(x, 976, x, 1119)
    for i, attempt in enumerate(extras or [None]):
        y = 976 + i * extra_h
        if i:
            line(left, y, left + width, y)
        attempt_row(attempt.extra if attempt else "E", y, extra_h, attempt)

    result = K.round_result(rnd.fmt, values, rnd.cutoff)
    best = K.format_result(result["best"], sep) if values else ""
    worst = K.format_result(max(values), sep) if values else ""
    final = (K.format_result(result["average"], sep) if result["average"] is not None else "") if rnd.fmt == "ao5" else best
    for x, label, value, bold in ((left, tr('Migliore'), best, False), (365, tr('Peggiore'), worst, False),
                                  (665, "Ao5" if rnd.fmt == "ao5" else tr('Migliore di 3'), final, True)):
        box(x, 1150, 280, 77, 2.5 if bold else 1.8)
        text(x + 6, 1154, 268, 18, label, 14, bold, color=ink if bold else muted)
        text(x + 10, 1174, 260, 45, value, 29, bold)
    limit = limit_text(rnd.limit) or "________"
    cutoff = limit_text(rnd.cutoff) or "________"
    text(left, 1230, width, 22, tr('Tempo limite: {0}    Cutoff: {1}    Penalità: +2 / DNF / DNS', f'{limit}', f'{cutoff}'), 13, color=muted)
    p.restore()


SCORECARD_RATIO = 1.31


class ScorecardView(QWidget):
    def __init__(self, rnd: K.Round, sep: str, parent=None):
        super().__init__(parent)
        self.rnd, self.sep = rnd, sep
        self.setMinimumSize(420, int(420 * SCORECARD_RATIO))

    def paintEvent(self, _):
        p = QPainter(self)
        w = min(self.width(), self.height() / SCORECARD_RATIO)
        rect = QRectF((self.width() - w) / 2, 0, w, w * SCORECARD_RATIO)
        paint_scorecard(p, rect, self.rnd, self.sep)
        p.end()


def export_scorecard(rnd: K.Round, path: str, sep: str = "."):
    """Salva il foglio del risultato in PDF (A4) o PNG, secondo l'estensione."""
    if path.lower().endswith(".pdf"):
        writer = QPdfWriter(path)
        writer.setPageSize(QPageSize(QPageSize.PageSizeId.A4))
        writer.setPageMargins(QMarginsF(0, 0, 0, 0))
        writer.setResolution(300)
        writer.setTitle(f"{rnd.name} · {get_event(rnd.event).name}")
        p = QPainter(writer)
        page = QRectF(0, 0, writer.width(), writer.height())
        w = min(page.width(), page.height() / SCORECARD_RATIO)
        paint_scorecard(p, QRectF((page.width() - w) / 2, (page.height() - w * SCORECARD_RATIO) / 2, w, w * SCORECARD_RATIO), rnd, sep)
        p.end()
        return
    width = 1200
    img = QImage(QSizeF(width, width * SCORECARD_RATIO).toSize(), QImage.Format.Format_ARGB32)
    img.fill(QColor("#ffffff"))
    p = QPainter(img)
    paint_scorecard(p, QRectF(0, 0, width, width * SCORECARD_RATIO), rnd, sep)
    p.end()
    if not img.save(path):
        raise OSError(tr('Impossibile salvare {0}', f'{path}'))


class RoundResultDialog(QDialog):
    """Risultato del turno: foglio, riga da copiare, download PDF/PNG; per le sfide il
    codice risultato da mandare e il confronto con gli altri."""

    def __init__(self, parent, rnd: K.Round, store: K.CompetitionStore, sep: str):
        super().__init__(parent)
        self.rnd, self.store, self.sep = rnd, store, sep
        self.setWindowTitle(tr('Risultato · {0}', f'{rnd.name}'))
        self.resize(760, 820)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 14, 16, 14)
        tabs = QTabWidget()
        lay.addWidget(tabs)
        page = QWidget()
        pl = QVBoxLayout(page)
        pl.addWidget(ScorecardView(rnd, sep), 1)
        ev = get_event(rnd.event)
        self.line = K.result_line(ev.name, rnd.fmt, rnd.attempts, rnd.cutoff, sep)
        lab = QLabel(self.line)
        lab.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        lab.setWordWrap(True)
        pl.addWidget(lab)
        row = QHBoxLayout()
        download = QPushButton(tr('Scarica'))
        download.setProperty("primary", True)
        menu = QMenu(download)
        menu.addAction("PDF", lambda: self._download("pdf"))
        menu.addAction(tr('Immagine PNG'), lambda: self._download("png"))
        download.setMenu(menu)
        row.addWidget(download)
        copy = QPushButton(tr('Copia testo'))
        copy.clicked.connect(lambda: QGuiApplication.clipboard().setText(self.line))
        row.addWidget(copy)
        row.addStretch(1)
        pl.addLayout(row)
        tabs.addTab(page, tr('Foglio del risultato'))
        close = QPushButton(tr('Chiudi'))
        close.clicked.connect(self.accept)
        lay.addWidget(close, 0, Qt.AlignmentFlag.AlignRight)

    def _download(self, kind: str):
        ev = get_event(self.rnd.event).short_name.replace(" ", "_")
        name = tr('risultato_{0}_{1}.{2}', f'{ev}', f'{datetime.fromtimestamp(self.rnd.date):%Y%m%d_%H%M}', f'{kind}')
        path, _ = QFileDialog.getSaveFileName(self, tr('Scarica il risultato'), name,
                                              "PDF (*.pdf)" if kind == "pdf" else tr('Immagine PNG (*.png)'))
        if not path:
            return
        if not path.lower().endswith("." + kind):
            path += "." + kind
        try:
            export_scorecard(self.rnd, path, self.sep)
        except OSError as e:
            QMessageBox.warning(self, tr('Scarica'), str(e))


# ============================================================================ storico
class HistoryDialog(QDialog):
    """Gare giocate: doppio clic per il foglio del risultato."""

    def __init__(self, parent, store: K.CompetitionStore, sep: str):
        super().__init__(parent)
        self.store, self.sep = store, sep
        self.setWindowTitle(tr('Storico delle gare'))
        self.resize(760, 520)
        lay = QVBoxLayout(self)
        self.table = QTableWidget(0, 6)
        self.table.setHorizontalHeaderLabels([tr('Data'), tr('Evento'), tr('Gara'), tr('Turno'), tr('Migliore'), tr('Media')])
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
        self.table.verticalHeader().setVisible(False)
        self.table.cellDoubleClicked.connect(self._open)
        lay.addWidget(self.table, 1)
        row = QHBoxLayout()
        delete = QPushButton(tr('Elimina'))
        delete.clicked.connect(self._delete)
        row.addWidget(delete)
        row.addStretch(1)
        close = QPushButton(tr('Chiudi'))
        close.clicked.connect(self.accept)
        row.addWidget(close)
        lay.addLayout(row)
        self._fill()

    def _rounds(self) -> list[K.Round]:
        return list(reversed(self.store.rounds))

    def _fill(self):
        rounds = self._rounds()
        self.table.setRowCount(len(rounds))
        for r, rnd in enumerate(rounds):
            res = K.round_result(rnd.fmt, rnd.values(), rnd.cutoff)
            cells = [datetime.fromtimestamp(rnd.date).strftime("%d/%m/%Y %H:%M"), get_event(rnd.event).name,
                     rnd.name, rnd.round_name,
                     K.format_result(res["best"], self.sep),
                     K.format_result(res["average"], self.sep) if res["average"] is not None else "-"]
            for c, text in enumerate(cells):
                it = QTableWidgetItem(text)
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                self.table.setItem(r, c, it)

    def _open(self, row: int, _col: int):
        RoundResultDialog(self, self._rounds()[row], self.store, self.sep).exec()

    def _delete(self):
        row = self.table.currentRow()
        if row < 0:
            return
        rnd = self._rounds()[row]
        if QMessageBox.question(self, tr('Elimina'), tr('Eliminare “{0}” del {1}?', f'{rnd.name}', f'{_date_text(rnd.date)}')) \
                != QMessageBox.StandardButton.Yes:
            return
        self.store.rounds.remove(rnd)
        self.store.save()
        self._fill()
