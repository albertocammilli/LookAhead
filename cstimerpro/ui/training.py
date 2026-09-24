"""Allenamento dei casi: disegno dei casi visti dall'alto, finestra per sceglierli,
tabella dei tempi per caso e coda dei casi in arrivo.

Gli scramble si applicano con il giallo sopra e il verde davanti: per disegni e anteprima
le facce del modello (URFDLB) prendono i colori di D, L, F, U, R, B del cubo."""

from __future__ import annotations

import math
import random

import numpy as np
from PyQt6.QtCore import QRectF, QSize, Qt
from PyQt6.QtGui import QColor, QIcon, QPainter, QPixmap
from PyQt6.QtWidgets import (QCheckBox, QDialog, QDialogButtonBox, QGridLayout, QHBoxLayout, QLabel, QPushButton,
                             QScrollArea, QToolButton, QVBoxLayout, QWidget)

from ..cases import CASES, SET_NAMES, case_cube, case_means, groups_of, next_case, values_by_case
from ..timefmt import format_value
from .stage import Segmented
from .widgets import CompactTable, panel

GRAY = QColor("#5b6070")
TILE = 84                                    # lato del disegno di un caso nella finestra


def training_face_colors(settings) -> list[str]:
    """Colori delle facce del modello con il giallo sopra e il verde davanti."""
    return [settings.puzzle_color(f"cube_{f}") for f in "DLFURB"]


# facelet (ordine di Kociemba) dello strato sopra e dei lati, come si vedono dall'alto con il
# davanti in basso: dietro (da destra a sinistra), destra (dal davanti), davanti, sinistra
_TOP3 = [[0, 1, 2], [3, 4, 5], [6, 7, 8]]
_SIDES3 = {"B": [47, 46, 45], "R": [9, 10, 11], "F": [18, 19, 20], "L": [36, 37, 38]}
_TOP2 = [[0, 2], [6, 8]]
_SIDES2 = {"B": [47, 45], "R": [9, 11], "F": [18, 20], "L": [36, 38]}


def draw_case(p: QPainter, rect: QRectF, case_id: str, colors: list[QColor], body: QColor):
    """Il caso visto dall'alto: adesivi sopra e strisce dei lati. OLL: solo giallo e grigio."""
    case = CASES[case_id]
    f = case_cube(case_id).to_facelets()
    n = 2 if case.set == "cll" else 3
    top, sides = (_TOP2, _SIDES2) if n == 2 else (_TOP3, _SIDES3)

    def color(idx):
        if case.set == "oll":
            return colors[0] if f[idx] == 0 else GRAY
        return colors[f[idx]]

    side = min(rect.width(), rect.height())
    unit = side / (n + 0.9)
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
    for k in range(n):
        cells = {
            "B": QRectF(ox + k * unit + gap, oy - off, unit - 2 * gap, strip),
            "F": QRectF(ox + k * unit + gap, oy + n * unit + gap * 2, unit - 2 * gap, strip),
            "L": QRectF(ox - off, oy + k * unit + gap, strip, unit - 2 * gap),
            "R": QRectF(ox + n * unit + gap * 2, oy + (n - 1 - k) * unit + gap, strip, unit - 2 * gap),
        }
        order = {"B": sides["B"][k], "F": sides["F"][k], "L": sides["L"][k], "R": sides["R"][k]}
        for s, r in cells.items():
            p.setBrush(color(order[s]))
            p.drawRoundedRect(r, gap, gap)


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


class CaseTable(CompactTable):
    """Tempi di ogni caso della sessione di allenamento, dal più lento (le ultime 5 nel
    suggerimento)."""

    def __init__(self, parent=None):
        super().__init__(["solve", "media", "migliore"], narrow={0: 46}, max_rows=10, parent=parent)

    def update_cases(self, session, millis: bool, sep: str):
        def f(v):
            return format_value(v, millis, sep)

        rows = []
        for case, vals in values_by_case([s.case for s in session.solves], session.stats.vals).items():
            arr = np.array(vals)
            ok = arr[np.isfinite(arr)]
            last = arr[-5:]
            last = last[np.isfinite(last)]
            rows.append((float(ok.mean()) if ok.size else math.inf, case, len(vals),
                         float(ok.min()) if ok.size else math.inf, float(last.mean()) if last.size else math.inf))
        rows.sort(key=lambda r: -r[0])
        # nomi brevi ("Sune B", "OLL 27"): quello completo è nel suggerimento
        self.set_rows([CASES[case].name.split(" · ")[0] for _, case, _, _, _ in rows],
                      [[str(n), f(mean), f(best)] for mean, _, n, best, _ in rows],
                      [f"{CASES[case].name}: media delle ultime 5 {f(last)}" for _, case, _, _, last in rows])


class CasePickerDialog(QDialog):
    """Scelta dei casi da allenare: gruppi con una casella ciascuno e i disegni dei casi.
    Sotto ogni caso il numero di solve e la media nella sessione di allenamento."""

    def __init__(self, parent, event, set_: str, selected: list[str], stats_by_set: dict, colors: list[str],
                 body: str):
        super().__init__(parent)
        self.setWindowTitle("Allenamento casi")
        self.resize(900, 720)
        self._colors = [QColor(c) for c in colors]
        self._body = QColor(body)
        self._stats_by_set = stats_by_set            # gruppo di casi -> {caso: (media, solve)}
        self._selected_by_set = {s: [] for s in event.training}
        self._selected_by_set[set_] = list(selected)
        self._fmt = parent.format_time
        root = QVBoxLayout(self)
        root.setContentsMargins(18, 16, 18, 16)
        root.setSpacing(10)
        head = QHBoxLayout()
        title = QLabel(f"Casi da allenare · {event.name}")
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
        hint = QLabel("Tieni il giallo sopra e il verde davanti quando applichi lo scramble: il caso compare "
                      "sopra. Il nome del caso si vede solo a timer fermo.")
        hint.setProperty("hint", True)
        hint.setWordWrap(True)
        root.addWidget(hint)
        self.scroll = QScrollArea()
        self.scroll.setWidgetResizable(True)
        self.scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        root.addWidget(self.scroll, 1)
        bottom = QHBoxLayout()
        for label, fn in (("Tutti", lambda: self._set_all(True)), ("Nessuno", lambda: self._set_all(False))):
            b = QPushButton(label)
            b.clicked.connect(fn)
            bottom.addWidget(b)
        self.count = QLabel()
        self.count.setProperty("hint", True)
        bottom.addWidget(self.count)
        bottom.addStretch(1)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        bb.button(QDialogButtonBox.StandardButton.Ok).setText("Allena questi casi")
        bb.button(QDialogButtonBox.StandardButton.Cancel).setText("Annulla")
        bb.accepted.connect(self._accept)
        bb.rejected.connect(self.reject)
        self.ok_button = bb.button(QDialogButtonBox.StandardButton.Ok)
        bottom.addWidget(bb)
        root.addLayout(bottom)
        self.set_ = set_
        self.sets.set_value(set_)
        self._build_set()

    def _show_set(self, set_: str):
        self._selected_by_set[self.set_] = self.selection()
        self.set_ = set_
        self._build_set()

    def _build_set(self):
        content = QWidget()
        lay = QVBoxLayout(content)
        lay.setContentsMargins(0, 0, 8, 0)
        lay.setSpacing(12)
        self._tiles: dict[str, QToolButton] = {}
        self._group_checks: list[tuple[QCheckBox, list[str]]] = []
        selected = set(self._selected_by_set.get(self.set_, []))
        stats = self._stats_by_set.get(self.set_, {})
        for group, cases in groups_of(self.set_):
            box = panel()
            bl = QVBoxLayout(box)
            bl.setContentsMargins(12, 8, 12, 10)
            check = QCheckBox(f"{group}  ({len(cases)})")
            f = check.font()
            f.setBold(True)
            check.setFont(f)
            check.setTristate(True)
            bl.addWidget(check)
            grid = QGridLayout()
            grid.setSpacing(6)
            for i, case in enumerate(cases):
                tile = QToolButton()
                tile.setCheckable(True)
                tile.setChecked(case.id in selected)
                tile.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextUnderIcon)
                tile.setIcon(QIcon(case_pixmap(case.id, TILE, self._colors, self._body)))
                tile.setIconSize(QSize(TILE, TILE))
                mean, n = stats.get(case.id, (math.nan, 0))
                tile.setText(case.name + (f"\n{n} · {self._fmt(mean)}" if n else "\n "))
                tile.setToolTip(f"{case.name}\nAlgoritmo: {case.alg}")
                tile.setFixedWidth(TILE + 58)
                tile.setFocusPolicy(Qt.FocusPolicy.NoFocus)
                tile.toggled.connect(self._changed)
                grid.addWidget(tile, i // 5, i % 5)
                self._tiles[case.id] = tile
            grid.setColumnStretch(5, 1)
            bl.addLayout(grid)
            ids = [c.id for c in cases]
            check.clicked.connect(lambda _=False, ids=ids, check=check: self._group_clicked(check, ids))
            self._group_checks.append((check, ids))
            lay.addWidget(box)
        lay.addStretch(1)
        self.scroll.setWidget(content)
        self._changed()

    def _group_clicked(self, check: QCheckBox, ids: list[str]):
        on = not all(self._tiles[i].isChecked() for i in ids)
        for i in ids:
            self._tiles[i].setChecked(on)

    def _set_all(self, on: bool):
        for tile in self._tiles.values():
            tile.setChecked(on)

    def _changed(self, *_):
        for check, ids in self._group_checks:
            n = sum(self._tiles[i].isChecked() for i in ids)
            check.blockSignals(True)
            check.setCheckState(Qt.CheckState.Checked if n == len(ids) else
                                Qt.CheckState.Unchecked if n == 0 else Qt.CheckState.PartiallyChecked)
            check.blockSignals(False)
        n = len(self.selection())
        self.count.setText(f"{n} {'caso scelto' if n == 1 else 'casi scelti'}")
        self.ok_button.setEnabled(n > 0)

    def selection(self) -> list[str]:
        return [cid for cid, tile in self._tiles.items() if tile.isChecked()]

    def _accept(self):
        if self.selection():
            self.accept()
