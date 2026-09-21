"""Zona centrale: tempo (o casella di inserimento) con il cubo accanto."""

from __future__ import annotations

from PyQt6.QtCore import QRect, Qt, pyqtSignal
from PyQt6.QtWidgets import QButtonGroup, QFrame, QHBoxLayout, QSizePolicy, QToolButton, QWidget

from .icons import ui_icon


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
        need = getattr(self, "_text_need", None)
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
        from PyQt6.QtCore import QSize
        from PyQt6.QtGui import QIcon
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

    def __init__(self, display, preview, preview_toggle, manual, parent=None):
        super().__init__(parent)
        self.display = display
        self.preview = preview
        self.toggle = preview_toggle
        self.manual = manual
        for w in (display, preview, preview_toggle, manual):
            w.setParent(self)
        self.mode = "display"
        self.cube_enabled = True
        self.cube_visible = True
        self.preview_scale = 1.0
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.setMinimumSize(260, 160)

    def set_mode(self, mode: str):
        self.mode = mode
        self.relayout()

    def set_cube(self, enabled: bool | None = None, visible: bool | None = None, scale: float | None = None):
        if enabled is not None:
            self.cube_enabled = enabled
        if visible is not None:
            self.cube_visible = visible
        if scale is not None:
            self.preview_scale = scale
        self.relayout()

    def resizeEvent(self, e):
        self.relayout()

    def relayout(self):
        W, H = self.width(), self.height()
        show = self.cube_enabled and self.cube_visible
        self.preview.setVisible(show)
        self.toggle.setVisible(show)
        tw = self.toggle.sizeHint().width()
        th = self.toggle.sizeHint().height()
        if self.mode == "manual":
            self.display.hide()
            self.manual.show()
            mh = self.manual.sizeHint().height()
            mw = int(min(620, max(300, W * 0.55)))
            S = min(H * 0.62, 250 * self.preview_scale) if show else 0
            gap = 40 if show else 0
            total = S + gap + mw
            if total > W * 0.96 and show:
                S = max(0, W * 0.96 - gap - mw)
                if S < 110:
                    show = False
                    self.preview.hide()
                    self.toggle.hide()
                    S, gap = 0, 0
                total = S + gap + mw
            mw = int(min(mw, W * 0.96))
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
        self.display.setGeometry(QRect(int(x0 + S + gap), 0, int(dw), H))
        self.display.update()
