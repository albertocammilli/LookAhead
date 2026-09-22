"""Widget riutilizzabili: testo scramble auto-adattato, display del timer,
caselle di testo ad altezza automatica, selettore di colore."""

from __future__ import annotations

from PyQt6.QtCore import QPointF, QRectF, QSize, Qt, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QFontMetricsF, QPainter, QPainterPath, QPen, QTextOption
from PyQt6.QtWidgets import (QColorDialog, QFrame, QPushButton, QSizePolicy, QTextEdit, QWidget)


def panel(parent=None) -> QFrame:
    f = QFrame(parent)
    f.setProperty("panel", True)
    return f


def show_full_screen(win: QWidget, screen=None):
    """Schermo intero vero sul monitor indicato (di solito quello della finestra
    principale). Si parte dalla geometria esatta del monitor: altrimenti su Windows
    una finestra figlia finisce spostata di qualche pixel, non viene riconosciuta
    come schermo intero e la barra delle applicazioni le resta sopra."""
    screen = screen or win.screen()
    win.setGeometry(screen.geometry())
    win.showFullScreen()


# ---------------------------------------------------------------------------------
class ScrambleText(QWidget):
    """Scramble su una riga: il font si riduce fino al minimo; si va a capo
    solo se nemmeno la dimensione minima basta."""
    clicked = pyqtSignal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self.text = ""
        self.family = "Consolas"
        self.max_pt = 26
        self.min_pt = 12
        self.bold = False
        self.align = "center"
        self.color = QColor("#ffffff")
        self.muted = QColor("#888888")
        self.placeholder = False
        self._lines: list[str] = []
        self._pt = self.max_pt
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        self.setMinimumWidth(200)
        self.setCursor(Qt.CursorShape.PointingHandCursor)

    def configure(self, family, max_pt, min_pt, bold, align, color, muted):
        self.family, self.max_pt, self.min_pt = family, max(6, max_pt), max(6, min(min_pt, max_pt))
        self.bold, self.align = bold, align
        self.color, self.muted = QColor(color), QColor(muted)
        self._relayout()

    def set_text(self, text: str, placeholder: bool = False):
        self.text = text
        self.placeholder = placeholder
        self._relayout()

    def _font(self, pt: float) -> QFont:
        f = QFont(self.family)
        f.setPointSizeF(pt)
        f.setBold(self.bold)
        f.setStyleHint(QFont.StyleHint.Monospace)
        return f

    def _line_h(self, pt: float) -> float:
        return QFontMetricsF(self._font(pt)).height() * 1.12

    def _relayout(self):
        avail = max(50, self.width() - 16)
        words = self.text.split()
        pt = float(self.max_pt)
        lines = [self.text]
        while pt >= self.min_pt:
            fm = QFontMetricsF(self._font(pt))
            if fm.horizontalAdvance(self.text) <= avail:
                break
            pt -= 0.5
        if pt < self.min_pt:
            pt = float(self.min_pt)
            fm = QFontMetricsF(self._font(pt))
            # a capo bilanciato: il minimo numero di righe, poi righe di lunghezza simile
            n = 2
            while True:
                lines = self._balanced(words, n, fm, avail)
                if lines is not None or n > len(words):
                    break
                n += 1
            lines = lines or [self.text]
        self._pt = pt
        self._lines = lines
        self.updateGeometry()
        self.update()

    @staticmethod
    def _balanced(words, n, fm, avail):
        total = fm.horizontalAdvance(" ".join(words))
        target = total / n
        lines, cur = [], []
        for w in words:
            trial = " ".join(cur + [w])
            if cur and (fm.horizontalAdvance(trial) > target * 1.08 and len(lines) < n - 1
                        or fm.horizontalAdvance(trial) > avail):
                lines.append(" ".join(cur))
                cur = [w]
            else:
                cur.append(w)
        if cur:
            lines.append(" ".join(cur))
        if len(lines) > n or any(fm.horizontalAdvance(line) > avail for line in lines):
            return None
        return lines

    def sizeHint(self):
        rows = max(1, len(self._lines))
        return QSize(400, int(max(self._line_h(self.max_pt), self._line_h(self._pt) * rows) + 12))

    def minimumSizeHint(self):
        return QSize(200, int(self._line_h(self.min_pt) + 8))

    def resizeEvent(self, e):
        old = (self._pt, len(self._lines))
        self._relayout()
        if old != (self._pt, len(self._lines)):
            self.updateGeometry()

    def mousePressEvent(self, e):
        if e.button() == Qt.MouseButton.LeftButton:
            self.clicked.emit()

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.TextAntialiasing)
        p.setFont(self._font(self._pt))
        p.setPen(self.muted if self.placeholder else self.color)
        lh = self._line_h(self._pt)
        total = lh * len(self._lines)
        y = (self.height() - total) / 2
        flags = {"left": Qt.AlignmentFlag.AlignLeft, "right": Qt.AlignmentFlag.AlignRight}.get(
            self.align, Qt.AlignmentFlag.AlignHCenter)
        for line in self._lines:
            p.drawText(QRectF(8, y, self.width() - 16, lh), int(flags | Qt.AlignmentFlag.AlignVCenter), line)
            y += lh
        p.end()


# ---------------------------------------------------------------------------------
# display a 7 segmenti
_SEG = {
    "0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd",
    "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg", "-": "g", " ": "",
    "D": "bcdeg", "N": "ceg", "F": "aefg", "+": "", "S": "afgcd", "P": "abefg",
}


class TimerDisplay(QWidget):
    """Tempo grande: ogni carattere sta in una cella a larghezza fissa, così
    le cifre non "ballano" mentre il timer scorre.

    Due modalità:
    - automatica (fixed_px None): il font si adatta al widget e il tempo è
      centrato (usata durante la solve, quando il tempo occupa tutto);
    - impaginata (fixed_px impostato dal contenitore): il tempo è allineato a
      destra dentro una casella di larghezza stabile, con il tempo grezzo
      accanto; serve per affiancare il cubo 3D.
    """
    REF = "00.00"
    layout_changed = pyqtSignal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self.text = "0.00"
        self.color = QColor("#ffffff")
        self.family = "Segoe UI Variable Display"
        self.weight = 600
        self.seven = False
        self.size_pct = 100
        self.raw_text = ""
        self.raw_caption = ""
        self.raw_color = QColor("#888888")
        self.fixed_px: float | None = None
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.setMinimumSize(120, 60)

    # -- configurazione ---------------------------------------------------------------
    def configure(self, family, weight, seven, size_pct, raw_color=None):
        self.family, self.weight, self.seven, self.size_pct = family, weight, seven, size_pct
        if raw_color is not None:
            self.raw_color = QColor(raw_color)
        self.update()

    def set_raw(self, text: str):
        if text != self.raw_text:
            relen = len(text) != len(self.raw_text)
            self.raw_text = text
            self.update()
            if relen and self.fixed_px is not None:
                self.layout_changed.emit()

    def set_text(self, text: str, color: QColor | str | None = None):
        changed = text != self.text
        relen = len(text) != len(self.text) and max(len(text), len(self.text)) > len(self.REF)
        self.text = text
        if relen and self.fixed_px is not None:
            self.layout_changed.emit()
        if color is not None:
            c = QColor(color)
            if c != self.color:
                self.color = c
                changed = True
        if changed:
            self.update()

    def set_color(self, color):
        c = QColor(color)
        if c != self.color:
            self.color = c
            self.update()

    # -- misure -----------------------------------------------------------------------
    def _font(self, px: float, weight: int | None = None) -> QFont:
        f = QFont(self.family)
        f.setPixelSize(max(8, int(px)))
        w = weight if weight is not None else self.weight
        try:
            f.setWeight(QFont.Weight(w))
        except ValueError:
            f.setWeight(QFont.Weight.DemiBold)
        return f

    def _cells(self, text: str, px: float) -> list[float]:
        if self.seven:
            hh = px * 0.72
            return [hh * 0.22 if ch in ".,:" else hh * 0.52 * 1.18 for ch in text]
        fm = QFontMetricsF(self._font(px))
        digit_w = max(fm.horizontalAdvance(c) for c in "0123456789")
        out = []
        for ch in text:
            if ch.isdigit():
                out.append(digit_w)
            elif ch in ".,:":
                out.append(fm.horizontalAdvance(ch) * 1.05)
            else:
                out.append(fm.horizontalAdvance(ch))
        return out

    def time_width(self, px: float) -> float:
        return max(sum(self._cells(self.text, px)), sum(self._cells(self.REF, px)))

    def raw_width(self, px: float) -> float:
        if not self.raw_text:
            return 0.0
        fm = QFontMetricsF(self._font(px * 0.30))
        cap = QFontMetricsF(self._font(px * 0.12, 400))
        return max(fm.horizontalAdvance(self.raw_text), cap.horizontalAdvance(self.raw_caption)) + px * 0.2

    def natural_width(self, px: float) -> float:
        return self.time_width(px) + self.raw_width(px)

    # -- disegno ----------------------------------------------------------------------
    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setRenderHint(QPainter.RenderHint.TextAntialiasing)
        w, h = self.width(), self.height()
        if self.fixed_px is not None:
            px = self.fixed_px
            cells = self._cells(self.text, px)
            x = (self.time_width(px) - sum(cells)) / 2    # centrato nella sua casella
        else:
            px = h * (0.62 if self.seven else 0.72) * self.size_pct / 100
            need = max(sum(self._cells(self.REF, px)) * 0.92, sum(self._cells(self.text, px))) \
                + 2 * self.raw_width(px)
            if need > w * 0.96:
                px *= (w * 0.96) / need
            cells = self._cells(self.text, px)
            x = (w - sum(cells)) / 2
        if self.seven:
            end, base = self._paint_seven(p, x, h, px, cells)
        else:
            end, base = self._paint_font(p, x, h, px, cells)
        self._paint_raw(p, end, base, px)
        p.end()

    def _paint_font(self, p, x, h, px, cells):
        font = self._font(px)
        fm = QFontMetricsF(font)
        base = (h + fm.capHeight()) / 2
        p.setFont(font)
        p.setPen(self.color)
        for ch, cw in zip(self.text, cells):
            aw = fm.horizontalAdvance(ch)
            p.drawText(QPointF(x + (cw - aw) / 2, base), ch)
            x += cw
        return x, base

    def _paint_raw(self, p: QPainter, x: float, base: float, px: float):
        if not self.raw_text:
            return
        x += px * 0.2
        f = self._font(px * 0.30)
        p.setFont(f)
        p.setPen(self.raw_color)
        p.drawText(QPointF(x, base), self.raw_text)
        fm = QFontMetricsF(f)
        cf = self._font(px * 0.12, 400)
        p.setFont(cf)
        cap = QColor(self.raw_color)
        cap.setAlphaF(0.75)
        p.setPen(cap)
        p.drawText(QPointF(x, base - fm.capHeight() - px * 0.08), self.raw_caption)

    def _paint_seven(self, p, x, h, px, cells):
        hh = px * 0.72
        dw = hh * 0.52
        y = (h - hh) / 2
        th = hh * 0.11
        on = self.color
        off = QColor(self.color)
        off.setAlphaF(0.07)
        for ch, cw in zip(self.text, cells):
            if ch in ".,":
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(on)
                p.drawEllipse(QRectF(x + cw / 2 - th * 0.6, y + hh - th * 1.2, th * 1.2, th * 1.2))
            elif ch == ":":
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(on)
                for yy in (y + hh * 0.3, y + hh * 0.7):
                    p.drawEllipse(QRectF(x + cw / 2 - th * 0.6, yy - th * 0.6, th * 1.2, th * 1.2))
            elif ch == "+":
                p.setPen(QPen(on, th, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
                cx, cy = x + cw / 2, y + hh / 2
                p.drawLine(QPointF(cx - dw * 0.3, cy), QPointF(cx + dw * 0.3, cy))
                p.drawLine(QPointF(cx, cy - dw * 0.3), QPointF(cx, cy + dw * 0.3))
            else:
                self._digit(p, x + (cw - dw) / 2, y, dw, hh, th, _SEG.get(ch.upper(), ""), on, off)
            x += cw
        return x, y + hh

    @staticmethod
    def _digit(p, x, y, w, h, t, segs, on, off):
        sk = w * 0.08  # inclinazione

        def seg(x0, y0, x1, y1):
            path = QPainterPath()
            if abs(y1 - y0) < 1e-6:     # orizzontale
                path.moveTo(x0 + t / 2, y0)
                path.lineTo(x0 + t, y0 - t / 2)
                path.lineTo(x1 - t, y1 - t / 2)
                path.lineTo(x1 - t / 2, y1)
                path.lineTo(x1 - t, y1 + t / 2)
                path.lineTo(x0 + t, y0 + t / 2)
            else:
                path.moveTo(x0, y0 + t / 2)
                path.lineTo(x0 + t / 2, y0 + t)
                path.lineTo(x1 + t / 2, y1 - t)
                path.lineTo(x1, y1 - t / 2)
                path.lineTo(x1 - t / 2, y1 - t)
                path.lineTo(x0 - t / 2, y0 + t)
            path.closeSubpath()
            return path

        L, R = x + t / 2, x + w - t / 2
        T, M, B = y + t / 2, y + h / 2, y + h - t / 2
        k = lambda yy: sk * (1 - (yy - y) / h)  # noqa: E731
        segments = {
            "a": seg(L + k(T), T, R + k(T), T),
            "b": seg(R + k(T), T, R + k(M), M),
            "c": seg(R + k(M), M, R + k(B), B),
            "d": seg(L + k(B), B, R + k(B), B),
            "e": seg(L + k(M), M, L + k(B), B),
            "f": seg(L + k(T), T, L + k(M), M),
            "g": seg(L + k(M), M, R + k(M), M),
        }
        p.setPen(Qt.PenStyle.NoPen)
        for name, path in segments.items():
            p.setBrush(on if name in segs else off)
            p.drawPath(path)


# ---------------------------------------------------------------------------------
class AutoTextBox(QTextEdit):
    """Casella di testo che cresce in altezza per mostrare tutto il testo."""

    def __init__(self, readonly=False, parent=None):
        super().__init__(parent)
        self.setAcceptRichText(False)
        self.setReadOnly(readonly)
        self.setProperty("readonly", readonly)
        self.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setLineWrapMode(QTextEdit.LineWrapMode.WidgetWidth)
        self.setWordWrapMode(QTextOption.WrapMode.WrapAtWordBoundaryOrAnywhere)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.document().setDocumentMargin(4)
        self.document().contentsChanged.connect(self._fit)
        if readonly:
            self.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse
                                         | Qt.TextInteractionFlag.TextSelectableByKeyboard)
        self._fit()

    def setPlainText(self, text):
        super().setPlainText(text)
        self._fit()

    def _fit(self):
        doc = self.document()
        w = self.viewport().width()
        if w > 20:
            doc.setTextWidth(w)
        m = self.contentsMargins()
        h = int(doc.size().height()) + m.top() + m.bottom() + 2
        h = max(h, self.fontMetrics().lineSpacing() + 14)
        if h != self.height():
            self.setFixedHeight(h)

    def resizeEvent(self, e):
        super().resizeEvent(e)
        self._fit()


# ---------------------------------------------------------------------------------
class ColorButton(QPushButton):
    color_changed = pyqtSignal(str)

    def __init__(self, color="#ffffff", parent=None):
        super().__init__(parent)
        self._color = color
        self.setFixedSize(46, 26)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.clicked.connect(self._pick)
        self._refresh()

    def color(self) -> str:
        return self._color

    def set_color(self, c: str):
        self._color = c
        self._refresh()

    def _refresh(self):
        self.setStyleSheet(f"QPushButton {{ background: {self._color}; border: 1px solid #777; "
                           f"border-radius: 5px; }}")
        self.setToolTip(self._color)

    def _pick(self):
        c = QColorDialog.getColor(QColor(self._color), self, "Scegli colore")
        if c.isValid():
            self._color = c.name()
            self._refresh()
            self.color_changed.emit(self._color)
