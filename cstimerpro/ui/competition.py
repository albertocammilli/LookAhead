"""Modalità gara e sfide: turno in corso, finestre di preparazione e di conferma dei
tentativi, foglio del risultato (PDF o PNG), storico delle gare e confronto delle sfide.

Il turno usa gli scramble riservati per lui (5, o 3 per il 3BLD, più 2 di riserva); le
solve non entrano nelle sessioni: finiscono nello storico delle gare."""

from __future__ import annotations

import math
import time
from datetime import datetime

from PyQt6.QtCore import QMarginsF, QObject, QRectF, QSizeF, Qt, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QGuiApplication, QImage, QPageSize, QPainter, QPdfWriter, QPen
from PyQt6.QtWidgets import (QAbstractItemView, QButtonGroup, QDialog, QDialogButtonBox, QFileDialog, QFormLayout,
                             QHBoxLayout, QHeaderView, QLabel, QLineEdit, QMenu, QMessageBox, QPlainTextEdit,
                             QPushButton, QTableWidget, QTableWidgetItem, QTabWidget, QVBoxLayout, QWidget)

from .. import competition as K
from ..events import get_event
from ..timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_solve, parse_time_text

MONTHS = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre",
          "ottobre", "novembre", "dicembre"]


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
                 challenge: dict | None = None, parent=None):
        super().__init__(parent)
        self.event = event
        self.fmt = get_event(event).comp_format
        self.scrambles, self.extras = list(scrambles), list(extras)
        self.cutoff, self.limit = cutoff, limit
        self.name, self.round_name, self.competitor = name, round_name, competitor
        self.target = target
        self.challenge = challenge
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
                       self.challenge["id"] if self.challenge else "")

    # -- testo della barra della modalità ------------------------------------------------------
    def info_html(self, fmt_time) -> str:
        what = "Sfida" if self.challenge else "Gara"
        parts = [f"<b>{what}</b>", get_event(self.event).name,
                 f"tentativo <b>{self.current_label()}</b> di {self.total}"]
        if self.cutoff:
            parts.append(f"cutoff {limit_text(self.cutoff)}")
        if self.limit:
            parts.append(f"limite {limit_text(self.limit)}")
        done = [K.format_result(v) for v in self.values()]
        if done:
            parts.append("tempi: " + " ".join(done))
        if self.fmt == "ao5" and len(self.attempts) == 4:
            bpa, wpa = K.bpa_wpa(self.values())
            parts.append(f"BPA <b>{K.format_result(bpa)}</b> · WPA <b>{K.format_result(wpa)}</b>")
            if math.isfinite(self.target):
                need = K.needed_for(self.values(), self.target)
                if need is None:
                    parts.append(f"obiettivo {fmt_time(self.target)} non più raggiungibile")
                elif math.isinf(need):
                    parts.append(f"obiettivo {fmt_time(self.target)} già in tasca")
                else:
                    parts.append(f"per l'obiettivo {fmt_time(self.target)}: meno di <b>{fmt_time(need)}</b>")
        return "  ·  ".join(parts)


# ============================================================================ preparazione
class CompetitionSetupDialog(QDialog):
    """Cutoff, tempo limite, nome della gara e del turno, concorrente e obiettivo."""

    def __init__(self, parent, event: str, store: K.CompetitionStore, competitor: str, target_hint: float,
                 challenge: dict | None = None):
        super().__init__(parent)
        ev = get_event(event)
        self.setWindowTitle("Sfida" if challenge else "Gara")
        self.setMinimumWidth(480)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(18, 16, 18, 16)
        title = QLabel(("Sfida di " + challenge["n"] if challenge and challenge.get("n") else
                        "Sfida" if challenge else "Nuova gara") + f" · {ev.name}")
        f = title.font()
        f.setPointSizeF(f.pointSizeF() + 4)
        f.setBold(True)
        title.setFont(f)
        lay.addWidget(title)
        fmt = "migliore di 3, senza ispezione" if ev.comp_format == "bo3" else \
            "media di 5 (tolti il migliore e il peggiore), ispezione di 15 secondi"
        info = QLabel(f"Formato WCA: {fmt}. Dopo ogni tentativo confermi tempo e penalità, come con il "
                      "giudice; con uno scramble sbagliato puoi rifarlo con uno dei 2 di riserva.")
        info.setProperty("hint", True)
        info.setWordWrap(True)
        lay.addWidget(info)
        form = QFormLayout()
        cutoff, limit = store.limits_for(event)
        self.cutoff = QLineEdit(limit_text(cutoff))
        self.cutoff.setPlaceholderText("nessuno")
        self.limit = QLineEdit(limit_text(limit))
        self.limit.setPlaceholderText("nessuno")
        self.name = QLineEdit((f"Sfida di {challenge['n']}" if challenge.get("n") else "Sfida") if challenge
                              else "Gara di casa")
        self.round_name = QLineEdit("Primo turno")
        self.competitor = QLineEdit(competitor)
        self.target = QLineEdit()
        self.target.setPlaceholderText("facoltativo, es. " + (limit_text(int(target_hint)) if math.isfinite(target_hint)
                                                              else "12.00"))
        attempts = K.CUTOFF_ATTEMPTS[ev.comp_format]
        form.addRow("Cutoff", self.cutoff)
        form.addRow("", self._hint(f"Senza un risultato sotto il cutoff nei primi {attempts} "
                                   f"{'tentativi' if attempts > 1 else 'tentativo'} il turno finisce lì."))
        form.addRow("Tempo limite", self.limit)
        form.addRow("", self._hint("Oltre il tempo limite il tentativo è DNF."))
        form.addRow("Gara", self.name)
        form.addRow("Turno", self.round_name)
        form.addRow("Concorrente", self.competitor)
        if ev.comp_format == "ao5":
            form.addRow("Obiettivo di media", self.target)
            form.addRow("", self._hint("Prima dell'ultimo tentativo ti dico il tempo che ti serve (se vuoto, "
                                       "il tuo PB di media)."))
        lay.addLayout(form)
        self.error = QLabel()
        self.error.setStyleSheet("color: #e5484d;")
        lay.addWidget(self.error)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        bb.button(QDialogButtonBox.StandardButton.Ok).setText("Inizia")
        bb.button(QDialogButtonBox.StandardButton.Cancel).setText("Annulla")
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
            self.error.setText("Tempo non valido (es. 1:00, 45, 10:00).")
            return
        if cutoff and limit and cutoff > limit:
            self.error.setText("Il cutoff non può superare il tempo limite.")
            return
        self.values = dict(cutoff=cutoff, limit=limit, name=self.name.text().strip() or "Gara",
                           round_name=self.round_name.text().strip() or "Primo turno",
                           competitor=self.competitor.text().strip(),
                           target=float(target) if target else self._target_hint)
        self.accept()


# ============================================================================ conferma del tentativo
class AttemptDialog(QDialog):
    """Il tempo appena fatto, come lo legge il giudice: penalità da confermare, oppure
    tentativo da rifare con uno scramble di riserva."""

    def __init__(self, parent, rnd: RoundController, attempt: K.Attempt, millis: bool, sep: str):
        super().__init__(parent)
        self.setWindowTitle(f"Tentativo {rnd.current_label()}")
        self.setMinimumWidth(420)
        self.attempt = attempt
        self.redo = False
        self._millis, self._sep = millis, sep
        lay = QVBoxLayout(self)
        lay.setContentsMargins(20, 16, 20, 16)
        lay.setSpacing(10)
        head = QLabel(f"TENTATIVO {rnd.current_label()} DI {rnd.total}")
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
        for pen, label in ((PEN_OK, "Nessuna penalità"), (PEN_PLUS2, "+2"), (PEN_DNF, "DNF")):
            b = QPushButton(label)
            b.setCheckable(True)
            b.setChecked(pen == attempt.penalty)
            b.clicked.connect(lambda _=False, p=pen: self._set_penalty(p))
            self.group.addButton(b)
            row.addWidget(b)
        lay.addLayout(row)
        actions = QHBoxLayout()
        redo = QPushButton(f"Scramble sbagliato: rifai (riserva {rnd.extras_left()})")
        redo.setEnabled(rnd.extras_left() > 0)
        redo.clicked.connect(self._redo)
        actions.addWidget(redo)
        actions.addStretch(1)
        ok = QPushButton("Conferma")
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
            notes.append("Oltre il tempo limite: il tentativo è DNF.")
        if a.penalty != PEN_DNF:
            notes.append(f"Tempo del timer {format_solve(a.raw, PEN_OK, self._millis, self._sep)}.")
        self.note.setText(" ".join(notes))

    def _redo(self):
        self.redo = True
        self.accept()


# ============================================================================ foglio del risultato
def paint_scorecard(p: QPainter, rect: QRectF, rnd: K.Round, sep: str = "."):
    """Foglio del risultato in stile scorecard WCA (bianco, per la stampa)."""
    p.save()
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.fillRect(rect, QColor("#ffffff"))
    ink, soft, line = QColor("#16181d"), QColor("#5d6472"), QColor("#c9ced8")
    pad = rect.width() * 0.05
    x0, y = rect.left() + pad, rect.top() + pad
    w = rect.width() - 2 * pad
    unit = rect.width() / 60

    def font(size, bold=False, mono=False):
        f = QFont("Consolas" if mono else "Segoe UI")
        f.setPixelSize(max(6, int(size * unit)))
        f.setBold(bold)
        return f

    def text(x, y_, width, height, s, f, color=ink, align=Qt.AlignmentFlag.AlignLeft):
        p.setFont(f)
        p.setPen(color)
        p.drawText(QRectF(x, y_, width, height), int(align | Qt.AlignmentFlag.AlignVCenter), s)

    ev = get_event(rnd.event)
    text(x0, y, w, 3.2 * unit, rnd.name, font(2.6, True))
    y += 3.4 * unit
    text(x0, y, w, 2.2 * unit, f"{ev.name}  ·  {rnd.round_name}  ·  {_date_text(rnd.date)}", font(1.6), soft)
    y += 2.4 * unit
    who = rnd.competitor or "Concorrente"
    text(x0, y, w, 2.6 * unit, who, font(2.0, True))
    y += 2.8 * unit
    limits = []
    fmt_name = "Migliore di 3" if rnd.fmt == "bo3" else "Media di 5"
    limits.append(fmt_name)
    if rnd.cutoff:
        limits.append(f"Cutoff {limit_text(rnd.cutoff)}")
    if rnd.limit:
        limits.append(f"Tempo limite {limit_text(rnd.limit)}")
    text(x0, y, w, 2.0 * unit, "  ·  ".join(limits), font(1.4), soft)
    y += 3.0 * unit
    # tabella dei tentativi
    col_n, col_res = 4 * unit, 10 * unit
    col_scr = w - col_n - col_res
    row_h = 4.4 * unit
    p.setPen(QPen(line, max(1.0, unit * 0.12)))
    p.drawLine(int(x0), int(y), int(x0 + w), int(y))
    text(x0, y, col_n, 2.6 * unit, "#", font(1.3, True), soft)
    text(x0 + col_n, y, col_scr, 2.6 * unit, "Scramble", font(1.3, True), soft)
    text(x0 + col_n + col_scr, y, col_res, 2.6 * unit, "Risultato", font(1.3, True), soft,
         Qt.AlignmentFlag.AlignRight)
    y += 2.8 * unit
    values = rnd.values()
    plus2 = any(a.penalty == PEN_PLUS2 and math.isfinite(a.value) for a in rnd.attempts)
    trimmed = set()
    if rnd.fmt == "ao5" and len(values) == 5:
        order = sorted(range(5), key=lambda i: (values[i], i))
        trimmed = {order[0], order[-1]}
    rows = []                                  # (etichetta, scramble, risultato)
    for i in range(K.ATTEMPTS[rnd.fmt]):
        if i < len(rnd.attempts):
            a = rnd.attempts[i]
            res = K.format_result(a.value, sep)
            if a.penalty == PEN_PLUS2 and math.isfinite(a.value):
                res += "+"                             # come nel resto dell'app: +2 compreso
            rows.append((str(i + 1) + (f" ({a.extra})" if a.extra else ""), a.scramble,
                         f"({res})" if i in trimmed else res))
        else:
            rows.append((str(i + 1), "", "—"))
    # righe alte quanto lo scramble (il Megaminx tiene le sue 7 righe); se il foglio non basta
    # il carattere degli scramble si rimpicciolisce
    flags = int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter | Qt.TextFlag.TextWordWrap)
    room = rect.bottom() - pad - 8.0 * unit - y          # sotto: migliore, media e nota
    size = 1.05
    while True:
        f_scr = font(size, mono=True)
        p.setFont(f_scr)
        heights = [max(4.4 * unit, p.boundingRect(QRectF(0, 0, col_scr - unit, 1e6), flags, scr).height() + unit)
                   for _, scr, _ in rows]
        if sum(heights) <= room or size <= 0.6:
            break
        size *= 0.9
    for (label, scr, res), row_h in zip(rows, heights):
        p.setPen(QPen(line, max(1.0, unit * 0.1)))
        p.drawLine(int(x0), int(y), int(x0 + w), int(y))
        text(x0, y, col_n, row_h, label, font(1.6, True))
        p.setFont(f_scr)
        p.setPen(soft)
        p.drawText(QRectF(x0 + col_n, y + 0.5 * unit, col_scr - unit, row_h - unit), flags, scr)
        text(x0 + col_n + col_scr, y, col_res, row_h, res, font(1.9, True), ink, Qt.AlignmentFlag.AlignRight)
        y += row_h
    p.setPen(QPen(line, max(1.0, unit * 0.12)))
    p.drawLine(int(x0), int(y), int(x0 + w), int(y))
    y += 1.2 * unit
    res = K.round_result(rnd.fmt, values, rnd.cutoff)
    best = K.format_result(res["best"], sep) if values else "—"
    text(x0, y, w / 2, 3.4 * unit, f"Migliore  {best}", font(2.2, True))
    if rnd.fmt == "ao5":
        avg = K.format_result(res["average"], sep) if res["average"] is not None else (
            "cutoff non superato" if not res["made_cutoff"] else "—")
        text(x0 + w / 2, y, w / 2, 3.4 * unit, f"Media  {avg}", font(2.2, True), ink, Qt.AlignmentFlag.AlignRight)
    elif res["average"] is not None:
        text(x0 + w / 2, y, w / 2, 3.4 * unit, f"Media di 3  {K.format_result(res['average'], sep)}", font(1.8),
             soft, Qt.AlignmentFlag.AlignRight)
    if plus2:
        text(x0, y + 3.8 * unit, w, 2.0 * unit, "+ = tempo con la penalità di 2 secondi (già compresa)", font(1.2),
             soft)
    p.restore()


SCORECARD_RATIO = 1.25            # altezza / larghezza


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
    """Salva il foglio del risultato in PDF (A5) o PNG, secondo l'estensione."""
    if path.lower().endswith(".pdf"):
        writer = QPdfWriter(path)
        writer.setPageSize(QPageSize(QPageSize.PageSizeId.A5))
        writer.setPageMargins(QMarginsF(0, 0, 0, 0))
        writer.setResolution(300)
        writer.setTitle(f"{rnd.name} · {get_event(rnd.event).name}")
        p = QPainter(writer)
        page = QRectF(0, 0, writer.width(), writer.height())
        w = min(page.width(), page.height() / SCORECARD_RATIO)
        paint_scorecard(p, QRectF((page.width() - w) / 2, 0, w, w * SCORECARD_RATIO), rnd, sep)
        p.end()
        return
    width = 1200
    img = QImage(QSizeF(width, width * SCORECARD_RATIO).toSize(), QImage.Format.Format_ARGB32)
    img.fill(QColor("#ffffff"))
    p = QPainter(img)
    paint_scorecard(p, QRectF(0, 0, width, width * SCORECARD_RATIO), rnd, sep)
    p.end()
    if not img.save(path):
        raise OSError(f"Impossibile salvare {path}")


class RoundResultDialog(QDialog):
    """Risultato del turno: foglio, riga da copiare, download PDF/PNG; per le sfide il
    codice risultato da mandare e il confronto con gli altri."""

    def __init__(self, parent, rnd: K.Round, store: K.CompetitionStore, sep: str):
        super().__init__(parent)
        self.rnd, self.store, self.sep = rnd, store, sep
        self.setWindowTitle(f"Risultato · {rnd.name}")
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
        download = QPushButton("Scarica")
        download.setProperty("primary", True)
        menu = QMenu(download)
        menu.addAction("PDF", lambda: self._download("pdf"))
        menu.addAction("Immagine PNG", lambda: self._download("png"))
        download.setMenu(menu)
        row.addWidget(download)
        copy = QPushButton("Copia testo")
        copy.clicked.connect(lambda: QGuiApplication.clipboard().setText(self.line))
        row.addWidget(copy)
        row.addStretch(1)
        pl.addLayout(row)
        tabs.addTab(page, "Foglio del risultato")
        if rnd.challenge:
            tabs.addTab(ChallengeCompare(self, rnd, store, sep), "Confronto della sfida")
        close = QPushButton("Chiudi")
        close.clicked.connect(self.accept)
        lay.addWidget(close, 0, Qt.AlignmentFlag.AlignRight)

    def _download(self, kind: str):
        ev = get_event(self.rnd.event).short_name.replace(" ", "_")
        name = f"risultato_{ev}_{datetime.fromtimestamp(self.rnd.date):%Y%m%d_%H%M}.{kind}"
        path, _ = QFileDialog.getSaveFileName(self, "Scarica il risultato", name,
                                              "PDF (*.pdf)" if kind == "pdf" else "Immagine PNG (*.png)")
        if not path:
            return
        if not path.lower().endswith("." + kind):
            path += "." + kind
        try:
            export_scorecard(self.rnd, path, self.sep)
        except OSError as e:
            QMessageBox.warning(self, "Scarica", str(e))


# ============================================================================ sfide
class ChallengeCompare(QWidget):
    """Codice risultato da mandare e tabella di confronto con i codici ricevuti."""

    def __init__(self, parent, rnd: K.Round, store: K.CompetitionStore, sep: str):
        super().__init__(parent)
        self.rnd, self.store, self.sep = rnd, store, sep
        lay = QVBoxLayout(self)
        mine = K.result_code(rnd.challenge, rnd.event, rnd.competitor or "Io", rnd.attempts)
        lay.addWidget(QLabel("Il tuo codice risultato: mandalo a chi fa la sfida con te."))
        code = QPlainTextEdit(mine)
        code.setReadOnly(True)
        code.setMaximumHeight(70)
        lay.addWidget(code)
        copy = QPushButton("Copia il codice risultato")
        copy.clicked.connect(lambda: QGuiApplication.clipboard().setText(mine))
        lay.addWidget(copy, 0, Qt.AlignmentFlag.AlignLeft)
        lay.addSpacing(8)
        lay.addWidget(QLabel("Incolla qui i codici risultato degli altri (uno per riga):"))
        self.input = QPlainTextEdit()
        self.input.setMaximumHeight(80)
        lay.addWidget(self.input)
        add = QPushButton("Aggiungi al confronto")
        add.clicked.connect(self._add)
        lay.addWidget(add, 0, Qt.AlignmentFlag.AlignLeft)
        self.status = QLabel()
        self.status.setProperty("hint", True)
        lay.addWidget(self.status)
        self.table = QTableWidget()
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        lay.addWidget(self.table, 1)
        self._fill()

    def _add(self):
        added, bad = 0, 0
        for line in self.input.toPlainText().splitlines():
            if not line.strip():
                continue
            try:
                res = K.read_result(line)
            except ValueError:
                bad += 1
                continue
            if res["id"] != self.rnd.challenge:
                bad += 1
                continue
            added += self.store.add_received(res)
        self.store.save()
        self.input.clear()
        self.status.setText(f"Aggiunti {added}" + (f", {bad} non validi o di un'altra sfida" if bad else ""))
        self._fill()

    def _fill(self):
        people = [(self.rnd.competitor or "Tu", self.rnd.attempts)]
        people += [(r.get("n") or "?", K.result_attempts(r)) for r in self.store.received.get(self.rnd.challenge, [])]
        fmt = self.rnd.fmt
        n = K.ATTEMPTS[fmt]
        results = [K.round_result(fmt, [a.value for a in att], self.rnd.cutoff) for _, att in people]
        key = [(r["average"] if r["average"] is not None and fmt == "ao5" else math.inf, r["best"]) for r in results]
        order = sorted(range(len(people)), key=lambda i: key[i])
        self.table.setColumnCount(len(people))
        self.table.setRowCount(n + 2)
        self.table.setHorizontalHeaderLabels([f"{k + 1}. {people[i][0]}" for k, i in enumerate(order)])
        self.table.setVerticalHeaderLabels([str(i + 1) for i in range(n)] + ["Migliore",
                                                                             "Media" if fmt == "ao5" else "Media di 3"])
        best_attempt = [min((people[i][1][a].value for i in range(len(people)) if a < len(people[i][1])),
                            default=math.inf) for a in range(n)]
        for col, i in enumerate(order):
            att = people[i][1]
            for a in range(n):
                v = att[a].value if a < len(att) else None
                it = QTableWidgetItem(K.format_result(v, self.sep) if v is not None else "—")
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                if v is not None and v == best_attempt[a] and math.isfinite(v):
                    f = it.font()
                    f.setBold(True)
                    it.setFont(f)
                self.table.setItem(a, col, it)
            res = results[i]
            for r, v in ((n, res["best"]), (n + 1, res["average"])):
                it = QTableWidgetItem(K.format_result(v, self.sep))
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                f = it.font()
                f.setBold(True)
                it.setFont(f)
                self.table.setItem(r, col, it)
        self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)


class ChallengeDialog(QDialog):
    """Crea una sfida (codice con gli scramble) o partecipa incollando un codice."""

    def __init__(self, parent, event: str, name: str):
        super().__init__(parent)
        self.setWindowTitle("Sfida")
        self.setMinimumWidth(560)
        self.choice = None                       # ("create", nome) o ("join", sfida)
        lay = QVBoxLayout(self)
        tabs = QTabWidget()
        lay.addWidget(tabs)
        create = QWidget()
        cl = QVBoxLayout(create)
        info = QLabel(f"Crea una sfida di {get_event(event).name}: preparo {K.ATTEMPTS[get_event(event).comp_format]} "
                      "scramble (più 2 di riserva) e un codice da mandare agli altri. Tutti fate la gara con gli "
                      "stessi scramble, poi vi scambiate i codici risultato per il confronto.")
        info.setWordWrap(True)
        cl.addWidget(info)
        form = QFormLayout()
        self.name = QLineEdit(name)
        form.addRow("Il tuo nome", self.name)
        cl.addLayout(form)
        cl.addStretch(1)
        go = QPushButton("Crea la sfida")
        go.setProperty("primary", True)
        go.clicked.connect(lambda: self._done(("create", self.name.text().strip())))
        cl.addWidget(go, 0, Qt.AlignmentFlag.AlignRight)
        tabs.addTab(create, "Crea")
        join = QWidget()
        jl = QVBoxLayout(join)
        jl.addWidget(QLabel("Incolla il codice della sfida che ti hanno mandato:"))
        self.code = QPlainTextEdit()
        self.code.setMaximumHeight(90)
        jl.addWidget(self.code)
        self.join_info = QLabel()
        self.join_info.setProperty("hint", True)
        self.join_info.setWordWrap(True)
        jl.addWidget(self.join_info)
        jl.addStretch(1)
        go2 = QPushButton("Partecipa")
        go2.setProperty("primary", True)
        go2.clicked.connect(self._join)
        jl.addWidget(go2, 0, Qt.AlignmentFlag.AlignRight)
        tabs.addTab(join, "Partecipa")
        cancel = QPushButton("Annulla")
        cancel.clicked.connect(self.reject)
        lay.addWidget(cancel, 0, Qt.AlignmentFlag.AlignRight)

    def _join(self):
        try:
            ch = K.read_challenge(self.code.toPlainText())
        except ValueError:
            self.join_info.setText("Codice non valido: controlla di averlo copiato tutto.")
            return
        self._done(("join", ch))

    def _done(self, choice):
        self.choice = choice
        self.accept()


class ChallengeCodeDialog(QDialog):
    """Il codice della sfida appena creata, da copiare."""

    def __init__(self, parent, code: str):
        super().__init__(parent)
        self.setWindowTitle("Codice della sfida")
        self.setMinimumWidth(520)
        lay = QVBoxLayout(self)
        lay.addWidget(QLabel("Manda questo codice a chi vuoi sfidare. Quando sei pronto, inizia la tua gara."))
        box = QPlainTextEdit(code)
        box.setReadOnly(True)
        box.setMinimumHeight(150)                  # il codice intero, senza scorrere
        lay.addWidget(box)
        row = QHBoxLayout()
        copy = QPushButton("Copia il codice")
        copy.clicked.connect(lambda: QGuiApplication.clipboard().setText(code))
        row.addWidget(copy)
        row.addStretch(1)
        go = QPushButton("Inizia la gara")
        go.setProperty("primary", True)
        go.clicked.connect(self.accept)
        row.addWidget(go)
        lay.addLayout(row)


# ============================================================================ storico
class HistoryDialog(QDialog):
    """Gare e sfide giocate: doppio clic per il foglio del risultato."""

    def __init__(self, parent, store: K.CompetitionStore, sep: str):
        super().__init__(parent)
        self.store, self.sep = store, sep
        self.setWindowTitle("Storico delle gare")
        self.resize(760, 520)
        lay = QVBoxLayout(self)
        self.table = QTableWidget(0, 6)
        self.table.setHorizontalHeaderLabels(["Data", "Evento", "Gara", "Turno", "Migliore", "Media"])
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
        self.table.verticalHeader().setVisible(False)
        self.table.cellDoubleClicked.connect(self._open)
        lay.addWidget(self.table, 1)
        row = QHBoxLayout()
        delete = QPushButton("Elimina")
        delete.clicked.connect(self._delete)
        row.addWidget(delete)
        row.addStretch(1)
        close = QPushButton("Chiudi")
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
            challenge = rnd.challenge and "sfida" not in rnd.name.lower()
            cells = [datetime.fromtimestamp(rnd.date).strftime("%d/%m/%Y %H:%M"), get_event(rnd.event).name,
                     rnd.name + (" (sfida)" if challenge else ""), rnd.round_name,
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
        if QMessageBox.question(self, "Elimina", f"Eliminare “{rnd.name}” del {_date_text(rnd.date)}?") \
                != QMessageBox.StandardButton.Yes:
            return
        self.store.rounds.remove(rnd)
        self.store.save()
        self._fill()
