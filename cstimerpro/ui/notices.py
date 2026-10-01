"""Messaggi sopra la schermata del timer: avvisi brevi e riquadro dei record."""

from __future__ import annotations

from cstimerpro.i18n import tr

from PyQt6.QtCore import QPoint, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtWidgets import QFrame, QHBoxLayout, QLabel, QPushButton

from . import motion
from .icons import ui_icon
from .theme import rgba


class Toast(QFrame):
    """Avviso breve, con un pulsante facoltativo (es. "Annulla"). `place(widget)` lo
    posiziona (lo decide la finestra)."""

    def __init__(self, parent, place):
        super().__init__(parent)
        self._place = place
        self.setObjectName("Toast")
        lay = QHBoxLayout(self)
        lay.setContentsMargins(20, 8, 10, 8)
        lay.setSpacing(12)
        self.label = QLabel()
        self.label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        lay.addWidget(self.label)
        self.button = QPushButton()
        self.button.setCursor(Qt.CursorShape.PointingHandCursor)
        self.button.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.button.clicked.connect(self._clicked)
        lay.addWidget(self.button)
        self._action = None
        self.hide()
        self._timer = QTimer(self, singleShot=True, interval=2600, timeout=lambda: motion.leave(self, dy=8))

    def show_text(self, text: str, colors: dict, ms: int = 2600, action: tuple[str, object] | None = None):
        self.label.setText(text)
        self._action = action
        self.button.setVisible(action is not None)
        if action is not None:
            self.button.setText(action[0])
        self.layout().setContentsMargins(20, 8, 10 if action else 20, 8)
        self.setStyleSheet(f"QFrame#Toast {{ background: {rgba(colors['panel'], 0.96)};"
                           f" border: 1px solid {rgba(colors['accent'], 0.55)}; border-radius: 14px; }}"
                           f" QLabel {{ color: {colors['text']}; font-weight: 600; }}"
                           f" QPushButton {{ color: {colors['accent']}; font-weight: 700; padding: 4px 12px; }}")
        self.adjustSize()
        self._place(self)
        self.raise_()
        motion.stop(self, "presence")          # una scomparsa in corso finisce subito
        fresh = not self.isVisible()
        self.show()
        if fresh:
            motion.enter(self, dy=12, ms=motion.NORMAL, curve=motion.POP)   # sale e compare
        self._timer.start(ms)

    def _clicked(self):
        action, self._action = self._action, None
        self.hide()
        if action is not None:
            action[1]()

    def reposition(self):
        if self.isVisible():
            self._place(self)


class RecordBanner(QFrame):
    """Riquadro dei record (e degli obiettivi completati) sotto lo scramble."""
    clicked = pyqtSignal(QPoint)                 # posizione globale del clic

    def __init__(self, parent, place):
        super().__init__(parent)
        self._place = place
        self.setObjectName("Celebration")
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setToolTip(tr('Clic: scegli quali record notificare'))
        lay = QHBoxLayout(self)
        lay.setContentsMargins(18, 16, 18, 16)
        lay.setSpacing(10)
        self._icon = QLabel()
        self._icon.setFixedSize(22, 22)
        lay.addWidget(self._icon, 0, Qt.AlignmentFlag.AlignTop)
        self._text = QLabel()
        self._text.setTextFormat(Qt.TextFormat.PlainText)
        self._text.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self._text.setWordWrap(True)
        lay.addWidget(self._text, 1)
        lay.addSpacing(22)                      # il testo resta centrato nel riquadro
        self._timer = QTimer(self, singleShot=True, timeout=lambda: motion.leave(self, dy=-8))
        self.hide()

    def show_message(self, text: str, colors: dict, seconds: float):
        # stella disegnata come icona: il carattere ★ non è nel font dell'interfaccia e la
        # prima ricerca di un font di ripiego bloccava la finestra per ~0,4 s dopo la solve
        self._icon.setPixmap(ui_icon("star", colors["pb"]).pixmap(QSize(22, 22)))
        self._text.setText(text)
        self.setStyleSheet(
            f"QFrame#Celebration {{ background: {colors['panel']}; border: 2px solid {colors['pb']};"
            f" border-radius: 16px; }} QLabel {{ color: {colors['pb']}; font-size: 18px; font-weight: 700; }}")
        self._place(self)
        motion.stop(self, "presence")          # una scomparsa in corso finisce subito
        fresh = not self.isVisible()
        self.show()
        self.raise_()
        if fresh:
            motion.enter(self, dy=-14, ms=motion.SLOW, curve=motion.POP)   # scende dallo scramble
        self._timer.start(int(seconds * 1000))

    def pause(self):
        """Resta aperto (per esempio mentre si sceglie dal menu)."""
        self._timer.stop()

    def resume(self, ms: int = 2000):
        if self.isVisible():
            self._timer.start(ms)

    def reposition(self):
        if self.isVisible():
            self._place(self)

    def mousePressEvent(self, e):
        self.clicked.emit(e.globalPosition().toPoint())
