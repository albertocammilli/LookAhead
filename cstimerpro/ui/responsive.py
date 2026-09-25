"""Disposizione adattiva delle colonne laterali della finestra principale.

`plan_side` decide (senza Qt) dove vanno statistiche, lista dei tempi, grafico piccolo,
dettaglio della solve e "Il tuo spazio" in base allo spazio disponibile; `SideTabs` è la
pila a schede che li raccoglie quando non stanno uno sotto l'altro. Il timer ha sempre
la precedenza: sotto `WIDE_MIN` resta una sola colonna laterale."""

from __future__ import annotations

from dataclasses import dataclass

from PyQt6.QtCore import Qt, pyqtSignal
from PyQt6.QtWidgets import QHBoxLayout, QScrollArea, QStackedWidget, QVBoxLayout, QWidget

from .stage import Segmented

WIDE_MIN = 1240          # larghezza utile sotto cui le colonne laterali diventano una sola
COMPACT_BELOW = 760      # altezza utile sotto cui spariscono le didascalie EVENTO e SESSIONE
CENTER_MAX = 1240        # larghezza massima del contenuto della colonna del timer
LEFT_MIN = 260           # colonna sinistra: la larghezza la sceglie l'utente trascinando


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
    "stats", "chart" (0 se nascosto), "times" = minima utile della lista, "detail" = minima
    comoda del dettaglio, "space", "tabbar", "gap")."""
    gap = h["gap"]
    compact = height < COMPACT_BELOW
    head = h["head"] - (h["captions"] if compact else 0)
    body = height - head - gap
    chart = h["chart"]
    chart_gap = h["chart"] + gap if chart else 0
    left_full = h["stats"] + gap + h["times"] + chart_gap
    if width >= WIDE_MIN:
        # a destra il dettaglio in alto e "Il tuo spazio" sempre in fondo; a sinistra resta
        # sempre la lista: se non sta tutto, a destra vanno prima il grafico piccolo (sopra
        # "Il tuo spazio") e poi le statistiche (scheda accanto al dettaglio)
        if body >= left_full:
            left, right = ("stats", "times", "chart"), ("detail", "space")
        elif body >= h["stats"] + gap + h["times"]:
            left, right = ("stats", "times"), ("detail", "chart", "space")
        else:
            left = ("times", "chart")
            right = (("tabs", (("detail", ("detail",)), ("stats", ("stats",)))), "space")
        return SidePlan(3, left, right, compact)
    # una sola colonna laterale: quello che non sta sotto la lista va nelle schede
    rest = h["tabbar"] + max(h["detail"], h["space"]) + gap
    if body >= left_full + rest:
        left = ("stats", "times", "chart", ("tabs", (("detail", ("detail",)), ("space", ("space",)))))
    else:
        left = (("tabs", (("times", ("times",)), ("stats", ("stats", "chart")),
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
                v.addWidget(w, 1 if getattr(w, "side_stretch", False) else 0)
            if stretchy:
                page = inner
            else:
                # pagine di altezza fissa (statistiche, il tuo spazio): scorrono se lo spazio manca
                v.addStretch(1)
                page = QScrollArea()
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
            self.changed.emit(key)

    def has(self, key: str) -> bool:
        return key in self.pages
