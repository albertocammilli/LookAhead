"""Disegno dei puzzle che non sono modelli ad adesivi: Square-1 (3D e 2D) e Clock (2D), e le
geometrie in comune con l'anteprima (poligoni tagliati da un piano, calotte dei giri).

Azimut in gradi: 0 = davanti (+z), 90 = destra (+x); y verso l'alto."""

from __future__ import annotations

import math

import numpy as np
from PyQt6.QtCore import QPointF, QRectF, Qt
from PyQt6.QtGui import QColor, QPainter, QPen, QPolygonF

from ..puzzles import square1 as SQ
from ..puzzles.clock import ClockState

SQ1_LAYER = 0.28              # metà spessore dello strato centrale (il cubo va da -1 a 1)
SQ1_FACE_INDEX = {f: i for i, f in enumerate("URFDLB")}   # colori nell'ordine URFDLB


# ============================================================================ piani e poligoni
def clip_polygon(poly: np.ndarray, normal: np.ndarray, offset: float, keep_above: bool) -> np.ndarray | None:
    """Parte del poligono convesso con dot(x, normal) >= offset (o <= se not keep_above)."""
    d = poly @ normal - offset
    if not keep_above:
        d = -d
    out = []
    n = len(poly)
    for i in range(n):
        a, b = poly[i], poly[(i + 1) % n]
        da, db = d[i], d[(i + 1) % n]
        if da >= 0:
            out.append(a)
        if (da >= 0) != (db >= 0):
            out.append(a + da / (da - db) * (b - a))
    return np.array(out) if len(out) >= 3 else None


def section(polys: list[np.ndarray], normal: np.ndarray, offset: float) -> np.ndarray | None:
    """Sezione di un solido convesso (le sue facce) con un piano: poligono ordinato."""
    pts = []
    for poly in polys:
        d = poly @ normal - offset
        n = len(poly)
        for i in range(n):
            if (d[i] >= 0) != (d[(i + 1) % n] >= 0):
                pts.append(poly[i] + d[i] / (d[i] - d[(i + 1) % n]) * (poly[(i + 1) % n] - poly[i]))
    if len(pts) < 3:
        return None
    pts = np.array(pts)
    c = pts.mean(axis=0)
    ref = pts[0] - c
    ref /= np.linalg.norm(ref) or 1.0
    other = np.cross(normal, ref)
    ang = np.arctan2((pts - c) @ other, (pts - c) @ ref)
    return pts[np.argsort(ang)]


def rot_y_deg(deg: float) -> np.ndarray:
    """Rotazione attorno all'asse verticale che porta l'azimut φ in φ + deg."""
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return np.array([[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]])


def rot_axis_rad(axis: np.ndarray, ang: float) -> np.ndarray:
    x, y, z = axis / np.linalg.norm(axis)
    k = np.array([[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]])
    return np.eye(3) + math.sin(ang) * k + (1 - math.cos(ang)) * (k @ k)


# ============================================================================ Square-1
def _dir(az: float) -> np.ndarray:
    a = math.radians(az)
    return np.array([math.sin(a), math.cos(a)])


def _square_point(az: float) -> np.ndarray:
    d = _dir(az)
    return d / max(abs(d[0]), abs(d[1]))


# pezzi nella posizione di riferimento: spigolo centrato su 0°, angolo su 45° (davanti-destra)
_EDGE_SHAPE = np.array([[0.0, 0.0], _square_point(-15), _square_point(15)])
_CORNER_SHAPE = np.array([[0.0, 0.0], _square_point(15), [1.0, 1.0], _square_point(75)])


def _piece_outline(corner: bool, center: float) -> np.ndarray:
    """Contorno (x, z) del pezzo centrato sull'azimut `center`."""
    shape, ref = (_CORNER_SHAPE, 45.0) if corner else (_EDGE_SHAPE, 0.0)
    a = math.radians(center - ref)
    c, s = math.cos(a), math.sin(a)
    return shape @ np.array([[c, -s], [s, c]])


def _prism(outline: np.ndarray, y0: float, y1: float, top_color, bottom_color, side_colors: dict) -> list:
    """Facce (poligono 3D, colore o None) di un prisma; `side_colors`: lato del contorno -> colore."""
    top = np.array([[x, y1, z] for x, z in outline])
    bottom = np.array([[x, y0, z] for x, z in outline])[::-1]
    faces = [(top, top_color), (bottom, bottom_color)]
    n = len(outline)
    for i in range(n):
        j = (i + 1) % n
        (x0, z0), (x1, z1) = outline[i], outline[j]
        quad = np.array([[x0, y1, z0], [x0, y0, z0], [x1, y0, z1], [x1, y1, z1]])
        faces.append((quad, side_colors.get(i)))
    return faces


# asse orizzontale di "/" (perpendicolare al taglio): la metà destra sta dalla sua parte
SQ1_TWIST_AXIS = np.array([_dir(SQ.TWIST_AXIS_AZIMUTH)[0], 0.0, _dir(SQ.TWIST_AXIS_AZIMUTH)[1]])


def sq1_pieces(state: SQ.Square1State, colors: list[QColor], turn=None) -> list[tuple]:
    """I pezzi 3D dello Square-1, con un eventuale giro in corso: `turn` = (spostamento sopra,
    spostamento sotto, frazione del mezzo giro di "/"). Ogni pezzo è (facce, metà destra,
    strato 0/1/2 dall'alto, "su" dello strato): servono all'ordine di disegno."""
    top_shift, bottom_shift, slash = turn if turn else (0.0, 0.0, 0.0)
    color = {f: colors[i] for f, i in SQ1_FACE_INDEX.items()}
    pieces = []
    for layer in (0, 1):
        for piece, slot in SQ.layer_pieces(state, layer):
            corner = SQ.is_corner(piece)
            span = 60.0 if corner else 30.0
            lo, hi = SQ.slot_azimuth(slot)
            if layer == 0:
                center = hi - span / 2
            else:
                center = lo + span / 2
            names = SQ.piece_colors(piece)
            outline = _piece_outline(corner, center)
            # lato esterno: per gli angoli il primo colore laterale sta all'inizio del pezzo
            # nell'ordine delle posizioni (azimut più alto sopra, più basso sotto)
            if corner:
                hi_side, lo_side = (names[1], names[2]) if layer == 0 else (names[2], names[1])
                sides = {2: color[hi_side], 1: color[lo_side]}
            else:
                sides = {1: color[names[1]]}
            y0, y1 = (SQ1_LAYER, 1.0) if layer == 0 else (-1.0, -SQ1_LAYER)
            top_c, bottom_c = (color[names[0]], None) if layer == 0 else (None, color[names[0]])
            faces = _prism(outline, y0, y1, top_c, bottom_c, sides)
            right = (6 <= slot <= 11) if layer == 0 else (12 <= slot <= 17)
            shift = top_shift if layer == 0 else bottom_shift
            pieces.append((faces, right, shift, 2 * layer))
    # strato centrale (contorni in senso antiorario visti da sopra): la metà sinistra resta
    # ferma, la destra si capovolge con "/" (mezzo giro attorno all'asse perpendicolare al taglio)
    axis = SQ1_TWIST_AXIS
    left = np.array([_square_point(165), [-1.0, -1.0], [-1.0, 1.0], _square_point(-15)])
    right_half = np.array([_square_point(-15), [1.0, 1.0], [1.0, -1.0], _square_point(165)])
    pieces.append((_prism(left, -SQ1_LAYER, SQ1_LAYER, None, None,
                          {0: color["B"], 1: color["L"], 2: color["F"]}), False, 0.0, 1))
    right_faces = _prism(right_half, -SQ1_LAYER, SQ1_LAYER, None, None,
                         {0: color["F"], 1: color["R"], 2: color["B"]})
    if not state.slice_solved:
        half_turn = rot_axis_rad(axis, math.pi)
        right_faces = [(poly @ half_turn.T, col) for poly, col in right_faces]
    pieces.append((right_faces, True, 0.0, 1))
    out = []
    up = np.array([0.0, 1.0, 0.0])
    flip = rot_axis_rad(axis, math.pi * slash) if slash else None
    for faces, right, shift, layer in pieces:
        R = rot_y_deg(shift) if shift else None
        moved = []
        for poly, col in faces:
            if R is not None:
                poly = poly @ R.T
            if flip is not None and right:
                poly = poly @ flip.T
            moved.append((poly, col))
        out.append((moved, right, layer, flip @ up if flip is not None and right else up))
    return out


def sq1_turn_amounts(move: str) -> tuple[float, float, float]:
    """(gradi sopra, gradi sotto, mezzi giri di "/") di una mossa dello Square-1."""
    if move == "/":
        return 0.0, 0.0, 1.0
    top, bottom = (int(x) for x in move.strip("()").split(","))
    return -30.0 * top, 30.0 * bottom, 0.0


def _layer_rank(layer: int, height: float) -> int:
    """Ordine di disegno di uno strato (0 sopra, 1 centro, 2 sotto) per chi guarda da
    `height` (lungo il "su" dello strato): prima gli strati dall'altra parte dei piani che
    li separano (y = ±SQ1_LAYER)."""
    if height > SQ1_LAYER:                     # da sopra: sotto, centro, sopra
        return (2, 1, 0)[layer]
    if height < -SQ1_LAYER:                    # da sotto: sopra, centro, sotto
        return layer
    return (0, 2, 1)[layer]                    # di lato: sopra e sotto, poi il centro


SQ1_CAMERA = math.sqrt(3.0) * 4.2              # distanza di chi guarda dal centro


def sq1_draw_order(R: np.ndarray, pieces: list, slashing: bool) -> list[list]:
    """Facce dei pezzi (da `sq1_pieces`) girate verso chi guarda, dal pezzo più lontano. L'ordine
    usa i piani che separano davvero i pezzi (la profondità dei baricentri sbaglia con le
    metà grandi dello strato centrale): durante "/" prima la metà dall'altra parte del
    taglio, poi gli strati, poi la profondità dentro lo strato."""
    eye = R.T @ np.array([0.0, 0.0, SQ1_CAMERA])    # chi guarda, nel riferimento del puzzle
    right_near = float(eye @ SQ1_TWIST_AXIS) > 0
    rotated = []
    for faces, right, layer, up in pieces:
        fr = [(poly @ R.T, col) for poly, col in faces]
        depth = float(np.mean([poly.mean(axis=0)[2] for poly, _ in fr]))
        near_half = int(right == right_near)
        key = (near_half if slashing else 0, _layer_rank(layer, float(eye @ up)),
               near_half if layer == 1 else 0, depth)    # le due metà del centro: dal taglio
        rotated.append((key, fr))
    rotated.sort(key=lambda t: t[0])
    return [fr for _, fr in rotated]


def paint_sq1_3d(p: QPainter, w: int, h: int, R: np.ndarray, pieces: list, body: QColor, slashing: bool = False):
    """Pezzi (da `sq1_pieces`) nell'ordine di `sq1_draw_order`, solo le facce visibili."""
    cam = SQ1_CAMERA
    scale = min(w, h) / (2.4 * math.sqrt(3.0))

    def proj(v):
        f = cam / (cam - v[2])
        return QPointF(w / 2 + v[0] * f * scale, h / 2 - v[1] * f * scale)

    for faces in sq1_draw_order(R, pieces, slashing):
        for poly, col in faces:
            n = np.cross(poly[1] - poly[0], poly[2] - poly[0])
            c = poly.mean(axis=0)
            if np.dot(n, np.array([0.0, 0.0, cam]) - c) <= 0:
                continue
            p.setPen(QPen(body, 1.2))
            p.setBrush(body)
            p.drawPolygon(QPolygonF([proj(v) for v in poly]))
            if col is None:
                continue
            nn = n / (np.linalg.norm(n) or 1.0)
            k = 0.1
            inner = poly + (c - poly) * k
            s = 0.72 + 0.28 * max(0.0, float(nn[2]))
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QColor.fromRgbF(min(1.0, col.redF() * s), min(1.0, col.greenF() * s), min(1.0, col.blueF() * s)))
            p.drawPolygon(QPolygonF([proj(v) for v in inner]))


def paint_sq1_2d(p: QPainter, w: int, h: int, state: SQ.Square1State, colors: list[QColor], body: QColor):
    """Strato sopra (visto da sopra) a sinistra e strato sotto (visto da sotto) a destra, come
    le immagini di TNoodle; sotto, lo strato centrale."""
    color = {f: colors[i] for f, i in SQ1_FACE_INDEX.items()}
    size = min(w / 2.3, h / 1.35)
    ring = 1.32
    r = size / (2 * ring * math.sqrt(2)) * 1.02
    centers = [QPointF(w / 2 - size * 0.56, h / 2 - size * 0.08), QPointF(w / 2 + size * 0.56, h / 2 - size * 0.08)]
    for layer, center in ((0, centers[0]), (1, centers[1])):
        mirror = -1.0 if layer == 1 else 1.0
        for piece, slot in SQ.layer_pieces(state, layer):
            corner = SQ.is_corner(piece)
            span = 60.0 if corner else 30.0
            lo, hi = SQ.slot_azimuth(slot)
            mid = hi - span / 2 if layer == 0 else lo + span / 2
            outline = _piece_outline(corner, mid)
            names = SQ.piece_colors(piece)

            def pt(v, k=1.0):
                return QPointF(center.x() + mirror * v[0] * r * k, center.y() + v[1] * r * k)

            p.setPen(QPen(body, 1.4))
            p.setBrush(color[names[0]])
            p.drawPolygon(QPolygonF([pt(v) for v in outline]))
            # lati: bande esterne
            if corner:
                hi_side, lo_side = (names[1], names[2]) if layer == 0 else (names[2], names[1])
                bands = [(outline[1], outline[2], lo_side), (outline[2], outline[3], hi_side)]
            else:
                bands = [(outline[1], outline[2], names[1])]
            for a, b, name in bands:
                p.setBrush(color[name])
                p.drawPolygon(QPolygonF([pt(a), pt(b), pt(b, ring), pt(a, ring)]))
    # strato centrale
    bar_w, bar_h = size * 1.1, size * 0.07
    y = h / 2 + size * 0.5
    x = w / 2 - bar_w / 2
    split = bar_w * (1 - math.tan(math.radians(15))) / 2
    p.setPen(QPen(body, 1.4))
    p.setBrush(color["F"])
    p.drawRect(QRectF(x, y, split, bar_h))
    p.setBrush(color["F"] if state.slice_solved else color["B"])
    p.drawRect(QRectF(x + split, y, bar_w - split, bar_h))


# ============================================================================ Clock
def paint_clock(p: QPainter, w: int, h: int, state: ClockState, face_colors: list[QColor]):
    """Le due facce: a sinistra quella rivolta verso chi guarda, a destra l'altra vista da
    dietro. Ogni quadrante ha 12 tacche e la lancetta; tra i quadranti i 4 pin."""
    front, back = face_colors[0], face_colors[1]
    left_face = front if state.front_is_front else back
    right_face = back if state.front_is_front else front
    radius = min(w / 4.3, h / 2.2)
    for k, (cx, face) in enumerate(((w / 2 - radius * 1.08, left_face), (w / 2 + radius * 1.08, right_face))):
        cy = h / 2
        dial_face = right_face if face is left_face else left_face
        p.setPen(QPen(QColor("#000000"), 1.4))
        p.setBrush(face)
        p.drawEllipse(QPointF(cx, cy), radius, radius)
        step = radius * 0.6
        dr = radius * 0.2
        for i in range(9):
            dx, dy = (i % 3 - 1) * step, (i // 3 - 1) * step
            c = QPointF(cx + dx, cy + dy)
            p.setPen(QPen(QColor("#000000"), 1.0))
            p.setBrush(dial_face)
            p.drawEllipse(c, dr, dr)
            p.setPen(Qt.PenStyle.NoPen)
            for t in range(12):
                a = math.radians(t * 30)
                p.setBrush(QColor("#ffcc44") if t == 0 else face)
                p.drawEllipse(QPointF(c.x() + math.sin(a) * dr * 1.28, c.y() - math.cos(a) * dr * 1.28),
                              dr * (0.11 if t == 0 else 0.07), dr * (0.11 if t == 0 else 0.07))
            pos = state.dials[i + 9 * k]
            a = math.radians(pos * 30)
            tip = QPointF(c.x() + math.sin(a) * dr * 0.85, c.y() - math.cos(a) * dr * 0.85)
            side = QPointF(math.cos(a) * dr * 0.14, math.sin(a) * dr * 0.14)
            p.setBrush(face)
            p.drawPolygon(QPolygonF([QPointF(c.x() + side.x(), c.y() + side.y()), tip,
                                     QPointF(c.x() - side.x(), c.y() - side.y())]))
            p.drawEllipse(c, dr * 0.16, dr * 0.16)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(face).darker(160))
        for i in (-1, 1):
            for j in (-1, 1):
                p.drawEllipse(QPointF(cx + j * step / 2, cy + i * step / 2), radius * 0.05, radius * 0.05)
