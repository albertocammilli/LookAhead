"""Tempi divisi: fasi predefinite per evento, barra delle fasi nel dettaglio della solve,
tabella delle fasi nella colonna sinistra e finestra per sceglierle."""

from __future__ import annotations

from PyQt6.QtCore import QRectF, Qt
from PyQt6.QtGui import QColor, QFontMetricsF, QPainter
from PyQt6.QtWidgets import (QComboBox, QDialog, QDialogButtonBox, QFormLayout, QLabel, QLineEdit, QSizePolicy,
                             QVBoxLayout, QWidget)

from ..timefmt import format_pct, format_value
from .widgets import CompactTable

MAX_PHASES = 8
CFOP = ["Cross", "F2L", "OLL", "PLL"]
LSLL = ["Cross", "F2L", "LSLL"]
# preset proposti per evento (il primo è quello predefinito)
PRESETS = {
    "333": [CFOP, LSLL], "333oh": [CFOP, LSLL],
    "333bf": [["Memo", "Esecuzione"]],
    "222": [["Primo strato", "Ultimo strato"]],
    "444": [["Centri", "Spigoli", "3x3"]],
    "clock": [["Faccia davanti", "Faccia dietro"]],
    "minx": [["Stella", "F2L", "S2L", "Ultimo strato"]],
    "pyram": [["Primo strato", "Ultimo strato"]],
    "skewb": [["Primo strato", "Ultimo strato"]],
    "sq1": [["Forma", "Orientamento", "Permutazione"]],
}
# colori delle fasi (barra nel dettaglio)
PHASE_COLORS = ["#4f8cff", "#34c98e", "#f5a524", "#e5484d", "#a66bff", "#22c7d6", "#ff7ab8", "#9aa3b5"]


def default_phases(event: str) -> list[str]:
    return list(PRESETS.get(event, [["Fase 1", "Fase 2"]])[0])


class PhaseBar(QWidget):
    """Barra proporzionale con le fasi di una solve: nome e durata di ognuna."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.names: list[str] = []
        self.splits: list[int] = []
        self.fmt = str
        self.text_color = QColor("#ffffff")
        self.setMinimumHeight(46)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)

    def set_phases(self, names: list[str], splits: list[int] | None, fmt, text_color: str):
        self.names, self.splits, self.fmt = list(names), list(splits or []), fmt
        self.text_color = QColor(text_color)
        self.setVisible(bool(self.splits) and len(self.splits) == len(self.names))
        self.update()

    def paintEvent(self, _):
        if not self.splits:
            return
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        total = sum(self.splits)
        w, bar_h = self.width(), 12
        x = 0.0
        fm = QFontMetricsF(p.font())
        for i, (name, ms) in enumerate(zip(self.names, self.splits)):
            seg = w * ms / total if total else 0
            color = QColor(PHASE_COLORS[i % len(PHASE_COLORS)])
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(color)
            p.drawRoundedRect(QRectF(x + 1, 2, max(2.0, seg - 2), bar_h), 4, 4)
            label = f"{name} {self.fmt(ms)}"
            if fm.horizontalAdvance(label) > seg - 4:
                label = self.fmt(ms)
            if fm.horizontalAdvance(label) <= seg + 2:
                p.setPen(self.text_color)
                p.drawText(QRectF(x, bar_h + 6, seg, fm.height() + 2), int(Qt.AlignmentFlag.AlignCenter), label)
            x += seg
        p.end()


class PhaseTable(CompactTable):
    """Per ogni fase: media, migliore e peso sul totale (ao5 e ao12 nel suggerimento)."""

    def __init__(self, parent=None):
        super().__init__(["media", "migliore", "%"], narrow={2: 44}, parent=parent)

    def update_phases(self, names: list[str], rows: list[dict], millis: bool, sep: str):
        def f(v):
            return format_value(v, millis, sep)

        self.set_rows(names, [[f(row["mean"]), f(row["best"]), format_pct(row["share"])] for row in rows],
                      [f"{name}: ao5 {f(row['ao5'])}  ·  ao12 {f(row['ao12'])}  ·  il {format_pct(row['share'])} "
                       "del tempo di una solve" for name, row in zip(names, rows)])


class PhasesDialog(QDialog):
    """Fasi della sessione: uno dei preset dell'evento o nomi liberi (da 2 a 8)."""

    def __init__(self, parent, event: str, current: list[str], locked_count: bool):
        super().__init__(parent)
        self.setWindowTitle("Fasi della sessione")
        self.setMinimumWidth(460)
        lay = QVBoxLayout(self)
        form = QFormLayout()
        self.preset = QComboBox()
        for names in PRESETS.get(event, []):
            self.preset.addItem(" · ".join(names), names)
        self.preset.addItem("Nomi liberi", None)
        form.addRow("Fasi", self.preset)
        self.custom = QLineEdit(" · ".join(current))
        self.custom.setPlaceholderText("Nomi separati da · o da virgole, es. Cross, F2L, LSLL")
        form.addRow("Nomi", self.custom)
        lay.addLayout(form)
        hint = QLabel("Durante la solve premi un tasto alla fine di ogni fase: l'ultima pressione ferma il "
                      "timer. Con l'inserimento manuale scrivi la durata di ogni fase separate da uno spazio.")
        if locked_count:
            hint.setText(hint.text() + "\n\nLa sessione ha già delle solve: puoi rinominare le fasi, ma per "
                                       "cambiarne il numero crea una nuova sessione a fasi.")
        hint.setProperty("hint", True)
        hint.setWordWrap(True)
        lay.addWidget(hint)
        self.error = QLabel()
        self.error.setStyleSheet("color: #e5484d;")
        lay.addWidget(self.error)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        bb.button(QDialogButtonBox.StandardButton.Ok).setText("Salva")
        bb.button(QDialogButtonBox.StandardButton.Cancel).setText("Annulla")
        bb.accepted.connect(self._accept)
        bb.rejected.connect(self.reject)
        lay.addWidget(bb)
        self._count = len(current) if locked_count else None
        idx = self.preset.findData(current)
        self.preset.setCurrentIndex(idx if idx >= 0 else self.preset.count() - 1)
        self.preset.currentIndexChanged.connect(self._preset_changed)
        self._preset_changed()

    def _preset_changed(self, *_):
        names = self.preset.currentData()
        if names is not None:
            self.custom.setText(" · ".join(names))
        self.custom.setEnabled(names is None)

    def names(self) -> list[str]:
        raw = self.custom.text().replace("·", ",")
        return [n.strip() for n in raw.split(",") if n.strip()]

    def _accept(self):
        names = self.names()
        if not 2 <= len(names) <= MAX_PHASES:
            self.error.setText(f"Servono da 2 a {MAX_PHASES} fasi.")
            return
        if self._count is not None and len(names) != self._count:
            self.error.setText(f"Questa sessione ha {self._count} fasi: crea una nuova sessione a fasi per "
                               "cambiarne il numero.")
            return
        self.accept()


def phases_hint(names: list[str]) -> str:
    """"Cross → F2L → OLL → PLL" per la barra della modalità."""
    return " → ".join(names)
