"""Zona centrale: tempo (o casella di inserimento) con il cubo accanto."""

from __future__ import annotations

from PyQt6.QtCore import QEvent, QRect, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QIcon, QPainter
from PyQt6.QtWidgets import QButtonGroup, QFrame, QHBoxLayout, QSizePolicy, QToolButton, QWidget

from .icons import ui_icon
from . import motion
from .motion import SlidingIndicator
from .widgets import GLOW_PAD


class Segmented(QFrame):
    """Controllo segmentato a pillola (una sola scelta attiva)."""
    changed = pyqtSignal(str)

    def __init__(self, options: list[tuple[str, str, str | None]], compact: bool = False, parent=None):
        super().__init__(parent)
        self.setProperty("segmented", True)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(3, 3, 3, 3)
        lay.setSpacing(2)
        self.group = QButtonGroup(self)
        self.group.setExclusive(True)
        self.buttons: dict[str, QToolButton] = {}
        self.icons = {}
        self._text_need: int | None = None          # larghezza con il testo, misurata sui pulsanti
        for value, label, icon in options:
            b = QToolButton()
            b.setProperty("seg", True)
            b.setCheckable(True)
            b.setText(label)
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            if icon:
                b.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
                self.icons[value] = icon
            if not compact:
                b.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
            b.clicked.connect(lambda _=False, v=value: self.changed.emit(v))
            self.group.addButton(b)
            self.buttons[value] = b
            lay.addWidget(b)
        self.indicator = SlidingIndicator(self, self.group)   # pillola accesa che scorre

    def paintEvent(self, e):
        super().paintEvent(e)
        p = QPainter(self)
        self.indicator.paint(p)
        p.end()

    def resizeEvent(self, e):
        super().resizeEvent(e)
        self._fit_labels()

    def _fit_labels(self):
        """Se il testo non ci sta si mostrano solo le icone (il nome resta nel tooltip)."""
        if not self.icons:
            return
        text_mode = Qt.ToolButtonStyle.ToolButtonTextBesideIcon
        lay = self.layout()
        m = lay.contentsMargins()
        extra = m.left() + m.right() + lay.spacing() * (len(self.buttons) - 1) + 4
        if all(b.toolButtonStyle() == text_mode for b in self.buttons.values()):
            # misura reale dei pulsanti con il testo (dipende da font e stile)
            self._text_need = sum(b.sizeHint().width() for b in self.buttons.values()) + extra
        need = self._text_need
        if need is None:
            fm = self.fontMetrics()
            need = sum(fm.horizontalAdvance(b.text()) + 48 for b in self.buttons.values()) + extra
        style = text_mode if need <= self.width() else Qt.ToolButtonStyle.ToolButtonIconOnly
        for value in self.icons:
            b = self.buttons[value]
            if b.toolButtonStyle() != style:
                b.setToolButtonStyle(style)

    def set_value(self, value: str):
        b = self.buttons.get(value)
        if b is not None:
            b.setChecked(True)

    def set_icon_colors(self, normal: str, active: str):
        for value, name in self.icons.items():
            ic = QIcon()
            ic.addPixmap(ui_icon(name, normal).pixmap(36, 36), QIcon.Mode.Normal, QIcon.State.Off)
            ic.addPixmap(ui_icon(name, active).pixmap(36, 36), QIcon.Mode.Normal, QIcon.State.On)
            self.buttons[value].setIcon(ic)
            self.buttons[value].setIconSize(QSize(16, 16))


class TimerStage(QWidget):
    """Impagina il cubo (a sinistra) e il tempo o la casella manuale (a destra)
    come un unico gruppo centrato. Prima della partenza il cubo è visibile;
    durante ispezione e solve sparisce e il tempo occupa tutto lo spazio."""

    def __init__(self, display, preview, preview_toggle, manual, fit_manual=None, parent=None):
        super().__init__(parent)
        self.display = display
        self.preview = preview
        self.toggle = preview_toggle
        self.manual = manual
        self.fit_manual = fit_manual               # dimensiona casella e font per un'altezza data
        for w in (display, preview, preview_toggle, manual):
            w.setParent(self)
        manual.installEventFilter(self)
        self._relayout_pending = False
        self.mode = "display"
        self.cube_enabled = True
        self.cube_visible = True
        self.toggle_enabled = True               # 2D/3D (il Clock è solo 2D)
        self.manual_chars = 7                    # caratteri che la casella manuale deve contenere
        self.preview_scale = 1.0
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.setMinimumSize(260, 160)

    def set_mode(self, mode: str):
        if mode != self.mode:
            self.mode = mode
            self.relayout()

    def set_manual_chars(self, n: int):
        """Larghezza della casella manuale in caratteri: 7 ("1:23.45"), di più per le fasi."""
        if n != self.manual_chars:
            self.manual_chars = n
            self.relayout()

    def set_cube(self, enabled: bool | None = None, visible: bool | None = None, scale: float | None = None,
                 toggle: bool | None = None):
        old = (self.cube_enabled, self.cube_visible, self.preview_scale, self.toggle_enabled)
        if enabled is not None:
            self.cube_enabled = enabled
        if visible is not None:
            self.cube_visible = visible
        if scale is not None:
            self.preview_scale = scale
        if toggle is not None:
            self.toggle_enabled = toggle
        if (self.cube_enabled, self.cube_visible, self.preview_scale, self.toggle_enabled) != old:
            self.relayout()
            if visible and not old[1] and self.preview.isVisible():
                # finita la solve il cubo torna accanto al tempo sfumando
                motion.enter(self.preview, dy=0, ms=motion.SLOW)
                if self.toggle.isVisible():
                    motion.enter(self.toggle, dy=6, ms=motion.SLOW, delay=80)

    def resizeEvent(self, e):
        self.relayout()

    def eventFilter(self, obj, e):
        # il pannello manuale ha cambiato dimensioni (font, casella): si reimpagina
        if obj is self.manual and e.type() == QEvent.Type.LayoutRequest and not self._relayout_pending:
            self._relayout_pending = True
            QTimer.singleShot(0, self._deferred_relayout)
        return False

    def _deferred_relayout(self):
        self._relayout_pending = False
        self.relayout()

    def relayout(self):
        W, H = self.width(), self.height()
        show = self.cube_enabled and self.cube_visible
        self.preview.setVisible(show)
        self.toggle.setVisible(show and self.toggle_enabled)
        tw = self.toggle.sizeHint().width()
        th = self.toggle.sizeHint().height()
        if self.mode == "manual":
            self.display.hide()
            self.manual.show()
            avail = W * 0.96
            k = 3.6 * max(1.0, self.manual_chars / 7)     # casella + tempo grezzo, in altezze della casella

            def need(h):            # casella (~7 caratteri, come "1:23.45", o le fasi) + tempo grezzo
                return h * k + 18

            ratio = 2.2 * self.preview_scale                # cubo ≈ 2,2 volte l'altezza della casella
            ih = min(H * 0.22, 160.0)                        # altezza della casella
            if show:
                ih = min(ih, H * 0.72 / ratio, (avail - 18) / (ratio * 1.14 + k))
                S = ih * ratio
                if S < 120:                                  # troppo stretto: si tiene solo la casella
                    show = False
                    self.preview.hide()
                    self.toggle.hide()
            if not show:
                S = 0
                ih = min(H * 0.22, 160.0, (avail - 18) / k)
            ih = max(48.0, ih)
            gap = S * 0.14 if show else 0
            if self.fit_manual is not None:
                self.fit_manual(int(ih))
            lay = self.manual.layout()
            if lay is not None:
                # le dimensioni della casella sono appena cambiate: misure aggiornate
                lay.invalidate()
                lay.activate()
            mw = int(min(need(ih) * 1.15, avail - S - gap))
            mh = self.manual.heightForWidth(mw) if self.manual.hasHeightForWidth() else -1
            mh = max(mh, self.manual.minimumSizeHint().height(), self.manual.sizeHint().height())
            total = S + gap + mw
            x0 = (W - total) / 2
            if show:
                cy = (H - (S + th + 8)) / 2
                self.preview.setGeometry(QRect(int(x0), int(cy), int(S), int(S)))
                self.toggle.setGeometry(QRect(int(x0 + (S - tw) / 2), int(cy + S + 8), tw, th))
            self.manual.setGeometry(QRect(int(x0 + S + gap), int((H - mh) / 2), mw, mh))
            return
        self.manual.hide()
        self.display.show()
        if not show:
            self.display.fixed_px = None
            self.display.pad = 0.0
            self.display.setGeometry(0, 0, W, H)
            self.display.update()
            return
        pct = self.display.size_pct / 100
        px = min(H * 0.36, 250.0) * pct
        S = min(H * 0.74, px * 1.6 * self.preview_scale)
        gap = px * 0.34
        total = S + gap + self.display.natural_width(px)
        if total > W * 0.95:
            k = W * 0.95 / total
            px *= k
            S *= k
            gap *= k
            total = S + gap + self.display.natural_width(px)
        x0 = (W - total) / 2
        cy = (H - (S + th + 8)) / 2
        self.preview.setGeometry(QRect(int(x0), int(cy), int(S), int(S)))
        self.toggle.setGeometry(QRect(int(x0 + (S - tw) / 2), int(cy + S + 8), tw, th))
        dw = self.display.natural_width(px) + 6
        self.display.fixed_px = px
        # margine ai lati per l'alone: il display (trasparente) passa sotto al cubo,
        # che resta sopra e riceve comunque il mouse
        self.display.pad = GLOW_PAD
        self.display.setGeometry(QRect(int(x0 + S + gap - GLOW_PAD), 0, int(dw + 2 * GLOW_PAD), H))
        self.display.update()
