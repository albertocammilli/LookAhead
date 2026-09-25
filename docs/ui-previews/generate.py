"""Generate two partial csTimer Pro visual directions for design review.

These are static illustrations with sample values, not product UI code.
"""

from __future__ import annotations

from html import escape
from pathlib import Path

from PyQt6.QtGui import QGuiApplication, QImage, QPainter
from PyQt6.QtSvg import QSvgRenderer


ROOT = Path(__file__).resolve().parent
W, H = 1440, 900

STYLES = {
    "strumento-scuro": {
        "bg": "#0E1420", "top": "#131C2A", "panel": "#172232", "raised": "#1D2B3D",
        "field": "#111A28", "border": "#304057", "rule": "#26364B", "text": "#F2F6FC",
        "muted": "#A8B7CB", "subtle": "#8295AE", "accent": "#82B9EB", "accent_ink": "#0E1927",
        "accent_soft": "#233F58", "pb": "#F1B85D", "bad": "#E7837B", "good": "#66C59B",
        "plot": "#8EABF5", "inactive": "#263A4C", "stroke": "#0C1220", "light": "#FFFFFF",
        "label": "STRUMENTO / SCURO", "radius": 12,
    },
    "scheda-chiara": {
        "bg": "#EEEDE7", "top": "#FAFAF7", "panel": "#FFFDF9", "raised": "#F5F5EF",
        "field": "#FFFFFF", "border": "#C8D0CA", "rule": "#DCE1DA", "text": "#1A2C2A",
        "muted": "#5A6B66", "subtle": "#71827B", "accent": "#24675E", "accent_ink": "#FFFFFF",
        "accent_soft": "#DCECE7", "pb": "#B76E24", "bad": "#BB534F", "good": "#227D58",
        "plot": "#24675E", "inactive": "#E1E7E1", "stroke": "#23332F", "light": "#FFFFFF",
        "label": "SCHEDA / CHIARO", "radius": 8,
    },
}


class Svg:
    def __init__(self, colors):
        self.c = colors
        self.parts = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">']

    def add(self, value):
        self.parts.append(value)

    def rect(self, x, y, w, h, fill, stroke=None, radius=0, sw=1):
        self.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" '
                 f'fill="{fill}"' + (f' stroke="{stroke}" stroke-width="{sw}"' if stroke else '') + '/>')

    def line(self, x1, y1, x2, y2, color, sw=1):
        self.add(f'<path d="M{x1} {y1}L{x2} {y2}" fill="none" stroke="{color}" stroke-width="{sw}"/>')

    def path(self, d, fill="none", stroke=None, sw=1.6, opacity=None):
        attrs = f' fill="{fill}"'
        if stroke:
            attrs += f' stroke="{stroke}" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round"'
        if opacity is not None:
            attrs += f' opacity="{opacity}"'
        self.add(f'<path d="{d}"{attrs}/>')

    def circle(self, x, y, r, fill="none", stroke=None, sw=1.6):
        self.add(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}"' +
                 (f' stroke="{stroke}" stroke-width="{sw}"' if stroke else '') + '/>')

    def text(self, x, y, value, size=13, color=None, weight=400, family=None, anchor=None, spacing=None):
        color = color or self.c["text"]
        family = family or "Segoe UI Variable Text, Segoe UI, Arial, sans-serif"
        attrs = f' x="{x}" y="{y}" fill="{color}" font-family="{family}" font-size="{size}" font-weight="{weight}"'
        if anchor:
            attrs += f' text-anchor="{anchor}"'
        if spacing is not None:
            attrs += f' letter-spacing="{spacing}"'
        self.add(f'<text{attrs}>{escape(value)}</text>')

    def icon(self, name, x, y, color=None, scale=1):
        color = color or self.c["muted"]
        self.add(f'<g transform="translate({x} {y}) scale({scale})" fill="none" stroke="{color}" '
                 f'stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">')
        paths = {
            "user": '<circle cx="9" cy="5" r="3"/><path d="M2 17c0-4 3-6 7-6s7 2 7 6"/>',
            "gear": '<circle cx="9" cy="9" r="3"/><path d="M9 0v2M9 16v2M0 9h2M16 9h2M3 3l2 2M13 13l2 2M15 3l-2 2M5 13l-2 2"/>',
            "clock": '<circle cx="9" cy="9" r="7"/><path d="M9 4v5l3 2"/>',
            "target": '<circle cx="9" cy="9" r="7"/><circle cx="9" cy="9" r="3"/>',
            "flag": '<path d="M3 17V2M3 3h12l-3 4 3 4H3"/>',
            "chart": '<path d="M1 16h16M2 13l4-4 3 2 4-6 4 1"/>',
            "search": '<circle cx="7" cy="7" r="5"/><path d="M11 11l5 5"/>',
            "calendar": '<rect x="2" y="3" width="14" height="13" rx="1"/><path d="M2 7h14M6 1v4M12 1v4"/>',
            "trash": '<path d="M3 5h12M6 5V2h6v3M5 5l1 11h6l1-11M8 8v5M10 8v5"/>',
            "copy": '<rect x="5" y="5" width="10" height="11" rx="1"/><path d="M3 12H2V2h10v1"/>',
            "left": '<path d="M12 3L6 9l6 6M6 9h11"/>',
            "right": '<path d="M6 3l6 6-6 6M1 9h11"/>',
            "refresh": '<path d="M15 5a7 7 0 1 0 1 5M15 1v4h-4"/>',
            "more": '<circle cx="3" cy="9" r="1"/><circle cx="9" cy="9" r="1"/><circle cx="15" cy="9" r="1"/>',
            "plus": '<path d="M9 2v14M2 9h14"/>',
            "chevron": '<path d="M3 6l6 6 6-6"/>',
            "pencil": '<path d="M3 15l3-.5L15 5l-3-3-9 9-.5 3.5z"/>',
            "grid": '<rect x="2" y="2" width="5" height="5"/><rect x="11" y="2" width="5" height="5"/><rect x="2" y="11" width="5" height="5"/><rect x="11" y="11" width="5" height="5"/>',
        }
        self.add(paths[name])
        self.add('</g>')

    def finish(self):
        return "\n".join(self.parts + ["</svg>"])


def cube(s, cx, cy, z=1):
    # Three visible 3×3 faces, using the real cube colors as functional preview data.
    def interp(a, b, t):
        return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)

    def face(a, b, c, d, colors):
        def point(u, v):
            top = interp(a, b, u)
            bottom = interp(d, c, u)
            return interp(top, bottom, v)
        for row in range(3):
            for col in range(3):
                pts = [point(col / 3, row / 3), point((col + 1) / 3, row / 3),
                       point((col + 1) / 3, (row + 1) / 3), point(col / 3, (row + 1) / 3)]
                p = " ".join(f"{x:.1f},{y:.1f}" for x, y in pts)
                s.add(f'<polygon points="{p}" fill="{colors[row][col]}" stroke="{s.c["stroke"]}" stroke-width="2"/>')

    x, y = cx, cy
    top = [(x, y), (x + 86*z, y - 35*z), (x + 174*z, y), (x + 88*z, y + 37*z)]
    left = [top[0], top[3], (top[3][0], top[3][1] + 112*z), (top[0][0], top[0][1] + 112*z)]
    right = [top[3], top[2], (top[2][0], top[2][1] + 112*z), left[2]]
    face(*top, [["#F7F7F4", "#E4E8EC", "#F7F7F4"], ["#F7F7F4"] * 3, ["#E8ECEF", "#F7F7F4", "#F7F7F4"]])
    face(*left, [["#1DA66A", "#199B62", "#20AF6D"], ["#20AF6D", "#1DA66A", "#199B62"], ["#199B62", "#20AF6D", "#1DA66A"]])
    face(*right, [["#D83C43", "#E5484D", "#D83C43"], ["#E5484D", "#D83C43", "#E5484D"], ["#D83C43", "#E5484D", "#D83C43"]])


def preview(name, c):
    s = Svg(c)
    R = c["radius"]
    s.rect(0, 0, W, H, c["bg"])
    s.rect(0, 0, W, 58, c["top"])
    s.line(0, 58, W, 58, c["border"])
    # Product mark: cube motif, consistent with the main preview.
    s.path("M28 19L37 15L46 19L37 23Z", "#F7F7F4", c["stroke"], 1)
    s.path("M28 19L37 23V35L28 31Z", "#1DA66A", c["stroke"], 1)
    s.path("M37 23L46 19V31L37 35Z", "#E5484D", c["stroke"], 1)
    s.text(58, 36, "csTimer Pro", 17, c["text"], 700)
    # Primary navigation: modes are separate from the insertion method.
    s.rect(434, 10, 296, 38, c["field"], c["border"], 9)
    s.rect(437, 13, 79, 32, c["accent"], None, 7)
    s.icon("clock", 448, 20, c["accent_ink"], 0.9)
    s.text(471, 35, "Timer", 12, c["accent_ink"], 700)
    s.icon("target", 529, 20, c["muted"], 0.85)
    s.text(552, 35, "Trainer", 12, c["muted"], 600)
    s.icon("flag", 640, 20, c["muted"], 0.85)
    s.text(663, 35, "Gara", 12, c["muted"], 600)
    s.icon("user", 1270, 19, c["muted"], 1)
    s.text(1294, 34, "Profilo", 11, c["muted"])
    s.icon("gear", 1388, 19, c["muted"], 1)

    # Left: event, session, insertion method.
    s.rect(18, 74, 318, 211, c["panel"], c["border"], R)
    s.text(34, 101, "EVENTO", 10, c["subtle"], 700, spacing=1.2)
    s.rect(34, 110, 286, 35, c["field"], c["border"], 7)
    s.text(46, 133, "3×3", 13, c["text"], 650)
    s.icon("chevron", 294, 120, c["muted"], 0.8)
    s.text(34, 166, "SESSIONE", 10, c["subtle"], 700, spacing=1.2)
    s.rect(34, 176, 250, 35, c["field"], c["border"], 7)
    s.text(46, 199, "Sessione 1 (3×3)", 12, c["text"], 500)
    s.icon("chevron", 257, 186, c["muted"], 0.7)
    s.rect(290, 176, 30, 35, c["raised"], c["border"], 7)
    s.icon("plus", 296, 184, c["accent"], 1)
    s.text(34, 231, "INSERIMENTO", 10, c["subtle"], 700, spacing=1.1)
    s.rect(34, 241, 286, 31, c["field"], c["border"], 8)
    s.rect(37, 244, 166, 25, c["accent_soft"], None, 6)
    s.icon("clock", 47, 249, c["accent"], 0.75)
    s.text(66, 261, "Spazio / Stackmat", 11, c["accent"], 650)
    s.text(220, 261, "Manuale", 11, c["muted"])

    # Statistics, with useful rows kept visible.
    s.rect(18, 299, 318, 247, c["panel"], c["border"], R)
    s.text(34, 327, "Statistiche", 14, c["text"], 700)
    s.icon("gear", 299, 312, c["muted"], 0.85)
    s.text(34, 347, "48 solve  ·  media 16.19", 11, c["muted"])
    s.text(42, 373, "", 10, c["muted"])
    s.text(123, 373, "attuale", 10, c["subtle"])
    s.text(235, 373, "migliore", 10, c["subtle"])
    s.line(34, 381, 320, 381, c["rule"])
    rows = [("singolo", "18.76", "12.87"), ("mo3", "17.38", "14.25"),
            ("ao5", "16.07", "15.24"), ("ao12", "16.27", "15.37"), ("ao25", "16.08", "15.82")]
    for i, (label, current, best) in enumerate(rows):
        y = 403 + i * 28
        s.text(42, y, label, 11, c["muted"])
        s.text(123, y, current, 12, c["text"], 700)
        s.text(235, y, best, 12, c["pb"], 650)

    # Times list with quick search and visible rows.
    s.rect(18, 560, 318, 214, c["panel"], c["border"], R)
    s.text(34, 588, "Tempi", 14, c["text"], 700)
    s.text(320, 588, "48 solve", 10, c["muted"], anchor="end")
    s.rect(34, 600, 286, 30, c["field"], c["border"], 6)
    s.icon("search", 43, 607, c["subtle"], 0.7)
    s.text(64, 620, "Cerca tempi…", 11, c["subtle"])
    s.text(40, 650, "#", 10, c["subtle"])
    s.text(92, 650, "tempo", 10, c["subtle"])
    s.text(188, 650, "ao5", 10, c["subtle"])
    s.text(255, 650, "ao12", 10, c["subtle"])
    s.line(34, 657, 320, 657, c["rule"])
    times = [("48", "18.76", "16.07", "16.27"), ("47", "17.38", "15.97", "16.27"),
             ("46", "16.00", "16.01", "15.66"), ("45", "14.83", "15.95", "15.68")]
    for i, row in enumerate(times):
        y = 677 + 24 * i
        if i == 0:
            s.rect(29, 660, 296, 25, c["accent_soft"], None, 4)
        s.text(40, y, row[0], 11, c["muted"])
        s.text(92, y, row[1], 12, c["text"], 700 if i == 0 else 500)
        s.text(188, y, row[2], 11, c["muted"])
        s.text(255, y, row[3], 11, c["muted"])

    # Small chart stays present and links to full chart.
    s.rect(18, 788, 318, 96, c["panel"], c["border"], R)
    s.icon("chart", 34, 806, c["accent"], 0.9)
    s.text(57, 820, "Andamento", 13, c["text"], 700)
    s.text(320, 819, "Apri", 11, c["accent"], 700, anchor="end")
    s.line(36, 860, 318, 860, c["rule"])
    s.path("M36 853L55 833L74 859L93 839L112 852L131 827L150 856L169 838L188 851L207 831L226 854L245 840L264 848L283 828L313 843",
           stroke=c["plot"], sw=2)
    for x, y in [(55, 833), (131, 827), (283, 828)]:
        s.circle(x, y, 3, c["pb"])

    # Center: scramble controls and substantial cube/timer stage.
    s.rect(350, 74, 722, 150, c["panel"], c["border"], R)
    s.text(372, 104, "Scramble 3×3", 14, c["text"], 700)
    s.icon("left", 949, 89, c["muted"], 0.9)
    s.icon("refresh", 981, 89, c["muted"], 0.9)
    s.icon("copy", 1014, 89, c["muted"], 0.9)
    s.rect(370, 119, 680, 77, c["field"], c["rule"], 7)
    s.text(387, 151, "R U R' U' F2 L D2 B' R2 U F' D L2 B", 20, c["text"], 600,
           "Bahnschrift, Segoe UI, Arial, sans-serif")
    s.text(387, 180, "U2 R2 D' F U'", 20, c["text"], 600,
           "Bahnschrift, Segoe UI, Arial, sans-serif")
    s.text(372, 213, "Pronto", 10, c["good"], 700)

    s.rect(350, 238, 722, 490, c["panel"], c["border"], R)
    # Tiny 3×3 grid inset references the puzzle without a decorative gradient.
    for gx in range(0, 3):
        for gy in range(0, 3):
            s.rect(989 + gx * 20, 256 + gy * 20, 16, 16, c["raised"])
    s.text(372, 272, "TIMER", 10, c["subtle"], 700, spacing=1.2)
    cube(s, 425, 369, 1.0)
    s.rect(468, 595, 114, 28, c["field"], c["border"], 14)
    s.rect(527, 598, 52, 22, c["accent_soft"], None, 11)
    s.text(488, 614, "2D", 10, c["muted"])
    s.text(545, 614, "3D", 10, c["accent"], 700)
    s.text(630, 461, "18.76", 109, c["text"], 700,
           "Bahnschrift, Segoe UI, Arial, sans-serif", spacing=-2)
    s.text(648, 502, "Tempo grezzo 18.76", 12, c["muted"])
    s.line(374, 647, 1048, 647, c["rule"])
    s.icon("clock", 375, 671, c["accent"], 0.85)
    s.text(401, 686, "Tieni premuto Spazio per iniziare", 12, c["muted"])
    s.text(1045, 686, "0,3 s", 12, c["subtle"], anchor="end")

    s.rect(350, 742, 722, 142, c["panel"], c["border"], R)
    s.text(372, 773, "Medie correnti", 13, c["text"], 700)
    s.rect(372, 789, 195, 74, c["raised"], c["rule"], 9)
    s.text(390, 815, "ao5", 11, c["muted"])
    s.text(390, 845, "16.07", 26, c["text"], 700)
    s.rect(578, 789, 195, 74, c["raised"], c["rule"], 9)
    s.text(596, 815, "ao12", 11, c["muted"])
    s.text(596, 845, "16.27", 26, c["text"], 700)
    s.icon("chart", 918, 810, c["accent"], 0.8)
    s.text(1048, 828, "Grafico completo", 12, c["accent"], 700, anchor="end")

    # Right: solve inspector and personal overview, preserved instead of removed.
    s.rect(1086, 74, 336, 448, c["panel"], c["border"], R)
    s.text(1106, 105, "Ultima solve", 14, c["text"], 700)
    s.text(1403, 105, "#48 · 3×3", 11, c["muted"], anchor="end")
    s.text(1106, 160, "18.76", 42, c["text"], 700)
    s.text(1108, 181, "nessuna penalità", 11, c["muted"])
    s.rect(1106, 196, 59, 28, c["raised"], c["border"], 6)
    s.text(1136, 215, "+2", 11, c["text"], 600, anchor="middle")
    s.rect(1172, 196, 60, 28, c["raised"], c["border"], 6)
    s.text(1202, 215, "DNF", 11, c["text"], 600, anchor="middle")
    s.icon("trash", 1379, 201, c["muted"], 0.8)
    s.line(1106, 242, 1402, 242, c["rule"])
    s.icon("calendar", 1106, 257, c["subtle"], 0.75)
    s.text(1130, 270, "25 settembre 2026, 18:54", 11, c["muted"])
    s.text(1106, 301, "SCRAMBLE", 10, c["subtle"], 700, spacing=1)
    s.rect(1106, 310, 296, 50, c["field"], c["rule"], 6)
    s.text(1116, 329, "R U R' U' F2 L D2 B' R2", 11, c["text"], 500,
           "Bahnschrift, Segoe UI, Arial, sans-serif")
    s.text(1116, 347, "U F' D L2 B U2…", 11, c["text"], 500,
           "Bahnschrift, Segoe UI, Arial, sans-serif")
    s.text(1106, 386, "COMMENTO", 10, c["subtle"], 700, spacing=1)
    s.rect(1106, 395, 296, 34, c["field"], c["rule"], 6)
    s.text(1117, 417, "Aggiungi un commento…", 11, c["subtle"])
    s.text(1106, 456, "RICOSTRUZIONE", 10, c["subtle"], 700, spacing=1)
    s.rect(1106, 465, 296, 35, c["field"], c["rule"], 6)
    s.text(1117, 488, "Aggiungi le mosse…", 11, c["subtle"])

    s.text(1089, 557, "IL TUO SPAZIO", 11, c["subtle"], 700, spacing=1)
    s.icon("gear", 1383, 542, c["muted"], 0.75)
    s.rect(1086, 570, 160, 78, c["panel"], c["border"], R)
    s.text(1102, 594, "Serie", 11, c["muted"], 650)
    s.text(1102, 623, "24 giorni", 23, c["text"], 700)
    s.rect(1258, 570, 164, 78, c["panel"], c["border"], R)
    s.text(1273, 594, "Rispetto al solito", 11, c["muted"], 650)
    s.text(1273, 622, "12% più lento", 16, c["bad"], 700)
    s.rect(1086, 661, 336, 93, c["panel"], c["border"], R)
    s.icon("grid", 1103, 677, c["accent"], 0.75)
    s.text(1128, 691, "Attività", 12, c["text"], 700)
    s.text(1402, 691, "Apri", 11, c["accent"], 700, anchor="end")
    for col in range(34):
        for row in range(4):
            active = col >= 26 and ((col + row) % 4 != 0)
            s.rect(1104 + col * 8.5, 708 + row * 8.5, 6, 6,
                   c["accent"] if active else c["inactive"], None, 1.5)
    s.rect(1086, 768, 336, 116, c["panel"], c["border"], R)
    s.icon("target", 1103, 784, c["accent"], 0.8)
    s.text(1128, 799, "Obiettivo", 12, c["text"], 700)
    s.text(1402, 799, "Gestisci", 11, c["accent"], 700, anchor="end")
    s.text(1104, 827, "Sub 15 ao5 · 7/10 sessioni", 12, c["muted"])
    s.rect(1104, 843, 297, 8, c["inactive"], None, 4)
    s.rect(1104, 843, 208, 8, c["accent"], None, 4)
    s.text(1104, 870, "70% completato", 10, c["subtle"])

    return s.finish()


def main():
    app = QGuiApplication([])
    for name, colors in STYLES.items():
        svg = preview(name, colors)
        svg_path = ROOT / f"{name}.svg"
        svg_path.write_text(svg, encoding="utf-8")
        renderer = QSvgRenderer(str(svg_path))
        if not renderer.isValid():
            raise RuntimeError(f"Invalid SVG: {svg_path}")
        image = QImage(W, H, QImage.Format.Format_ARGB32_Premultiplied)
        image.fill(0)
        painter = QPainter(image)
        renderer.render(painter)
        painter.end()
        if not image.save(str(ROOT / f"{name}.png")):
            raise RuntimeError(f"Could not save {name}.png")
        print(name)
    del app


if __name__ == "__main__":
    main()
