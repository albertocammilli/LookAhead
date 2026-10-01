"""Icone disegnate via codice (nessun file esterno)."""

from __future__ import annotations

import math

from PyQt6.QtCore import QPointF, QRectF, Qt
from PyQt6.QtGui import QColor, QIcon, QPainter, QPainterPath, QPen, QPixmap, QPolygonF

S = 64  # lato del disegno di base


def _pix(size=S) -> tuple[QPixmap, QPainter]:
    pm = QPixmap(size, size)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    return pm, p


def _lerp(a: QPointF, b: QPointF, t: float) -> QPointF:
    return QPointF(a.x() + (b.x() - a.x()) * t, a.y() + (b.y() - a.y()) * t)


def _grid_face(p: QPainter, o: QPointF, u: QPointF, v: QPointF, n: int, color: QColor, gap=0.09):
    """Disegna una faccia a parallelogramma divisa in n x n adesivi."""
    for i in range(n):
        for j in range(n):
            def pt(a, b):
                return QPointF(o.x() + u.x() * a + v.x() * b, o.y() + u.y() * a + v.y() * b)
            a0, a1 = (i + gap) / n, (i + 1 - gap) / n
            b0, b1 = (j + gap) / n, (j + 1 - gap) / n
            poly = QPolygonF([pt(a0, b0), pt(a1, b0), pt(a1, b1), pt(a0, b1)])
            p.setBrush(color)
            p.setPen(Qt.PenStyle.NoPen)
            p.drawPolygon(poly)


def _cube_geometry(scale=1.0, cx=32.0, cy=33.0):
    a = 25.0 * scale
    h = a * 0.5
    T = QPointF(cx, cy - a)
    TR = QPointF(cx + a * 0.866, cy - h)
    TL = QPointF(cx - a * 0.866, cy - h)
    C = QPointF(cx, cy)
    BR = QPointF(cx + a * 0.866, cy + h)
    BL = QPointF(cx - a * 0.866, cy + h)
    B = QPointF(cx, cy + a)
    return T, TR, TL, C, BR, BL, B


def _draw_cube(p: QPainter, n: int, colors, scale=1.0, cx=32.0, cy=33.0):
    T, TR, TL, C, BR, BL, B = _cube_geometry(scale, cx, cy)
    body = QPolygonF([T, TR, BR, B, BL, TL])
    p.setBrush(QColor("#111318"))
    p.setPen(QPen(QColor("#111318"), 2.2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap,
                  Qt.PenJoinStyle.RoundJoin))
    p.drawPolygon(body)
    top, left, right = colors
    # faccia superiore: da TL verso T (u) e verso C (v)
    _grid_face(p, TL, T - TL, C - TL, n, top)
    _grid_face(p, TL, C - TL, BL - TL, n, left)
    _grid_face(p, C, TR - C, B - C, n, right)


def _draw_skewb(p: QPainter, colors, cx=32.0, cy=33.0):
    T, TR, TL, C, BR, BL, B = _cube_geometry(1.0, cx, cy)
    p.setBrush(QColor("#111318"))
    p.setPen(QPen(QColor("#111318"), 2.2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap,
                  Qt.PenJoinStyle.RoundJoin))
    p.drawPolygon(QPolygonF([T, TR, BR, B, BL, TL]))
    faces = [(T, TR, C, TL), (TL, C, B, BL), (C, TR, BR, B)]

    def shrink(pts, k):
        cen = _centroid(pts)
        return QPolygonF([_lerp(x, cen, k) for x in pts])

    p.setPen(Qt.PenStyle.NoPen)
    for (q0, q1, q2, q3), col in zip(faces, colors):
        m01, m12, m23, m30 = _lerp(q0, q1, .5), _lerp(q1, q2, .5), _lerp(q2, q3, .5), _lerp(q3, q0, .5)
        p.setBrush(col)
        for tri in ((q0, m01, m30), (q1, m12, m01), (q2, m23, m12), (q3, m30, m23)):
            p.drawPolygon(shrink(tri, 0.2))
        p.drawPolygon(shrink((m01, m12, m23, m30), 0.1))


def _centroid(pts):
    return QPointF(sum(q.x() for q in pts) / len(pts), sum(q.y() for q in pts) / len(pts))


def _draw_pyraminx(p: QPainter, colors):
    top = QPointF(32, 5)
    bl = QPointF(4, 55)
    br = QPointF(60, 55)
    p.setBrush(QColor("#111318"))
    p.setPen(QPen(QColor("#111318"), 2.4, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap,
                  Qt.PenJoinStyle.RoundJoin))
    p.drawPolygon(QPolygonF([top, bl, br]))
    front = colors[0]

    def P(i, j):
        u = QPointF((bl.x() - top.x()) / 3, (bl.y() - top.y()) / 3)
        v = QPointF((br.x() - top.x()) / 3, (br.y() - top.y()) / 3)
        return QPointF(top.x() + u.x() * i + v.x() * j, top.y() + u.y() * i + v.y() * j)

    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(front)
    for i in range(3):
        for j in range(3 - i):
            tri = (P(i, j), P(i + 1, j), P(i, j + 1))
            p.drawPolygon(QPolygonF([_lerp(x, _centroid(tri), 0.16) for x in tri]))
            if i + j <= 1:
                tri = (P(i + 1, j), P(i + 1, j + 1), P(i, j + 1))
                p.drawPolygon(QPolygonF([_lerp(x, _centroid(tri), 0.16) for x in tri]))


def _draw_blindfold(p: QPainter):
    T, TR, TL, C, BR, BL, B = _cube_geometry()
    k0, k1 = 0.33, 0.62
    band = QPolygonF([_lerp(TL, BL, k0), _lerp(C, B, k0), _lerp(TR, BR, k0),
                      _lerp(TR, BR, k1), _lerp(C, B, k1), _lerp(TL, BL, k1)])
    p.setPen(QPen(QColor("#050505"), 1.2))
    p.setBrush(QColor("#23262d"))
    p.drawPolygon(band)
    # nodo della benda
    p.setBrush(QColor("#23262d"))
    knot = _lerp(_lerp(TR, BR, k0), _lerp(TR, BR, k1), 0.5)
    tail = QPainterPath(knot)
    tail.cubicTo(knot + QPointF(6, 2), knot + QPointF(6, 10), knot + QPointF(2, 14))
    p.setPen(QPen(QColor("#23262d"), 3.2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawPath(tail)


def _draw_hand(p: QPainter, x: float, y: float, s: float, color: QColor):
    """Mano stilizzata (palmo + dita) nel riquadro (x, y, s, s)."""
    p.save()
    p.translate(x, y)
    p.scale(s / 32.0, s / 32.0)
    p.setPen(QPen(QColor("#111318"), 2.0, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap,
                  Qt.PenJoinStyle.RoundJoin))
    p.setBrush(color)
    path = QPainterPath()
    path.addRoundedRect(QRectF(7, 13, 17, 16), 5, 5)
    for fx, fh in ((7.5, 11), (11.8, 13), (16.1, 12.5), (20.2, 10)):
        path.addRoundedRect(QRectF(fx, 17 - fh, 4.2, fh + 4), 2.1, 2.1)
    thumb = QPainterPath()
    thumb.addRoundedRect(QRectF(0, 0, 4.4, 11), 2.2, 2.2)
    p.drawPath(path.simplified())
    p.translate(24.5, 13.5)
    p.rotate(35)
    p.drawPath(thumb)
    p.restore()


def _draw_megaminx(p: QPainter, colors):
    """Dodecaedro visto dall'alto: pentagono centrale e cinque facce attorno."""
    top, left, right = colors
    cx, cy, r = 32.0, 33.0, 29.0

    def pent(cx, cy, r, rot):
        return [QPointF(cx + r * math.cos(math.radians(rot + 72 * k)), cy + r * math.sin(math.radians(rot + 72 * k)))
                for k in range(5)]

    outer = pent(cx, cy, r, -90)
    p.setBrush(QColor("#111318"))
    p.setPen(QPen(QColor("#111318"), 2.2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
    p.drawPolygon(QPolygonF(outer))
    inner = pent(cx, cy, r * 0.46, 90)
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(top)
    p.drawPolygon(QPolygonF([_lerp(q, QPointF(cx, cy), 0.12) for q in inner]))
    for k in range(5):
        face = [inner[k], inner[(k + 1) % 5], outer[(k + 3) % 5]]
        cen = _centroid(face)
        p.setBrush(left if k % 2 else right)
        p.drawPolygon(QPolygonF([_lerp(q, cen, 0.2) for q in face]))


def _draw_square1(p: QPainter, colors):
    """Square-1 visto dall'alto: angoli e spigoli attorno al centro, con i lati colorati."""
    top, left, right = colors
    cx, cy = 32.0, 32.0
    p.setBrush(QColor("#111318"))
    p.setPen(QPen(QColor("#111318"), 2.2))
    p.drawRoundedRect(QRectF(7, 7, 50, 50), 4, 4)
    p.setPen(Qt.PenStyle.NoPen)
    r = 22.0
    for k in range(8):
        a0, a1 = math.radians(-105 + 45 * k), math.radians(-60 + 45 * k)
        pts = [QPointF(cx, cy)]
        for a in (a0, (a0 + a1) / 2, a1):
            d = max(abs(math.cos(a)), abs(math.sin(a)))
            pts.append(QPointF(cx + r * math.cos(a) / d, cy + r * math.sin(a) / d))
        p.setBrush(top if k % 2 == 0 else (left if k % 4 == 1 else right))
        p.drawPolygon(QPolygonF([_lerp(q, _centroid(pts), 0.14) for q in pts]))


def _draw_clock(p: QPainter):
    """Clock: disco con i nove quadranti."""
    p.setBrush(QColor("#1d3f73"))
    p.setPen(QPen(QColor("#111318"), 2.2))
    p.drawEllipse(QPointF(32, 32), 27, 27)
    for i in range(3):
        for j in range(3):
            c = QPointF(16 + 16 * j, 16 + 16 * i)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QColor("#dce8f5"))
            p.drawEllipse(c, 6.2, 6.2)
            p.setPen(QPen(QColor("#1d3f73"), 2.0, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
            a = math.radians(30 * (i * 3 + j) * 2)
            p.drawLine(c, QPointF(c.x() + 4.5 * math.sin(a), c.y() - 4.5 * math.cos(a)))


CUBE_TOP, CUBE_LEFT, CUBE_RIGHT = "#ffffff", "#1ab24b", "#e3262f"


def event_pixmap(event_id: str, size: int = 64, colors: dict | None = None) -> QPixmap:
    col = colors or {}
    top = QColor(col.get("U", CUBE_TOP))
    left = QColor(col.get("F", CUBE_LEFT))
    right = QColor(col.get("R", CUBE_RIGHT))
    # il disegno è in coordinate da 64 px: per le icone grandi si disegna già alla dimensione
    # finale (vettoriale, nitido); ingrandire l'immagine da 64 px la sfocava (logo dell'avvio)
    base = max(S, size)
    pm, p = _pix(base)
    if base != S:
        p.scale(base / S, base / S)
    if event_id in ("333", "333bf", "333cross", "333f2l", "333lsls"):
        _draw_cube(p, 3, (top, left, right))
        if event_id == "333bf":
            _draw_blindfold(p)
    elif event_id == "333oh":
        _draw_cube(p, 3, (top, left, right), scale=0.86, cx=28, cy=29)
        _draw_hand(p, 34, 32, 30, QColor("#f4c89a"))
    elif event_id in ("222", "222nobar"):
        _draw_cube(p, 2, (top, left, right))
    elif event_id == "444":
        _draw_cube(p, 4, (top, left, right))
    elif event_id == "minx":
        _draw_megaminx(p, (top, left, right))
    elif event_id == "sq1":
        _draw_square1(p, (QColor(col.get("D", "#ffd500")), QColor(col.get("R", CUBE_RIGHT)), left))
    elif event_id == "clock":
        _draw_clock(p)
    elif event_id == "pyram":
        _draw_pyraminx(p, (QColor(col.get("pyraF", "#1ab24b")),))
    elif event_id == "skewb":
        _draw_skewb(p, (top, left, right))
    p.end()
    if size != base:
        pm = pm.scaled(size, size, Qt.AspectRatioMode.KeepAspectRatio,
                       Qt.TransformationMode.SmoothTransformation)
    return pm


def event_icon(event_id: str, colors: dict | None = None) -> QIcon:
    ic = QIcon()
    for sz in (16, 20, 24, 32, 48, 64):
        ic.addPixmap(event_pixmap(event_id, sz, colors))
    return ic


# -- icone di interfaccia -------------------------------------------------------------------
def _pen(color: QColor, w=5.0) -> QPen:
    return QPen(color, w, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin)


def _draw_ui(p: QPainter, name: str, c: QColor):
    p.setPen(_pen(c))
    p.setBrush(Qt.BrushStyle.NoBrush)
    if name == "gear":
        path = QPainterPath()
        n = 8
        for k in range(n * 2):
            a0 = math.pi * 2 * k / (n * 2)
            rr = 24 if k % 2 == 0 else 18
            a_mid = a0 + math.pi / (n * 2)
            p1 = QPointF(32 + rr * math.cos(a0), 32 + rr * math.sin(a0))
            p2 = QPointF(32 + rr * math.cos(a_mid), 32 + rr * math.sin(a_mid))
            if k == 0:
                path.moveTo(p1)
            else:
                path.lineTo(p1)
            path.lineTo(p2)
        path.closeSubpath()
        p.setPen(_pen(c, 4.5))
        p.drawPath(path)
        p.drawEllipse(QPointF(32, 32), 7.5, 7.5)
    elif name == "reroll":
        p.drawArc(QRectF(12, 12, 40, 40), 60 * 16, 280 * 16)
        p.setBrush(c)
        p.setPen(Qt.PenStyle.NoPen)
        tip = QPointF(32 + 20 * math.cos(math.radians(60)), 32 - 20 * math.sin(math.radians(60)))
        p.drawPolygon(QPolygonF([tip + QPointF(-11, -7), tip + QPointF(5, -2), tip + QPointF(-5, 11)]))
    elif name == "back":
        path = QPainterPath(QPointF(50, 46))
        path.cubicTo(QPointF(50, 26), QPointF(40, 22), QPointF(18, 22))
        p.drawPath(path)
        p.drawPolyline(QPolygonF([QPointF(28, 12), QPointF(17, 22), QPointF(28, 32)]))
    elif name == "plus":
        p.drawLine(QPointF(32, 14), QPointF(32, 50))
        p.drawLine(QPointF(14, 32), QPointF(50, 32))
    elif name == "trash":
        p.drawLine(QPointF(14, 18), QPointF(50, 18))
        p.drawLine(QPointF(26, 18), QPointF(27, 11))
        p.drawLine(QPointF(27, 11), QPointF(37, 11))
        p.drawLine(QPointF(37, 11), QPointF(38, 18))
        p.drawPolyline(QPolygonF([QPointF(18, 18), QPointF(21, 53), QPointF(43, 53), QPointF(46, 18)]))
        p.drawLine(QPointF(28, 27), QPointF(28, 44))
        p.drawLine(QPointF(36, 27), QPointF(36, 44))
    elif name == "pencil":
        p.drawPolygon(QPolygonF([QPointF(14, 50), QPointF(16, 40), QPointF(42, 14),
                                 QPointF(50, 22), QPointF(24, 48)]))
        p.drawLine(QPointF(36, 20), QPointF(44, 28))
    elif name == "close":
        p.drawLine(QPointF(18, 18), QPointF(46, 46))
        p.drawLine(QPointF(46, 18), QPointF(18, 46))
    elif name == "keyboard":
        p.setPen(_pen(c, 4))
        p.drawRoundedRect(QRectF(8, 18, 48, 30), 5, 5)
        for x in (17, 27, 37, 47):
            p.drawPoint(QPointF(x, 27))
        p.drawLine(QPointF(20, 39), QPointF(44, 39))
    elif name == "manual":
        p.setPen(_pen(c, 4))
        p.drawRoundedRect(QRectF(8, 18, 48, 28), 5, 5)
        p.drawLine(QPointF(20, 25), QPointF(20, 39))
        p.drawLine(QPointF(16, 25), QPointF(24, 25))
        p.drawLine(QPointF(16, 39), QPointF(24, 39))
        p.drawLine(QPointF(30, 32), QPointF(46, 32))
    elif name == "stackmat":
        p.setPen(_pen(c, 4))
        path = QPainterPath()
        path.moveTo(6, 44)
        path.cubicTo(QPointF(8, 28), QPointF(22, 24), QPointF(32, 24))
        path.cubicTo(QPointF(42, 24), QPointF(56, 28), QPointF(58, 44))
        path.closeSubpath()
        p.drawPath(path)
        p.drawRoundedRect(QRectF(23, 30, 18, 9), 2, 2)
        p.drawEllipse(QPointF(14, 38), 3.5, 3.5)
        p.drawEllipse(QPointF(50, 38), 3.5, 3.5)
    elif name == "cube3d":
        T, TR, TL, C, BR, BL, B = _cube_geometry(0.9)
        p.setPen(_pen(c, 4))
        p.drawPolygon(QPolygonF([T, TR, BR, B, BL, TL]))
        p.drawLine(TL, C)
        p.drawLine(C, TR)
        p.drawLine(C, B)
    elif name == "net2d":
        p.setPen(_pen(c, 3.5))
        for (x, y) in ((1, 0), (0, 1), (1, 1), (2, 1), (3, 1), (1, 2)):
            p.drawRect(QRectF(6 + x * 13, 12 + y * 13, 13, 13))
    elif name == "copy":
        p.setPen(_pen(c, 4))
        p.drawRoundedRect(QRectF(22, 20, 28, 34), 4, 4)
        p.drawPolyline(QPolygonF([QPointF(14, 44), QPointF(14, 12), QPointF(40, 12)]))
    elif name == "dots":
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        for x in (16, 32, 48):
            p.drawEllipse(QPointF(x, 32), 4.6, 4.6)
    elif name == "chart":
        p.setPen(_pen(c, 4))
        p.drawPolyline(QPolygonF([QPointF(10, 50), QPointF(24, 34), QPointF(34, 40), QPointF(52, 16)]))
    elif name == "expand":
        p.setPen(_pen(c, 4.5))
        for sx, sy in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
            cx, cy = 32 + sx * 19, 32 + sy * 19
            p.drawPolyline(QPolygonF([QPointF(cx - sx * 11, cy), QPointF(cx, cy), QPointF(cx, cy - sy * 11)]))
    elif name == "user":
        p.setPen(_pen(c, 4.5))
        p.drawEllipse(QPointF(32, 23), 10, 10)
        path = QPainterPath(QPointF(12, 54))
        path.cubicTo(QPointF(13, 42), QPointF(21, 37), QPointF(32, 37))
        path.cubicTo(QPointF(43, 37), QPointF(51, 42), QPointF(52, 54))
        p.drawPath(path)
    elif name == "dashboard":
        p.setPen(_pen(c, 4))
        p.drawRoundedRect(QRectF(10, 10, 19, 24), 4, 4)
        p.drawRoundedRect(QRectF(35, 10, 19, 13), 4, 4)
        p.drawRoundedRect(QRectF(10, 40, 19, 14), 4, 4)
        p.drawRoundedRect(QRectF(35, 29, 19, 25), 4, 4)
    elif name == "sort":
        p.setPen(_pen(c, 4.5))
        for y in (18, 32, 46):
            p.drawLine(QPointF(14, y), QPointF(40, y))
        p.drawPolyline(QPolygonF([QPointF(46, 22), QPointF(52, 14), QPointF(58, 22)]))
        p.drawPolyline(QPolygonF([QPointF(46, 42), QPointF(52, 50), QPointF(58, 42)]))
    elif name == "grip":
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        for x in (24, 40):
            for y in (16, 32, 48):
                p.drawEllipse(QPointF(x, y), 4.2, 4.2)
    elif name == "trophy":
        p.setPen(_pen(c, 4))
        path = QPainterPath(QPointF(20, 10))
        path.lineTo(44, 10)
        path.lineTo(44, 24)
        path.cubicTo(QPointF(44, 34), QPointF(38, 40), QPointF(32, 40))
        path.cubicTo(QPointF(26, 40), QPointF(20, 34), QPointF(20, 24))
        path.closeSubpath()
        p.drawPath(path)
        p.drawArc(QRectF(8, 13, 14, 14), 90 * 16, 180 * 16)
        p.drawArc(QRectF(42, 13, 14, 14), -90 * 16, 180 * 16)
        p.drawLine(QPointF(32, 40), QPointF(32, 48))
        p.drawLine(QPointF(22, 54), QPointF(42, 54))
    elif name == "calendar":
        p.setPen(_pen(c, 4))
        p.drawRoundedRect(QRectF(10, 14, 44, 40), 6, 6)
        p.drawLine(QPointF(10, 26), QPointF(54, 26))
        p.drawLine(QPointF(22, 9), QPointF(22, 18))
        p.drawLine(QPointF(42, 9), QPointF(42, 18))
    elif name == "palette":
        p.setPen(_pen(c, 4))
        path = QPainterPath(QPointF(32, 10))
        path.cubicTo(QPointF(16, 10), QPointF(8, 22), QPointF(8, 32))
        path.cubicTo(QPointF(8, 46), QPointF(20, 54), QPointF(30, 54))
        path.cubicTo(QPointF(36, 54), QPointF(36, 48), QPointF(33, 45))
        path.cubicTo(QPointF(30, 41), QPointF(33, 37), QPointF(38, 37))
        path.lineTo(46, 37)
        path.cubicTo(QPointF(52, 37), QPointF(56, 33), QPointF(56, 28))
        path.cubicTo(QPointF(56, 18), QPointF(46, 10), QPointF(32, 10))
        p.drawPath(path)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        for x, y in ((20, 30), (27, 20), (39, 19), (46, 27)):
            p.drawEllipse(QPointF(x, y), 3.2, 3.2)
    elif name == "image":
        p.setPen(_pen(c, 4))
        p.drawRoundedRect(QRectF(8, 12, 48, 40), 5, 5)
        p.drawPolyline(QPolygonF([QPointF(12, 46), QPointF(26, 30), QPointF(36, 40), QPointF(42, 34),
                                  QPointF(52, 46)]))
        p.drawEllipse(QPointF(42, 23), 4, 4)
    elif name == "stopwatch":
        p.setPen(_pen(c, 4))
        p.drawEllipse(QPointF(32, 36), 19, 19)
        p.drawLine(QPointF(32, 36), QPointF(32, 25))
        p.drawLine(QPointF(26, 9), QPointF(38, 9))
        p.drawLine(QPointF(32, 9), QPointF(32, 17))
        p.drawLine(QPointF(47, 19), QPointF(51, 15))
    elif name == "zoom":
        p.setPen(_pen(c, 4.5))
        p.drawEllipse(QPointF(28, 28), 16, 16)
        p.drawLine(QPointF(40, 40), QPointF(54, 54))
        p.setPen(_pen(c, 4))
        p.drawLine(QPointF(21, 28), QPointF(35, 28))
        p.drawLine(QPointF(28, 21), QPointF(28, 35))
    elif name == "search":
        p.setPen(_pen(c, 4.5))
        p.drawEllipse(QPointF(28, 28), 15, 15)
        p.drawLine(QPointF(39, 39), QPointF(52, 52))
    elif name == "bell":
        p.setPen(_pen(c, 4))
        path = QPainterPath(QPointF(14, 44))
        path.lineTo(18, 38)
        path.lineTo(18, 28)
        path.cubicTo(QPointF(18, 18), QPointF(24, 12), QPointF(32, 12))
        path.cubicTo(QPointF(40, 12), QPointF(46, 18), QPointF(46, 28))
        path.lineTo(46, 38)
        path.lineTo(50, 44)
        path.closeSubpath()
        p.drawPath(path)
        p.drawArc(QRectF(26, 44, 12, 10), 180 * 16, 180 * 16)
    elif name == "info":
        p.setPen(_pen(c, 4))
        p.drawEllipse(QPointF(32, 32), 22, 22)
        p.drawLine(QPointF(32, 29), QPointF(32, 44))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        p.drawEllipse(QPointF(32, 21), 3.2, 3.2)
    elif name in ("play", "pause", "step_forward", "step_back", "to_start", "to_end"):
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        if name == "play":
            p.drawPolygon(QPolygonF([QPointF(20, 12), QPointF(52, 32), QPointF(20, 52)]))
        elif name == "pause":
            p.drawRoundedRect(QRectF(16, 12, 11, 40), 3, 3)
            p.drawRoundedRect(QRectF(37, 12, 11, 40), 3, 3)
        else:
            forward = name in ("step_forward", "to_end")
            sx = 1 if forward else -1
            tip = 32 + sx * 14
            p.drawPolygon(QPolygonF([QPointF(32 - sx * 14, 14), QPointF(tip, 32), QPointF(32 - sx * 14, 50)]))
            if name in ("to_start", "to_end"):
                p.drawRoundedRect(QRectF(tip - (0 if forward else 7), 14, 7, 36), 2, 2)
            else:
                p.drawRoundedRect(QRectF(tip + (2 if forward else -9), 14, 7, 36), 2, 2)
    elif name == "split":
        p.setPen(_pen(c, 4))
        p.drawEllipse(QPointF(32, 36), 19, 19)
        p.drawLine(QPointF(26, 9), QPointF(38, 9))
        p.drawLine(QPointF(32, 9), QPointF(32, 17))
        for a in (0, 120, 240):
            r = math.radians(a)
            p.drawLine(QPointF(32, 36), QPointF(32 + 15 * math.sin(r), 36 - 15 * math.cos(r)))
    elif name == "target":
        p.setPen(_pen(c, 4))
        p.drawEllipse(QPointF(32, 32), 22, 22)
        p.drawEllipse(QPointF(32, 32), 12, 12)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        p.drawEllipse(QPointF(32, 32), 4, 4)
    elif name == "flag":
        p.setPen(_pen(c, 4))
        p.drawLine(QPointF(16, 10), QPointF(16, 56))
        path = QPainterPath(QPointF(16, 12))
        path.cubicTo(QPointF(26, 6), QPointF(36, 18), QPointF(50, 12))
        path.lineTo(50, 34)
        path.cubicTo(QPointF(36, 40), QPointF(26, 28), QPointF(16, 34))
        p.drawPath(path)
    elif name == "versus":
        p.setPen(_pen(c, 4.5))
        p.drawLine(QPointF(12, 12), QPointF(46, 46))
        p.drawLine(QPointF(52, 12), QPointF(18, 46))
        p.drawLine(QPointF(38, 50), QPointF(50, 38))
        p.drawLine(QPointF(14, 38), QPointF(26, 50))
    elif name == "alert":
        p.setPen(_pen(c, 4.5))
        p.drawPolygon(QPolygonF([QPointF(32, 10), QPointF(56, 52), QPointF(8, 52)]))
        p.drawLine(QPointF(32, 25), QPointF(32, 38))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        p.drawEllipse(QPointF(32, 45.5), 3.2, 3.2)
    elif name == "focus":
        # quattro angoli di un mirino e un punto al centro: solo l'essenziale
        p.setPen(_pen(c, 4.5))
        for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            x, y = 32 + sx * 20, 32 + sy * 20
            p.drawPolyline(QPolygonF([QPointF(x, y - sy * 10), QPointF(x, y), QPointF(x - sx * 10, y)]))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        p.drawEllipse(QPointF(32, 32), 5, 5)
    elif name in ("chevron_left", "chevron_right"):
        p.setPen(_pen(c, 5.5))
        sx = 1 if name == "chevron_right" else -1
        p.drawPolyline(QPolygonF([QPointF(32 - sx * 8, 14), QPointF(32 + sx * 10, 32), QPointF(32 - sx * 8, 50)]))
    elif name == "check":
        p.setPen(_pen(c, 5.5))
        p.drawPolyline(QPolygonF([QPointF(14, 33), QPointF(27, 46), QPointF(51, 19)]))
    elif name == "star":
        # stella piena disegnata: il carattere ★ non è nei font dell'interfaccia e la
        # prima ricerca di un font che lo contenga blocca la finestra per ~0,4 s
        pts = []
        for k in range(10):
            a = -math.pi / 2 + k * math.pi / 5
            rr = 26 if k % 2 == 0 else 11
            pts.append(QPointF(32 + rr * math.cos(a), 34 + rr * math.sin(a)))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(c)
        p.drawPolygon(QPolygonF(pts))


_UI_CACHE: dict = {}


def ui_icon(name: str, color: str) -> QIcon:
    key = (name, color)
    if key not in _UI_CACHE:
        pm, p = _pix(S)
        _draw_ui(p, name, QColor(color))
        p.end()
        _UI_CACHE[key] = QIcon(pm)
    return _UI_CACHE[key]


def app_icon() -> QIcon:
    return event_icon("333")


def flag_icon(code: str) -> QIcon:
    """Small vector flags, independent of platform emoji support."""
    pm = QPixmap(72, 48)
    pm.fill(QColor("white"))
    p = QPainter(pm)
    if code == "it":
        p.fillRect(0, 0, 24, 48, QColor("#009246"))
        p.fillRect(48, 0, 24, 48, QColor("#ce2b37"))
    else:
        p.fillRect(0, 0, 72, 48, QColor("#012169"))
        p.setPen(QPen(QColor("white"), 12))
        p.drawLine(0, 0, 72, 48)
        p.drawLine(0, 48, 72, 0)
        p.setPen(QPen(QColor("#c8102e"), 5))
        p.drawLine(0, 0, 72, 48)
        p.drawLine(0, 48, 72, 0)
        p.fillRect(27, 0, 18, 48, QColor("white"))
        p.fillRect(0, 15, 72, 18, QColor("white"))
        p.fillRect(31, 0, 10, 48, QColor("#c8102e"))
        p.fillRect(0, 19, 72, 10, QColor("#c8102e"))
    p.end()
    return QIcon(pm)
