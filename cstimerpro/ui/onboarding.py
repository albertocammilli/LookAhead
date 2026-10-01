"""Benvenuto del primo avvio: tre passi (evento, come si usa il timer, import da csTimer)
invece di trovarsi davanti un timer vuoto. Si apre solo se non ci sono ancora solve e
non è già stato visto (`onboarding_done`)."""

from __future__ import annotations

from cstimerpro.i18n import tr

from PyQt6.QtCore import QRectF, QSize, Qt
from PyQt6.QtGui import QColor, QFont, QPainter, QPen
from PyQt6.QtWidgets import (QFileDialog, QGridLayout, QLabel, QPushButton, QStackedWidget, QToolButton,
                             QVBoxLayout, QWidget)

from .. import APP_NAME
from ..events import EVENTS, WCA_EVENT_ORDER
from . import motion
from .dialogs import StyledDialog, card, hint, message
from .icons import event_icon
from .theme import ACTIVE


class _Keycap(QWidget):
    """Disegno della barra spaziatrice che si accende (rosso, poi verde): come parte il timer."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setFixedHeight(96)
        self.phase = 0.0
        motion.tween(self, 2600, self._step, key="demo", curve=motion.IN_OUT)

    def _step(self, t: float):
        self.phase = t
        self.update()

    def paintEvent(self, _):
        c = ACTIVE or {}
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        w = self.width()
        key = QRectF(w / 2 - 170, 18, 340, 56)
        held = 0.15 < self.phase < 0.85
        ready = self.phase > 0.45 and held
        tone = QColor(c.get("timer_ready", "#34d399") if ready else c.get("timer_hold", "#f87171") if held
                      else c.get("text_muted", "#8a93a7"))
        fill = QColor(tone)
        fill.setAlphaF(0.18 if held else 0.07)
        p.setPen(QPen(tone, 2))
        p.setBrush(fill)
        p.drawRoundedRect(key.translated(0, 3 if held else 0), 12, 12)
        f = QFont(self.font())
        f.setPointSizeF(13)
        f.setWeight(QFont.Weight.DemiBold)
        p.setFont(f)
        p.setPen(tone)
        text = tr('pronto: rilascia') if ready else tr('tieni premuto…') if held else tr('SPAZIO')
        p.drawText(key.translated(0, 3 if held else 0), int(Qt.AlignmentFlag.AlignCenter), text)
        p.end()

    def mousePressEvent(self, _):
        motion.tween(self, 2600, self._step, key="demo", curve=motion.IN_OUT)   # rivedi


class _Dots(QWidget):
    """Punti dei passi: quello attuale acceso e allungato."""

    def __init__(self, n: int, parent=None):
        super().__init__(parent)
        self.n, self.current = n, 0
        self.setFixedSize(16 * n + 16, 14)

    def set_current(self, i: int):
        self.current = i
        self.update()

    def paintEvent(self, _):
        c = ACTIVE or {}
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(Qt.PenStyle.NoPen)
        x = 2.0
        for k in range(self.n):
            on = k == self.current
            w = 18.0 if on else 7.0
            color = QColor(c.get("accent", "#5b7cff") if on else c.get("text_muted", "#8a93a7"))
            if not on:
                color.setAlphaF(0.5)
            p.setBrush(color)
            p.drawRoundedRect(QRectF(x, 3.5, w, 7), 3.5, 3.5)
            x += w + 6
        p.end()


class OnboardingDialog(StyledDialog):
    STEPS = 3

    def __init__(self, main):
        super().__init__(main, tr('Benvenuto in {0}', APP_NAME), "", "stopwatch", width=600)
        self.main = main
        self.setWindowTitle(APP_NAME)
        self.resize(640, 520)
        self.stack = QStackedWidget()
        self.body.addWidget(self.stack, 1)
        self.stack.addWidget(self._page_event())
        self.stack.addWidget(self._page_timer())
        self.stack.addWidget(self._page_import())
        self.dots = _Dots(self.STEPS)
        self.add_button(tr('Salta'), "ghost", self.accept, left=True)
        self.footer.insertWidget(self._left, self.dots)
        self._left += 1
        self.back = self.add_button(tr('Indietro'), "normal", lambda: self._go(-1))
        self.next = self.add_button(tr('Avanti'), "primary", lambda: self._go(1))
        self._show(0)

    # -- pagine ------------------------------------------------------------------------
    def _page_event(self) -> QWidget:
        page = QWidget()
        lay = QVBoxLayout(page)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addWidget(hint(tr('Con che puzzle ti alleni di più? Lo puoi cambiare quando vuoi dal menu EVENTO.')))
        frame, flay = card(margins=(10, 10, 10, 10))
        grid = QGridLayout()
        grid.setSpacing(8)
        cols = self.main.settings.icon_colors()
        current = self.main.current_event().id
        self._event_buttons = {}
        for i, eid in enumerate(WCA_EVENT_ORDER):
            b = QToolButton()
            b.setText(EVENTS[eid].short_name)        # i nomi lunghi verrebbero tagliati
            b.setToolTip(EVENTS[eid].name)
            b.setIcon(event_icon(eid, cols))
            b.setIconSize(QSize(34, 34))
            b.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextUnderIcon)
            b.setCheckable(True)
            b.setChecked(eid == current)
            b.setAutoExclusive(True)
            b.setMinimumSize(104, 74)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            b.clicked.connect(lambda _on, e=eid: self.main.change_event(e))
            grid.addWidget(b, i // 5, i % 5)
            self._event_buttons[eid] = b
        flay.addLayout(grid)
        lay.addWidget(frame)
        lay.addStretch(1)
        return page

    def _page_timer(self) -> QWidget:
        page = QWidget()
        lay = QVBoxLayout(page)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(10)
        frame, flay = card(margins=(14, 12, 14, 12))
        flay.addWidget(_Keycap())
        flay.addWidget(hint(tr('Tieni premuta la barra spaziatrice finché il tempo diventa verde, poi rilascia: il timer parte. Un tasto qualsiasi lo ferma. Clic sul disegno per rivederlo.')))
        lay.addWidget(frame)
        tips, tlay = card(margins=(14, 12, 14, 12), spacing=6)
        head = QLabel(tr('DA SAPERE'))
        head.setProperty("heading", True)
        tlay.addWidget(head)
        for text in (tr('Clic sullo scramble: lo copia.'),
                     tr('F o il pulsante accanto allo scramble: modalità concentrazione, solo scramble e tempo.'),
                     tr('Clic sulle medie ao5 / ao12: i tempi che le compongono.'),
                     tr('Ctrl+Z rimette una solve eliminata; Ctrl+1/2/3 cambiano la penalità.'),
                     tr('Frecce: ruotano il cubo accanto al tempo.')):
            tlay.addWidget(QLabel("•  " + text))
        lay.addWidget(tips)
        lay.addStretch(1)
        return page

    def _page_import(self) -> QWidget:
        page = QWidget()
        lay = QVBoxLayout(page)
        lay.setContentsMargins(0, 0, 0, 0)
        frame, flay = card(margins=(16, 14, 16, 14))
        flay.addWidget(hint(tr('Usavi csTimer? Esporta i tuoi tempi da csTimer con “Esporta su file” e importali qui: sessioni, tempi e scramble arrivano tutti, con le statistiche già calcolate.')))
        btn = QPushButton(tr('Importa da csTimer...'))
        btn.setMinimumHeight(36)
        btn.clicked.connect(self._import)
        flay.addWidget(btn, 0, Qt.AlignmentFlag.AlignLeft)
        self.import_result = QLabel()
        self.import_result.setProperty("hint", True)
        self.import_result.setWordWrap(True)
        flay.addWidget(self.import_result)
        lay.addWidget(frame)
        lay.addWidget(hint(tr('Puoi farlo anche più avanti da Impostazioni → Dati e backup.')))
        lay.addStretch(1)
        return page

    def _import(self):
        path, _ = QFileDialog.getOpenFileName(self, tr('Importa da csTimer'), "", tr('File di csTimer (*.txt *.json);;Tutti (*)'))
        if not path:
            return
        try:
            n_s, n_t, _skipped = self.main.store.import_cstimer(path)
        except Exception as e:
            message(self, tr('Importazione'), tr('Impossibile leggere il file: {0}', f'{e}'), "error")
            return
        self.main.reload_all()
        self.import_result.setText(tr('Importate {0} sessioni con {1} tempi.', f'{n_s}', f'{n_t}'))

    # -- navigazione -------------------------------------------------------------------
    def _go(self, step: int):
        i = self.stack.currentIndex() + step
        if i >= self.STEPS:
            self.accept()
            return
        self._show(max(0, i))

    def _show(self, i: int):
        self.stack.setCurrentIndex(i)
        motion.switch_page(self.stack.currentWidget(), dy=12)
        titles = [tr('Benvenuto in {0}', APP_NAME), tr('Come si usa il timer'), tr('Hai già dei tempi?')]
        subtitles = [tr('Tre passi veloci per partire. Puoi saltarli quando vuoi.'),
                     tr('Il cuore dell’app: tieni premuto, rilascia, risolvi.'),
                     tr('Porta qui la tua storia da csTimer.')]
        icons = ["stopwatch", "keyboard", "copy"]
        self.title_label.setText(titles[i])
        self.set_subtitle(subtitles[i])
        self.badge.icon = icons[i]
        self.badge.update()
        self.dots.set_current(i)
        self.back.setVisible(i > 0)
        self.next.setText(tr('Inizia') if i == self.STEPS - 1 else tr('Avanti'))
