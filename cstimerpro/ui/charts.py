"""Grafici disegnati con QPainter (nessuna dipendenza esterna), nei colori del tema.

- SessionChart: andamento di una o più sessioni (singoli, ao5...ao100), PB e DNF
  evidenziati, zoom con la rotellina, trascinamento, tooltip.
- HistogramChart: distribuzione dei tempi, anche di più gruppi a confronto.
- BarChart: valori per categoria (attività per giorno, ora...), anche divergenti.
- TimeLineChart: valori nel tempo (medie mensili, storico dei PB a gradini).
- CalendarHeatmap: calendario dell'attività in stile GitHub.
"""

from __future__ import annotations

import math
import time
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta

import numpy as np
from PyQt6.QtCore import QPointF, QRectF, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QFontMetricsF, QPainter, QPainterPath, QPen, QPixmap, QPolygonF
from PyQt6.QtWidgets import QSizePolicy, QWidget

from ..analysis import MONTHS, MONTHS_SHORT, WEEKDAYS, WEEKDAYS_SHORT, linear_trend
from .theme import is_dark, mix

# palette categoriale (ordine fisso); il giallo resta ai PB
_PALETTE_DARK = ["#3987e5", "#d95926", "#199e70", "#9085e9", "#d55181", "#008300", "#e66767"]
_PALETTE_LIGHT = ["#2a78d6", "#eb6834", "#1baf7a", "#4a3aa7", "#e87ba4", "#008300", "#e34948"]
METRICS = ["single", "ao5", "ao12", "ao50", "ao100"]
METRIC_LABELS = {"single": "tempi", "ao5": "ao5", "ao12": "ao12", "ao50": "ao50", "ao100": "ao100"}
DASHES = [Qt.PenStyle.SolidLine, Qt.PenStyle.DashLine, Qt.PenStyle.DotLine, Qt.PenStyle.DashDotLine]


class ChartTheme:
    def __init__(self, colors: dict):
        self.dark = is_dark(colors["bg"])
        self.text = QColor(colors["text"])
        self.muted = QColor(colors["text_muted"])
        self.surface = QColor(mix(colors["bg"], colors["panel"], 0.75))
        self.tooltip_bg = QColor(mix(colors["bg"], colors["panel"], 0.9))
        self.border = QColor(colors["panel_border"])
        self.accent = QColor(colors["accent"])
        self.accent2 = QColor(colors.get("accent2", colors["accent"]))
        self.pb = QColor(colors["pb"])
        self.dnf = QColor("#ff5c6c" if self.dark else "#d93a44")
        self.good = QColor("#34d399" if self.dark else "#12a150")
        self.bad = QColor("#f87171" if self.dark else "#e5484d")
        self.palette = [QColor(h) for h in (_PALETTE_DARK if self.dark else _PALETTE_LIGHT)]
        self.trend = self.palette[4]            # linea di tendenza: colore che nessuna serie usa

    def alpha(self, c: QColor, a: float) -> QColor:
        q = QColor(c)
        q.setAlphaF(max(0.0, min(1.0, a)))
        return q

    @property
    def grid(self) -> QColor:
        return self.alpha(self.text, 0.07)

    @property
    def axis(self) -> QColor:
        return self.alpha(self.text, 0.16)

    def metric_color(self, metric: str) -> QColor:
        if metric == "single":
            return self.alpha(self.text, 0.55)
        return self.palette[{"ao5": 0, "ao12": 1, "ao50": 2, "ao100": 3}.get(metric, 4)]

    def series_color(self, i: int) -> QColor:
        return self.palette[i % len(self.palette)]


DEFAULT_THEME_COLORS = {"bg": "#0b0d12", "panel": "#161a23", "panel_border": "#2a3142", "text": "#eef1f7",
                        "text_muted": "#8a93a7", "accent": "#6c8cff", "accent2": "#a66bff", "pb": "#ffb547"}


# ================================================================================ formattazione
def fmt_seconds(ms: float) -> str:
    if ms is None or not math.isfinite(ms):
        return "DNF" if ms == math.inf else "-"
    s = ms / 1000
    if s >= 60:
        m, r = divmod(s, 60)
        return f"{int(m)}:{r:05.2f}"
    return f"{s:.2f}"


def fmt_tick(ms: float, step_ms: float) -> str:
    s = ms / 1000
    dec = 0 if step_ms >= 1000 else (1 if step_ms >= 100 else 2)
    if s >= 60:
        m, r = divmod(s, 60)
        if dec == 0:
            return f"{int(m)}:{int(round(r)):02d}"
        return f"{int(m)}:{r:0{3 + dec}.{dec}f}"
    return f"{s:.{dec}f}"


def fmt_date(ts: float, with_time: bool = False) -> str:
    dt = datetime.fromtimestamp(ts)
    s = f"{dt.day} {MONTHS_SHORT[dt.month - 1]} {dt.year}"
    return s + f", {dt.hour:02d}:{dt.minute:02d}" if with_time else s


def fmt_trend(ms: float, fmt=fmt_seconds) -> str:
    """Variazione con il segno: "−0.15" (più veloce) o "+0.20"."""
    return ("−" if ms < 0 else "+") + fmt(abs(ms))


def fmt_count(v: float) -> str:
    if abs(v - round(v)) < 1e-9:
        return f"{int(round(v)):,}".replace(",", ".")
    return f"{v:.1f}".replace(".", ",")


_TIME_STEPS = (10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000,
               120000, 300000, 600000, 1800000, 3600000)


def _count_steps():
    out = []
    k = 1
    while k < 1e9:
        out += [k, 2 * k, 5 * k]
        k *= 10
    return out


_COUNT_STEPS = [0.5] + _count_steps()


def nice_ticks(lo: float, hi: float, max_n: int, steps=_TIME_STEPS) -> tuple[list[float], float]:
    span = max(hi - lo, 1e-9)
    step = steps[-1]
    for st in steps:
        if span / st <= max_n:
            step = st
            break
    first = math.ceil(lo / step) * step
    ticks = []
    v = first
    while v <= hi + 1e-9 and len(ticks) < 100:
        ticks.append(v)
        v += step
    return ticks, step


def _points(xs: np.ndarray, ys: np.ndarray) -> QPolygonF:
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


# Qt disegna molto più in fretta tante spezzate corte che una sola lunghissima: con
# l'antialiasing e i tratti spessi il costo di una spezzata unica esplode (3000 punti:
# ~750 ms contro ~15 ms a pezzi), mentre l'aspetto resta identico.
POLY_CHUNK = 48
# ridisegno completo più lento di così (ms): durante zoom e trascinamento si mostra
# un'anteprima leggera e il grafico vero arriva quando il mouse si ferma
PREVIEW_AFTER_MS = 60.0
# Oltre questa densità (punti per pixel) una media è un fascio di zig-zag: si usa il
# tratto da un pixel, che Qt disegna con una scorciatoia (~50 volte più veloce).
DENSE_POINTS_PER_PX = 0.6


def _decimate(xs: np.ndarray, ys: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Decimazione M4: per ogni colonna di pixel tiene primo, minimo, massimo e ultimo
    punto. La linea disegnata non cambia, ma i punti non superano quattro per pixel."""
    col = np.floor(xs).astype(np.int64)
    starts = np.flatnonzero(np.r_[True, col[1:] != col[:-1]])
    if starts.size * 4 >= xs.size:
        return xs, ys
    ends = np.r_[starts[1:], xs.size] - 1
    # xs cresce, quindi le colonne sono blocchi contigui: dopo l'ordinamento per
    # (colonna, y) il primo e l'ultimo di ogni blocco sono il minimo e il massimo
    order = np.lexsort((ys, col))
    keep = np.unique(np.concatenate([starts, ends, order[starts], order[ends]]))
    return xs[keep], ys[keep]


def _stamp_rings(p: QPainter, xs: np.ndarray, ys: np.ndarray, r: float, color: QColor, width: float):
    """Cerchietti vuoti tutti insieme: l'immagine di un cerchio viene "timbrata" in ogni
    punto. Stesso aspetto dei cerchi disegnati uno per uno, circa quattro volte più veloce."""
    if xs.size == 0:
        return
    k = 2 * max(1.0, p.device().devicePixelRatioF())      # timbro più fine del pixel
    side = math.ceil(2 * r + width + 2)
    sprite = QPixmap(math.ceil(side * k), math.ceil(side * k))
    sprite.fill(Qt.GlobalColor.transparent)
    q = QPainter(sprite)
    q.setRenderHint(QPainter.RenderHint.Antialiasing)
    q.scale(k, k)
    q.setPen(QPen(color, width))
    q.setBrush(Qt.BrushStyle.NoBrush)
    q.drawEllipse(QPointF(side / 2, side / 2), r, r)
    q.end()
    src = QRectF(0, 0, sprite.width(), sprite.height())
    create = QPainter.PixmapFragment.create
    fragments = [create(QPointF(x, y), src, 1 / k, 1 / k) for x, y in zip(xs.tolist(), ys.tolist())]
    p.save()
    p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
    p.drawPixmapFragments(fragments, sprite)
    p.restore()


def _polyline(p: QPainter, xs: np.ndarray, ys: np.ndarray, pen: QPen, dense: bool):
    """Linea di una serie già in pixel: tratto sottile veloce se densa, altrimenti a
    pezzi corti (il tratteggio prosegue da un pezzo all'altro)."""
    n = int(xs.size)
    if n == 0:
        return
    if n == 1:
        p.setPen(pen)
        p.drawPoint(QPointF(float(xs[0]), float(ys[0])))
        return
    if dense:
        thin = QPen(pen)
        thin.setWidthF(1.0)
        thin.setCosmetic(True)          # un pixel del dispositivo: scorciatoia di Qt
        p.setPen(thin)
        poly = _points(xs, ys)
        p.drawPolyline(poly)
        if pen.style() == Qt.PenStyle.SolidLine and pen.widthF() > 1.2:
            # secondo passaggio sfalsato di mezzo pixel: spessore come prima (~1,5 px)
            p.drawPolyline(poly.translated(0.55, 0.55))
        return
    dashed = pen.style() != Qt.PenStyle.SolidLine
    if dashed:
        cum = np.r_[0.0, np.cumsum(np.hypot(np.diff(xs), np.diff(ys)))]
    else:
        p.setPen(pen)
    for a in range(0, n - 1, POLY_CHUNK):
        b = min(n, a + POLY_CHUNK + 1)
        if dashed:
            q = QPen(pen)
            q.setDashOffset(float(cum[a]) / max(pen.widthF(), 1e-6))
            p.setPen(q)
        p.drawPolyline(_points(xs[a:b], ys[a:b]))


# ================================================================================ base
class PlotBase(QWidget):
    """Tema, font, tooltip e posizione del mouse, comuni a tutti i grafici."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.theme = ChartTheme(DEFAULT_THEME_COLORS)
        self.hover: QPointF | None = None
        self.compact = False
        self.fmt = fmt_seconds
        self.setMouseTracking(True)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.setMinimumSize(120, 80)

    def set_theme(self, theme: ChartTheme):
        self.theme = theme
        self.update()

    def small_font(self, delta: float = -1.0, bold: bool = False) -> QFont:
        f = QFont(self.font())
        pt = f.pointSizeF() if f.pointSizeF() > 0 else 9.0
        f.setPointSizeF(max(6.5, pt + delta))
        if bold:
            f.setWeight(QFont.Weight.DemiBold)
        return f

    def leaveEvent(self, e):
        self.hover = None
        self.update()
        super().leaveEvent(e)

    def mouseMoveEvent(self, e):
        self.hover = e.position()
        self.update()
        super().mouseMoveEvent(e)

    def draw_empty(self, p: QPainter, text: str):
        p.setPen(self.theme.muted)
        p.setFont(self.small_font(0))
        p.drawText(QRectF(self.rect()), int(Qt.AlignmentFlag.AlignCenter), text)

    def draw_tooltip(self, p: QPainter, anchor: QPointF, title: str,
                     rows: list[tuple[QColor | None, str, str]], bounds: QRectF | None = None):
        """rows: (colore del segno o None, etichetta, valore). Un'etichetta che inizia con '#'
        è un'intestazione di gruppo."""
        th = self.theme
        fb = self.small_font(0, bold=True)
        fr = self.small_font(-0.5)
        fmb, fmr = QFontMetricsF(fb), QFontMetricsF(fr)
        pad, sw, gap = 10.0, 10.0, 16.0
        lh = fmr.height() + 3
        lw = max([fmr.horizontalAdvance(r[1].lstrip("#")) for r in rows] + [0])
        vw = max([fmr.horizontalAdvance(r[2]) for r in rows] + [0])
        w = max(fmb.horizontalAdvance(title), sw + 6 + lw + gap + vw) + pad * 2
        h = pad * 2 + fmb.height() + (4 + lh * len(rows) if rows else 0)
        b = bounds or QRectF(self.rect())
        x = anchor.x() + 14
        if x + w > b.right() - 2:
            x = anchor.x() - 14 - w
        x = max(b.left() + 2, x)
        y = min(max(b.top() + 2, anchor.y() - h / 2), b.bottom() - h - 2)
        r = QRectF(x, y, w, h)
        p.save()
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        shadow = QColor(0, 0, 0, 70 if th.dark else 30)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(shadow)
        p.drawRoundedRect(r.translated(0, 3), 9, 9)
        p.setBrush(th.tooltip_bg)
        p.setPen(QPen(th.alpha(th.text, 0.14), 1))
        p.drawRoundedRect(r, 9, 9)
        p.setPen(th.text)
        p.setFont(fb)
        p.drawText(QPointF(x + pad, y + pad + fmb.ascent()), title)
        yy = y + pad + fmb.height() + 4
        p.setFont(fr)
        for color, label, value in rows:
            base = yy + (lh - fmr.height()) / 2 + fmr.ascent()
            header = label.startswith("#")
            if color is not None:
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(color)
                p.drawRoundedRect(QRectF(x + pad, yy + lh / 2 - 4, sw, 8), 3, 3)
            p.setPen(th.text if header else th.muted)
            p.drawText(QPointF(x + pad + sw + 6, base), label.lstrip("#"))
            p.setPen(th.text)
            p.drawText(QPointF(r.right() - pad - fmr.horizontalAdvance(value), base), value)
            yy += lh
        p.restore()

    def ring_dot(self, p: QPainter, c: QPointF, r: float, color: QColor, ring: float = 1.6):
        p.setPen(QPen(self.theme.surface, ring))
        p.setBrush(color)
        p.drawEllipse(c, r, r)


# ================================================================================ andamento sessione
@dataclass
class ChartSeries:
    key: str
    label: str
    vals: np.ndarray                                  # singoli in ms (inf = DNF)
    lines: dict = field(default_factory=dict)          # "ao5" -> array (nan = non disponibile)
    show: set = field(default_factory=lambda: {"single", "ao5", "ao12"})
    dates: np.ndarray | None = None
    plus2: np.ndarray | None = None                    # bool: solve con +2
    style: int = 0
    pb: dict = field(default_factory=dict)             # "single"/"ao5" -> set di indici PB (progressivi)
    mean: float = math.nan
    raws: np.ndarray | None = None                     # tempo del timer (serve per collocare i DNF)


class SessionChart(PlotBase):
    """x = numero della solve, y = tempo. Rotellina: zoom; trascina: sposta;
    doppio clic: vista completa.

    La versione piccola (`compact`) è volutamente essenziale: una linea solve
    dopo solve con PB e DNF come pallini; clic apre la solve, doppio clic lo
    schermo intero con medie e statistiche."""
    solve_clicked = pyqtSignal(str, int)
    view_changed = pyqtSignal(int, int)
    expand_requested = pyqtSignal()

    def __init__(self, compact: bool = False, parent=None):
        super().__init__(parent)
        self.compact = compact
        self.series: list[ChartSeries] = []
        self.view: tuple[float, float] | None = None
        self.show_trend = False                # retta di tendenza dei singoli (intervallo visibile)
        self._press: QPointF | None = None
        self._press_view = None
        self._dragging = False
        self._base_image: QPixmap | None = None
        self._base_key = None
        self._series_generation = 0
        self._render_ms = 0.0                  # durata dell'ultimo disegno completo
        # sotto questa durata zoom e trascinamento ridisegnano dal vivo; sopra si
        # mostra l'anteprima leggera finché il mouse non si ferma
        self.preview_after_ms = PREVIEW_AFTER_MS
        self._preview_active = False
        self._preview_pos: QPointF | None = None
        self._preview_timer = QTimer(self)
        self._preview_timer.setSingleShot(True)
        self._preview_timer.setInterval(150)
        self._preview_timer.timeout.connect(self._finish_preview)
        self.setCursor(Qt.CursorShape.CrossCursor)
        self.setMinimumSize(160, 100 if compact else 240)

    # -- dati e vista -------------------------------------------------------------
    def set_series(self, series: list[ChartSeries], keep_view: bool = True):
        self._cancel_preview()
        old_n = self.n
        self.series = series
        self._series_generation += 1
        if not keep_view or self.view is None:
            self.view = None
        elif self.view[1] >= old_n - 0.5 - 1e-6:
            # la vista seguiva la fine: continua a seguirla
            span = self.view[1] - self.view[0]
            hi = self.n - 0.5
            self.view = (max(-0.5, hi - span), hi)
        self._clamp()
        self.update()
        self._emit_view()

    def set_trend(self, on: bool):
        if bool(on) != self.show_trend:
            self.show_trend = bool(on)
            self.update()

    def trend_fit(self, s: ChartSeries, i0: int, i1: int) -> tuple[float, float, int, int] | None:
        """Retta dei singoli validi tra le solve i0 e i1: (pendenza, intercetta, prima, ultima)."""
        a, b = max(0, i0), min(i1, s.vals.size - 1)
        if b - a < 1:
            return None
        fit = linear_trend(np.arange(a, b + 1), s.vals[a:b + 1])
        return None if fit is None else (fit[0], fit[1], a, b)

    @property
    def n(self) -> int:
        return max((s.vals.size for s in self.series), default=0)

    def full_view(self) -> tuple[float, float]:
        return (-0.5, max(self.n, 1) - 0.5)

    def cur_view(self) -> tuple[float, float]:
        return self.view or self.full_view()

    def visible_range(self) -> tuple[int, int]:
        x0, x1 = self.cur_view()
        return max(0, math.ceil(x0)), min(self.n - 1, math.floor(x1))

    def reset_view(self):
        self._cancel_preview()
        self.view = None
        self.update()
        self._emit_view()

    def set_visible_range(self, i0: int, i1: int):
        self._cancel_preview()
        self.view = (i0 - 0.5, i1 + 0.5)
        self._clamp()
        self.update()
        self._emit_view()

    def _clamp(self):
        if self.view is None:
            return
        lo, hi = self.full_view()
        x0, x1 = self.view
        span = min(max(x1 - x0, min(8.0, hi - lo)), hi - lo)
        x0 = min(max(x0, lo), hi - span)
        self.view = (x0, x0 + span)
        if abs(span - (hi - lo)) < 1e-6:
            self.view = None

    def _emit_view(self):
        if self.n:
            self.view_changed.emit(*self.visible_range())

    def set_theme(self, theme: ChartTheme):
        pending_view = self._preview_active
        self._cancel_preview()
        super().set_theme(theme)
        if pending_view:
            self._emit_view()

    def _cancel_preview(self):
        self._preview_timer.stop()
        self._preview_active = False
        self._preview_pos = None

    def _needs_preview(self) -> bool:
        """L'anteprima serve solo se ridisegnare costa davvero (dati enormi o PC lento)."""
        i0, i1 = self.visible_range()
        return (self._base_image is not None and i1 - i0 + 1 > 600
                and self._render_ms >= self.preview_after_ms)

    def _start_preview(self, position: QPointF):
        self._preview_active = True
        self._preview_pos = position
        self._preview_timer.start()

    def _finish_preview(self):
        if not self._preview_active:
            return
        self._cancel_preview()
        self._emit_view()
        self.update()

    # -- geometria --------------------------------------------------------------------
    def _legend_items(self) -> list[tuple[str, str, object]]:
        """(tipo, testo, dato): tipo 'metric' / 'series' / 'pb' / 'dnf'."""
        items = []
        shown = [m for m in METRICS if any(m in s.show for s in self.series)]
        for m in shown:
            items.append(("metric", "tempi" if m == "single" else m, m))
        if len(self.series) > 1:
            for s in self.series:
                items.append(("series", s.label, s.style))
        if self.show_trend:
            items.append(("trend", "tendenza", None))
        items.append(("pb", "PB", None))
        if any(np.isinf(s.vals).any() for s in self.series):
            items.append(("dnf", "DNF", None))
        return items

    def _marker_band(self) -> float:
        """Fascia in alto riservata a DNF e tempi fuori scala (una riga per sessione con DNF)."""
        rows = sum(1 for s in self.series if np.isinf(s.vals).any()) or 1
        return 13.0 * rows + 2

    def _plot_rect(self, y_labels: list[str]) -> QRectF:
        fm = QFontMetricsF(self.small_font(-0.5))
        left = max([fm.horizontalAdvance(t) for t in y_labels] + [fm.horizontalAdvance("00.0")]) + 10
        top = 8.0 + self._legend_height() + self._marker_band()
        bottom = fm.height() + 10
        return QRectF(left, top, max(10.0, self.width() - left - 10), max(10.0, self.height() - top - bottom))

    def _legend_height(self) -> float:
        return QFontMetricsF(self.small_font(-0.5)).height() + 12

    def _y_range(self, i0: int, i1: int) -> tuple[float, float]:
        vals = []
        singles = []
        for s in self.series:
            a, b = i0, min(i1, s.vals.size - 1)
            if b < a:
                continue
            if "single" in s.show:
                v = s.vals[a:b + 1]
                singles.append(v[np.isfinite(v)])
            for m in s.show:
                if m != "single" and m in s.lines:
                    v = s.lines[m][a:b + 1]
                    vals.append(v[np.isfinite(v)])
        allv = [x for x in vals + singles if x.size]
        if not allv:
            return 0.0, 1000.0
        cat = np.concatenate(allv)
        lo = float(cat.min())
        hi = float(cat.max())
        sv = [x for x in singles if x.size]
        if sv:
            # un tempo lunghissimo non deve schiacciare tutto il resto
            s_all = np.concatenate(sv)
            robust = float(np.percentile(s_all, 98.5)) if s_all.size >= 30 else float(s_all.max())
            av = [x for x in vals if x.size]
            hi = max(robust, float(np.concatenate(av).max()) if av else robust)
        pad = max((hi - lo) * 0.07, 50.0)
        return max(0.0, lo - pad), hi + pad

    # -- disegno ---------------------------------------------------------------------
    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        if self.n == 0:
            self.draw_empty(p, "Nessun tempo da mostrare")
            p.end()
            return
        if self._preview_active:
            self._draw_drag_skeleton(p)
            p.end()
            return
        dpr = self.devicePixelRatioF()
        key = (self.size(), dpr, self.font().toString(), id(self.theme),
               self._series_generation, self.cur_view(), self.compact, id(self.fmt), self.show_trend)
        if key != self._base_key:
            started = time.perf_counter()
            image = QPixmap(round(self.width() * dpr), round(self.height() * dpr))
            image.setDevicePixelRatio(dpr)
            image.fill(Qt.GlobalColor.transparent)
            base = QPainter(image)
            base.setRenderHint(QPainter.RenderHint.Antialiasing)
            if self.compact:
                self._paint_simple(base)
            else:
                self._paint_full(base)
            base.end()
            self._base_image = image
            self._base_key = key
            self._render_ms = (time.perf_counter() - started) * 1000
        p.drawPixmap(QPointF(0, 0), self._base_image)
        if self.compact:
            self._draw_simple_hover(p)
        else:
            R = self._R
            x0, x1, ylo, yhi = self._map

            def X(i):
                return R.left() + (i - x0) / (x1 - x0) * R.width()

            def Y(v):
                return R.bottom() - (v - ylo) / (yhi - ylo) * R.height()

            self._draw_hover(p, R, X, Y, yhi)
        p.end()

    def _draw_drag_skeleton(self, p: QPainter):
        """Anteprima economica durante lo spostamento di molti punti.

        Il grafico vero viene disegnato soltanto dopo una pausa o il rilascio.
        """
        th = self.theme
        p.fillRect(self.rect(), th.surface)
        R = self._R
        p.setPen(QPen(th.alpha(th.text, 0.12), 1))
        p.setBrush(th.alpha(th.text, 0.025))
        p.drawRoundedRect(R, 7, 7)
        p.setPen(QPen(th.alpha(th.text, 0.08), 1))
        for row in range(1, 4):
            y = R.top() + R.height() * row / 4
            p.drawLine(QPointF(R.left() + 12, y), QPointF(R.right() - 12, y))

        # La casella segue il cursore, mentre il range mostra la vista in attesa.
        pos = self._preview_pos or QPointF(R.center())
        width, height = 215.0, 69.0
        x = min(max(pos.x() + 14, 8.0), max(8.0, self.width() - width - 8))
        y = min(max(pos.y() + 14, 8.0), max(8.0, self.height() - height - 8))
        box = QRectF(x, y, width, height)
        p.setPen(QPen(th.alpha(th.text, 0.22), 1))
        p.setBrush(th.tooltip_bg)
        p.drawRoundedRect(box, 8, 8)
        i0, i1 = self.visible_range()
        p.setPen(th.muted)
        p.setFont(self.small_font(-0.5, bold=True))
        p.drawText(QPointF(x + 12, y + 20), f"Solve {fmt_count(i0 + 1)}–{fmt_count(i1 + 1)}")
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(th.alpha(th.text, 0.11))
        p.drawRoundedRect(QRectF(x + 12, y + 32, width - 48, 8), 4, 4)
        p.drawRoundedRect(QRectF(x + 12, y + 48, width - 82, 8), 4, 4)

    def _paint_full(self, p: QPainter):
        th = self.theme
        x0, x1 = self.cur_view()
        i0, i1 = self.visible_range()
        ylo, yhi = self._y_range(i0, i1)
        fsz = -0.5
        yt, ystep = nice_ticks(ylo, yhi, 8)
        ylabels = [fmt_tick(v, ystep) for v in yt]
        R = self._plot_rect(ylabels)
        self._R = R
        self._map = (x0, x1, ylo, yhi)

        def X(i):
            return R.left() + (i - x0) / (x1 - x0) * R.width()

        def Y(v):
            return R.bottom() - (v - ylo) / (yhi - ylo) * R.height()

        # griglia e assi
        f = self.small_font(fsz)
        fm = QFontMetricsF(f)
        p.setFont(f)
        for v, lab in zip(yt, ylabels):
            y = Y(v)
            p.setPen(QPen(th.grid, 1))
            p.drawLine(QPointF(R.left(), y), QPointF(R.right(), y))
            p.setPen(th.muted)
            p.drawText(QRectF(0, y - fm.height() / 2, R.left() - 6, fm.height()),
                       int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter), lab)
        xt, _ = nice_ticks(max(1, i0 + 1), i1 + 1, max(2, int(R.width() / (fm.horizontalAdvance("00000") + 16))),
                           _COUNT_STEPS[1:])
        p.setPen(th.muted)
        for v in xt:
            x = X(v - 1)
            lab = fmt_count(v)
            w = fm.horizontalAdvance(lab)
            p.drawText(QPointF(min(max(x - w / 2, R.left() - 4), self.width() - w - 2), R.bottom() + fm.ascent() + 5), lab)
        p.setPen(QPen(th.axis, 1))
        p.drawLine(QPointF(R.left(), R.bottom()), QPointF(R.right(), R.bottom()))

        # media della sessione principale
        prim = self.series[0]
        mean_label = None
        if math.isfinite(prim.mean) and ylo < prim.mean < yhi:
            y = Y(prim.mean)
            p.setPen(QPen(th.alpha(th.text, 0.28), 1))
            p.drawLine(QPointF(R.left(), y), QPointF(R.right(), y))
            mean_label = (f"media sessione {self.fmt(prim.mean)}", y)

        band = self._marker_band()
        trend_label = None
        p.save()
        p.setClipRect(R.adjusted(-6, -band, 6, 2))
        dot = 3.0
        for s in reversed(self.series):         # la sessione principale sopra alle altre
            a, b = max(0, i0 - 1), min(s.vals.size - 1, i1 + 1)
            if b < a:
                continue
            idx = np.arange(a, b + 1)
            vis = b - a + 1
            # singoli
            if "single" in s.show:
                v = s.vals[a:b + 1]
                fin = np.isfinite(v)
                inside = fin & (v <= yhi)
                c = th.metric_color("single")
                if vis > R.width() * 0.8:
                    c = th.alpha(c, max(0.25, c.alphaF() * R.width() / vis))
                px, py = X(idx[inside]), Y(v[inside])
                if px.size > 3 * R.width():
                    # moltissimi punti: uno solo per mezzo pixel (i pallini sono larghi 4-6 px)
                    _, first = np.unique(np.round(px * 2) * 1e6 + np.round(py * 2), return_index=True)
                    first.sort()
                    px, py = px[first], py[first]
                r = dot if vis < R.width() / 3 else dot * 0.75
                if s.style == 0:
                    p.setPen(QPen(c, r * 2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
                    p.drawPoints(_points(px, py))
                else:
                    _stamp_rings(p, px, py, r, c, 1.2)
                # fuori scala: triangolino sul bordo alto del grafico
                over = fin & (v > yhi)
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(th.alpha(th.muted, 0.8))
                for i in idx[over].tolist():
                    x = X(i)
                    p.drawPolygon(QPolygonF([QPointF(x - 3, R.top() + 1), QPointF(x + 3, R.top() + 1),
                                             QPointF(x, R.top() - 4)]))
            # medie
            for m in METRICS[1:]:
                if m not in s.show or m not in s.lines:
                    continue
                arr = s.lines[m]
                dense = vis > R.width() * DENSE_POINTS_PER_PX
                color = th.metric_color(m) if s.style == 0 else th.alpha(th.metric_color(m), 0.8)
                width = 1.5 if dense else 2.0
                pen = QPen(color, width, DASHES[s.style % 4], Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin)
                p.setBrush(Qt.BrushStyle.NoBrush)
                values = arr[a:b + 1]
                finite = np.isfinite(values)
                starts = np.nonzero(finite & ~np.r_[False, finite[:-1]])[0]
                ends = np.nonzero(finite & ~np.r_[finite[1:], False])[0] + 1
                for start, end in zip(starts, ends):
                    if end - start == 1 and end != values.size:
                        continue            # un valore isolato conta solo se è l'ultimo
                    xs = X(idx[start:end])
                    ys = Y(np.minimum(values[start:end], yhi * 1.5))
                    if xs.size > 3 * R.width():
                        xs, ys = _decimate(xs, ys)
                    _polyline(p, xs, ys, pen, dense)
            # tendenza: retta dei singoli dell'intervallo visibile
            fit = self.trend_fit(s, i0, i1) if self.show_trend else None
            if fit is not None:
                slope, icpt, ta, tb = fit
                p.setPen(QPen(th.trend if s.style == 0 else th.alpha(th.trend, 0.85), 2.2 if s.style == 0 else 1.8,
                              DASHES[s.style % 4], Qt.PenCapStyle.RoundCap))
                p.drawLine(QPointF(X(ta), Y(icpt + slope * ta)), QPointF(X(tb), Y(icpt + slope * tb)))
                if s is prim:
                    trend_label = (f"tendenza {fmt_trend(slope * 100, self.fmt)} ogni 100 solve",
                                   Y(icpt + slope * tb), X(tb))
            # PB (singoli e medie)
            for m in METRICS:
                if m not in s.show:
                    continue
                arr = s.vals if m == "single" else s.lines.get(m)
                if arr is None:
                    continue
                r = 4.2 if m == "single" else 3.2
                for i in s.pb.get(m, ()):
                    if a <= i <= b and arr[i] <= yhi:
                        self.ring_dot(p, QPointF(X(i), Y(arr[i])), r, th.pb, 1.4)
            # DNF: crocetta rossa nella fascia sopra al grafico, una riga per sessione
            if "single" in s.show or s is prim:
                dn = idx[np.isinf(s.vals[a:b + 1])]
                k = 3.4
                p.setPen(QPen(th.dnf, 1.6 if s.style == 0 else 1.1, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
                row = sum(1 for x in self.series[:self.series.index(s)] if np.isinf(x.vals).any())
                yy = R.top() - band + 7.5 + row * 13
                if dn.size:
                    # due segmenti per crocetta, tutti in una sola chiamata
                    x = X(dn)
                    p.drawLines(_points(np.stack([x - k, x + k, x - k, x + k], axis=1).ravel(),
                                        np.tile([yy - k, yy + k, yy + k, yy - k], dn.size)))
        p.restore()
        mean_rect = None
        if mean_label is not None:
            text, y = mean_label
            w = fm.horizontalAdvance(text) + 12
            r = QRectF(R.right() - w - 2, y - fm.height() / 2 - 2, w, fm.height() + 4)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(th.alpha(th.surface, 0.9))
            p.drawRoundedRect(r, 5, 5)
            p.setPen(th.muted)
            p.drawText(r, int(Qt.AlignmentFlag.AlignCenter), text)
            mean_rect = r
        if trend_label is not None:
            text, y, x_end = trend_label
            w = fm.horizontalAdvance(text) + 12
            h = fm.height() + 4
            # sopra la fine della retta; sotto se in alto non c'è posto o se copre la media
            top = y - h - 6 if y - h - 6 >= R.top() else y + 6
            r = QRectF(min(x_end, R.right()) - w - 2, min(top, R.bottom() - h), w, h)
            if mean_rect is not None and r.intersects(mean_rect):
                r.moveTop(mean_rect.bottom() + 4 if y >= mean_rect.center().y() else mean_rect.top() - h - 4)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(th.alpha(th.surface, 0.9))
            p.drawRoundedRect(r, 5, 5)
            p.setPen(th.trend)
            p.drawText(r, int(Qt.AlignmentFlag.AlignCenter), text)

        self._draw_legend(p)

    def _paint_simple(self, p: QPainter):
        """Versione piccola: una linea solve dopo solve, PB (giallo) e DNF (rosso) come pallini."""
        th = self.theme
        s = self.series[0]
        v = s.vals
        x0, x1 = self.full_view()
        ok = v[np.isfinite(v)]
        if ok.size:
            lo = float(ok.min())
            # un tempo lunghissimo non deve schiacciare il resto: la linea tocca il bordo e basta
            hi = float(np.percentile(ok, 98.5)) if ok.size >= 30 else float(ok.max())
        else:
            lo, hi = 0.0, 1000.0
        pad = max((hi - lo) * 0.08, 50.0)
        ylo, yhi = max(0.0, lo - pad), hi + pad
        f = self.small_font(-1.5)
        fm = QFontMetricsF(f)
        p.setFont(f)
        yt, ystep = nice_ticks(ylo, yhi, 3)
        labels = [fmt_tick(t, ystep) for t in yt]
        left = max([fm.horizontalAdvance(t) for t in labels] + [fm.horizontalAdvance("00")]) + 8
        R = QRectF(left, 8, max(10.0, self.width() - left - 8), max(10.0, self.height() - 16 - fm.height()))
        self._R, self._map = R, (x0, x1, ylo, yhi)

        def X(i):
            return R.left() + (i - x0) / (x1 - x0) * R.width()

        def Y(val):
            return R.bottom() - (min(max(val, ylo), yhi) - ylo) / (yhi - ylo) * R.height()

        for t, lab in zip(yt, labels):
            y = Y(t)
            p.setPen(QPen(th.grid, 1))
            p.drawLine(QPointF(R.left(), y), QPointF(R.right(), y))
            p.setPen(th.muted)
            p.drawText(QRectF(0, y - fm.height() / 2, R.left() - 5, fm.height()),
                       int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter), lab)
        n = v.size
        xt, _ = nice_ticks(1, n, max(2, int(R.width() / (fm.horizontalAdvance("0000") + 22))), _COUNT_STEPS[1:])
        p.setPen(th.muted)
        for t in xt:
            lab = fmt_count(t)
            w = fm.horizontalAdvance(lab)
            p.drawText(QPointF(min(max(X(t - 1) - w / 2, R.left() - 4), self.width() - w - 2),
                       R.bottom() + fm.ascent() + 4), lab)
        # linea delle solve valide (i DNF non hanno un tempo: la linea li scavalca)
        idx = np.nonzero(np.isfinite(v))[0]
        dense = n > R.width() * 0.7
        p.setBrush(Qt.BrushStyle.NoBrush)
        if idx.size > 1:
            xs = X(idx)
            ys = R.bottom() - (np.clip(v[idx], ylo, yhi) - ylo) / (yhi - ylo) * R.height()
            if xs.size > 3 * R.width():
                xs, ys = _decimate(xs, ys)
            _polyline(p, xs, ys, QPen(th.alpha(th.accent, 0.6 if dense else 0.95), 1.0 if dense else 1.7,
                                      Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin),
                      dense)
        elif idx.size == 1:
            self.ring_dot(p, QPointF(X(int(idx[0])), Y(float(v[idx[0]]))), 2.5, th.accent, 0)
        fit = self.trend_fit(s, 0, n - 1) if self.show_trend else None
        if fit is not None:
            slope, icpt, ta, tb = fit
            p.setPen(QPen(th.trend, 1.8, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
            p.drawLine(QPointF(X(ta), Y(icpt + slope * ta)), QPointF(X(tb), Y(icpt + slope * tb)))
        # DNF: pallino rosso all'altezza del tempo del timer (in alto se il tempo non c'è)
        raws = s.raws if s.raws is not None else np.zeros(n)
        for i in np.nonzero(np.isinf(v))[0].tolist():
            r = float(raws[i])
            y = Y(r) if r > 0 else R.top()
            self.ring_dot(p, QPointF(X(i), y), 2.8, th.dnf, 1.2)
        for i in sorted(s.pb.get("single", ())):
            self.ring_dot(p, QPointF(X(i), Y(float(v[i]))), 3.2, th.pb, 1.2)

    def _draw_simple_hover(self, p: QPainter):
        # passaggio del mouse: solo numero, tempo e data
        if not self.series:
            return
        th = self.theme
        s = self.series[0]
        v = s.vals
        R = self._R
        x0, x1, ylo, yhi = self._map

        def X(i):
            return R.left() + (i - x0) / (x1 - x0) * R.width()

        def Y(val):
            return R.bottom() - (min(max(val, ylo), yhi) - ylo) / (yhi - ylo) * R.height()

        raws = s.raws if s.raws is not None else np.zeros(v.size)
        i = self._hover_index()
        if i is not None:
            x = X(i)
            p.setPen(QPen(th.alpha(th.text, 0.25), 1))
            p.drawLine(QPointF(x, R.top()), QPointF(x, R.bottom()))
            val = float(v[i])
            if math.isinf(val):
                r = float(raws[i])
                txt = f"DNF ({self.fmt(r)})" if r > 0 else "DNF"
                color = th.dnf
                y = Y(r) if r > 0 else R.top()
            else:
                plus = "+" if s.plus2 is not None and bool(s.plus2[i]) else ""
                txt = self.fmt(val) + plus + ("  PB" if i in s.pb.get("single", ()) else "")
                color = th.pb if i in s.pb.get("single", ()) else th.accent
                y = Y(val)
            self.ring_dot(p, QPointF(x, y), 4, color, 1.6)
            title = f"Solve {i + 1}"
            if s.dates is not None:
                title += f"  ·  {fmt_date(float(s.dates[i]))}"
            self.draw_tooltip(p, QPointF(x, y), title, [(color, "tempo", txt)])

    def _draw_legend(self, p: QPainter):
        th = self.theme
        f = self.small_font(-0.5)
        fm = QFontMetricsF(f)
        p.setFont(f)
        x = self._R.left()
        y = 4 + fm.height() / 2
        for kind, text, data in self._legend_items():
            w = 22 + fm.horizontalAdvance(text) + 16
            if kind == "metric":
                if data == "single":
                    self.ring_dot(p, QPointF(x + 8, y), 3.2, th.metric_color("single"), 0)
                else:
                    p.setPen(QPen(th.metric_color(data), 2.4, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
                    p.drawLine(QPointF(x + 1, y), QPointF(x + 15, y))
            elif kind == "series":
                p.setPen(QPen(th.alpha(th.text, 0.7), 1.8, DASHES[data % 4], Qt.PenCapStyle.RoundCap))
                p.drawLine(QPointF(x, y), QPointF(x + 16, y))
            elif kind == "pb":
                self.ring_dot(p, QPointF(x + 8, y), 4, th.pb, 1.4)
            elif kind == "trend":
                p.setPen(QPen(th.trend, 2.2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
                p.drawLine(QPointF(x + 1, y), QPointF(x + 15, y))
            else:
                k = 3.4
                p.setPen(QPen(th.dnf, 1.6))
                p.drawLine(QPointF(x + 8 - k, y - k), QPointF(x + 8 + k, y + k))
                p.drawLine(QPointF(x + 8 - k, y + k), QPointF(x + 8 + k, y - k))
            p.setPen(th.text if kind != "series" else th.muted)
            p.drawText(QPointF(x + 22, y + fm.ascent() / 2 - 1), text)
            x += w

    def _hover_index(self) -> int | None:
        if self.hover is None or not hasattr(self, "_R") or self._dragging:
            return None
        R = self._R
        band = 0 if self.compact else self._marker_band()
        if not R.adjusted(-4, -band - 4, 4, 4).contains(self.hover):
            return None
        x0, x1, _, _ = self._map
        i = int(round(x0 + (self.hover.x() - R.left()) / R.width() * (x1 - x0)))
        return min(max(i, 0), self.n - 1)

    def _draw_hover(self, p: QPainter, R: QRectF, X, Y, yhi: float):
        i = self._hover_index()
        if i is None:
            return
        th = self.theme
        x = X(i)
        p.setPen(QPen(th.alpha(th.text, 0.25), 1))
        p.drawLine(QPointF(x, R.top()), QPointF(x, R.bottom()))
        rows = []
        multi = len(self.series) > 1
        date_txt = ""
        for s in self.series:
            if i >= s.vals.size:
                continue
            if multi:
                rows.append((None, "#" + s.label, ""))
            if s.dates is not None and not date_txt:
                date_txt = fmt_date(float(s.dates[i]), with_time=True)
            v = float(s.vals[i])
            tag = "  PB" if i in s.pb.get("single", ()) else ""
            plus = "+" if s.plus2 is not None and bool(s.plus2[i]) and math.isfinite(v) else ""
            rows.append((th.metric_color("single"), "tempo", ("DNF" if math.isinf(v) else self.fmt(v) + plus) + tag))
            if "single" in s.show and math.isfinite(v) and v <= yhi:
                self.ring_dot(p, QPointF(x, Y(v)), 4.5, th.pb if tag else th.text, 1.6)
            for m in METRICS[1:]:
                if m in s.lines:
                    a = float(s.lines[m][i])
                    if math.isnan(a):
                        continue
                    tag = "  PB" if i in s.pb.get(m, ()) else ""
                    rows.append((th.metric_color(m), m, ("DNF" if math.isinf(a) else self.fmt(a)) + tag))
                    if m in s.show and math.isfinite(a):
                        self.ring_dot(p, QPointF(x, Y(min(a, yhi))), 3.6, th.metric_color(m), 1.6)
        title = f"Solve {i + 1}" + (f"  ·  {date_txt}" if date_txt else "")
        self.draw_tooltip(p, QPointF(x, self.hover.y()), title, rows)

    # -- mouse ---------------------------------------------------------------------------
    def wheelEvent(self, e):
        if self.compact or self.n < 2 or not hasattr(self, "_R"):
            e.ignore()
            return
        steps = e.angleDelta().y() / 120
        if steps == 0:
            if self._preview_active:
                self._preview_pos = e.position()
                self.update()
            return
        x0, x1 = self.cur_view()
        R = self._R
        frac = min(max((e.position().x() - R.left()) / max(1.0, R.width()), 0.0), 1.0)
        center = x0 + frac * (x1 - x0)
        k = 0.8 ** steps
        span = (x1 - x0) * k
        self.view = (center - frac * span, center - frac * span + span)
        self._clamp()
        if self._press is not None:
            # Se la rotellina viene usata durante un trascinamento, il prossimo
            # movimento parte dalla nuova scala senza tornare alla vista vecchia.
            self._press = e.position()
            self._press_view = self.cur_view()
            self._dragging = True
            self.setCursor(Qt.CursorShape.ClosedHandCursor)
        if self._needs_preview() and (self.cur_view() != (x0, x1) or self._preview_active):
            self._start_preview(e.position())
        else:
            self._cancel_preview()
            if self.cur_view() != (x0, x1):
                self._emit_view()
        self.update()
        e.accept()

    def mousePressEvent(self, e):
        self.hover = e.position()
        if e.button() == Qt.MouseButton.LeftButton:
            self._press = e.position()
            self._press_view = self.cur_view()
            self._dragging = False

    def mouseMoveEvent(self, e):
        if self._press is not None and hasattr(self, "_R") and not self.compact:
            dx = e.position().x() - self._press.x()
            if abs(dx) > 4:
                self._dragging = True
                self.setCursor(Qt.CursorShape.ClosedHandCursor)
            if self._dragging:
                old_view = self.cur_view()
                x0, x1 = self._press_view
                shift = -dx / max(1.0, self._R.width()) * (x1 - x0)
                self.view = (x0 + shift, x1 + shift)
                self._clamp()
                if self._needs_preview() and (self.cur_view() != old_view or self._preview_active):
                    self._start_preview(e.position())
                else:
                    self._cancel_preview()
                    if self.cur_view() != old_view:
                        self._emit_view()
        elif self._preview_active:
            self._preview_pos = e.position()
        super().mouseMoveEvent(e)

    def mouseReleaseEvent(self, e):
        if e.button() != Qt.MouseButton.LeftButton or self._press is None:
            return
        if not self._dragging:
            self.hover = e.position()
            i = self._hover_index()
            if i is not None and self.series and i < self.series[0].vals.size:
                self.solve_clicked.emit(self.series[0].key, i)
        self._press = None
        self._dragging = False
        if self._preview_active:
            self._finish_preview()
        self.setCursor(Qt.CursorShape.CrossCursor)
        self.update()

    def resizeEvent(self, e):
        pending_view = self._preview_active
        self._cancel_preview()
        super().resizeEvent(e)
        if pending_view:
            self._emit_view()

    def mouseDoubleClickEvent(self, e):
        if self.compact:
            self.expand_requested.emit()
        else:
            self.reset_view()


# ================================================================================ istogramma
@dataclass
class HistGroup:
    label: str
    color: QColor
    counts: np.ndarray
    total: int


class HistogramChart(PlotBase):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.edges = np.zeros(0)
        self.groups: list[HistGroup] = []
        self.percent = False
        self.markers: list[tuple[str, float, QColor]] = []
        self.setMinimumSize(200, 150)

    def set_data(self, edges: np.ndarray, groups: list[HistGroup], percent: bool = False,
                 markers: list[tuple[str, float, QColor]] | None = None):
        self.edges = np.asarray(edges, dtype=np.float64)
        self.groups = groups
        self.percent = percent
        self.markers = markers or []
        self.update()

    def _value(self, g: HistGroup, k: int) -> float:
        c = float(g.counts[k])
        return c / g.total * 100 if self.percent and g.total else c

    def _bin_label(self, k: int) -> str:
        nb = self.edges.size - 1
        step = self.edges[1] - self.edges[0]
        if k == 0 and nb > 1:
            return f"< {fmt_tick(self.edges[1], step)} s"
        if k == nb - 1 and nb > 1:
            return f"≥ {fmt_tick(self.edges[k], step)} s"
        return f"{fmt_tick(self.edges[k], step)} – {fmt_tick(self.edges[k + 1], step)} s"

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        th = self.theme
        nb = self.edges.size - 1
        if nb < 1 or not self.groups or all(g.total == 0 for g in self.groups):
            self.draw_empty(p, "Nessun dato")
            p.end()
            return
        vmax = max(self._value(g, k) for g in self.groups for k in range(nb)) or 1
        steps = [0.5, 1, 2, 5, 10, 20, 25, 50] if self.percent else _COUNT_STEPS[1:]
        yt, ystep = nice_ticks(0, vmax * 1.08, 5, steps)
        f = self.small_font(-1)
        fm = QFontMetricsF(f)
        p.setFont(f)
        ylabels = [(fmt_count(v) + ("%" if self.percent else "")) for v in yt]
        left = max(fm.horizontalAdvance(t) for t in ylabels) + 10
        top = 10 + (fm.height() + 6 if len(self.groups) > 1 or self.markers else 0)
        R = QRectF(left, top, self.width() - left - 8, self.height() - top - fm.height() - 12)
        self._R = R
        ytop = max(yt[-1], vmax * 1.08)

        def Y(v):
            return R.bottom() - v / ytop * R.height()

        for v, lab in zip(yt, ylabels):
            y = Y(v)
            p.setPen(QPen(th.grid, 1))
            p.drawLine(QPointF(R.left(), y), QPointF(R.right(), y))
            p.setPen(th.muted)
            p.drawText(QRectF(0, y - fm.height() / 2, left - 6, fm.height()),
                       int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter), lab)
        slot = R.width() / nb
        hk = None
        if self.hover is not None and R.adjusted(0, -10, 0, 10).contains(self.hover):
            hk = min(nb - 1, max(0, int((self.hover.x() - R.left()) / slot)))
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(th.alpha(th.text, 0.05))
            p.drawRect(QRectF(R.left() + hk * slot, R.top(), slot, R.height()))
        ng = len(self.groups)
        if ng <= 2:
            bw = min(24.0, max(2.0, (slot - 2) / ng - (1 if ng > 1 else 0)))
            for gi, g in enumerate(self.groups):
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(g.color)
                for k in range(nb):
                    v = self._value(g, k)
                    if v <= 0:
                        continue
                    cx = R.left() + slot * k + slot / 2 + (gi - (ng - 1) / 2) * (bw + 1)
                    top_y = Y(v)
                    h = R.bottom() - top_y
                    path = QPainterPath()
                    rr = min(3.0, bw / 2, h)
                    path.moveTo(cx - bw / 2, R.bottom())
                    path.lineTo(cx - bw / 2, top_y + rr)
                    path.quadTo(cx - bw / 2, top_y, cx - bw / 2 + rr, top_y)
                    path.lineTo(cx + bw / 2 - rr, top_y)
                    path.quadTo(cx + bw / 2, top_y, cx + bw / 2, top_y + rr)
                    path.lineTo(cx + bw / 2, R.bottom())
                    path.closeSubpath()
                    p.drawPath(path)
        else:
            # molti gruppi: poligoni di frequenza, più leggibili delle barre affiancate
            for g in self.groups:
                pts = [QPointF(R.left() + slot * k + slot / 2, Y(self._value(g, k))) for k in range(nb)]
                p.setPen(QPen(g.color, 2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
                p.setBrush(Qt.BrushStyle.NoBrush)
                p.drawPolyline(QPolygonF(pts))
        p.setPen(QPen(th.axis, 1))
        p.drawLine(QPointF(R.left(), R.bottom()), QPointF(R.right(), R.bottom()))
        # etichette asse x sui bordi delle classi
        step = self.edges[1] - self.edges[0]
        every = max(1, math.ceil((fm.horizontalAdvance("00.0") + 14) / slot))
        p.setPen(th.muted)
        for k in range(0, nb + 1, every):
            x = R.left() + slot * k
            lab = fmt_tick(self.edges[k], step)
            w = fm.horizontalAdvance(lab)
            p.drawText(QPointF(min(max(x - w / 2, 0), self.width() - w), R.bottom() + fm.ascent() + 5), lab)
        # indicatori (media, mediana) e legenda
        lx = R.left()
        ly = 6 + fm.ascent()
        if len(self.groups) > 1:
            for g in self.groups:
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(g.color)
                p.drawRoundedRect(QRectF(lx, ly - fm.ascent() / 2 - 4, 10, 8), 3, 3)
                p.setPen(th.text)
                p.drawText(QPointF(lx + 14, ly), g.label)
                lx += 14 + fm.horizontalAdvance(g.label) + 14
        lo, hi = self.edges[0], self.edges[-1]
        for label, v, color in self.markers:
            if not (math.isfinite(v) and lo <= v <= hi):
                continue
            x = R.left() + (v - lo) / (hi - lo) * R.width()
            p.setPen(QPen(color, 1.4))
            p.drawLine(QPointF(x, R.top()), QPointF(x, R.bottom()))
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(color)
            p.drawRoundedRect(QRectF(lx, ly - fm.ascent() / 2 - 1, 12, 2.4), 1, 1)
            p.setPen(th.text)
            txt = f"{label} {self.fmt(v)}"
            p.drawText(QPointF(lx + 16, ly), txt)
            lx += 16 + fm.horizontalAdvance(txt) + 14
        if hk is not None:
            rows = []
            for g in self.groups:
                c = int(g.counts[hk])
                pct = c / g.total * 100 if g.total else 0
                rows.append((g.color, g.label, f"{fmt_count(c)}  ({pct:.1f}%)".replace(".", ",")))
            self.draw_tooltip(p, QPointF(R.left() + slot * (hk + 0.5), self.hover.y()), self._bin_label(hk), rows)
        p.end()


# ================================================================================ barre
class BarChart(PlotBase):
    """Barre per categoria. Con `diverging` le barre partono da zero verso l'alto
    (verde) o verso il basso (rosso)."""
    bar_clicked = pyqtSignal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.labels: list[str] = []
        self.values: list[float | None] = []
        self.color = QColor("#3987e5")
        self.value_fmt = fmt_count
        self.titles: list[str] | None = None
        self.extra: list[str] | None = None
        self.highlight: int | None = None
        self.diverging = False
        self.unit = ""
        self.setMinimumSize(200, 130)

    def set_data(self, labels, values, color: QColor | None = None, value_fmt=None, titles=None,
                 extra=None, highlight=None, diverging=False, unit=""):
        self.labels, self.values = list(labels), list(values)
        if color is not None:
            self.color = color
        if value_fmt is not None:
            self.value_fmt = value_fmt
        self.titles, self.extra, self.highlight = titles, extra, highlight
        self.diverging, self.unit = diverging, unit
        self.update()

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        th = self.theme
        n = len(self.values)
        vals = [v for v in self.values if v is not None]
        if n == 0 or not vals:
            self.draw_empty(p, "Nessun dato")
            p.end()
            return
        f = self.small_font(-1)
        fm = QFontMetricsF(f)
        p.setFont(f)
        if self.diverging:
            m = max(abs(v) for v in vals) or 1
            lo, hi = -m * 1.1, m * 1.1
            steps = [0.5, 1, 2, 5, 10, 20, 50]
        else:
            lo, hi = 0.0, max(vals) * 1.1 or 1
            steps = _COUNT_STEPS[1:]
        yt, _ = nice_ticks(lo, hi, 4, steps)
        ylabels = [fmt_count(v) + self.unit for v in yt]
        left = max(fm.horizontalAdvance(t) for t in ylabels) + 10
        R = QRectF(left, 10, self.width() - left - 8, self.height() - 10 - fm.height() - 12)
        self._R = R

        def Y(v):
            return R.bottom() - (v - lo) / (hi - lo) * R.height()

        for v, lab in zip(yt, ylabels):
            y = Y(v)
            p.setPen(QPen(th.axis if (self.diverging and abs(v) < 1e-9) else th.grid, 1))
            p.drawLine(QPointF(R.left(), y), QPointF(R.right(), y))
            p.setPen(th.muted)
            p.drawText(QRectF(0, y - fm.height() / 2, left - 6, fm.height()),
                       int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter), lab)
        slot = R.width() / n
        bw = min(24.0, max(2.0, slot - 3))
        hk = None
        if self.hover is not None and R.adjusted(0, -10, 0, 20).contains(self.hover):
            hk = min(n - 1, max(0, int((self.hover.x() - R.left()) / slot)))
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(th.alpha(th.text, 0.05))
            p.drawRect(QRectF(R.left() + hk * slot, R.top(), slot, R.height()))
        base = Y(0) if self.diverging else R.bottom()
        for k, v in enumerate(self.values):
            if v is None or v == 0:
                continue
            cx = R.left() + slot * (k + 0.5)
            color = (th.good if v > 0 else th.bad) if self.diverging else self.color
            if self.highlight is not None and k != self.highlight and not self.diverging:
                color = th.alpha(color, 0.55)
            y = Y(v)
            top, bot = (y, base) if y < base else (base, y)
            rr = min(3.0, bw / 2, (bot - top) / 2)
            path = QPainterPath()
            path.addRoundedRect(QRectF(cx - bw / 2, top, bw, max(1.0, bot - top)), rr, rr)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(color)
            p.drawPath(path)
        if not self.diverging:
            p.setPen(QPen(th.axis, 1))
            p.drawLine(QPointF(R.left(), R.bottom()), QPointF(R.right(), R.bottom()))
        every = max(1, math.ceil((max(fm.horizontalAdvance(t) for t in self.labels) + 8) / slot))
        p.setPen(th.muted)
        for k in range(0, n, every):
            lab = self.labels[k]
            w = fm.horizontalAdvance(lab)
            p.drawText(QPointF(R.left() + slot * (k + 0.5) - w / 2, R.bottom() + fm.ascent() + 5), lab)
        if hk is not None:
            v = self.values[hk]
            title = self.titles[hk] if self.titles else self.labels[hk]
            rows = [(None, "valore" if not self.titles else "", "poche solve" if v is None else
                     (("+" if self.diverging and v > 0 else "") + self.value_fmt(v) + self.unit))]
            if self.extra and self.extra[hk]:
                rows.append((None, self.extra[hk], ""))
            self.draw_tooltip(p, QPointF(R.left() + slot * (hk + 0.5), self.hover.y()), title, rows)
        p.end()

    def mouseReleaseEvent(self, e):
        if hasattr(self, "_R") and self.values and self._R.adjusted(0, -10, 0, 20).contains(e.position()):
            slot = self._R.width() / len(self.values)
            self.bar_clicked.emit(min(len(self.values) - 1, max(0, int((e.position().x() - self._R.left()) / slot))))


# ================================================================================ valori nel tempo
@dataclass
class TimeSeries:
    label: str
    color: QColor
    xs: np.ndarray                       # timestamp
    ys: np.ndarray                       # ms
    mode: str = "line"                   # line | step | dots | line+dots
    notes: list | None = None            # testo aggiuntivo per il tooltip
    width: float = 2.0
    gap: float | None = None             # oltre questa pausa (s) la linea si interrompe
    pen_style: Qt.PenStyle = Qt.PenStyle.SolidLine


class TimeLineChart(PlotBase):
    point_clicked = pyqtSignal(int, int)          # serie, indice

    def __init__(self, parent=None):
        super().__init__(parent)
        self.series: list[TimeSeries] = []
        self.x_end: float | None = None           # i gradini arrivano fin qui (es. oggi)
        self.robust = True
        self.setMinimumSize(240, 170)

    def set_series(self, series: list[TimeSeries], x_end: float | None = None, robust: bool = True):
        self.series = [s for s in series if s.xs.size]
        self.x_end = x_end
        self.robust = robust
        self.update()

    def _date_ticks(self, x0: float, x1: float, max_n: int) -> list[tuple[float, str]]:
        d0 = datetime.fromtimestamp(x0)
        d1 = datetime.fromtimestamp(x1)
        days = (x1 - x0) / 86400
        out = []
        if days > 365 * 2.5:
            for y in range(d0.year, d1.year + 2):
                out.append((datetime(y, 1, 1).timestamp(), str(y)))
        elif days > 75:
            months = (d1.year - d0.year) * 12 + d1.month - d0.month + 2
            step = next(s for s in (1, 2, 3, 6, 12) if months / s <= max_n)
            m = d0.year * 12 + d0.month - 1
            m -= m % step
            while True:
                dt = datetime(m // 12, m % 12 + 1, 1)
                if dt.timestamp() > x1:
                    break
                lab = MONTHS_SHORT[dt.month - 1] + (f" {dt.year % 100:02d}" if dt.month == 1 or step >= 3 else "")
                out.append((dt.timestamp(), lab))
                m += step
        else:
            step = next(s for s in (1, 2, 7, 14) if days / s <= max_n)
            d = datetime(d0.year, d0.month, d0.day)
            if step >= 7:
                d -= timedelta(days=d.weekday())
            while d.timestamp() <= x1:
                out.append((d.timestamp(), f"{d.day} {MONTHS_SHORT[d.month - 1]}"))
                d += timedelta(days=step)
        return [(t, lab) for t, lab in out if x0 <= t <= x1]

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        th = self.theme
        if not self.series:
            self.draw_empty(p, "Nessun dato")
            p.end()
            return
        xs = np.concatenate([s.xs for s in self.series])
        ys = np.concatenate([s.ys[np.isfinite(s.ys)] for s in self.series])
        if ys.size == 0:
            self.draw_empty(p, "Nessun dato")
            p.end()
            return
        x0, x1 = float(xs.min()), float(max(xs.max(), self.x_end or xs.max()))
        if x1 - x0 < 86400:
            x0, x1 = x0 - 43200, x1 + 43200
        pad_x = (x1 - x0) * 0.02
        x0, x1 = x0 - pad_x, x1 + pad_x
        lo, hi = float(ys.min()), float(ys.max())
        if self.robust and ys.size >= 12:
            hi = min(hi, float(np.percentile(ys, 97)) * 1.08)
        pad = max((hi - lo) * 0.08, 50.0)
        lo, hi = max(0.0, lo - pad), hi + pad
        f = self.small_font(-1)
        fm = QFontMetricsF(f)
        p.setFont(f)
        yt, ystep = nice_ticks(lo, hi, 6)
        ylabels = [fmt_tick(v, ystep) for v in yt]
        left = max(fm.horizontalAdvance(t) for t in ylabels) + 10
        legend_h = fm.height() + 8 if len(self.series) > 1 else 0
        R = QRectF(left, 10 + legend_h, self.width() - left - 10, self.height() - 10 - legend_h - fm.height() - 12)
        self._R = R

        def X(t):
            return R.left() + (t - x0) / (x1 - x0) * R.width()

        def Y(v):
            return R.bottom() - (min(v, hi) - lo) / (hi - lo) * R.height()

        for v, lab in zip(yt, ylabels):
            y = Y(v)
            p.setPen(QPen(th.grid, 1))
            p.drawLine(QPointF(R.left(), y), QPointF(R.right(), y))
            p.setPen(th.muted)
            p.drawText(QRectF(0, y - fm.height() / 2, left - 6, fm.height()),
                       int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter), lab)
        max_n = max(2, int(R.width() / (fm.horizontalAdvance("mmm 00") + 18)))
        for t, lab in self._date_ticks(x0, x1, max_n):
            x = X(t)
            p.setPen(QPen(th.grid, 1))
            p.drawLine(QPointF(x, R.top()), QPointF(x, R.bottom()))
            p.setPen(th.muted)
            w = fm.horizontalAdvance(lab)
            p.drawText(QPointF(min(max(x - w / 2, 0), self.width() - w), R.bottom() + fm.ascent() + 5), lab)
        p.setPen(QPen(th.axis, 1))
        p.drawLine(QPointF(R.left(), R.bottom()), QPointF(R.right(), R.bottom()))
        p.save()
        p.setClipRect(R.adjusted(-6, -6, 6, 2))
        for s in self.series:
            pts = [QPointF(X(t), Y(v)) for t, v in zip(s.xs.tolist(), s.ys.tolist()) if math.isfinite(v)]
            if not pts:
                continue
            pen = QPen(s.color, s.width, s.pen_style, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin)
            p.setPen(pen)
            p.setBrush(Qt.BrushStyle.NoBrush)
            if s.mode == "step":
                path = QPainterPath(pts[0])
                for a, b in zip(pts, pts[1:]):
                    path.lineTo(b.x(), a.y())
                    path.lineTo(b)
                end_x = X(self.x_end) if self.x_end else pts[-1].x()
                path.lineTo(max(end_x, pts[-1].x()), pts[-1].y())
                p.drawPath(path)
                for pt in pts:
                    self.ring_dot(p, pt, 3.4, s.color, 1.4)
            elif s.mode == "dots":
                for pt in pts:
                    self.ring_dot(p, pt, 3.2, s.color, 1.2)
            else:
                if len(pts) > 1:
                    if s.gap:
                        fx = [t for t, v in zip(s.xs.tolist(), s.ys.tolist()) if math.isfinite(v)]
                        start = 0
                        for j in range(1, len(pts) + 1):
                            if j == len(pts) or fx[j] - fx[j - 1] > s.gap:
                                if j - start > 1:
                                    p.drawPolyline(QPolygonF(pts[start:j]))
                                start = j
                    else:
                        p.drawPolyline(QPolygonF(pts))
                if s.mode == "line+dots" and len(pts) <= R.width() / 6:
                    for pt in pts:
                        self.ring_dot(p, pt, 3.2, s.color, 1.2)
        p.restore()
        if len(self.series) > 1:
            lx = R.left()
            ly = 6 + fm.ascent()
            for s in self.series:
                if s.mode == "dots":
                    self.ring_dot(p, QPointF(lx + 7, ly - fm.ascent() / 2 + 1), 3.4, s.color, 0)
                else:
                    p.setPen(QPen(s.color, 2.4, s.pen_style, Qt.PenCapStyle.RoundCap))
                    p.drawLine(QPointF(lx, ly - fm.ascent() / 2 + 1), QPointF(lx + 14, ly - fm.ascent() / 2 + 1))
                p.setPen(th.text)
                p.drawText(QPointF(lx + 20, ly), s.label)
                lx += 20 + fm.horizontalAdvance(s.label) + 16
        # tooltip: punto più vicino
        if self.hover is not None and R.adjusted(-6, -6, 6, 6).contains(self.hover):
            best = None
            for si, s in enumerate(self.series):
                for k, (t, v) in enumerate(zip(s.xs.tolist(), s.ys.tolist())):
                    if not math.isfinite(v):
                        continue
                    d = (X(t) - self.hover.x()) ** 2 + ((Y(v) - self.hover.y()) * 0.35) ** 2
                    if best is None or d < best[0]:
                        best = (d, si, k)
            if best is not None and best[0] < 60 ** 2:
                _, si, k = best
                s = self.series[si]
                pt = QPointF(X(float(s.xs[k])), Y(float(s.ys[k])))
                p.setPen(QPen(th.alpha(th.text, 0.25), 1))
                p.drawLine(QPointF(pt.x(), R.top()), QPointF(pt.x(), R.bottom()))
                self.ring_dot(p, pt, 5, s.color, 2)
                rows = [(s.color, s.label, self.fmt(float(s.ys[k])))]
                if s.notes and k < len(s.notes) and s.notes[k]:
                    for line in str(s.notes[k]).split("\n"):
                        rows.append((None, line, ""))
                self.draw_tooltip(p, pt, fmt_date(float(s.xs[k])), rows)
                self._hover_point = (si, k)
            else:
                self._hover_point = None
        else:
            self._hover_point = None
        p.end()

    def mouseReleaseEvent(self, e):
        hp = getattr(self, "_hover_point", None)
        if hp is not None:
            self.point_clicked.emit(*hp)


# ================================================================================ calendario attività
class CalendarHeatmap(PlotBase):
    """Una colonna per settimana (lunedì in alto), una cella per giorno."""
    day_clicked = pyqtSignal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.counts: dict[int, int] = {}
        self.details: dict[int, str] = {}
        self.first = date.today() - timedelta(days=364)
        self.last = date.today()
        self.selected: int | None = None
        self.setMinimumSize(300, 120)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.setFixedHeight(190)
        self.max_cell = 28.0

    def set_data(self, counts: dict[int, int], first: date, last: date, details: dict[int, str] | None = None):
        self.counts = counts
        self.first, self.last = first, last
        self.details = details or {}
        self._fit_height()
        self.update()

    def _levels(self) -> list[int]:
        vals = sorted(c for o, c in self.counts.items()
                      if self.first.toordinal() <= o <= self.last.toordinal() and c > 0)
        if not vals:
            return [1, 2, 3]
        q = [vals[min(len(vals) - 1, int(len(vals) * f))] for f in (0.25, 0.5, 0.75)]
        return q

    def _geometry(self):
        f = self.small_font(-1)
        fm = QFontMetricsF(f)
        start = self.first - timedelta(days=self.first.weekday())
        ncols = (self.last - start).days // 7 + 1
        left = fm.horizontalAdvance("mer") + 10
        top = fm.height() + 8
        avail_w = self.width() - left - 6
        cell = max(6.0, min(avail_w / ncols, self.max_cell))
        gap = max(2.0, cell * 0.16)
        return f, fm, start, ncols, left, top, cell, gap

    def _fit_height(self):
        f, fm, start, ncols, left, top, cell, gap = self._geometry()
        h = int(top + 7 * cell + fm.height() + 18)
        if h != self.height():
            self.setFixedHeight(h)

    def resizeEvent(self, e):
        super().resizeEvent(e)
        self._fit_height()

    def _cell_at(self, pos: QPointF):
        f, fm, start, ncols, left, top, cell, gap = self._geometry()
        c = int((pos.x() - left) // cell)
        r = int((pos.y() - top) // cell)
        if 0 <= c < ncols and 0 <= r < 7:
            d = start + timedelta(days=c * 7 + r)
            if self.first <= d <= self.last:
                return d, QRectF(left + c * cell, top + r * cell, cell - gap, cell - gap)
        return None

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        th = self.theme
        f, fm, start, ncols, left, top, cell, gap = self._geometry()
        p.setFont(f)
        lv = self._levels()
        empty = th.alpha(th.text, 0.06)
        ramp = [th.alpha(th.accent, a) for a in (0.30, 0.52, 0.76, 1.0)]
        rad = max(1.5, cell * 0.18)
        last_month = None
        for c in range(ncols):
            for r in range(7):
                d = start + timedelta(days=c * 7 + r)
                if d < self.first or d > self.last:
                    continue
                if r == 0 or d == self.first:
                    if d.month != last_month and d.day <= 7:
                        p.setPen(th.muted)
                        p.drawText(QPointF(left + c * cell, top - 6), MONTHS_SHORT[d.month - 1])
                        last_month = d.month
                n = self.counts.get(d.toordinal(), 0)
                if n <= 0:
                    col = empty
                else:
                    col = ramp[sum(1 for q in lv if n > q)]
                rect = QRectF(left + c * cell, top + r * cell, cell - gap, cell - gap)
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(col)
                p.drawRoundedRect(rect, rad, rad)
                if self.selected == d.toordinal():
                    p.setPen(QPen(th.text, 1.6))
                    p.setBrush(Qt.BrushStyle.NoBrush)
                    p.drawRoundedRect(rect.adjusted(-1, -1, 1, 1), rad, rad)
        p.setPen(th.muted)
        for r, lab in ((0, WEEKDAYS_SHORT[0]), (2, WEEKDAYS_SHORT[2]), (4, WEEKDAYS_SHORT[4])):
            p.drawText(QRectF(0, top + r * cell, left - 6, cell - gap),
                       int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter), lab)
        # legenda
        y = top + 7 * cell + 8
        x = left + ncols * cell - (5 * (cell - gap + 3)) - fm.horizontalAdvance("meno  più") - 12
        p.drawText(QPointF(x, y + fm.ascent()), "meno")
        x += fm.horizontalAdvance("meno") + 6
        for col in [empty] + ramp:
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(col)
            p.drawRoundedRect(QRectF(x, y + 1, cell - gap, cell - gap), rad, rad)
            x += cell - gap + 3
        p.setPen(th.muted)
        p.drawText(QPointF(x + 4, y + fm.ascent()), "più")
        if self.hover is not None:
            hit = self._cell_at(self.hover)
            if hit is not None:
                d, rect = hit
                p.setPen(QPen(th.text, 1.4))
                p.setBrush(Qt.BrushStyle.NoBrush)
                p.drawRoundedRect(rect.adjusted(-1, -1, 1, 1), rad, rad)
                n = self.counts.get(d.toordinal(), 0)
                title = f"{WEEKDAYS[d.weekday()]} {d.day} {MONTHS[d.month - 1]} {d.year}"
                rows = [(None, "solve", fmt_count(n))]
                det = self.details.get(d.toordinal())
                if det:
                    rows += [(None, line.split("\t")[0], line.split("\t")[1] if "\t" in line else "")
                             for line in det.split("\n")]
                self.draw_tooltip(p, rect.center(), title, rows)
        p.end()

    def mouseReleaseEvent(self, e):
        hit = self._cell_at(e.position())
        if hit is not None:
            self.selected = hit[0].toordinal()
            self.update()
            self.day_clicked.emit(self.selected)
