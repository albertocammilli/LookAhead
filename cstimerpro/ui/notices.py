"""Messaggi sopra la schermata del timer: avvisi brevi e riquadro dei record."""

from __future__ import annotations

from PyQt6.QtCore import QPoint, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtWidgets import QFrame, QHBoxLayout, QLabel

from .icons import ui_icon
from .theme import rgba


class Toast(QLabel):
    """Avviso breve. `place(widget)` lo posiziona (lo decide la finestra)."""

    def __init__(self, parent, place):
        super().__init__(parent)
        self._place = place
        self.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.hide()
        self._timer = QTimer(self, singleShot=True, interval=2600, timeout=self.hide)

    def show_text(self, text: str, colors: dict, ms: int = 2600):
        self.setText(text)
        self.setStyleSheet(f"background: {rgba(colors['panel'], 0.94)}; color: {colors['text']};"
                           f" border: 1px solid {rgba(colors['accent'], 0.55)};"
                           f" border-radius: 14px; padding: 9px 20px; font-weight: 600;")
        self.adjustSize()
        self._place(self)
        self.raise_()
        self.show()
        self._timer.start(ms)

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
        self.setToolTip("Clic: scegli quali record notificare")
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
        self._timer = QTimer(self, singleShot=True, timeout=self.hide)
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
        self.show()
        self.raise_()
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
