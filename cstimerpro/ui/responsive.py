"""Disposizione adattiva delle colonne laterali della finestra principale.

`plan_side` decide (senza Qt) dove vanno statistiche, lista dei tempi, grafico piccolo,
dettaglio della solve e "Il tuo spazio" in base allo spazio disponibile; `SideTabs` è la
pila a schede che li raccoglie quando non stanno uno sotto l'altro. Il timer ha sempre
la precedenza: sotto `WIDE_MIN` resta una sola colonna laterale."""

from __future__ import annotations

from dataclasses import dataclass

from PyQt6.QtCore import QEvent, QSize, Qt, pyqtSignal
from PyQt6.QtWidgets import QHBoxLayout, QScrollArea, QSizePolicy, QStackedWidget, QVBoxLayout, QWidget

from . import motion
from .stage import Segmented

WIDE_MIN = 1240          # larghezza utile sotto cui le colonne laterali diventano una sola
COMPACT_BELOW = 760      # altezza utile sotto cui spariscono le didascalie EVENTO e SESSIONE
CENTER_MAX = 1240        # larghezza massima del contenuto della colonna del timer
LEFT_MIN = 260           # colonna sinistra: la larghezza la sceglie l'utente trascinando
TAB_MIN = 200            # altezza minima perché una scheda sotto il dettaglio serva a qualcosa


@dataclass(frozen=True)
class SidePlan:
    """`left` e `right`: blocchi dall'alto in basso; un blocco è un nome ("stats",
    "times", "chart", "detail", "space") oppure ("tabs", ((scheda, blocchi), ...))."""
    columns: int
    left: tuple
    right: tuple
    compact: bool

    def tabs(self) -> tuple:
        for item in self.left + self.right:
            if isinstance(item, tuple):
                return item[1]
        return ()


def plan_side(width: int, height: int, h: dict) -> SidePlan:
    """Disposizione per uno spazio utile `width` x `height`. `h`: altezze dei blocchi
    ("head" = marchio e controlli, "captions" = didascalie risparmiate in compatto,
    "stats", "chart" (0 se nascosto), "times" = minima utile della lista, "detail" = altezza
    intera del dettaglio (misurata, senza le righe che dipendono dalla singola solve),
    "space", "tabbar", "gap").
    Regole: a sinistra stanno sempre i controlli e la lista dei tempi con il grafico piccolo
    sotto; il dettaglio non si taglia mai (se non ci sta intero va in una scheda); le
    statistiche stanno sopra la lista se c'è posto, altrimenti passano a destra; "Il tuo
    spazio" resta in fondo a destra se ci sta, altrimenti diventa una scheda."""
    gap = h["gap"]
    compact = height < COMPACT_BELOW
    head = h["head"] - (h["captions"] if compact else 0)
    body = height - head - gap
    chart = h["chart"]
    times_chart = h["times"] + (chart + gap if chart else 0)
    if width >= WIDE_MIN:
        stats_left = body >= h["stats"] + gap + times_chart
        left = ("stats", "times", "chart") if stats_left else ("times", "chart")
        rest = ("space",) if stats_left else ("stats", "space")
        rest_h = sum(h[b] for b in rest) + gap * (len(rest) - 1)
        below = height - h["detail"] - gap            # spazio sotto il dettaglio intero
        if below >= rest_h:
            right = ("detail",) + rest
        elif below - h["tabbar"] >= TAB_MIN:
            right = ("detail", ("tabs", tuple((b, (b,)) for b in rest)))
        else:
            right = (("tabs", (("detail", ("detail",)),) + tuple((b, (b,)) for b in rest)),)
        return SidePlan(3, left, right, compact)
    # una sola colonna laterale: quello che non sta sotto la lista va nelle schede
    tabs_rest = h["tabbar"] + max(h["detail"], h["space"]) + gap
    if body >= h["stats"] + gap + times_chart + tabs_rest:
        left = ("stats", "times", "chart", ("tabs", (("detail", ("detail",)), ("space", ("space",)))))
    else:
        # il grafico sotto la lista se la scheda li tiene entrambi, altrimenti con le statistiche
        fits = body - h["tabbar"] - gap >= times_chart
        left = (("tabs", (("times", ("times", "chart") if fits else ("times",)),
                          ("stats", ("stats",) if fits else ("stats", "chart")),
                          ("detail", ("detail",)), ("space", ("space",)))),)
    return SidePlan(2, left, (), compact)


def side_widths(columns: int, width: int, left: int, right_ratio: float) -> tuple[int, int]:
    """Larghezze delle colonne laterali: la sinistra quella scelta dall'utente (come sempre),
    la destra proporzionale alla finestra, entro limiti che lasciano spazio al timer."""
    left = max(LEFT_MIN, int(left))
    if columns == 2:
        return left, 0
    return left, int(min(490, max(290, width * right_ratio)))


def hidden_on_purpose(w: QWidget) -> bool:
    """Nascosto con hide()/setVisible(False): un widget mai mostrato risulta "isHidden" ma
    comparirà con il genitore."""
    return w.isHidden() and w.testAttribute(Qt.WidgetAttribute.WA_WState_ExplicitShowHide)


class ContentScroll(QScrollArea):
    """Area a scorrimento alta quanto il suo contenuto: QScrollArea limita il sizeHint a
    24 righe di testo, e il dettaglio messo sopra alle schede verrebbe tagliato."""

    def sizeHint(self):
        w = self.widget()
        if w is None:
            return super().sizeHint()
        f = 2 * self.frameWidth()
        return w.sizeHint() + QSize(f, f)

    def eventFilter(self, obj, e):
        # il contenuto ha cambiato altezza: lo deve sapere anche il layout che contiene l'area
        if obj is self.widget() and e.type() == QEvent.Type.LayoutRequest:
            self.updateGeometry()
        return super().eventFilter(obj, e)


class FillScroll(QScrollArea):
    """Pagina a scorrimento delle schede: chiede poco, così lo spazio che avanza nella
    colonna va alle schede senza togliere altezza al dettaglio sopra di loro."""

    def sizeHint(self):
        return QSize(160, 120)


class CenterColumn(QWidget):
    """Colonna del timer: sui monitor larghi il contenuto (scramble, tempo, medie) resta
    entro `CENTER_MAX`, centrato, invece di allargarsi su tutto lo spazio. Il limite è la
    larghezza massima di un contenitore interno (dei margini alzerebbero il minimo della
    finestra, che poi non si stringerebbe più)."""

    def __init__(self, parent=None):
        super().__init__(parent)
        outer = QHBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(0)
        self.inner = QWidget()
        self.inner.setMaximumWidth(CENTER_MAX)
        self.lay = QVBoxLayout(self.inner)
        self.lay.setContentsMargins(0, 4, 0, 4)
        self.lay.setSpacing(6)
        # lo spazio in più va al contenuto finché non arriva al massimo, poi ai due lati
        outer.addStretch(1)
        outer.addWidget(self.inner, 1000)
        outer.addStretch(1)


class SideTabs(QWidget):
    """Schede della colonna laterale: pillola in alto e una pagina per scheda. Le pagine
    contengono i blocchi (widget) che la finestra vi sposta; una scheda sparisce quando
    tutti i suoi blocchi sono nascosti (gara, Algorithm trainer)."""
    changed = pyqtSignal(str)

    def __init__(self, labels: dict[str, str], parent=None):
        super().__init__(parent)
        self.labels = dict(labels)                   # scheda -> testo
        self.lay = QVBoxLayout(self)
        self.lay.setContentsMargins(0, 0, 0, 0)
        self.lay.setSpacing(8)
        self.bar: Segmented | None = None
        self.stack = QStackedWidget()
        self.lay.addWidget(self.stack, 1)
        self.pages: dict[str, tuple[QWidget, list]] = {}
        self.current = ""

    def set_label(self, key: str, text: str):
        if self.labels.get(key) != text:
            self.labels[key] = text
            if self.bar is not None and key in self.bar.buttons:
                self.bar.buttons[key].setText(text)

    def set_pages(self, pages: list[tuple[str, list]]):
        """Pagine nuove: [(scheda, [widget])]. I widget arrivano già staccati dalle pagine
        vecchie (la finestra li parcheggia prima), che qui si buttano. Con schede diverse
        da prima si riparte dalla prima (la lista dei tempi, quando c'è)."""
        if pages and [k for k, _w in pages] != list(self.pages):
            self.current = ""
        for page, _widgets in self.pages.values():
            page.hide()
            self.stack.removeWidget(page)
            page.deleteLater()
        self.pages = {}
        if self.bar is not None:
            self.bar.hide()
            self.lay.removeWidget(self.bar)
            self.bar.deleteLater()
            self.bar = None
        if not pages:
            return
        # solo testo: le icone da sole non dicono che cosa c'è nella scheda
        self.bar = Segmented([(k, self.labels[k], None) for k, _w in pages])
        self.bar.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        # margini laterali stretti: quattro schede stanno anche nella colonna sinistra più stretta
        self.bar.setStyleSheet('QToolButton[seg="true"] { padding-left: 2px; padding-right: 2px; }')
        self.bar.changed.connect(self.select)
        self.lay.insertWidget(0, self.bar)
        for key, widgets in pages:
            stretchy = any(getattr(w, "side_stretch", False) for w in widgets)
            inner = QWidget()
            v = QVBoxLayout(inner)
            v.setContentsMargins(0, 0, 0, 0)
            v.setSpacing(12)
            for w in widgets:
                if stretchy:
                    v.addWidget(w, 1 if getattr(w, "side_stretch", False) else 0)
                else:
                    # i riquadri riempiono la pagina fino in fondo, come i pannelli della
                    # colonna sinistra; quelli ad altezza fissa (grafico piccolo) no
                    fixed = w.sizePolicy().verticalPolicy() == QSizePolicy.Policy.Fixed
                    v.addWidget(w, 0 if fixed else 1)
            if stretchy:
                page = inner
            else:
                # pagine che scorrono se lo spazio manca (statistiche, il tuo spazio)
                page = FillScroll()
                page.setFrameShape(QScrollArea.Shape.NoFrame)
                page.setWidgetResizable(True)
                page.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
                page.setWidget(inner)
            self.stack.addWidget(page)
            self.pages[key] = (page, widgets)
        self.sync()

    def visible_keys(self) -> list[str]:
        return [k for k, (_p, widgets) in self.pages.items() if any(not hidden_on_purpose(w) for w in widgets)]

    def sync(self):
        """Schede e pillola secondo i blocchi visibili; resta aperta la scheda scelta."""
        keys = self.visible_keys()
        if self.bar is not None:
            for k, b in self.bar.buttons.items():
                b.setVisible(k in keys)
            self.bar.setVisible(len(keys) > 1)
        self.setVisible(bool(keys))
        if not keys:
            return
        self.select(self.current if self.current in keys else keys[0], quiet=True)

    def select(self, key: str, quiet: bool = False):
        if key not in self.pages:
            return
        changed = key != self.current
        self.current = key
        self.stack.setCurrentWidget(self.pages[key][0])
        if self.bar is not None:
            self.bar.set_value(key)
        if changed and not quiet:
            motion.switch_page(self.pages[key][0], dy=10)
            self.changed.emit(key)

    def has(self, key: str) -> bool:
        return key in self.pages
