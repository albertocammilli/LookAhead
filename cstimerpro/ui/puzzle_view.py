"""Anteprima del puzzle scramblato: net 2D o vista 3D ruotabile col mouse."""

from __future__ import annotations

import math

import numpy as np
from PyQt6.QtCore import QPointF, Qt, QTimer, QElapsedTimer, pyqtSignal
from PyQt6.QtGui import QColor, QPainter, QPen, QPolygonF, QRadialGradient
from PyQt6.QtWidgets import QSizePolicy, QWidget

from ..puzzles.geometry import GeoPuzzle, get_puzzle

# vista iniziale: si vedono U, F e R come nella reg. 12h (Skewb) / net classico
DEFAULT_VIEW = {
    "cube2": (-35.0, 28.0),
    "cube3": (-35.0, 28.0),
    "skewb": (-40.0, 30.0),
    "pyraminx": (-28.0, 24.0),
}


DRAG_DEG_PER_PX = 0.6


def rot_x(deg: float) -> np.ndarray:
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return np.array([[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]])


def rot_y(deg: float) -> np.ndarray:
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return np.array([[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]])


def view_matrix(yaw: float, pitch: float) -> np.ndarray:
    """Orientamento dato da rotazione orizzontale e inclinazione (vista iniziale)."""
    return rot_x(pitch) @ rot_y(yaw)


def orthonormal(m: np.ndarray) -> np.ndarray:
    """Riporta la matrice a una rotazione pura: sommando tante piccole rotazioni
    gli arrotondamenti deformerebbero il puzzle."""
    u, _, vt = np.linalg.svd(m)
    return u @ vt


def _shrink(pts: list[tuple[float, float]], k: float) -> list[tuple[float, float]]:
    cx = sum(p[0] for p in pts) / len(pts)
    cy = sum(p[1] for p in pts) / len(pts)
    return [(x + (cx - x) * k, y + (cy - y) * k) for x, y in pts]


class PuzzleView(QWidget):
    mode_changed = pyqtSignal(str)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.puzzle: GeoPuzzle | None = None
        self.kind = ""
        self.state: np.ndarray | None = None
        self.face_colors: list[QColor] = []
        self.body = QColor("#111111")
        self.shadow = QColor(0, 0, 0, 110)
        self.mode = "3d"
        # orientamento come matrice di rotazione: il trascinamento non ha limiti
        # (nessun blocco a ±90°, niente assi che si incastrano)
        self.rotation = view_matrix(*DEFAULT_VIEW["cube3"])
        self._drag = None
        self.spin_enabled = True
        self.spin_speed = 6
        self.spin_paused = False
        self._elapsed = QElapsedTimer()
        self._elapsed.start()
        self._spin_timer = QTimer(self, interval=33, timeout=self._spin)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.setMinimumSize(120, 90)
        self.setMouseTracking(False)

    def configure_spin(self, enabled, speed):
        self.spin_enabled = bool(enabled)
        self.spin_speed = max(1, min(30, float(speed)))
        self._sync_spin()

    def pause_spin(self, paused: bool):
        """Ferma la rotazione automatica (es. mentre si tiene premuta la barra)."""
        if paused != self.spin_paused:
            self.spin_paused = paused
            self._sync_spin()

    def _sync_spin(self):
        self._elapsed.restart()
        if self.spin_enabled and not self.spin_paused and self.isVisible() and self.mode == '3d':
            self._spin_timer.start()
        else:
            self._spin_timer.stop()

    def _spin(self):
        elapsed = min(100, self._elapsed.restart()) / 1000
        if self._drag is None:
            # attorno all'asse U-D del puzzle: la faccia sopra resta in vista
            self.rotation = orthonormal(self.rotation @ rot_y(elapsed * self.spin_speed))
            self.update()

    def reset_view(self):
        self.rotation = view_matrix(*DEFAULT_VIEW.get(self.kind, (-35.0, 28.0)))
        self.update()

    def showEvent(self, event):
        super().showEvent(event)
        self._sync_spin()

    def hideEvent(self, event):
        self._spin_timer.stop()
        super().hideEvent(event)

    # -- dati --------------------------------------------------------------------------
    def set_puzzle(self, kind: str):
        if kind != self.kind:
            self.kind = kind
            self.puzzle = get_puzzle(kind)
            self.rotation = view_matrix(*DEFAULT_VIEW.get(kind, (-35.0, 28.0)))
            self.state = self.puzzle.solved_state()
            self._update_tooltip()
            self.update()

    def set_scramble(self, scramble: str | None):
        if self.puzzle is None:
            return
        st = self.puzzle.solved_state()
        if scramble:
            try:
                st = self.puzzle.apply(st, scramble)
            except KeyError:
                pass
        self.state = st
        self.update()

    def set_colors(self, colors: list[str], body: str):
        self.face_colors = [QColor(c) for c in colors]
        self.body = QColor(body)
        self.update()

    def set_mode(self, mode: str):
        if mode != self.mode:
            self.mode = mode
            self._sync_spin()
            self._update_tooltip()
            self.update()
            self.mode_changed.emit(mode)

    def _update_tooltip(self):
        self.setToolTip("Trascina per ruotare in qualsiasi direzione - doppio clic per tornare alla vista iniziale"
                        if self.mode == "3d" else "")

    # -- mouse (vista 3D) -------------------------------------------------------------------
    def mousePressEvent(self, e):
        if self.mode == "3d" and e.button() == Qt.MouseButton.LeftButton:
            self._drag = e.position()
            self.setCursor(Qt.CursorShape.ClosedHandCursor)

    def mouseMoveEvent(self, e):
        if self._drag is not None:
            d = e.position() - self._drag
            self._drag = e.position()
            self.drag_by(d.x(), d.y())

    def drag_by(self, dx: float, dy: float):
        """Trackball: il puzzle segue il mouse attorno agli assi dello schermo,
        qualunque sia l'orientamento, senza limiti (anche oltre la verticale)."""
        step = rot_x(dy * DRAG_DEG_PER_PX) @ rot_y(dx * DRAG_DEG_PER_PX)
        self.rotation = orthonormal(step @ self.rotation)
        self.update()

    def mouseReleaseEvent(self, e):
        self._drag = None
        self.unsetCursor()

    def mouseDoubleClickEvent(self, e):
        if self.mode == "3d":
            self.reset_view()

    # -- disegno ------------------------------------------------------------------------------
    def paintEvent(self, _):
        if self.puzzle is None or self.state is None or not self.face_colors:
            return
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        if self.mode == "3d":
            self._paint_3d(p)
        else:
            self._paint_2d(p)
        p.end()

    def _sticker_color(self, i: int) -> QColor:
        f = int(self.state[i])
        return self.face_colors[f] if f < len(self.face_colors) else QColor("#888")

    def _paint_2d(self, p: QPainter):
        pz = self.puzzle
        xs = [x for poly in pz.face_polys2 for x, _ in poly]
        ys = [y for poly in pz.face_polys2 for _, y in poly]
        minx, maxx, miny, maxy = min(xs), max(xs), min(ys), max(ys)
        w, h = self.width(), self.height()
        margin = 4
        gap_units = 0.12 if pz.kind.startswith("cube") or pz.kind == "skewb" else 0.1
        spread = gap_units   # spazio tra le facce del net
        # posizione di ogni faccia allargata dallo spazio tra le facce
        face_off = []
        for poly in pz.face_polys2:
            cx = sum(x for x, _ in poly) / len(poly)
            cy = sum(y for _, y in poly) / len(poly)
            face_off.append((cx, cy))
        if pz.kind == "pyraminx":
            scale_extra = 0.0
        else:
            scale_extra = spread
        unit_w = (maxx - minx) + scale_extra * 4
        unit_h = (maxy - miny) + scale_extra * 3
        scale = min((w - 2 * margin) / unit_w, (h - 2 * margin) / unit_h)
        ox = (w - unit_w * scale) / 2 - minx * scale
        oy = (h - unit_h * scale) / 2 - miny * scale

        def face_shift(fi):
            if pz.kind == "pyraminx":
                return 0.0, 0.0
            poly = pz.face_polys2[fi]
            # indice di colonna/riga della faccia nel net a croce
            n = (maxx - minx) / 4
            col = round((min(x for x, _ in poly) - minx) / n)
            row = round((min(y for _, y in poly) - miny) / n)
            return col * spread, row * spread

        # corpo delle facce
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(self.body)
        for fi, poly in enumerate(pz.face_polys2):
            sx, sy = face_shift(fi)
            if pz.kind == "pyraminx":
                pts = _shrink(poly, -0.04)
            else:
                pts = poly
            p.drawPolygon(QPolygonF([QPointF(ox + (x + sx) * scale, oy + (y + sy) * scale) for x, y in pts]))
        k = 0.13 if pz.kind != "pyraminx" else 0.16
        for i, st in enumerate(pz.stickers):
            sx, sy = face_shift(st.face)
            pts = _shrink(st.poly2, k)
            p.setBrush(self._sticker_color(i))
            p.drawPolygon(QPolygonF([QPointF(ox + (x + sx) * scale, oy + (y + sy) * scale) for x, y in pts]))

    def _paint_3d(self, p: QPainter):
        pz = self.puzzle
        R = self.rotation
        pts3 = [poly @ R.T for poly in pz.face_polys3]
        radius = max(float(np.linalg.norm(v, axis=1).max()) for v in pz.face_polys3)
        w, h = self.width(), self.height()
        cam = radius * 4.2
        scale = min(w, h) / (2.3 * radius)
        # ombra morbida sotto il puzzle
        sh_c = QPointF(w / 2, h / 2 + radius * scale * 0.98)
        g = QRadialGradient(sh_c, radius * scale * 0.95)
        c0 = QColor(self.shadow)
        c1 = QColor(self.shadow)
        c1.setAlpha(0)
        g.setColorAt(0.0, c0)
        g.setColorAt(1.0, c1)
        p.save()
        p.translate(sh_c)
        p.scale(1.0, 0.22)
        p.translate(-sh_c)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(g)
        p.drawEllipse(sh_c, radius * scale * 0.95, radius * scale * 0.95)
        p.restore()

        def proj(v):
            f = cam / (cam - v[2])
            return QPointF(w / 2 + v[0] * f * scale, h / 2 - v[1] * f * scale)

        normals = []
        for poly in pts3:
            n = np.cross(poly[1] - poly[0], poly[2] - poly[0])
            n /= np.linalg.norm(n)
            c = poly.mean(axis=0)
            if np.dot(n, c) < 0:
                n = -n
            normals.append(n)
        order = sorted(range(len(pts3)), key=lambda i: pts3[i].mean(axis=0)[2])
        visible = set()
        for fi in order:
            c = pts3[fi].mean(axis=0)
            view = np.array([0.0, 0.0, cam]) - c
            if np.dot(normals[fi], view) <= 0:
                continue
            visible.add(fi)
            p.setPen(QPen(self.body, 2.0))
            p.setBrush(self.body)
            p.drawPolygon(QPolygonF([proj(v) for v in pts3[fi]]))
        p.setPen(Qt.PenStyle.NoPen)
        k = 0.11 if pz.kind != "pyraminx" else 0.15
        for i, st in enumerate(pz.stickers):
            if st.face not in visible:
                continue
            poly = st.poly3 @ R.T
            c = poly.mean(axis=0)
            poly = poly + (c - poly) * k
            shade = 0.72 + 0.28 * max(0.0, float(normals[st.face][2]))
            col = self._sticker_color(i)
            col = QColor.fromRgbF(min(1.0, col.redF() * shade), min(1.0, col.greenF() * shade),
                                  min(1.0, col.blueF() * shade))
            p.setBrush(col)
            p.drawPolygon(QPolygonF([proj(v) for v in poly]))
