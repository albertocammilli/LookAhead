"""Widget riutilizzabili: testo scramble auto-adattato, display del timer,
caselle di testo ad altezza automatica, selettore di colore, pillole cliccabili."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math

import numpy as np
from PyQt6.QtCore import QPointF, QRectF, QSize, Qt, pyqtSignal
from PyQt6.QtGui import (QColor, QFont, QFontMetricsF, QImage, QImageReader, QPainter, QPainterPath, QPen,
                         QPixmap, QPolygonF, QTextOption)
from PyQt6.QtWidgets import (QAbstractItemView, QColorDialog, QFrame, QHeaderView, QLabel, QPushButton,
                             QSizePolicy, QTableWidget, QTableWidgetItem, QTextEdit, QWidget)

from . import motion


def polygon_xy(xs: np.ndarray, ys: np.ndarray) -> QPolygonF:
    """QPolygonF riempito da numpy (coordinate già in pixel), senza un QPointF per punto."""
    points = QPolygonF()
    n = int(xs.size)
    points.resize(n)
    if n:
        memory = points.data()
        memory.setsize(n * 16)  # QPointF = due double
        xy = np.frombuffer(memory, dtype=np.float64, count=n * 2).reshape(n, 2)
        xy[:, 0] = xs
        xy[:, 1] = ys
    return points


def panel(parent=None) -> QFrame:
    f = QFrame(parent)
    f.setProperty("panel", True)
    return f


class CompactTable(QTableWidget):
    """Tabellina a sola lettura della colonna sinistra (fasi, casi): i nomi stanno
    nell'intestazione delle righe; le colonne si dividono lo spazio, tranne quelle strette
    (`narrow`: colonna -> larghezza). Oltre `max_rows` righe scorre."""
    ROW_HEIGHT = 25

    def __init__(self, headers: list[str], narrow: dict[int, int] | None = None, max_rows: int = 0,
                 parent=None):
        super().__init__(0, len(headers), parent)
        self.max_rows = max_rows
        self.setHorizontalHeaderLabels(headers)
        self.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.setShowGrid(False)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        if not max_rows:
            self.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        vh = self.verticalHeader()
        vh.setSectionResizeMode(QHeaderView.ResizeMode.Fixed)
        vh.setDefaultSectionSize(self.ROW_HEIGHT)
        vh.setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        vh.setStyleSheet("QHeaderView::section { border: none; padding-left: 4px; }")
        hh = self.horizontalHeader()
        for c in range(len(headers)):
            if narrow and c in narrow:
                hh.setSectionResizeMode(c, QHeaderView.ResizeMode.Fixed)
                hh.resizeSection(c, narrow[c])
            else:
                hh.setSectionResizeMode(c, QHeaderView.ResizeMode.Stretch)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)

    def set_rows(self, names: list[str], rows: list[list[str]], tips: list[str] | None = None):
        """Una riga per nome; `tips`: suggerimento di ogni riga (nome completo, altri valori)."""
        self.setRowCount(len(names))
        self.setVerticalHeaderLabels(names)
        for r, values in enumerate(rows):
            tip = tips[r] if tips else ""
            for c, text in enumerate(values):
                it = QTableWidgetItem(text)
                it.setTextAlignment(int(Qt.AlignmentFlag.AlignCenter))
                it.setToolTip(tip)
                self.setItem(r, c, it)
            if tip:
                self.verticalHeaderItem(r).setToolTip(tip)
        shown = min(len(names), self.max_rows) if self.max_rows else len(names)
        self.setFixedHeight(self.horizontalHeader().sizeHint().height() + self.ROW_HEIGHT * max(1, shown) + 4)


class ClickChip(QLabel):
    """Etichetta a pillola che si usa come un pulsante (le medie sotto il tempo)."""
    clicked = pyqtSignal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setAttribute(Qt.WidgetAttribute.WA_Hover)

    def mouseReleaseEvent(self, e):
        if e.button() == Qt.MouseButton.LeftButton and self.rect().contains(e.position().toPoint()):
            self.clicked.emit()


def load_oriented(path: str) -> QImage:
    """Immagine letta con l'orientamento EXIF applicato (le foto del telefono sono spesso
    salvate di lato con l'indicazione di girarle): QPixmap(path) la ignorerebbe."""
    reader = QImageReader(path)
    reader.setAutoTransform(True)
    image = reader.read()
    return image


def circle_pixmap(path: str, size: int, dpr: float = 1.0) -> QPixmap | None:
    """Immagine del profilo nel cerchio: ritagliata al centro (riempie il cerchio senza
    deformarsi), orientata secondo l'EXIF, nitida sugli schermi con la scala. None se il
    file manca o non si legge."""
    if not path:
        return None
    image = load_oriented(path)
    if image.isNull():
        return None
    side = min(image.width(), image.height())
    image = image.copy((image.width() - side) // 2, (image.height() - side) // 2, side, side)
    px = max(1, round(size * dpr))
    image = image.scaled(px, px, Qt.AspectRatioMode.IgnoreAspectRatio, Qt.TransformationMode.SmoothTransformation)
    out = QPixmap(px, px)
    out.fill(Qt.GlobalColor.transparent)
    p = QPainter(out)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
    clip = QPainterPath()
    clip.addEllipse(QRectF(0, 0, px, px))
    p.setClipPath(clip)
    p.drawImage(0, 0, image)
    p.end()
    out.setDevicePixelRatio(dpr)
    return out


def show_full_screen(win: QWidget, screen=None):
    """Schermo intero vero sul monitor indicato (di solito quello della finestra
    principale). Si parte dalla geometria esatta del monitor: altrimenti su Windows
    una finestra figlia finisce spostata di qualche pixel, non viene riconosciuta
    come schermo intero e la barra delle applicazioni le resta sopra."""
    screen = screen or win.screen()
    win.setGeometry(screen.geometry())
    win.showFullScreen()


def show_maximized(win: QWidget, screen=None):
    """Finestra ingrandita sul monitor indicato, con la normale barra del titolo di
    Windows (riduci, ripristina, chiudi). La geometria di partenza è quella che la
    finestra riprende quando viene ripristinata."""
    screen = screen or win.screen()
    area = screen.availableGeometry()
    win.setGeometry(area.adjusted(area.width() // 12, area.height() // 12,
                                  -area.width() // 12, -area.height() // 12))
    win.showMaximized()


def separate_window_flags() -> Qt.WindowType:
    """Finestra a sé (grafico grande, Profilo) con tutti i pulsanti della barra del titolo."""
    return (Qt.WindowType.Window | Qt.WindowType.WindowTitleHint | Qt.WindowType.WindowSystemMenuHint
            | Qt.WindowType.WindowMinMaxButtonsHint | Qt.WindowType.WindowCloseButtonHint)


# ---------------------------------------------------------------------------------
class ScrambleText(QWidget):
    """Scramble su una riga: il font si riduce fino al minimo; si va a capo
    solo se nemmeno la dimensione minima basta. Uno scramble con le righe già decise
    (il Megaminx) le mantiene."""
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
        self._fade = 1.0                          # comparsa del testo nuovo (motion)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        self.setMinimumWidth(200)
        self.setCursor(Qt.CursorShape.PointingHandCursor)

    def configure(self, family, max_pt, min_pt, bold, align, color, muted):
        self.family, self.max_pt, self.min_pt = family, max(6, max_pt), max(6, min(min_pt, max_pt))
        self.bold, self.align = bold, align
        self.color, self.muted = QColor(color), QColor(muted)
        self._relayout()

    def set_text(self, text: str, placeholder: bool = False):
        changed = text != self.text
        self.text = text
        self.placeholder = placeholder
        self._relayout()
        if changed and text and self.isVisible():
            # scramble nuovo: compare salendo leggermente
            def step(t):
                self._fade = t
                self.update()
            motion.tween(self, motion.NORMAL, step, key="text")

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
        if "\n" in self.text:
            # righe già decise (Megaminx: 7 righe): il font si riduce finché la più lunga ci sta
            lines = self.text.split("\n")
            pt = float(self.max_pt)
            while pt > self.min_pt and max(QFontMetricsF(self._font(pt)).horizontalAdvance(x) for x in lines) > avail:
                pt -= 0.5
            self._pt, self._lines = max(pt, float(self.min_pt)), lines
            self.updateGeometry()
            self.update()
            return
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
        y = (self.height() - total) / 2 + 6.0 * (1.0 - self._fade)
        if self._fade < 1.0:
            p.setOpacity(self._fade)
        flags ={"left": Qt.AlignmentFlag.AlignLeft, "right": Qt.AlignmentFlag.AlignRight}.get(
            self.align, Qt.AlignmentFlag.AlignHCenter)
        for line in self._lines:
            p.drawText(QRectF(8, y, self.width() - 16, lh), int(flags | Qt.AlignmentFlag.AlignVCenter), line)
            y += lh
        p.end()


# ---------------------------------------------------------------------------------
# alone del tempo: come l'ombra sfocata di Qt (raggio 80, senza spostamento), ma
# calcolato a un quarto della risoluzione e riusato finché il tempo non cambia
GLOW_RADIUS = 80.0
GLOW_SCALE = 4
GLOW_PAD = 80            # spazio ai lati del tempo impaginato, perché l'alone non venga tagliato


def _one_pole(x: np.ndarray, a: np.float32):
    """Filtro a un polo lungo la prima dimensione, avanti e poi indietro (sul posto)."""
    z = np.zeros(x.shape[1], np.float32)
    for j in range(x.shape[0]):
        z += a * (x[j] - z)
        x[j] = z
    for j in range(x.shape[0] - 2, -1, -1):
        z += a * (x[j] - z)
        x[j] = z


def exp_blur(img: np.ndarray, radius: float) -> np.ndarray:
    """Sfocatura esponenziale come qt_blurImage: il filtro a un polo avanti e indietro,
    prima in orizzontale e poi in verticale. `radius` è la distanza (in pixel) a cui
    un punto pieno scende a 2/255."""
    a = np.float32(1 - (2 / 255) ** (1 / max(radius, 1e-5)))
    x = np.ascontiguousarray(img.T, dtype=np.float32)      # righe = colonne dell'immagine
    _one_pole(x, a)                                         # orizzontale
    x = np.ascontiguousarray(x.T)                           # righe = righe dell'immagine
    _one_pole(x, a)                                         # verticale
    return x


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
        self.pad = 0.0                        # spazio ai lati (modalità impaginata) per l'alone
        self.glow: QColor | None = None       # alone attorno al tempo (tasto premuto, pronto...)
        self._glow_key = None
        self._glow_image: QImage | None = None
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
        old = self.text
        changed = text != old
        relen = len(text) != len(old) and max(len(text), len(old)) > len(self.REF)
        self.text = text
        if relen and self.fixed_px is not None:
            self.layout_changed.emit()
        recolor = False
        if color is not None:
            c = QColor(color)
            if c != self.color:
                self.color = c
                recolor = True
        diff = [i for i, (a, b) in enumerate(zip(old, text)) if a != b] if changed else []
        digits_only = all(old[i].isdigit() and text[i].isdigit() for i in diff)
        if recolor or (changed and (len(text) != len(old) or self.glow is not None or not digits_only)):
            self.update()
        elif changed:
            # stesse celle (solo cifre cambiate): si ridisegnano i caratteri cambiati
            # (durante la solve di solito gli ultimi due), non tutto il display
            px, x, cells = self._layout()
            first, last = diff[0], diff[-1]
            left = x + sum(cells[:first])
            right = x + sum(cells[:last + 1])
            margin = px * 0.08 + 2                   # i glifi possono sporgere dalla cella
            self.update(QRectF(left - margin, 0, right - left + 2 * margin, self.height()).toAlignedRect())

    def set_glow(self, color: QColor | str | None):
        """Alone del colore indicato (None: nessun alone)."""
        c = None if color is None else QColor(color)
        if (c is None) != (self.glow is None) or (c is not None and c.rgba() != self.glow.rgba()):
            self.glow = c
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

    def _segments(self, text: str) -> bool:
        """Display a 7 segmenti per tempi, ispezione e DNF; una parola come "solve" usa il
        font (con i segmenti la V si leggerebbe come una U)."""
        return self.seven and not any(ch.isalpha() and ch.upper() not in "DNF" for ch in text)

    def _cells(self, text: str, px: float) -> list[float]:
        if self._segments(text):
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
        if self.glow is not None:
            p.drawImage(QPointF(0, 0), self._glow_layer())
        self._paint_content(p)
        p.end()

    def _glow_layer(self) -> QImage:
        """Alone già sfocato: si ricalcola solo quando cambiano testo, colori o misure
        (l'effetto ombra di Qt rifaceva la sfocatura a pieno formato a ogni ridisegno)."""
        dpr = self.devicePixelRatioF()
        key = (self.text, self.raw_text, self.raw_caption, self.color.rgba(), self.raw_color.rgba(),
               self.glow.rgba(), self.width(), self.height(), self.fixed_px, self.pad, self.family,
               self.weight, self.seven, self.size_pct, dpr)
        if key == self._glow_key and self._glow_image is not None:
            return self._glow_image
        k = GLOW_SCALE
        sw, sh = max(1, math.ceil(self.width() / k)), max(1, math.ceil(self.height() / k))
        small = QImage(sw, sh, QImage.Format.Format_ARGB32_Premultiplied)
        small.fill(0)
        q = QPainter(small)
        q.scale(1 / k, 1 / k)
        self._paint_content(q)
        q.end()
        bits = small.constBits()
        bits.setsize(small.sizeInBytes())
        rows = np.frombuffer(bits, np.uint8).reshape(sh, small.bytesPerLine())[:, :sw * 4]
        alpha = exp_blur(rows.reshape(sh, sw, 4)[..., 3] / 255.0, GLOW_RADIUS / k)
        a = np.clip(alpha * self.glow.alphaF(), 0.0, 1.0)
        out = np.empty((sh, sw, 4), np.uint8)          # ARGB premoltiplicato: byte B, G, R, A
        out[..., 0] = a * self.glow.blue()
        out[..., 1] = a * self.glow.green()
        out[..., 2] = a * self.glow.red()
        out[..., 3] = a * 255
        img = QImage(out.tobytes(), sw, sh, sw * 4, QImage.Format.Format_ARGB32_Premultiplied)
        img = img.scaled(max(1, round(self.width() * dpr)), max(1, round(self.height() * dpr)),
                         Qt.AspectRatioMode.IgnoreAspectRatio, Qt.TransformationMode.SmoothTransformation)
        img.setDevicePixelRatio(dpr)
        self._glow_key, self._glow_image = key, img
        return img

    def _layout(self) -> tuple[float, float, list[float]]:
        """Dimensione del font, inizio del tempo e larghezza di ogni cella."""
        w, h = self.width(), self.height()
        if self.fixed_px is not None:
            px = self.fixed_px
            cells = self._cells(self.text, px)
            x = self.pad + (self.time_width(px) - sum(cells)) / 2    # centrato nella sua casella
        else:
            px = h * (0.62 if self.seven else 0.72) * self.size_pct / 100
            need = max(sum(self._cells(self.REF, px)) * 0.92, sum(self._cells(self.text, px))) \
                + 2 * self.raw_width(px)
            if need > w * 0.96:
                px *= (w * 0.96) / need
            cells = self._cells(self.text, px)
            x = (w - sum(cells)) / 2
        return px, x, cells

    def _paint_content(self, p: QPainter):
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setRenderHint(QPainter.RenderHint.TextAntialiasing)
        h = self.height()
        px, x, cells = self._layout()
        if self._segments(self.text):
            end, base = self._paint_seven(p, x, h, px, cells)
        else:
            end, base = self._paint_font(p, x, h, px, cells)
        self._paint_raw(p, end, base, px)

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
        c = QColorDialog.getColor(QColor(self._color), self, tr('Scegli colore'))
        if c.isValid():
            self._color = c.name()
            self._refresh()
            self.color_changed.emit(self._color)
