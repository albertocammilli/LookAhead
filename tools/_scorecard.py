from pathlib import Path
p=Path('cstimerpro/competition.py');s=p.read_text(encoding='utf-8');s=s.replace('    challenge: str = ""', '    group: str = ""\n    competitor_id: str = ""\n    challenge: str = ""');p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/competition.py');s=p.read_text(encoding='utf-8')
s=s.replace('                 parent=None):', '                 parent=None, group: str = "", competitor_id: str = ""):',1)
s=s.replace('        self.target = target\n', '        self.target = target\n        self.group, self.competitor_id = group, competitor_id\n',1)
s=s.replace('self.competitor, self.cutoff, self.limit, list(self.attempts))', 'self.competitor, self.cutoff, self.limit, list(self.attempts),\n                       group=self.group, competitor_id=self.competitor_id)')
s=s.replace('        self.competitor = QLineEdit(competitor)', '        self.competitor = QLineEdit(competitor)\n        self.group = QLineEdit()\n        self.competitor_id = QLineEdit()\n        self.group.setPlaceholderText("facoltativo")\n        self.competitor_id.setPlaceholderText("facoltativo")')
s=s.replace('        form.addRow("Concorrente", self.competitor)', '        form.addRow("Gruppo", self.group)\n        form.addRow("ID concorrente", self.competitor_id)\n        form.addRow("Concorrente", self.competitor)')
s=s.replace('                           competitor=self.competitor.text().strip(),', '                           competitor=self.competitor.text().strip(),\n                           group=self.group.text().strip(), competitor_id=self.competitor_id.text().strip(),')
a=s.index('def paint_scorecard(');b=s.index('\n\nclass ScorecardView',a)
s=s[:a]+'''def paint_scorecard(p: QPainter, rect: QRectF, rnd: K.Round, sep: str = "."):
    """Printable scorecard, matching the supplied ruled form. Coordinates are in 1000 units."""
    p.save()
    p.translate(rect.left(), rect.top())
    p.scale(rect.width() / 1000, rect.height() / (1000 * SCORECARD_RATIO))
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.fillRect(QRectF(0, 0, 1000, 1310), QColor("white"))
    ink, muted = QColor("#111111"), QColor("#777777")
    left, width = 65, 880

    def text(x, y, w, h, value, size=18, bold=False, align=Qt.AlignmentFlag.AlignLeft,
             color=ink, wrap=False, mono=False):
        f = QFont("Consolas" if mono else "Arial")
        f.setPixelSize(size)
        f.setBold(bold)
        flags = int(align | Qt.AlignmentFlag.AlignVCenter)
        if wrap:
            flags |= int(Qt.TextFlag.TextWordWrap)
        # Long names and long puzzle scrambles must remain inside their cells.
        while True:
            p.setFont(f)
            bounds = p.boundingRect(QRectF(x, y, w, 10000), flags, value)
            if (bounds.height() <= h and bounds.width() <= w) or f.pixelSize() <= 9:
                break
            f.setPixelSize(f.pixelSize() - 1)
        p.setPen(color)
        p.drawText(QRectF(x, y, w, h), flags, value)

    def line(x, y, x2, y2, weight=1.6, color=ink):
        p.setPen(QPen(color, weight))
        p.drawLine(QPointF(x, y), QPointF(x2, y2))

    def box(x, y, w, h, weight=1.8):
        p.setPen(QPen(ink, weight))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRect(QRectF(x, y, w, h))

    def field(label, value, x, y, w, label_w):
        text(x, y, label_w, 30, label)
        line(x + label_w, y + 28, x + w, y + 28, 0.9)
        text(x + label_w + 6, y, w - label_w - 8, 27, value, 17)

    text(left, 19, width, 34, "Scorecard", 29, True, Qt.AlignmentFlag.AlignCenter)
    format_name = "Media di 5" if rnd.fmt == "ao5" else "Migliore di 3"
    text(left, 54, width, 23, f"Formato: {format_name}", 16, align=Qt.AlignmentFlag.AlignCenter, color=muted)
    field("Gara", rnd.name, left, 82, width, 111)
    field("Evento", get_event(rnd.event).name, left, 121, 396, 63)
    field("Turno", rnd.round_name, 478, 121, 221, 64)
    field("Gruppo", rnd.group, 716, 121, 229, 64)
    box(left, 163, 124, 33)
    text(left + 5, 164, 114, 12, "ID", 12, color=muted)
    text(left + 5, 175, 114, 19, rnd.competitor_id, 15)
    box(200, 163, 745, 33)
    text(205, 164, 735, 12, "Nome", 12, color=muted)
    text(205, 175, 735, 19, rnd.competitor, 16)

    x1, x2 = left + 57, 765
    head_y, body_y, body_h = 212, 238, 715
    p.fillRect(QRectF(left, head_y, width, 26), QColor("#eeeeee"))
    box(left, head_y, width, body_h + 26)
    line(left, body_y, left + width, body_y)
    text(left, head_y, 57, 26, "#", 16, True, Qt.AlignmentFlag.AlignCenter)
    text(x1, head_y, x2 - x1, 26, "Scramble", 16, True, Qt.AlignmentFlag.AlignCenter)
    text(x2, head_y, left + width - x2, 26, "Risultato", 16, True, Qt.AlignmentFlag.AlignCenter)
    for x in (x1, x2):
        line(x, body_y, x, body_y + body_h)
    values = rnd.values()
    trimmed = set()
    if rnd.fmt == "ao5" and len(values) == 5:
        order = sorted(range(5), key=lambda i: (values[i], i))
        trimmed = {order[0], order[-1]}

    def attempt_row(label, y, h, attempt=None, trim=False):
        text(left, y, 57, h, label, 22, True, Qt.AlignmentFlag.AlignCenter)
        if attempt is None:
            line(x1 + 8, y + h / 2, x2 - 8, y + h / 2, 0.7, QColor("#cccccc"))
            return
        text(x1 + 10, y + 10, x2 - x1 - 20, h - 20, attempt.scramble, 17, wrap=True, mono=True)
        value = K.format_result(attempt.value, sep)
        if attempt.penalty == PEN_PLUS2 and math.isfinite(attempt.value):
            value += "+"
        if trim:
            value = f"({value})"
        if attempt.extra:
            value += f"  [{attempt.extra}]"
        text(x2 + 6, y + 8, left + width - x2 - 12, h - 16, value, 23, True, Qt.AlignmentFlag.AlignCenter, wrap=True)

    n = K.ATTEMPTS[rnd.fmt]
    row_h = body_h / n
    for i in range(n):
        y = body_y + i * row_h
        if i:
            line(left, y, left + width, y)
        attempt_row(str(i + 1), y, row_h, rnd.attempts[i] if i < len(rnd.attempts) else None, i in trimmed)
    text(left, 956, width, 20, "Tentativo extra", 13, color=muted)
    extras = [a for a in rnd.attempts if a.extra]
    extra_h = 143 / max(1, len(extras))
    box(left, 976, width, 143)
    for x in (x1, x2):
        line(x, 976, x, 1119)
    for i, attempt in enumerate(extras or [None]):
        y = 976 + i * extra_h
        if i:
            line(left, y, left + width, y)
        attempt_row(attempt.extra if attempt else "E", y, extra_h, attempt)

    result = K.round_result(rnd.fmt, values, rnd.cutoff)
    best = K.format_result(result["best"], sep) if values else ""
    worst = K.format_result(max(values), sep) if values else ""
    final = (K.format_result(result["average"], sep) if result["average"] is not None else "") if rnd.fmt == "ao5" else best
    for x, label, value, bold in ((left, "Migliore", best, False), (365, "Peggiore", worst, False),
                                  (665, "Ao5" if rnd.fmt == "ao5" else "Migliore di 3", final, True)):
        box(x, 1150, 280, 77, 2.5 if bold else 1.8)
        text(x + 6, 1154, 268, 18, label, 14, bold, color=ink if bold else muted)
        text(x + 10, 1174, 260, 45, value, 29, bold)
    limit = limit_text(rnd.limit) or "________"
    cutoff = limit_text(rnd.cutoff) or "________"
    text(left, 1230, width, 22, f"Tempo limite: {limit}    Cutoff: {cutoff}    Penalità: +2 / DNF / DNS", 13, color=muted)
    p.restore()


SCORECARD_RATIO = 1.31
''' + s[b:]
s=s.replace('from PyQt6.QtCore import QMarginsF, QObject, QRectF', 'from PyQt6.QtCore import QMarginsF, QObject, QPointF, QRectF')
s=s.replace('PDF (A5)', 'PDF (A4)').replace('QPageSize.PageSizeId.A5', 'QPageSize.PageSizeId.A4')
s=s.replace('QRectF((page.width() - w) / 2, 0, w, w * SCORECARD_RATIO)', 'QRectF((page.width() - w) / 2, (page.height() - w * SCORECARD_RATIO) / 2, w, w * SCORECARD_RATIO)')
p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/main_window.py');s=p.read_text(encoding='utf-8');s=s.replace('values["round_name"], values["competitor"], values["target"], parent=self)', 'values["round_name"], values["competitor"], values["target"], parent=self,\n                                     group=values.get("group", ""), competitor_id=values.get("competitor_id", ""))');p.write_text(s,encoding='utf-8')
