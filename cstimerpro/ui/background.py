"""Sfondo delle finestre: colore con bagliori sfumati ed eventuale immagine, in cache."""

from __future__ import annotations

import os

from PyQt6.QtCore import QPointF, QRect, Qt, QTimer
from PyQt6.QtGui import QColor, QPainter, QPixmap, QRadialGradient
from PyQt6.QtWidgets import QWidget

from .theme import is_dark

# impostazioni che cambiano lo sfondo
BACKGROUND_KEYS = {"theme", "colors", "bg_gradient", "bg_glow", "bg_image", "bg_image_opacity", "bg_image_mode"}


class Central(QWidget):
    """Sfondo della finestra: colore con bagliori sfumati, eventuale immagine."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("Central")
        self.bg = QColor("#0b0d12")
        self.glow1 = QColor("#4f6bff")
        self.glow2 = QColor("#9b4dff")
        self.gradient = True
        self.intensity = 1.0
        self.image: QPixmap | None = None
        self.image_path = ""
        self.opacity = 0.35
        self.mode = "cover"
        # sfondo già disegnato: i bagliori sfumati costano decine di ms a pieno schermo e
        # andrebbero ricalcolati sotto ogni widget trasparente che si aggiorna (il tempo
        # durante la solve, il cubo che ruota...)
        self._cache: QPixmap | None = None
        self._cache_key = None
        self.on_painted = None                 # chiamata una volta, dopo il primo disegno
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, False)

    def apply_settings(self, s):
        """Colori, bagliori e immagine dalle impostazioni (`Settings`)."""
        self.set_background(s["colors"], s["bg_gradient"], s["bg_glow"], s["bg_image"],
                            s["bg_image_opacity"], s["bg_image_mode"])

    def set_background(self, colors: dict, gradient: bool, intensity: int,
                       image_path: str, opacity: int, mode: str):
        self.bg = QColor(colors["bg"])
        self.glow1 = QColor(colors.get("glow1", colors["accent"]))
        self.glow2 = QColor(colors.get("glow2", colors.get("accent2", colors["accent"])))
        self.gradient = gradient
        self.intensity = intensity / 100.0
        if image_path != self.image_path:
            self.image_path = image_path
            self.image = None
            if image_path and os.path.exists(image_path):
                pm = QPixmap(image_path)
                if not pm.isNull():
                    self.image = pm
        self.opacity = opacity / 100.0
        self.mode = mode
        self._cache = None
        self.update()

    def mousePressEvent(self, e):
        self.setFocus()
        super().mousePressEvent(e)

    def _glow(self, p: QPainter, center: QPointF, radius: float, color: QColor, alpha: float):
        g = QRadialGradient(center, radius)
        c0 = QColor(color)
        c0.setAlphaF(max(0.0, min(1.0, alpha)))
        c1 = QColor(color)
        c1.setAlphaF(0.0)
        g.setColorAt(0.0, c0)
        g.setColorAt(1.0, c1)
        p.fillRect(self.rect(), g)

    def paintEvent(self, _):
        dpr = self.devicePixelRatioF()
        key = (self.width(), self.height(), dpr)
        if self._cache is None or key != self._cache_key:
            pm = QPixmap(max(1, round(self.width() * dpr)), max(1, round(self.height() * dpr)))
            pm.setDevicePixelRatio(dpr)
            painter = QPainter(pm)
            self._paint_background(painter)
            painter.end()
            self._cache, self._cache_key = pm, key
        p = QPainter(self)
        # Qt limita il disegno alla zona da aggiornare: si copia solo quella
        p.drawPixmap(QPointF(0, 0), self._cache)
        p.end()
        if self.on_painted is not None:
            callback, self.on_painted = self.on_painted, None
            QTimer.singleShot(0, callback)      # dopo che il disegno è arrivato sullo schermo

    def _paint_background(self, p: QPainter):
        p.fillRect(self.rect(), self.bg)
        w, h = self.width(), self.height()
        if self.gradient and self.intensity > 0:
            dark = is_dark(self.bg.name())
            k = self.intensity * (1.0 if dark else 0.8)
            big = max(w, h)
            self._glow(p, QPointF(w * 0.08, -h * 0.12), big * 0.80, self.glow1, 0.30 * k)
            self._glow(p, QPointF(w * 1.02, h * 1.08), big * 0.72, self.glow2, 0.22 * k)
            self._glow(p, QPointF(w * 0.55, h * 0.45), big * 0.45, self.glow1, 0.05 * k)
            if dark:
                # vignettatura leggera ai bordi
                v = QRadialGradient(QPointF(w / 2, h / 2), big * 0.75)
                v.setColorAt(0.55, QColor(0, 0, 0, 0))
                v.setColorAt(1.0, QColor(0, 0, 0, int(90 * self.intensity)))
                p.fillRect(self.rect(), v)
        if self.image is not None:
            p.setOpacity(self.opacity)
            p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
            iw, ih = self.image.width(), self.image.height()
            if self.mode == "tile":
                p.drawTiledPixmap(self.rect(), self.image)
            elif self.mode == "stretch":
                p.drawPixmap(self.rect(), self.image)
            elif self.mode == "center":
                p.drawPixmap((w - iw) // 2, (h - ih) // 2, self.image)
            else:
                k2 = max(w / iw, h / ih) if self.mode == "cover" else min(w / iw, h / ih)
                tw, th = int(iw * k2), int(ih * k2)
                p.drawPixmap(QRect((w - tw) // 2, (h - th) // 2, tw, th), self.image)
