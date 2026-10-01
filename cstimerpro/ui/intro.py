"""Animazione d'avvio: sullo sfondo della finestra compare il logo (con un'onda di luce
dietro) e il nome dell'app; poi il logo vola al suo posto nell'intestazione della colonna
sinistra, lo sfondo si apre e le tre colonne salgono una dopo l'altra.

È solo un disegno sopra la finestra: non riceve mouse e tastiera. Premendo la barra
`motion.set_busy` la porta subito alla fine, come ogni altra animazione."""

from __future__ import annotations

from PyQt6.QtCore import QEasingCurve, QPointF, QRectF, Qt
from PyQt6.QtGui import QColor, QFont, QFontMetricsF, QPainter, QPen, QRadialGradient
from PyQt6.QtWidgets import QWidget

from . import motion

DURATION = 1700          # ms a velocità normale
LOGO = 176               # lato del logo al centro (px)


def _seg(t: float, a: float, b: float) -> float:
    """Avanzamento 0..1 della fase tra `a` e `b` dell'animazione intera."""
    return max(0.0, min(1.0, (t - a) / (b - a)))


_OUT_BACK = QEasingCurve(QEasingCurve.Type.OutBack)
_OUT = QEasingCurve(QEasingCurve.Type.OutCubic)
_IN_OUT = QEasingCurve(QEasingCurve.Type.InOutCubic)


class StartupIntro(QWidget):
    """Copre `central` (lo sfondo della finestra) durante l'animazione. `target` è il widget
    dove il logo va a posarsi; `logo` il suo QPixmap grande; `on_open()` viene chiamata quando
    lo sfondo comincia ad aprirsi (lì entrano le colonne)."""

    def __init__(self, central, target: QWidget, logo, title: str, colors: dict, on_open, on_done):
        super().__init__(central)
        self.central = central
        self.target = target
        self.logo = logo
        self.title = title
        self.text = QColor(colors["text"])
        self.muted = QColor(colors["text_muted"])
        self.accent = QColor(colors["accent"])
        self.accent2 = QColor(colors.get("accent2", colors["accent"]))
        self.bg = QColor(colors["bg"])
        self.on_open = on_open
        self.on_done = on_done
        self._opened = False
        self.t = 0.0
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        self.setGeometry(central.rect())

    def play(self):
        self.show()
        self.raise_()
        motion.tween(self, DURATION, self._step, self._finish, key="intro", curve=QEasingCurve.Type.Linear)

    def _step(self, t: float):
        self.t = t
        if t >= 0.58 and not self._opened:
            self._opened = True
            self.on_open()
        self.setGeometry(self.central.rect())
        self.raise_()
        self.update()

    def _finish(self):
        if not self._opened:
            self._opened = True
            self.on_open()
        self.hide()
        self.deleteLater()
        self.on_done()

    # -- disegno ------------------------------------------------------------------------
    def _target_rect(self) -> QRectF:
        t = self.target
        top_left = t.mapTo(self.central, t.rect().topLeft())
        return QRectF(top_left.x(), top_left.y(), t.width(), t.height())

    def paintEvent(self, _):
        t = self.t
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
        w, h = self.width(), self.height()
        # sfondo: pieno fino all'apertura, poi sfuma e lascia vedere le colonne
        cover = 1.0 - _OUT.valueForProgress(_seg(t, 0.6, 0.95))
        if cover > 0:
            p.setOpacity(cover)
            cache = getattr(self.central, "_cache", None)
            if cache is not None:
                p.drawPixmap(QPointF(0, 0), cache)
            else:
                p.fillRect(self.rect(), self.bg)
            p.setOpacity(1.0)
        center = QPointF(w / 2, h / 2 - 24)
        # onda di luce dietro al logo
        wave = _seg(t, 0.08, 0.6)
        if 0 < wave < 1:
            r = LOGO * (0.6 + 1.6 * _OUT.valueForProgress(wave))
            g = QRadialGradient(center, r)
            c0 = QColor(self.accent)
            c0.setAlphaF(0.38 * (1 - wave))
            c1 = QColor(self.accent2)
            c1.setAlphaF(0.0)
            g.setColorAt(0.0, c0)
            g.setColorAt(1.0, c1)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(g)
            p.drawEllipse(center, r, r)
            ring = QColor(self.accent)
            ring.setAlphaF(0.5 * (1 - wave))
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.setPen(QPen(ring, 2.0))
            rr = LOGO * (0.55 + 0.9 * _OUT.valueForProgress(wave))
            p.drawEllipse(center, rr, rr)
        # logo: entra con un rimbalzo, poi vola nell'intestazione
        appear = _seg(t, 0.0, 0.3)
        fly = _IN_OUT.valueForProgress(_seg(t, 0.55, 0.9))
        side = LOGO * (0.55 + 0.45 * _OUT_BACK.valueForProgress(appear))
        start = QRectF(center.x() - side / 2, center.y() - side / 2, side, side)
        rect = motion.lerp_rect(start, self._target_rect(), fly) if fly > 0 else start
        p.setOpacity(min(1.0, appear * 1.6))
        p.drawPixmap(rect, self.logo, QRectF(self.logo.rect()))
        p.setOpacity(1.0)
        # nome e sottotitolo sotto al logo
        text_in = _OUT.valueForProgress(_seg(t, 0.14, 0.4))
        text_out = 1.0 - _seg(t, 0.52, 0.64)
        alpha = text_in * text_out
        if alpha > 0:
            f = QFont(self.font())
            f.setPointSizeF(26)
            f.setWeight(QFont.Weight.Bold)
            fm = QFontMetricsF(f)
            y = center.y() + LOGO / 2 + 26 + fm.ascent() + 14 * (1 - text_in)
            c = QColor(self.text)
            c.setAlphaF(alpha)
            p.setFont(f)
            p.setPen(c)
            p.drawText(QPointF(center.x() - fm.horizontalAdvance(self.title) / 2, y), self.title)
        p.end()
