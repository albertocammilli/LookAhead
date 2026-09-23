"""Anteprima del puzzle scramblato: net 2D o vista 3D ruotabile col mouse."""

from __future__ import annotations

import math
import time

import numpy as np
from PyQt6.QtCore import QElapsedTimer, QPointF, Qt, QTimer
from PyQt6.QtGui import QColor, QPainter, QPen, QPolygonF, QRadialGradient
from PyQt6.QtWidgets import QSizePolicy, QWidget

from ..puzzles.geometry import GeoPuzzle, get_puzzle
from .widgets import polygon_xy

# vista iniziale: si vedono U, F e R come nella reg. 12h (Skewb) / net classico
DEFAULT_VIEW = {
    "cube2": (-35.0, 28.0),
    "cube3": (-35.0, 28.0),
    "skewb": (-40.0, 30.0),
    "pyraminx": (-28.0, 24.0),
}


DRAG_DEG_PER_PX = 0.6
TURN_FRAME_MS = 15          # passo dell'animazione delle frecce (~60 fotogrammi al secondo)


def ease_out_sine(t: float) -> float:
    """Parte veloce e rallenta dolcemente fino a fermarsi (0 -> 0, 1 -> 1)."""
    return math.sin(max(0.0, min(1.0, t)) * math.pi / 2)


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


def rot_axis(axis: np.ndarray, deg: float) -> np.ndarray:
    """Rotazione di `deg` gradi attorno a un asse qualsiasi (formula di Rodrigues)."""
    a = math.radians(deg)
    x, y, z = axis
    k = np.array([[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]])
    return np.eye(3) + math.sin(a) * k + (1 - math.cos(a)) * (k @ k)


def axis_angle(m: np.ndarray) -> tuple[np.ndarray, float]:
    """Asse (unitario) e angolo in gradi di una rotazione."""
    angle = math.acos(max(-1.0, min(1.0, (float(np.trace(m)) - 1) / 2)))
    if angle < 1e-9:
        return np.array([0.0, 1.0, 0.0]), 0.0
    if math.pi - angle < 1e-6:
        # mezzo giro: l'asse è la colonna più lunga di (m + I) / 2
        cols = (m + np.eye(3)) / 2
        axis = cols[:, int(np.argmax(np.linalg.norm(cols, axis=0)))]
    else:
        axis = np.array([m[2, 1] - m[1, 2], m[0, 2] - m[2, 0], m[1, 0] - m[0, 1]])
    return axis / np.linalg.norm(axis), math.degrees(angle)


# freccia -> dove si trova, sullo schermo, la faccia che deve venire davanti: con → arriva
# la faccia di destra (il puzzle gira verso sinistra), con ↑ quella di sopra
TURN_SIDE = {"right": (1.0, 0.0, 0.0), "left": (-1.0, 0.0, 0.0), "up": (0.0, 1.0, 0.0), "down": (0.0, -1.0, 0.0)}


def face_frames(puzzle) -> list[tuple[np.ndarray, list[np.ndarray]]]:
    """Per ogni faccia: normale verso l'esterno e le direzioni "in su" che la tengono dritta
    (verso il centro di ogni lato e il contrario: lati orizzontali per i quadrati,
    triangolo con la punta in su o in giù per il Pyraminx)."""
    frames = []
    for poly in puzzle.face_polys3:
        pts = np.asarray(poly, dtype=np.float64)
        center = pts.mean(axis=0)
        n = np.cross(pts[1] - pts[0], pts[2] - pts[0])
        n /= np.linalg.norm(n)
        if np.dot(n, center) < 0:
            n = -n
        ups = []
        for i in range(len(pts)):
            mid = (pts[i] + pts[(i + 1) % len(pts)]) / 2 - center
            for u in (mid, -mid):
                u = u - np.dot(u, n) * n
                ups.append(u / np.linalg.norm(u))
        frames.append((n, ups))
    return frames


def facing_target(frames, rotation: np.ndarray, direction: str) -> np.ndarray | None:
    """Orientamento con la faccia successiva nella direzione della freccia perfettamente
    davanti (normale verso lo spettatore) e dritta; None se non c'è una faccia da quella parte."""
    side = np.array(TURN_SIDE[direction])
    best = None
    for n, ups in frames:
        ns = rotation @ n
        if ns[2] > 0.9999:                     # è già davanti: si passa alla successiva
            continue
        along = float(ns @ side)
        if along <= 0.05:
            continue
        # la faccia più spostata da quella parte, preferendo quelle già visibili
        score = along + 0.5 * float(ns[2])
        if best is None or score > best[0]:
            best = (score, n, ups)
    if best is None:
        return None
    _, n, ups = best
    # tra le posizioni "dritte" quella più vicina all'orientamento attuale (giro più corto)
    targets = [np.array([np.cross(u, n), u, n]) for u in ups]
    return max(targets, key=lambda t: float(np.trace(t @ rotation.T)))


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
        # frecce direzionali: una faccia alla volta, animata; la rotazione automatica
        # resta ferma per `turn_pause_s` secondi dopo l'ultimo giro
        self.turn_ms = 350
        self.turn_pause_s = 3.0
        self._turn = None                      # (partenza, asse, gradi, arrivo)
        self._frames = []                      # normali e direzioni "in su" delle facce
        # adesivi raggruppati per numero di vertici: una sola moltiplicazione per gruppo
        self._groups: list[tuple[np.ndarray, np.ndarray, np.ndarray]] = []   # (indici, vertici, facce)
        self._radius = 1.0
        self._turn_clock = QElapsedTimer()
        self._turn_timer = QTimer(self, interval=TURN_FRAME_MS, timeout=self._turn_step)
        self._hold_until = 0.0                 # time.monotonic() fino a cui non ruota da solo
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.setMinimumSize(120, 90)
        self.setMouseTracking(False)

    def configure_spin(self, enabled, speed):
        self.spin_enabled = bool(enabled)
        self.spin_speed = max(1, min(30, float(speed)))
        self._sync_spin()

    def configure_turns(self, duration_ms, pause_s):
        self.turn_ms = max(0, int(duration_ms))
        self.turn_pause_s = max(0.0, float(pause_s))

    def pause_spin(self, paused: bool):
        """Ferma la rotazione automatica (es. mentre si tiene premuta la barra)."""
        if paused:
            self._finish_turn()                # niente animazioni mentre si prepara la solve
        if paused != self.spin_paused:
            self.spin_paused = paused
            self._sync_spin()

    def _sync_spin(self):
        self._elapsed.restart()
        if self.spin_enabled and not self.spin_paused and self.isVisible() and self.mode == "3d":
            self._spin_timer.start()
        else:
            self._spin_timer.stop()

    def _spin(self):
        elapsed = min(100, self._elapsed.restart()) / 1000
        if self._turn is not None or time.monotonic() < self._hold_until:
            return
        if self._drag is None:
            # attorno all'asse U-D del puzzle: la faccia sopra resta in vista
            self.rotation = orthonormal(self.rotation @ rot_y(elapsed * self.spin_speed))
            self.update()

    # -- frecce direzionali ---------------------------------------------------------------
    def turn(self, direction: str) -> bool:
        """Porta davanti, perfettamente frontale e dritta, la faccia successiva nella direzione
        della freccia ("left", "right", "up", "down"), con un'animazione sine out. L'angolo
        dipende da come è girato il puzzle: il giro è il più corto possibile."""
        if self.mode != "3d" or self.puzzle is None or direction not in TURN_SIDE:
            return False
        self._finish_turn()                    # un giro ancora in corso arriva subito in fondo
        target = facing_target(self._frames, self.rotation, direction)
        if target is None:
            return False
        self._animate_to(target)
        self._hold_until = time.monotonic() + self.turn_ms / 1000 + self.turn_pause_s
        return True

    def _animate_to(self, target: np.ndarray):
        """Giro più corto fino a `target`, con l'animazione sine out (subito se la durata è 0)."""
        axis, deg = axis_angle(target @ self.rotation.T)
        self._turn = (self.rotation.copy(), axis, deg, target)
        if self.turn_ms <= 0 or deg < 1e-6:
            self._finish_turn()
        else:
            self._turn_clock.start()
            self._turn_timer.start()

    def _turned(self, fraction: float) -> np.ndarray:
        start, axis, deg, _target = self._turn
        return rot_axis(axis, deg * ease_out_sine(fraction)) @ start

    def _turn_step(self):
        if self._turn is None:
            self._turn_timer.stop()
            return
        t = self._turn_clock.elapsed() / max(1, self.turn_ms)
        if t >= 1.0:
            self._finish_turn()
            return
        self.rotation = self._turned(t)
        self.update()

    def _finish_turn(self):
        if self._turn is None:
            return
        self.rotation = self._turn[3].copy()   # esatta: nessun errore di arrotondamento
        self._turn = None
        self._turn_timer.stop()
        self._elapsed.restart()
        self.update()

    def reset_view(self, animate: bool = False):
        """Vista iniziale (bianco sopra, verde davanti, di tre quarti); con `animate` ci arriva
        con lo stesso giro morbido delle frecce e poi riprende a ruotare da sola."""
        self._finish_turn()
        self._hold_until = 0.0
        target = view_matrix(*DEFAULT_VIEW.get(self.kind, (-35.0, 28.0)))
        if animate and self.mode == "3d" and self.puzzle is not None:
            self._animate_to(target)
            return
        self.rotation = target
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
            self._frames = face_frames(self.puzzle)
            self._radius = max(float(np.linalg.norm(v, axis=1).max()) for v in self.puzzle.face_polys3)
            by_size: dict[int, list[int]] = {}
            for i, st in enumerate(self.puzzle.stickers):
                by_size.setdefault(len(st.poly3), []).append(i)
            self._groups = [(np.array(idx), np.stack([self.puzzle.stickers[i].poly3 for i in idx]),
                             np.array([self.puzzle.stickers[i].face for i in idx])) for idx in by_size.values()]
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

    def _update_tooltip(self):
        self.setToolTip("Trascina per ruotare in qualsiasi direzione (o usa le frecce ← → ↑ ↓) - doppio clic "
                        "per tornare alla vista iniziale" if self.mode == "3d" else "")

    # -- mouse (vista 3D) -------------------------------------------------------------------
    def mousePressEvent(self, e):
        if self.mode == "3d" and e.button() == Qt.MouseButton.LeftButton:
            self._finish_turn()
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
        # spazio tra le facce del net a croce (il Pyraminx è un triangolo unico)
        spread = 0.0 if pz.kind == "pyraminx" else 0.12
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
        radius = self._radius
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
        shades = [0.72 + 0.28 * max(0.0, float(n[2])) for n in normals]
        colors: dict[tuple[int, int], QColor] = {}      # (colore, faccia) -> colore ombreggiato
        for idx, polys, faces in self._groups:
            # tutti gli adesivi del gruppo insieme: rotazione, rimpicciolimento e prospettiva
            rot = polys @ R.T
            rot = rot + (rot.mean(axis=1, keepdims=True) - rot) * k
            f = cam / (cam - rot[..., 2])
            xs = w / 2 + rot[..., 0] * f * scale
            ys = h / 2 - rot[..., 1] * f * scale
            for j, (i, face) in enumerate(zip(idx.tolist(), faces.tolist())):
                if face not in visible:
                    continue
                key = (int(self.state[i]), face)
                col = colors.get(key)
                if col is None:
                    base, shade = self._sticker_color(i), shades[face]
                    col = QColor.fromRgbF(min(1.0, base.redF() * shade), min(1.0, base.greenF() * shade),
                                          min(1.0, base.blueF() * shade))
                    colors[key] = col
                p.setBrush(col)
                p.drawPolygon(polygon_xy(xs[j], ys[j]))
