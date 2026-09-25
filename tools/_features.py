from pathlib import Path
p=Path('cstimerpro/ui/main_window.py'); s=p.read_text(encoding='utf-8')
s=s.replace('case_channel(case, self.settings["training_top"])', 'case_channel(case, self.settings["training_top"], self.settings["training_front"])')
s=s.replace('"large_view_mode", "training_pick", "training_top",', '"large_view_mode", "training_pick", "training_top", "training_front", "language",')
p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/settings_dialog.py'); s=p.read_text(encoding='utf-8')
a=s.index('        f.addRow("Scramble dei casi"'); b=s.index('        f.addRow("", self._hint("OLL',a)
s=s[:a]+'''        from ..orientation import COLORS, fronts
        top = QComboBox()
        front = QComboBox()
        for key, label in COLORS.items():
            top.addItem(label, key)
        top.setCurrentIndex(top.findData(self.s["training_top"]))

        def fill_front():
            front.blockSignals(True)
            front.clear()
            for key in fronts(top.currentData()):
                front.addItem(COLORS[key], key)
            i = front.findData(self.s["training_front"])
            front.setCurrentIndex(max(0, i))
            front.blockSignals(False)

        def orient():
            allowed = fronts(top.currentData())
            chosen = self.s["training_front"]
            self.s.update_from({"training_top": top.currentData(),
                                "training_front": chosen if chosen in allowed else allowed[0]})
            fill_front()

        fill_front()
        top.currentIndexChanged.connect(orient)
        front.currentIndexChanged.connect(lambda: self.s.set("training_front", front.currentData()))
        f.addRow("Colore sopra", top)
        f.addRow("Colore davanti", front)
        f.addRow("", self._hint("La faccia risolta o F2L rimane sotto. Scegli due colori adiacenti; "
                                "anteprima e disegni dei casi seguono questo orientamento."))
''' + s[b:]; p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/profile_pages.py'); s=p.read_text(encoding='utf-8')
s=s.replace('        self.period_label = title_label("", 3)', '        self.period_label = QPushButton()\n        self.period_label.setProperty("ghost", True)\n        self.period_label.setToolTip("Scegli una data")\n        self.period_label.clicked.connect(self._pick_date)')
s=s.replace('        self.period_label.setAlignment(Qt.AlignmentFlag.AlignCenter)\n', '')
s=s.replace('        period_row.addWidget(self.period_label, 1)', '        period_row.addWidget(self.period_label)')
s=s.replace('        period_row.addWidget(today)', '        period_row.addWidget(today)\n        period_row.addStretch(1)')
pos=s.index('    def set_period(self, kind: str, start: datetime):')
s=s[:pos]+'''    def _pick_date(self):
        dialog = QDialog(self)
        dialog.setWindowTitle("Scegli il giorno")
        layout = QVBoxLayout(dialog)
        calendar = QCalendarWidget()
        calendar.setMaximumDate(QDate.currentDate())
        calendar.setSelectedDate(QDate(self.start.year, self.start.month, self.start.day))
        layout.addWidget(calendar)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        buttons.accepted.connect(dialog.accept)
        buttons.rejected.connect(dialog.reject)
        calendar.activated.connect(lambda _: dialog.accept())
        layout.addWidget(buttons)
        if dialog.exec() == QDialog.DialogCode.Accepted:
            self.set_period(self.kind, datetime.combine(calendar.selectedDate().toPyDate(), datetime.min.time()))

''' + s[pos:]
s=s.replace('self.seg = Segmented([("week", "Settimana", None), ("month", "Mese", None), ("year", "Anno", None)],', 'self.seg = Segmented([("day", "Giorno", None), ("week", "Settimana", None), ("month", "Mese", None), ("year", "Anno", None)],')
s=s.replace('{"week": 11, "month": 45, "year": 550}', '{"day": 1.5, "week": 11, "month": 45, "year": 550}')
s=s.replace('{"week": (7 * 86400, "a settimana")', '{"day": (86400, "al giorno"), "week": (7 * 86400, "a settimana")')
s=s.replace('        if self.kind == "week":\n            return A.period_label', '        if self.kind == "day":\n            return A.period_label("day", st)\n        if self.kind == "week":\n            return A.period_label')
s=s.replace('(30 if self.kind != "week" else 15)', '({"day": 5, "week": 15}.get(self.kind, 30))')
s=s.replace('{"week": "SOLVE PER SETTIMANA"', '{"day": "SOLVE PER GIORNO", "week": "SOLVE PER SETTIMANA"')
s=s.replace("{'SETTIMANA' if self.kind == 'week' else 'MESE' if self.kind == 'month' else 'ANNO'}", "{'GIORNO' if self.kind == 'day' else 'SETTIMANA' if self.kind == 'week' else 'MESE' if self.kind == 'month' else 'ANNO'}")
a=s.index('class TrendPage'); b=s.index('class ComparePage'); part=s[a:b]
part=part.replace('        self._rolling_key = None', '        self._rolling_pb = {}\n        self._rolling_key = None',1)
part=part.replace('        v.addStretch(1)\n\n    def _set_kind', '        v.addStretch(1)\n        self._job = LatestJob(self, overlay=True, background=win.main.settings.color("bg"))\n\n    def _set_kind',1)
part=part.replace('        pb = {"single": pb_set(ed.vals)}\n        pb.update({k: pb_set(a) for k, a in lines.items()})', '        pb = self._rolling_pb')
old='''    def refresh(self):
        win = self.win
        th = win.theme'''
new='''    def refresh(self):
        ed, kind, millis = self.win.ed(), self.kind, self.win.millis
        if ed is None:
            return
        keys = [(id(ed), k, millis) for k in dict.fromkeys((kind, "month"))]
        cached = {key: self._group_cache[key] for key in keys if key in self._group_cache}

        def work():
            groups = {key: cached[key] if key in cached else A.group_stats(ed, key[1], millis) for key in keys}
            pb = {"single": pb_set(ed.vals)}
            pb.update({k: pb_set(ed.avgs[k]) for k in ("ao5", "ao12", "ao50", "ao100")})
            return groups, pb

        def done(result):
            self._group_cache.update(result[0])
            self._rolling_pb = result[1]
            self._render()
        self._job.run(work, done)

    def _render(self):
        win = self.win
        th = win.theme'''
assert old in part;part=part.replace(old,new,1);s=s[:a]+part+s[b:]
a=s.index('class ActivityPage');part=s[a:]
part=part.replace('        v.addStretch(1)\n\n    def refresh(self):', '        v.addStretch(1)\n        self._job = LatestJob(self, overlay=True, background=win.main.settings.color("bg"))\n\n    def refresh(self):',1)
start=part.index('    def refresh(self):');end=part.index('        self.heat.set_data',start)
part=part[:start]+'''    def refresh(self):
        win = self.win
        all_ed, ed, data, events = win.data["all"], win.ed(), win.data, tuple(win.events)
        y, today = self.year.currentData(), date.today()
        first, last = (date(y, 1, 1), date(y, 12, 31)) if y else (today - timedelta(days=364), today)
        o0, o1 = first.toordinal(), last.toordinal()

        def work():
            counts = A.daily_counts(all_ed)
            details = {}
            for ev in events:
                for o, n in A.daily_counts(data[ev]).items():
                    if o0 <= o <= o1:
                        details.setdefault(o, []).append(f"{get_event(ev).short_name}\\t{n}")
            perf = None if ed is None else (A.relative_performance(ed, ed.weekdays, 7),
                                           A.relative_performance(ed, ed.hours, 24))
            return counts, details, perf
        self._job.run(work, lambda result: self._render_activity(result, y, today, first, last))

    def _render_activity(self, result, y, today, first, last):
        win, th = self.win, self.win.theme
        all_ed = win.data["all"]
        o0, o1 = first.toordinal(), last.toordinal()
        counts, details, perf = result
''' + part[end:]
part=part.replace('            rw = A.relative_performance(ed, ed.weekdays, 7)\n            rh = A.relative_performance(ed, ed.hours, 24)', '            rw, rh = perf');s=s[:a]+part
p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/profile.py');s=p.read_text(encoding='utf-8')
s=s.replace('        self.stack = QStackedWidget()\n', '        self.stack = QStackedWidget()\n        self._page_skeleton = Skeleton()\n        self.stack.addWidget(self._page_skeleton)\n        self._navigation_id = 0\n')
a=s.index('        self._ensure_page(key)\n',s.index('    def show_page'));b=s.index('\n    def _event_changed',a)
s=s[:a]+'''        self._navigation_id += 1
        request = self._navigation_id
        self.nav.set_value(key)
        self.stack.setCurrentWidget(self._page_skeleton)

        def open_page():
            if self._closed or request != self._navigation_id:
                return
            page = self._ensure_page(key)
            self.stack.setCurrentWidget(page)
            page.refresh()
        QTimer.singleShot(16, open_page)
''' + s[b:];p.write_text(s,encoding='utf-8')
