"""Modalità del timer e riquadro della modalità attiva sopra lo scramble.

Timer e Algorithm trainer usano sessioni. La pagina Gara ha turni e storico dedicati,
senza creare o modificare sessioni."""

from __future__ import annotations

from cstimerpro.i18n import tr

from PyQt6.QtCore import QSize, Qt
from PyQt6.QtWidgets import QBoxLayout, QFrame, QHBoxLayout, QLabel, QPushButton, QSizePolicy, QWidget

MODE_NORMAL, MODE_TRAINING, MODE_COMP = "normal", "training", "comp"
MODES = [(MODE_NORMAL, "Timer"), (MODE_TRAINING, "Algorithm trainer"), (MODE_COMP, tr('Gara'))]
MODE_TIPS = {
    MODE_NORMAL: tr('Torna alle sessioni del timer'),
    MODE_TRAINING: tr('Allenati sui casi OLL, PLL e CLL e confronta le medie dei casi'),
    MODE_COMP: tr('Gare con tentativi, cutoff, tempo limite e storico dedicato'),
}


class ModeBar(QFrame):
    """Testo della modalità attiva e i suoi pulsanti; nascosto in modalità normale."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setProperty("panel", True)
        self.setObjectName("ModeBar")
        self.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Maximum)
        lay = QBoxLayout(QBoxLayout.Direction.LeftToRight, self)
        lay.setContentsMargins(14, 6, 8, 6)
        lay.setSpacing(8)
        heading = QWidget()
        row = QHBoxLayout(heading)
        row.setContentsMargins(0, 0, 0, 0)
        self.icon = QLabel()
        self.icon.setFixedSize(18, 18)
        row.addWidget(self.icon)
        self.text = QLabel()
        self.text.setTextFormat(Qt.TextFormat.RichText)
        self.text.setWordWrap(True)
        row.addWidget(self.text, 1)
        lay.addWidget(heading, 1)
        self.buttons = QWidget()
        self._buttons_layout = QHBoxLayout(self.buttons)
        self._buttons_layout.setContentsMargins(0, 0, 0, 0)
        self._buttons_layout.setSpacing(6)
        lay.addWidget(self.buttons)
        self._actions: list[tuple[str, object]] = []
        self.hide()

    def resizeEvent(self, event):
        self.layout().setDirection(QBoxLayout.Direction.TopToBottom if self.width() < 520
                                   else QBoxLayout.Direction.LeftToRight)
        super().resizeEvent(event)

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
            for i, (label, fn) in enumerate(actions):
                b = QPushButton(label, self)
                # con più azioni l'ultima (tornare al timer) è secondaria: pulsante leggero
                b.setProperty("ghost", len(actions) > 1 and i == len(actions) - 1)
                b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
                b.setCursor(Qt.CursorShape.PointingHandCursor)
                b.clicked.connect(fn)
                self._buttons_layout.addWidget(b)
        self.buttons.setVisible(bool(actions))
        self.show()
