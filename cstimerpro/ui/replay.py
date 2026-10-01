"""Riproduzione di una ricostruzione sul puzzle 3D, con i giri degli strati animati:
play e pausa, una mossa avanti o indietro, inizio e fine, velocità e barra di avanzamento."""

from __future__ import annotations

from cstimerpro.i18n import language, tr

import html

from PyQt6.QtCore import QElapsedTimer, QSize, Qt, QTimer
from PyQt6.QtWidgets import QHBoxLayout, QLabel, QSlider, QToolButton

from ..puzzles.models import apply_moves, apply_scramble
from ..puzzles.notation import Alg
from .dialogs import StyledDialog, card
from .icons import ui_icon
from .puzzle_view import PuzzleView

FRAME_MS = 15


def smooth(t: float) -> float:
    """Parte e arriva piano, come un giro vero."""
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


class ReplayWindow(StyledDialog):
    def __init__(self, parent, kind: str, scramble: str, alg: Alg, tps: float, colors: list[str], body: str,
                 icon_color: str, title: str):
        # separatore dei decimali delle impostazioni (come i tempi), altrimenti quello della lingua
        settings = getattr(parent, "settings", None)
        sep = settings["decimal_sep"] if settings is not None else ("," if language() == "it" else ".")
        super().__init__(parent, tr('Riproduzione · {0}', f'{title}'),
                         tr('{0} mosse (STM)', f'{len(alg.moves)}') + (f"  ·  {tps:.2f} TPS".replace(".", sep) if tps > 0 else ""),
                         "play")
        self.resize(760, 720)
        self.alg = alg
        self.moves = alg.moves
        # stati prima di ogni mossa (l'ultimo è quello finale)
        self.states = [apply_scramble(kind, scramble)]
        for m in self.moves:
            self.states.append(apply_moves(kind, self.states[-1], [m]))
        self.index = 0
        self.fraction = 0.0
        self.playing = False
        frame, lay = card(margins=(10, 10, 10, 10))
        self.body.addWidget(frame, 1)
        self.view = PuzzleView()
        self.view.set_puzzle(kind)
        self.view.set_colors(colors, body)
        self.view.set_mode("3d")
        self.view.configure_spin(False, 6)
        lay.addWidget(self.view, 1)
        self.moves_label = QLabel()
        self.moves_label.setTextFormat(Qt.TextFormat.RichText)
        self.moves_label.setWordWrap(True)
        self.moves_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.body.addWidget(self.moves_label)
        self.position = QSlider(Qt.Orientation.Horizontal)
        self.position.setRange(0, len(self.moves))
        self.position.valueChanged.connect(self._seek)
        self.body.addWidget(self.position)
        row = QHBoxLayout()
        row.addStretch(1)
        self.buttons = {}
        for name, tip, fn in (("to_start", tr('Inizio'), lambda: self._seek(0)),
                              ("step_back", tr('Mossa indietro'), self._back),
                              ("play", tr('Riproduci / pausa (spazio)'), self._toggle),
                              ("step_forward", tr('Mossa avanti'), self._forward),
                              ("to_end", tr('Fine'), lambda: self._seek(len(self.moves)))):
            b = QToolButton()
            b.setProperty("ghost", True)
            b.setIcon(ui_icon(name, icon_color))
            b.setIconSize(QSize(22, 22))
            b.setFixedSize(42, 42)
            b.setToolTip(tip)
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.clicked.connect(fn)
            row.addWidget(b)
            self.buttons[name] = b
        row.addSpacing(18)
        row.addWidget(QLabel(tr('Velocità')))
        self.speed = QSlider(Qt.Orientation.Horizontal)
        self.speed.setRange(1, 15)
        self.speed.setValue(max(1, min(15, round(tps))) if tps > 0 else 4)
        self.speed.setFixedWidth(160)
        self.speed.valueChanged.connect(self._update_speed_label)
        row.addWidget(self.speed)
        self.speed_label = QLabel()
        row.addWidget(self.speed_label)
        row.addStretch(1)
        self.body.addLayout(row)
        close = self.add_button(tr('Chiudi'), "primary", self.accept)
        close.setDefault(False)                 # spazio e Invio restano alla riproduzione
        close.setAutoDefault(False)
        close.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self._icon_color = icon_color
        self._clock = QElapsedTimer()
        self._timer = QTimer(self, interval=FRAME_MS, timeout=self._tick)
        self._update_speed_label()
        self._render()

    def _update_speed_label(self):
        self.speed_label.setText(f"{self.speed.value()} TPS")

    # -- comandi -----------------------------------------------------------------------
    def _toggle(self):
        """Riproduci o pausa; finita la riproduzione, si riparte dall'inizio."""
        if self.playing:
            self._pause()
            return
        if self.index >= len(self.moves):
            self._seek(0)
        self.playing = True
        self._clock.start()
        self._timer.start()
        self._show_play_state()

    def _pause(self):
        if not self.playing:
            return
        self.playing = False
        self._timer.stop()
        self.fraction = 0.0
        self._show_play_state()

    def _show_play_state(self):
        self.buttons["play"].setIcon(ui_icon("pause" if self.playing else "play", self._icon_color))
        self._render()

    def _forward(self):
        self._pause()
        self._seek(min(len(self.moves), self.index + 1))

    def _back(self):
        self._pause()
        self._seek(max(0, self.index - 1))

    def _seek(self, index: int):
        self.index = int(index)
        self.fraction = 0.0
        if self.position.value() != self.index:
            self.position.blockSignals(True)
            self.position.setValue(self.index)
            self.position.blockSignals(False)
        self._render()

    def _tick(self):
        duration = 1000 / self.speed.value()
        self.fraction = self._clock.elapsed() / duration
        if self.fraction >= 1.0:
            self._clock.restart()
            self._seek(self.index + 1)
            if self.index >= len(self.moves):
                self._pause()                  # si resta sul puzzle risolto
            return
        self._render()

    def keyPressEvent(self, e):
        if e.key() == Qt.Key.Key_Space:
            self._toggle()
            return
        if e.key() == Qt.Key.Key_Right:
            self._forward()
            return
        if e.key() == Qt.Key.Key_Left:
            self._back()
            return
        super().keyPressEvent(e)

    # -- disegno -----------------------------------------------------------------------
    def _render(self):
        self.view.set_state(self.states[self.index])
        if self.playing and self.index < len(self.moves):
            self.view.set_layer_turn(self.moves[self.index], smooth(self.fraction))
        lines = []
        for comment, a, b in self.alg.lines:
            words = []
            for k in range(a, b):
                m = html.escape(self.moves[k])
                if k == self.index and self.index < len(self.moves):
                    m = f"<b><u>{m}</u></b>"
                elif k < self.index:
                    m = f"<span style='color:{self._icon_color}'>{m}</span>"
                words.append(m)
            if comment:
                words.append(f"<i>// {html.escape(comment)}</i>")
            lines.append(" ".join(words))
        self.moves_label.setText("<br>".join(lines) + tr('<br><small>mossa {0} di {1}</small>', f'{self.index}', f'{len(self.moves)}'))
