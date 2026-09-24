"""Modalità del timer e riquadro della modalità attiva sopra lo scramble.

Normale, Tempi divisi e Allenamento casi corrispondono al tipo della sessione aperta
(normale, a fasi, di allenamento); Gara e Sfida sono un turno in corso, con gli scramble
del turno e le solve salvate nello storico delle gare."""

from __future__ import annotations

from PyQt6.QtCore import QSize, Qt
from PyQt6.QtWidgets import QFrame, QHBoxLayout, QLabel, QPushButton

MODE_NORMAL, MODE_PHASES, MODE_TRAINING, MODE_COMP, MODE_CHALLENGE = (
    "normal", "phases", "training", "comp", "challenge")
MODES = [(MODE_NORMAL, "Normale"), (MODE_PHASES, "Tempi divisi"), (MODE_TRAINING, "Allenamento casi"),
         (MODE_COMP, "Gara"), (MODE_CHALLENGE, "Sfida")]
MODE_TIPS = {
    MODE_NORMAL: "Le sessioni di sempre",
    MODE_PHASES: "Più pressioni durante la solve: una per fase (sessione a parte, record solo interni)",
    MODE_TRAINING: "Scramble che portano ai casi scelti (OLL, PLL, CLL) e tempi di ogni caso",
    MODE_COMP: "5 tentativi con ispezione obbligatoria, cutoff e tempo limite, risultato WCA",
    MODE_CHALLENGE: "Gli stessi scramble per più persone con un codice, poi il confronto",
}


class ModeBar(QFrame):
    """Testo della modalità attiva e i suoi pulsanti; nascosto in modalità normale."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setProperty("panel", True)
        self.setObjectName("ModeBar")
        lay = QHBoxLayout(self)
        lay.setContentsMargins(14, 6, 8, 6)
        lay.setSpacing(8)
        self.icon = QLabel()
        self.icon.setFixedSize(18, 18)
        lay.addWidget(self.icon)
        self.text = QLabel()
        self.text.setTextFormat(Qt.TextFormat.RichText)
        self.text.setWordWrap(True)
        lay.addWidget(self.text, 1)
        self._buttons_layout = QHBoxLayout()
        self._buttons_layout.setSpacing(6)
        lay.addLayout(self._buttons_layout)
        self._actions: list[tuple[str, object]] = []
        self.hide()

    def show_mode(self, icon, text: str, actions: list[tuple[str, object]]):
        """`actions`: (testo del pulsante, funzione). I pulsanti si rifanno solo se cambiano
        (la barra si aggiorna a ogni solve)."""
        self.icon.setPixmap(icon.pixmap(QSize(18, 18)))
        self.text.setText(text)
        if actions != self._actions:
            self._actions = list(actions)
            while self._buttons_layout.count():
                w = self._buttons_layout.takeAt(0).widget()
                if w is not None:
                    w.hide()                   # sparisce subito, prima che Qt lo distrugga
                    w.deleteLater()
            for label, fn in actions:
                b = QPushButton(label, self)
                b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
                b.setCursor(Qt.CursorShape.PointingHandCursor)
                b.clicked.connect(fn)
                self._buttons_layout.addWidget(b)
        self.show()
