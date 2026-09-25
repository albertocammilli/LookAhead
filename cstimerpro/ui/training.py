"""Algorithm trainer: disegno dei casi, finestra per sceglierli, tabella dei tempi per caso e
coda dei casi in arrivo.

I disegni mostrano il caso come si risolve, con il giallo sopra e il verde davanti: le facce
del modello (URFDLB) prendono i colori di D, L, F, U, R, B del cubo. Lo scramble si applica
così oppure con il bianco sopra (impostazione "training_top")."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math
import random

from PyQt6.QtCore import QPointF, QRectF, QSize, Qt
from PyQt6.QtGui import QColor, QIcon, QPainter, QPen, QPixmap, QPolygonF
from PyQt6.QtWidgets import (QAbstractItemView, QCheckBox, QDialog, QDialogButtonBox, QGridLayout,
                             QHBoxLayout, QHeaderView, QLabel, QPushButton, QScrollArea, QToolButton,
                             QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget)

from ..cases import (CASES, SET_NAMES, TWO_BY_TWO, case_cube, case_means, cases_of, groups_of, next_case,
                     subgroups_of, values_by_case)
from ..scramblers.cube3 import CORNER_FACELET, EDGE_FACELET
from ..timefmt import format_value, format_pct
from .stage import Segmented
from .widgets import panel

GRAY = QColor("#5b6070")
TILE = 84                                    # lato del disegno di un caso nella finestra
COLUMNS = 6                                  # casi per riga nella finestra
BIG_SET = 60                                 # oltre, i gruppi partono chiusi (disegni all'apertura)
HOLD_HINTS = {
    "white": tr('Applica lo scramble con il bianco sopra e il verde davanti, come gli scramble WCA: il caso compare sotto e con z2 lo porti sopra, come nei disegni.'),
    "yellow": tr('Applica lo scramble con il giallo sopra e il verde davanti: il caso compare sopra, come nei disegni.'),
}


def training_face_colors(settings) -> list[str]:
    """Colori delle facce del modello con il giallo sopra e il verde davanti."""
    from ..orientation import face_order
    return [settings.puzzle_color(f"cube_{f}")
            for f in face_order(settings["training_top"], settings["training_front"])]


# facelet (ordine di Kociemba) dello strato sopra e dei lati, come si vedono dall'alto con il
# davanti in basso: dietro (da destra a sinistra), destra (dal davanti), davanti, sinistra;
# nell'EG anche la riga dello strato sotto
_TOP3 = [[0, 1, 2], [3, 4, 5], [6, 7, 8]]
_SIDES3 = {"B": [47, 46, 45], "R": [9, 10, 11], "F": [18, 19, 20], "L": [36, 37, 38]}
_TOP2 = [[0, 2], [6, 8]]
_SIDES2 = {"B": [47, 45], "R": [9, 11], "F": [18, 20], "L": [36, 38]}
_SIDES2_DOWN = {"B": [53, 51], "R": [15, 17], "F": [24, 26], "L": [42, 44]}
_EDGE_FACELETS = {f for pair in EDGE_FACELET for f in pair}


def _pieces(cc) -> dict[int, tuple[bool, int]]:
    """Per ogni facelet di angoli e spigoli: (è un angolo, pezzo che c'è)."""
    out = {}
    for i, facelets in enumerate(CORNER_FACELET):
        for f in facelets:
            out[f] = (True, cc.cp[i])
    for i, facelets in enumerate(EDGE_FACELET):
        for f in facelets:
            out[f] = (False, cc.ep[i])
    return out


def _colorizer(set_: str, cc, colors: list[QColor]):
    """Colore di ogni facelet nel disegno: si vede solo quello che conta per il set."""
    f = cc.to_facelets()
    if set_ == "oll":
        return lambda i: colors[0] if f[i] == 0 else GRAY
    if set_ == "coll":                   # spigoli orientati: conta solo il giallo sopra
        return lambda i: GRAY if i in _EDGE_FACELETS and f[i] != 0 else colors[f[i]]
    if set_ == "zbls":                   # coppia e F2L a colori, orientamento degli spigoli sopra
        pieces = _pieces(cc)

        def zbls(i):
            corner, piece = pieces.get(i, (False, 99))
            if piece >= 4:
                return colors[f[i]]
            if corner:
                return GRAY
            return colors[0] if f[i] == 0 else GRAY
        return zbls
    return lambda i: colors[f[i]]


def draw_case(p: QPainter, rect: QRectF, case_id: str, colors: list[QColor], body: QColor):
    """Il caso visto dall'alto: adesivi sopra e strisce dei lati (EG: anche lo strato sotto;
    ZBLS: vista di tre facce con lo slot davanti a destra)."""
    case = CASES[case_id]
    color = _colorizer(case.set, case_cube(case_id), colors)
    if case.set == "zbls":
        _draw_slot_view(p, rect, color, body)
        return
    n = 2 if case.set in TWO_BY_TWO else 3
    top = _TOP2 if n == 2 else _TOP3
    rings = [_SIDES2, _SIDES2_DOWN] if case.set == "eg" else [_SIDES2 if n == 2 else _SIDES3]
    side = min(rect.width(), rect.height())
    unit = side / (n + 0.9 + 0.8 * (len(rings) - 1))
    strip = unit * 0.32
    ox = rect.x() + (rect.width() - unit * n) / 2
    oy = rect.y() + (rect.height() - unit * n) / 2
    gap = unit * 0.07
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(body)
    p.drawRoundedRect(QRectF(ox - gap, oy - gap, unit * n + 2 * gap, unit * n + 2 * gap), gap * 2, gap * 2)
    for r in range(n):
        for c in range(n):
            p.setBrush(color(top[r][c]))
            p.drawRoundedRect(QRectF(ox + c * unit + gap, oy + r * unit + gap, unit - 2 * gap, unit - 2 * gap),
                              gap * 1.5, gap * 1.5)
    off = strip + gap * 2
    for sides in rings:
        for k in range(n):
            cells = {
                "B": QRectF(ox + k * unit + gap, oy - off, unit - 2 * gap, strip),
                "F": QRectF(ox + k * unit + gap, oy + n * unit + off - strip, unit - 2 * gap, strip),
                "L": QRectF(ox - off, oy + k * unit + gap, strip, unit - 2 * gap),
                "R": QRectF(ox + n * unit + off - strip, oy + (n - 1 - k) * unit + gap, strip, unit - 2 * gap),
            }
            for s, r in cells.items():
                p.setBrush(color(sides[s][k]))
                p.drawRoundedRect(r, gap, gap)
        off += strip + gap


def _draw_slot_view(p: QPainter, rect: QRectF, color, body: QColor):
    """Facce U, F e R in prospettiva obliqua: lo slot FR si vede sullo spigolo davanti a destra."""
    side = min(rect.width(), rect.height())
    u = side / 5.0
    ox = rect.x() + (rect.width() - 4.5 * u) / 2
    oy = rect.y() + (rect.height() - 4.5 * u) / 2 + 1.5 * u      # angolo in alto a sinistra di F
    back = (0.5 * u, -0.5 * u)

    def pt(x, d, y):                          # x verso destra, d verso il fondo, y verso il basso
        return QPointF(ox + x * u + d * back[0], oy + d * back[1] + y * u)

    quads = []                                # (facelet, angoli)
    for r in range(3):
        for c in range(3):
            quads.append((r * 3 + c, [pt(c, 3 - r, 0), pt(c + 1, 3 - r, 0), pt(c + 1, 2 - r, 0), pt(c, 2 - r, 0)]))
            quads.append((18 + r * 3 + c, [pt(c, 0, r), pt(c + 1, 0, r), pt(c + 1, 0, r + 1), pt(c, 0, r + 1)]))
            quads.append((9 + r * 3 + c, [pt(3, c, r), pt(3, c + 1, r), pt(3, c + 1, r + 1), pt(3, c, r + 1)]))
    p.setPen(QPen(body, u * 0.12))
    p.setBrush(body)
    for outline in ([pt(0, 0, 0), pt(3, 0, 0), pt(3, 3, 0), pt(0, 3, 0)],
                    [pt(0, 0, 0), pt(3, 0, 0), pt(3, 0, 3), pt(0, 0, 3)],
                    [pt(3, 0, 0), pt(3, 3, 0), pt(3, 3, 3), pt(3, 0, 3)]):
        p.drawPolygon(QPolygonF(outline))
    p.setPen(Qt.PenStyle.NoPen)
    for facelet, corners in quads:
        cx = sum(q.x() for q in corners) / 4
        cy = sum(q.y() for q in corners) / 4
        p.setBrush(color(facelet))
        p.drawPolygon(QPolygonF([QPointF(q.x() + (cx - q.x()) * 0.14, q.y() + (cy - q.y()) * 0.14) for q in corners]))


def case_pixmap(case_id: str, size: int, colors: list[QColor], body: QColor) -> QPixmap:
    pm = QPixmap(size * 2, size * 2)
    pm.setDevicePixelRatio(2.0)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    draw_case(p, QRectF(0, 0, size, size), case_id, colors, body)
    p.end()
    return pm


def session_case_means(session) -> dict[str, tuple[float, int]]:
    """`cases.case_means` delle solve di una sessione di allenamento."""
    return case_means([s.case for s in session.solves], session.stats.vals)


class CaseQueue:
    """Caso corrente di ogni sessione di allenamento e prossimi casi (per chiederne gli
    scramble in anticipo), con il modo di estrazione delle impostazioni."""

    def __init__(self):
        self.rng = random.Random()
        self.current: dict[str, str] = {}
        self._decks: dict[str, list[str]] = {}

    def case_for(self, session, mode: str) -> str | None:
        cases = [c for c in session.training.get("cases", []) if c in CASES]
        if not cases:
            return None
        if self.current.get(session.id) not in cases:
            self.advance(session, mode)
        return self.current[session.id]

    def advance(self, session, mode: str):
        cases = [c for c in session.training.get("cases", []) if c in CASES]
        if not cases:
            self.current.pop(session.id, None)
            return
        means = {c: m for c, (m, _n) in session_case_means(session).items()}
        deck = self._decks.setdefault(session.id, [])
        self.current[session.id] = next_case(cases, mode, self.rng, deck, means)

    def upcoming(self, session, mode: str) -> list[str]:
        """I prossimi casi già decisi (solo con "tutti prima di ripetere")."""
        return list(reversed(self._decks.get(session.id, [])[-2:])) if mode == "deck" else []

    def reset(self, session_id: str):
        self._decks.pop(session_id, None)
        self.current.pop(session_id, None)


class CaseTable(QWidget):
    """Riepilogo e tabella espandibile di tutti i casi del set nella sessione."""

    def __init__(self, parent=None):
        super().__init__(parent)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.summary = QLabel()
        self.summary.setWordWrap(True)
        self.summary.setTextFormat(Qt.TextFormat.PlainText)
        lay.addWidget(self.summary)
        self.toggle = QToolButton()
        self.toggle.setCheckable(True)
        self.toggle.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        self.toggle.setArrowType(Qt.ArrowType.RightArrow)
        self.toggle.setText(tr('Medie di tutti i casi'))
        lay.addWidget(self.toggle)
        self.table = QTreeWidget()
        self.table.setHeaderLabels([tr('Caso'), tr('Media'), "Δ %", "Solve", "DNF"])
        self.table.setRootIsDecorated(False)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setAlternatingRowColors(True)
        self.table.setMinimumHeight(300)
        self.table.setToolTip(tr('Medie della sessione; DNF esclusi e +2 compresi. Ogni caso ha lo stesso peso nel riferimento del set. Δ negativo = più veloce; positivo = più lento.'))
        self.table.header().setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
        self.table.header().setResizeContentsPrecision(80)      # larghezze misurate su 80 righe, non su 493
        self.table.header().setStretchLastSection(False)
        self.table.hide()
        self.toggle.toggled.connect(self._expand)
        lay.addWidget(self.table)
        self.baseline = math.nan
        self._rows: list[list[str]] = []           # righe da mostrare quando la tabella si apre
        self._rows_shown = True

    def _expand(self, expanded):
        self.table.setVisible(expanded)
        self.toggle.setArrowType(Qt.ArrowType.DownArrow if expanded else Qt.ArrowType.RightArrow)
        if expanded and not self._rows_shown:
            self._show_rows()

    def _show_rows(self):
        """Tutte le righe in un colpo solo (ZBLL: 493 casi) e solo con la tabella aperta."""
        items = []
        for texts, tip in self._rows:
            row = QTreeWidgetItem(texts)
            row.setToolTip(0, tip)
            for col in range(1, 5):
                row.setTextAlignment(col, Qt.AlignmentFlag.AlignRight)
            items.append(row)
        self.table.setUpdatesEnabled(False)
        self.table.clear()
        self.table.addTopLevelItems(items)
        self.table.setUpdatesEnabled(True)
        self._rows_shown = True

    def update_cases(self, session, millis: bool, sep: str):
        per = values_by_case([s.case for s in session.solves], session.stats.vals)
        cases = cases_of(session.training.get("set", ""))
        means = {}
        for case in cases:
            valid = [v for v in per.get(case.id, []) if math.isfinite(v)]
            if valid:
                means[case.id] = sum(valid) / len(valid)
        self.baseline = sum(means.values()) / len(means) if means else math.nan
        def delta(mean):
            return format_pct(100 * (mean / self.baseline - 1), sign=True) if self.baseline > 0 else "—"
        def fmt(value):
            return format_value(value, millis, sep)
        text = tr('Media del set: {0} · {1}/{2} casi misurati', f'{fmt(self.baseline)}', f'{len(means)}', f'{len(cases)}')
        if len(means) > 1:
            fast, slow = min(means, key=means.get), max(means, key=means.get)
            text += tr('\nPiù veloce: {0} · {1} ({2})', f'{CASES[fast].name}', f'{fmt(means[fast])}', f'{delta(means[fast])}')
            text += tr('\nPiù lento: {0} · {1} ({2})', f'{CASES[slow].name}', f'{fmt(means[slow])}', f'{delta(means[slow])}')
        self.summary.setText(text)
        # come si calcola il riferimento: spiegazione nel suggerimento, non nel riquadro
        self.summary.setToolTip(tr('Ogni caso pesa allo stesso modo; DNF esclusi.'))
        self._rows = []
        for case in cases:
            vals = per.get(case.id, [])
            mean = means.get(case.id, math.nan)
            self._rows.append(([case.label, fmt(mean), delta(mean) if math.isfinite(mean) else "—",
                                str(len(vals)), str(sum(not math.isfinite(v) for v in vals))], case.name))
        self._rows_shown = False
        if self.toggle.isChecked():
            self._show_rows()


class CasePickerDialog(QDialog):
    """Scelta dei casi da allenare: gruppi e sottogruppi con una casella ciascuno e i disegni
    dei casi. Sotto ogni caso il numero di solve e la media nella sessione di allenamento. Nei
    set grandi i gruppi partono chiusi e i disegni si fanno quando si aprono."""

    def __init__(self, parent, event, set_: str, selected: list[str], stats_by_set: dict, colors: list[str],
                 body: str):
        super().__init__(parent)
        self.setWindowTitle(tr('Algorithm trainer · Scegli i casi'))
        self.resize(1040, 760)
        self._colors = [QColor(c) for c in colors]
        self._body = QColor(body)
        self._stats_by_set = stats_by_set            # gruppo di casi -> {caso: (media, solve)}
        self._selected = {s: set() for s in event.training}      # la scelta sta qui, non nei pulsanti
        self._selected[set_] = set(selected)
        self._fmt = parent.format_time
        root = QVBoxLayout(self)
        root.setContentsMargins(18, 16, 18, 16)
        root.setSpacing(10)
        head = QHBoxLayout()
        title = QLabel(tr('Casi da allenare · {0}', f'{event.name}'))
        f = title.font()
        f.setPointSizeF(f.pointSizeF() + 4)
        f.setBold(True)
        title.setFont(f)
        head.addWidget(title)
        head.addStretch(1)
        self.sets = Segmented([(s, SET_NAMES[s], None) for s in event.training], compact=True)
        self.sets.setVisible(len(event.training) > 1)
        self.sets.changed.connect(self._show_set)
        head.addWidget(self.sets)
        root.addLayout(head)
        hint = QLabel(tr('La faccia risolta o F2L è sotto. Imposta i colori sopra e davanti nelle impostazioni. Il nome del caso si vede solo a timer fermo.'))
        hint.setProperty("hint", True)
        hint.setWordWrap(True)
        root.addWidget(hint)
        self.scroll = QScrollArea()
        self.scroll.setWidgetResizable(True)
        self.scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        root.addWidget(self.scroll, 1)
        bottom = QHBoxLayout()
        for label, fn in ((tr('Tutti'), lambda: self._set_all(True)), (tr('Nessuno'), lambda: self._set_all(False))):
            b = QPushButton(label)
            b.clicked.connect(fn)
            bottom.addWidget(b)
        self.count = QLabel()
        self.count.setProperty("hint", True)
        bottom.addWidget(self.count)
        bottom.addStretch(1)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        bb.button(QDialogButtonBox.StandardButton.Ok).setText(tr('Allena questi casi'))
        bb.button(QDialogButtonBox.StandardButton.Cancel).setText(tr('Annulla'))
        bb.accepted.connect(self._accept)
        bb.rejected.connect(self.reject)
        self.ok_button = bb.button(QDialogButtonBox.StandardButton.Ok)
        bottom.addWidget(bb)
        root.addLayout(bottom)
        self.set_ = set_
        self.sets.set_value(set_)
        self._build_set()

    def _show_set(self, set_: str):
        self.set_ = set_
        self._build_set()

    @property
    def _sel(self) -> set[str]:
        return self._selected.setdefault(self.set_, set())

    def _build_set(self):
        content = QWidget()
        lay = QVBoxLayout(content)
        lay.setContentsMargins(0, 0, 8, 0)
        lay.setSpacing(12)
        self._tiles: dict[str, QToolButton] = {}
        self._checks: list[tuple[QCheckBox, str, list[str]]] = []      # (casella, nome, casi)
        groups = groups_of(self.set_)
        closed = sum(len(cases) for _, cases in groups) > BIG_SET
        for group, cases in groups:
            box = panel()
            bl = QVBoxLayout(box)
            bl.setContentsMargins(12, 8, 12, 10)
            head = QHBoxLayout()
            head.setSpacing(4)
            inner = QWidget()
            inner_lay = QVBoxLayout(inner)
            inner_lay.setContentsMargins(0, 4, 0, 0)
            inner_lay.setSpacing(8)
            if closed:
                arrow = QToolButton()
                arrow.setAutoRaise(True)
                arrow.setCheckable(True)
                arrow.setArrowType(Qt.ArrowType.RightArrow)
                arrow.setToolTip(tr('Mostra i casi'))
                arrow.toggled.connect(lambda on, a=arrow, w=inner, g=group, c=cases: self._open_group(on, a, w, g, c))
                head.addWidget(arrow)
                inner.hide()
            else:
                self._fill(inner_lay, cases)
            head.addWidget(self._check(group, cases, bold=True))
            head.addStretch(1)
            bl.addLayout(head)
            bl.addWidget(inner)
            lay.addWidget(box)
        lay.addStretch(1)
        self.scroll.setWidget(content)
        self._refresh()

    def _check(self, name: str, cases, bold: bool = False) -> QCheckBox:
        check = QCheckBox()
        check.setTristate(True)
        if bold:
            f = check.font()
            f.setBold(True)
            check.setFont(f)
        ids = [c.id for c in cases]
        check.clicked.connect(lambda _=False, ids=ids: self._toggle(ids))
        self._checks.append((check, name, ids))
        return check

    def _open_group(self, on: bool, arrow: QToolButton, inner: QWidget, group: str, cases):
        arrow.setArrowType(Qt.ArrowType.DownArrow if on else Qt.ArrowType.RightArrow)
        if on and inner.layout().count() == 0:
            self._fill(inner.layout(), cases)
            self._refresh()
        inner.setVisible(on)

    def _fill(self, lay: QVBoxLayout, cases):
        """Disegni dei casi di un gruppo, divisi nei sottogruppi (con la loro casella)."""
        stats = self._stats_by_set.get(self.set_, {})
        subs = subgroups_of(cases)
        for sub, sub_cases in subs:
            if sub and len(subs) > 1:
                lay.addWidget(self._check(sub, sub_cases))
            grid = QGridLayout()
            grid.setSpacing(6)
            for i, case in enumerate(sub_cases):
                tile = QToolButton()
                tile.setCheckable(True)
                tile.setChecked(case.id in self._sel)
                tile.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextUnderIcon)
                tile.setIcon(QIcon(case_pixmap(case.id, TILE, self._colors, self._body)))
                tile.setIconSize(QSize(TILE, TILE))
                mean, n = stats.get(case.id, (math.nan, 0))
                tile.setText(case.name + (f"\n{n} · {self._fmt(mean)}" if n else "\n "))
                tile.setToolTip(tr('{0}\nAlgoritmo: {1}', f'{case.name}', f'{case.alg}'))
                tile.setFixedWidth(TILE + 58)
                tile.setFocusPolicy(Qt.FocusPolicy.NoFocus)
                tile.toggled.connect(lambda on, cid=case.id: self._tile_toggled(cid, on))
                grid.addWidget(tile, i // COLUMNS, i % COLUMNS)
                self._tiles[case.id] = tile
            grid.setColumnStretch(COLUMNS, 1)
            lay.addLayout(grid)

    def _tile_toggled(self, case_id: str, on: bool):
        (self._sel.add if on else self._sel.discard)(case_id)
        self._refresh()

    def _toggle(self, ids: list[str]):
        on = not all(i in self._sel for i in ids)
        self._apply(ids, on)

    def _set_all(self, on: bool):
        self._apply([c.id for c in cases_of(self.set_)], on)

    def _apply(self, ids: list[str], on: bool):
        for i in ids:
            (self._sel.add if on else self._sel.discard)(i)
            tile = self._tiles.get(i)
            if tile is not None:
                tile.blockSignals(True)
                tile.setChecked(on)
                tile.blockSignals(False)
        self._refresh()

    def _refresh(self):
        for check, name, ids in self._checks:
            n = sum(i in self._sel for i in ids)
            check.blockSignals(True)
            check.setCheckState(Qt.CheckState.Checked if n == len(ids) else
                                Qt.CheckState.Unchecked if n == 0 else Qt.CheckState.PartiallyChecked)
            check.setText(f"{name}  ({n}/{len(ids)})" if 0 < n < len(ids) else f"{name}  ({len(ids)})")
            check.blockSignals(False)
        n = len(self._sel)
        self.count.setText(f"{n} {(tr('caso scelto') if n == 1 else tr('casi scelti'))}")
        self.ok_button.setEnabled(n > 0)

    def selection(self) -> list[str]:
        return [c.id for c in cases_of(self.set_) if c.id in self._sel]

    def _accept(self):
        if self.selection():
            self.accept()
