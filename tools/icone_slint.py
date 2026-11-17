"""Genera le icone dell'interfaccia nativa dalle icone dell'app Python (una sola fonte).

- `lookahead/native/ui/icone.slint`: le icone di interfaccia (`cstimerpro/ui/icons.py`,
  `_draw_ui`) diventano `Path` di Slint sulla griglia 64 x 64. Il disegno Python si esegue
  davvero, con un "pittore" che registra linee, archi, ellissi e percorsi invece di disegnarli:
  ogni tratto finisce in un percorso con il suo spessore (in 64esimi della misura dell'icona,
  come nella pixmap da 64 px che Qt rimpicciolisce), i riempimenti in un percorso pieno.
- `lookahead/native/ui/immagini/`: le icone degli eventi (`event_pixmap`, a colori) e il logo
  (`assets/logo.svg`) come PNG, disegnati da Qt.

Rilanciare dopo aver cambiato un'icona dell'app Python (serve PyQt6, quindi il `.venv`):

    .venv\\Scripts\\python.exe tools/icone_slint.py
"""

from __future__ import annotations

import math
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
os.environ.setdefault("QT_QPA_FONTDIR", "C:/Windows/Fonts")

from PyQt6.QtCore import QPointF, QRectF, Qt  # noqa: E402
from PyQt6.QtGui import QBrush, QColor, QGuiApplication, QPainterPath, QPen, QPolygonF  # noqa: E402

from cstimerpro.events import EVENT_ORDER  # noqa: E402
from cstimerpro.ui import icons  # noqa: E402

TARGET = ROOT / "lookahead/native/ui/icone.slint"
IMAGES = ROOT / "lookahead/native/ui/immagini"
NAMES = ["gear", "reroll", "back", "plus", "trash", "pencil", "close", "keyboard", "manual", "stackmat",
         "cube3d", "copy", "dots", "chart", "expand", "user", "dashboard", "sort", "trophy", "calendar",
         "palette", "image", "stopwatch", "zoom", "search", "bell", "info", "play", "pause", "step_forward",
         "step_back", "to_start", "to_end", "target", "flag", "alert", "focus", "chevron_left",
         "chevron_right", "check", "star"]


def f(v: float) -> str:
    text = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def pt(p: QPointF) -> str:
    return f"{f(p.x())} {f(p.y())}"


def ellipse(cx: float, cy: float, rx: float, ry: float) -> str:
    return (f"M{f(cx - rx)} {f(cy)}A{f(rx)} {f(ry)} 0 1 0 {f(cx + rx)} {f(cy)}"
            f"A{f(rx)} {f(ry)} 0 1 0 {f(cx - rx)} {f(cy)}Z")


def rounded(r: QRectF, rx: float, ry: float) -> str:
    x, y, w, h = r.x(), r.y(), r.width(), r.height()
    rx, ry = min(rx, w / 2), min(ry, h / 2)
    return (f"M{f(x + rx)} {f(y)}H{f(x + w - rx)}A{f(rx)} {f(ry)} 0 0 1 {f(x + w)} {f(y + ry)}"
            f"V{f(y + h - ry)}A{f(rx)} {f(ry)} 0 0 1 {f(x + w - rx)} {f(y + h)}H{f(x + rx)}"
            f"A{f(rx)} {f(ry)} 0 0 1 {f(x)} {f(y + h - ry)}V{f(y + ry)}A{f(rx)} {f(ry)} 0 0 1 {f(x + rx)} {f(y)}Z")


def arc(r: QRectF, start16: int, span16: int) -> str:
    """Arco di `drawArc` (angoli in sedicesimi di grado, antiorario, y verso il basso)."""
    cx, cy, rx, ry = r.center().x(), r.center().y(), r.width() / 2, r.height() / 2
    a0, span = math.radians(start16 / 16), math.radians(span16 / 16)

    def at(a):
        return cx + rx * math.cos(a), cy - ry * math.sin(a)

    x0, y0 = at(a0)
    out = f"M{f(x0)} {f(y0)}"
    # a pezzi di al massimo 180 gradi: l'arco SVG da solo non distingue un giro intero
    steps = max(1, math.ceil(abs(span) / math.pi))
    for k in range(1, steps + 1):
        x, y = at(a0 + span * k / steps)
        sweep = 0 if span > 0 else 1
        out += f"A{f(rx)} {f(ry)} 0 0 {sweep} {f(x)} {f(y)}"
    return out


def path_commands(path: QPainterPath) -> str:
    out, i, n = [], 0, path.elementCount()
    while i < n:
        e = path.elementAt(i)
        if e.type == QPainterPath.ElementType.MoveToElement:
            out.append(f"M{f(e.x)} {f(e.y)}")
            i += 1
        elif e.type == QPainterPath.ElementType.LineToElement:
            out.append(f"L{f(e.x)} {f(e.y)}")
            i += 1
        else:
            c2, end = path.elementAt(i + 1), path.elementAt(i + 2)
            out.append(f"C{f(e.x)} {f(e.y)} {f(c2.x)} {f(c2.y)} {f(end.x)} {f(end.y)}")
            i += 3
    text = "".join(out)
    # `closeSubpath` torna al primo punto con una linea: in SVG è una Z
    first = path.elementAt(0) if n else None
    last = path.elementAt(n - 1) if n else None
    if n > 1 and (first.x, first.y) == (last.x, last.y):
        text += "Z"
    return text


class Recorder:
    """Pittore finto: raccoglie i comandi di percorso per spessore del tratto e riempimento."""

    def __init__(self):
        self.stroke: float | None = None
        self.fill = False
        self.strokes: dict[float, list[str]] = {}
        self.fills: list[str] = []

    def setPen(self, pen):
        if isinstance(pen, QPen) and pen.style() != Qt.PenStyle.NoPen:
            self.stroke = pen.widthF()
        else:
            self.stroke = None

    def setBrush(self, brush):
        if isinstance(brush, Qt.BrushStyle):
            self.fill = brush != Qt.BrushStyle.NoBrush
        elif isinstance(brush, QBrush):
            self.fill = brush.style() != Qt.BrushStyle.NoBrush
        else:
            self.fill = isinstance(brush, (QColor, Qt.GlobalColor))

    def _add(self, cmd: str, closed: bool):
        if self.stroke is not None:
            self.strokes.setdefault(self.stroke, []).append(cmd)
        if self.fill and closed:
            self.fills.append(cmd)

    def drawLine(self, a, b):
        self._add(f"M{pt(a)}L{pt(b)}", False)

    def drawPolyline(self, poly: QPolygonF):
        pts = [poly.at(i) for i in range(poly.count())]
        self._add("M" + "L".join(pt(p) for p in pts), False)

    def drawPolygon(self, poly: QPolygonF):
        pts = [poly.at(i) for i in range(poly.count())]
        self._add("M" + "L".join(pt(p) for p in pts) + "Z", True)

    def drawPath(self, path: QPainterPath):
        cmd = path_commands(path)
        self._add(cmd, cmd.endswith("Z"))

    def drawEllipse(self, c, rx, ry):
        self._add(ellipse(c.x(), c.y(), rx, ry), True)

    def drawRoundedRect(self, r, rx, ry):
        self._add(rounded(r, rx, ry), True)

    def drawArc(self, r, start, span):
        self._add(arc(r, start, span), False)

    def drawPoint(self, p):
        # un punto con la penna tonda è un dischetto grande quanto il tratto
        if self.stroke is not None:
            self.fills.append(ellipse(p.x(), p.y(), self.stroke / 2, self.stroke / 2))


def icon_paths(name: str) -> Recorder:
    rec = Recorder()
    icons._draw_ui(rec, name, QColor("#ffffff"))
    return rec


def write_slint():
    lines = [
        "// GENERATO da tools/icone_slint.py dalle icone dell'app Python (cstimerpro/ui/icons.py,",
        "// `_draw_ui`): non modificare a mano. Griglia 64 x 64 come le pixmap di `ui_icon`; i tratti",
        "// sono in 64esimi della misura, quindi crescono con l'icona come nell'app Python.",
        "",
        "export component Icona inherits Rectangle {",
        "    in property <string> nome;",
        "    in property <color> colore: #eef1f7;",
        "    in property <length> misura: 18px;",
        "    width: self.misura;",
        "    height: self.misura;",
    ]
    for name in NAMES:
        rec = icon_paths(name)
        for width, cmds in sorted(rec.strokes.items()):
            lines += [
                f'    if root.nome == "{name}": Path {{',
                "        width: 100%; height: 100%; viewbox-width: 64; viewbox-height: 64;",
                f"        stroke: root.colore; stroke-width: root.misura * {f(width)} / 64; fill: transparent;",
                "        stroke-line-cap: round; stroke-line-join: round;",
                f'        commands: "{" ".join(cmds)}";',
                "    }",
            ]
        if rec.fills:
            lines += [
                f'    if root.nome == "{name}": Path {{',
                "        width: 100%; height: 100%; viewbox-width: 64; viewbox-height: 64;",
                "        fill: root.colore; stroke: transparent;",
                f'        commands: "{" ".join(rec.fills)}";',
                "    }",
            ]
    lines.append("}")
    TARGET.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("scritto", TARGET.relative_to(ROOT), len(NAMES), "icone")


def write_images():
    IMAGES.mkdir(parents=True, exist_ok=True)
    for eid in EVENT_ORDER:
        icons.event_pixmap(eid, 64).save(str(IMAGES / f"evento-{eid}.png"))
    icons.logo_pixmap(64).save(str(IMAGES / "logo.png"))
    print("scritte", len(EVENT_ORDER), "icone degli eventi e il logo in", IMAGES.relative_to(ROOT))
    # le immagini si incorporano nell'eseguibile con `@image-url`: un globale le dà per nome
    lines = [
        "// GENERATO da tools/icone_slint.py: le icone a colori degli eventi (`event_pixmap`) e il",
        "// logo dell'app Python, incorporati nell'eseguibile. Non modificare a mano.",
        "",
        "export global Immagini {",
        '    out property <image> logo: @image-url("immagini/logo.png");',
        "    out property <image> vuota;",
        "    public pure function evento(id: string) -> image {",
    ]
    for eid in EVENT_ORDER:
        lines.append(f'        if id == "{eid}" {{ return @image-url("immagini/evento-{eid}.png"); }}')
    lines += ["        return Immagini.vuota;", "    }", "}"]
    (TARGET.parent / "immagini.slint").write_text("\n".join(lines) + "\n", encoding="utf-8")


if __name__ == "__main__":
    app = QGuiApplication([])
    write_slint()
    write_images()
