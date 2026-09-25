"""Pagine del Profilo: Riepilogo del periodo, Record, Andamento, Confronto e Attività."""

from __future__ import annotations

from cstimerpro.i18n import qt_locale_name

from cstimerpro.i18n import tr

import math
from datetime import date, datetime, timedelta
from typing import TYPE_CHECKING

import numpy as np
from PyQt6.QtCore import QDate, QLocale, Qt, pyqtSignal
from PyQt6.QtGui import QColor
from PyQt6.QtWidgets import (QBoxLayout, QCalendarWidget, QComboBox, QDialog, QDialogButtonBox, QFrame,
                             QHBoxLayout, QLabel, QPushButton, QToolButton, QVBoxLayout, QWidget)

from .. import analysis as A
from .. import insights as I
from ..events import EVENT_ORDER, get_event
from ..progress import STREAK_LEVELS, streak_color
from ..stats import pb_set
from ..timefmt import PEN_PLUS2, format_pct as pct
from .charts import (BarChart, CalendarHeatmap, ChartSeries, HistGroup, HistogramChart, SessionChart,
                     TimeLineChart, TimeSeries, fmt_count, fmt_date, fmt_trend)
from .loading import LatestJob
from .personal import Flame
from .profile_widgets import (StatTile, chart_panel, day_text, fill_table, heading, make_table, plural,
                              responsive_row, scroll_page, span_text, title_label)
from .session_chart import MetricPills, TrendPill
from .stage import Segmented
from .widgets import panel

if TYPE_CHECKING:
    from .profile import ProfileWindow

MAIN_KINDS = ("single", "mo3", "ao5", "ao12")          # i record "da gara"
LONG_KINDS = ("ao50", "ao100", "ao1000")               # medie lunghe: migliorano a piccoli passi


def _markup(text: str) -> str:
    """"**grassetto**" delle frasi -> HTML (il testo è nostro, niente da sfuggire)."""
    parts = text.split("**")
    return "".join(f"<b>{t}</b>" if i % 2 else t for i, t in enumerate(parts))


# ================================================================================ riepilogo del periodo
class SummaryPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        self.kind = "month"
        self.start = A.period_start("month", datetime.now())
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        ctrl_host = QWidget()
        ctrl = QBoxLayout(QBoxLayout.Direction.TopToBottom, ctrl_host)
        ctrl.setContentsMargins(0, 0, 0, 0)
        ctrl.setSpacing(8)
        self._ctrl_layout = ctrl
        period_row = QHBoxLayout()
        self.seg = Segmented([("day", tr('Giorno'), None), ("week", tr('Settimana'), None), ("month", tr('Mese'), None),
                              ("year", tr('Anno'), None)], compact=True)
        for b in self.seg.buttons.values():
            b.setMinimumWidth(0)
        self.seg.set_value(self.kind)
        self.seg.changed.connect(self._switch_kind)
        ctrl.addWidget(self.seg)
        self.btn_prev = QToolButton()
        self.btn_next = QToolButton()
        for b, txt, d in ((self.btn_prev, "‹", -1), (self.btn_next, "›", 1)):
            b.setText(txt)
            b.setFixedSize(38, 34)
            f = b.font()
            f.setPointSizeF(f.pointSizeF() + 6)
            b.setFont(f)
            b.setToolTip(tr('Periodo precedente') if d < 0 else tr('Periodo successivo'))
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.clicked.connect(lambda _=False, k=d: self.set_period(self.kind, A.shift_period(self.kind, self.start, k)))
        period_row.addWidget(self.btn_prev)
        self.period_label = QPushButton()
        self.period_label.setProperty("ghost", True)
        self.period_label.setToolTip(tr('Scegli una data'))
        self.period_label.clicked.connect(self._pick_date)
        self.period_label.setMinimumWidth(0)
        period_row.addWidget(self.period_label)
        period_row.addWidget(self.btn_next)
        today = QPushButton(tr('Oggi'))
        today.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        today.clicked.connect(lambda: self.set_period(self.kind, A.period_start(self.kind, datetime.now())))
        period_row.addWidget(today)
        period_row.addStretch(1)
        ctrl.addLayout(period_row)
        outer.addWidget(ctrl_host)
        outer.addSpacing(8)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)

        # riquadri: il dato principale del periodo, subito sotto la navigazione
        self.t_solves = StatTile(tr('SOLVE'))
        self.t_time = StatTile(tr('TEMPO DI CUBO'))
        self.t_days = StatTile(tr('GIORNI ATTIVI'))
        self.t_pb = StatTile(tr('RECORD BATTUTI'))
        self.t_mean = StatTile(tr('MEDIA'))
        responsive_row(v, [self.t_solves, self.t_time, self.t_days, self.t_pb, self.t_mean], 5, 150)

        # frasi di riepilogo: solo quello che riquadri e tabelle non dicono già
        hp = self.notes_panel = panel()
        hl = QVBoxLayout(hp)
        hl.setContentsMargins(20, 16, 20, 16)
        hl.setSpacing(6)
        self.lead = heading("")
        hl.addWidget(self.lead)
        self.bullets = QLabel()
        self.bullets.setTextFormat(Qt.TextFormat.RichText)
        self.bullets.setWordWrap(True)
        f = self.bullets.font()
        f.setPointSizeF(f.pointSizeF() + 1.5)
        self.bullets.setFont(f)
        hl.addWidget(self.bullets)
        v.addWidget(hp)

        # cosa dicono i dati: abitudini, fatica, progressi, fasi e casi
        ip = panel()
        il = QVBoxLayout(ip)
        il.setContentsMargins(20, 14, 20, 14)
        il.setSpacing(4)
        self.insights_head = heading(tr('COSA DICONO I TUOI DATI'))
        il.addWidget(self.insights_head)
        self.insights = QLabel()
        self.insights.setTextFormat(Qt.TextFormat.RichText)
        self.insights.setWordWrap(True)
        il.addWidget(self.insights)
        v.addWidget(ip)

        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        tl.addWidget(heading(tr('PER EVENTO')))
        self.ev_table = make_table([tr('Evento'), "Solve", tr('Media'), tr('Mediana'), "σ", tr('Singolo'), "ao5", "ao12",
                                    tr('vs solito'), "PB"])
        tl.addWidget(self.ev_table)
        tl.addStretch(1)
        self.activity = BarChart()
        self.activity.set_theme(win.theme)
        responsive_row(v, [tp, chart_panel(tr('ATTIVITÀ NEL PERIODO'), self.activity, 220)], 2, 425)

        self.hist = HistogramChart()
        self.hist.set_theme(win.theme)
        self.hist.fmt = win.fmt
        self.hist_panel = chart_panel(tr('DISTRIBUZIONE: PERIODO E SOLITO'), self.hist, 250)
        pp = panel()
        pl = QVBoxLayout(pp)
        pl.setContentsMargins(14, 10, 14, 12)
        pl.addWidget(heading(tr('RECORD BATTUTI NEL PERIODO')))
        self.pb_table = make_table([tr('Evento'), tr('Categoria'), tr('Record'), tr('Prima del periodo'), tr('Guadagno'), tr('Volte'),
                                    tr('Ultimo')])
        pl.addWidget(self.pb_table)
        self.pb_empty = QLabel(tr('Nessun nuovo record in questo periodo.'))
        self.pb_empty.setProperty("hint", True)
        pl.addWidget(self.pb_empty)
        pl.addStretch(1)
        responsive_row(v, [self.hist_panel, pp], 2, 425)
        v.addStretch(1)
        self._job = LatestJob(self, overlay=True, background=win.main.settings.color("bg"))

    def resizeEvent(self, event):
        super().resizeEvent(event)
        direction = (QBoxLayout.Direction.LeftToRight if self.width() >= 1100 else
                     QBoxLayout.Direction.TopToBottom)
        if self._ctrl_layout.direction() != direction:
            self._ctrl_layout.setDirection(direction)

    @staticmethod
    def _pb_count(pbs) -> str:
        n_main = sum(1 for r in pbs if r.kind in MAIN_KINDS)
        n_long = len(pbs) - n_main
        if not pbs:
            return "-"
        return f"{n_main}" + (f" (+{n_long})" if n_long else "")

    def _switch_kind(self, kind: str):
        # si resta sul periodo che contiene oggi, se era quello mostrato
        now = datetime.now()
        cur = self.start <= now < A.shift_period(self.kind, self.start, 1)
        self.set_period(kind, now if cur else self.start)

    def _pick_date(self):
        dialog = QDialog(self)
        dialog.setWindowTitle(tr('Scegli il giorno'))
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

    def set_period(self, kind: str, start: datetime):
        self.kind = kind
        self.start = A.period_start(kind, start)
        self.seg.set_value(kind)
        self.refresh()

    def refresh(self):
        win = self.win
        data, kind, start, millis, pbs = win.data, self.kind, self.start, win.millis, win.pbs
        views, event, fmt = win.views, win.event, win.fmt
        self.lead.setText("")
        self.bullets.setText("")
        self.insights.setText("")

        def work():
            report = A.period_report(data, kind, start, millis, pbs=pbs)
            ed = data.get(event)
            found = []
            if ed is not None and ed.n:
                found = I.habits(ed) + I.progress_insights(ed, kind, start, millis, fmt)
            end = A.shift_period(kind, start, 1)
            found += I.special_insights(views, event, start.timestamp(), end.timestamp(), fmt)
            return report, found

        self._job.run(work, lambda result: (self._render_report(result[0]), self._render_insights(result[1])))

    def _render_insights(self, found: list):
        """Le frasi per famiglia, dalle più forti (al massimo 4 per famiglia)."""
        th = self.win.theme
        colors = {"good": th.good.name(), "bad": th.bad.name(), "neutral": th.accent.name()}
        muted = th.muted.name()
        self.insights_head.setText(tr('COSA DICONO I TUOI DATI  ·  {0}', f'{get_event(self.win.event).name.upper()}'))
        blocks = []
        for family, title in I.FAMILIES.items():
            items = sorted((x for x in found if x.family == family), key=lambda x: -x.weight)[:4]
            if not items:
                continue
            # una riga per frase, con la barretta del colore (buona, da migliorare, neutra)
            rows = "".join(
                f"<p style='margin:0 0 4px 0'><span style='background-color:{colors[x.tone]}'>&nbsp;</span>"
                f"&nbsp;&nbsp;{_markup(x.text)}</p>" for x in items)
            blocks.append(f"<p style='color:{muted}; font-weight:700; margin:8px 0 5px 0'>{title.upper()}</p>{rows}")
        self.insights.setText("".join(blocks) if blocks else
                              tr("<span style='color:{0}'>Servono più solve per trovare abitudini affidabili: le frasi compaiono solo quando le differenze sono chiare.</span>", f'{muted}'))

    def _render_report(self, rep):
        win = self.win
        th = win.theme
        F = win.fmt
        now = datetime.now()
        self.btn_next.setEnabled(rep["end"] <= now)
        label = rep["label"]
        self.period_label.setText(label[:1].upper() + label[1:])
        cur = rep["is_current"]
        lead = {"day": tr('Oggi hai'), "week": tr('Questa settimana hai'), "month": tr('Questo mese hai'),
                "year": tr("Quest'anno hai")}[self.kind] if cur else {
            "day": tr('Il {0} {1} hai', f'{self.start.day}', f'{A.MONTHS[self.start.month - 1]}'),
            "week": tr('Nella settimana {0} hai', f'{label}'), "month": tr('A {0} hai', f'{label}'), "year": tr('Nel {0} hai', f'{label}')}[self.kind]
        if self.kind == "day" and self.start.date() == (now - timedelta(days=1)).date():
            lead = tr('Ieri hai')
        evs = rep["events"]
        main_ev = win.event if win.event in evs and evs[win.event]["n"] else A.main_event(rep)
        b = []
        acc = th.text.name()
        good, bad = th.good.name(), th.bad.name()

        def B(x):
            return f"<b style='color:{acc}'>{x}</b>"

        # solve, tempo, giorni, record, media e confronto con il solito stanno nei riquadri e
        # nelle tabelle: qui solo quello che aggiungono le frasi
        if rep["n"] == 0:
            self.lead.setText(lead.replace(tr(' hai'), ":").replace(tr('Oggi:'), tr('Oggi')) + tr(' nessuna solve'))
            msg = tr('Nessuna solve in questo periodo.')
            if rep["prev_n"]:
                msg += tr(' Nel periodo precedente ({0}) ne avevi fatte {1}.', f"{rep['prev_label']}", f"{fmt_count(rep['prev_n'])}")
            self.bullets.setText(msg)
        else:
            self.lead.setText(tr('DA NOTARE'))
            for ev in [e for e in EVENT_ORDER if e in evs]:
                p = evs[ev]
                d = p["describe"]
                if d["ok"] < 5:
                    continue
                name = get_event(ev).name
                if math.isfinite(p["vs_base"]) and p["below_base"]:
                    b.append(tr('sul {0} {1} sotto la tua media abituale ({2})', f'{name}',
                                f"{B(fmt_count(p['below_base']) + tr(' solve'))}",
                                f"{pct(p['below_base'] / max(1, d['ok']) * 100)}"))
                if math.isfinite(p["sd_vs_base"]) and abs(p["sd_vs_base"]) >= 3 and d["ok"] >= 10:
                    reg = p["sd_vs_base"] > 0
                    b.append(tr('sul {0} sei stato {1} {2} del solito (σ {3} contro {4})', f'{name}', f"{B(pct(abs(p['sd_vs_base'])))}", f"{(tr('più costante') if reg else tr('meno costante'))}", f"{F(d['sd'])}", f"{F(p['base_sd'])}"))
            if rep["busiest_day"] and self.kind != "day":
                o, n = rep["busiest_day"]
                b.append(tr('giornata più attiva: {0} con {1} solve', f'{B(day_text(o))}', f'{fmt_count(n)}'))
            dnf = sum(p["describe"]["dnf"] for p in evs.values())
            p2 = sum(p["describe"]["plus2"] for p in evs.values())
            if dnf or p2:
                b.append(f"DNF: {dnf} ({pct(dnf / rep['n'] * 100)}), +2: {p2}")
            # la serie attuale è già nell'intestazione del Profilo
            self.bullets.setText("<ul style='margin-left:-18px; line-height:150%'>"
                                 + "".join(f"<li style='margin-bottom:4px'>{x}</li>" for x in b) + "</ul>")
        self.notes_panel.setVisible(rep["n"] == 0 or bool(b))

        # riquadri
        prev_n = rep["prev_n"]
        d_n = (rep["n"] - prev_n) / prev_n * 100 if prev_n else math.nan
        self.t_solves.set(fmt_count(rep["n"]), tr('{0} vs periodo precedente', f'{pct(d_n, sign=True)}')
                          if prev_n else "", None if not prev_n else d_n >= 0, tr('prima: {0}', f'{fmt_count(prev_n)}'), th)
        self.t_time.set(span_text(rep["time"]), "", None, tr('prima: {0}', f"{span_text(rep['prev_time'])}"), th)
        n_days = (rep["end"] - rep["start"]).days
        self.t_days.set(f"{rep['days_active']} / {n_days}" if self.kind != "day" else
                        ("sì" if rep["days_active"] else "no"), "", None,
                        plural(rep["sessions"], tr('sessione usata'), tr('sessioni usate')), th)
        all_pbs = [r for p in evs.values() for r in p["pbs"]]
        n_main = sum(1 for r in all_pbs if r.kind in MAIN_KINDS)
        n_long = len(all_pbs) - n_main
        kinds = sorted({r.kind for r in all_pbs if r.kind in MAIN_KINDS}, key=A.PB_KINDS.index)
        sub = ", ".join(A.KIND_LABELS[k] for k in kinds) or tr('singolo, mo3, ao5, ao12: nessuno')
        if n_long:
            sub += tr('  ·  più {0} sulle medie lunghe', f'{n_long}')
        self.t_pb.set(fmt_count(n_main), "", None, sub, th, caption=tr('RECORD BATTUTI'))
        if main_ev and main_ev in evs:
            p = evs[main_ev]
            d = p["describe"]
            vs = p["vs_base"]
            self.t_mean.set(F(d["mean"]), (tr('{0} {1} del solito', f'{pct(vs)}', f"{(tr('meglio') if vs >= 0 else tr('peggio'))}")
                                           if math.isfinite(vs) else ""), None if not math.isfinite(vs) else vs >= 0,
                            tr('solito {0}', f"{F(p['base_mean'])}") if math.isfinite(p["base_mean"]) else "", th,
                            caption=tr('MEDIA {0}', f'{get_event(main_ev).short_name.upper()}'))
        else:
            self.t_mean.set("-", "", None, "", th, caption=tr('MEDIA'))

        # tabella per evento
        rows, colors = [], {}
        for ev in [e for e in EVENT_ORDER if e in evs]:
            p = evs[ev]
            d = p["describe"]
            if p["n"] == 0:
                continue
            vs = p["vs_base"]
            r = len(rows)
            if d["ok"] < 5:
                vs = math.nan
            rows.append([get_event(ev).short_name, fmt_count(p["n"]), F(d["mean"]), F(d["median"]), F(d["sd"]),
                         F(d["best"]), F(p["ao5_best"]), F(p["ao12_best"]),
                         pct(vs, sign=True) if math.isfinite(vs) else "-", self._pb_count(p["pbs"])])
            if math.isfinite(vs):
                colors[(r, 8)] = th.good if vs >= 0 else th.bad
            if any(x.kind == "single" for x in p["pbs"]):
                colors[(r, 5)] = th.pb
        fill_table(self.ev_table, rows or [[tr('Nessuna solve'), "", "", "", "", "", "", "", "", ""]], colors=colors,
                   bold_cols=(2,))

        # attività
        labels = rep["activity_labels"]
        titles = None
        if self.kind == "day":
            titles = [tr('ore {0}:00–{1}:59', f'{h}', f'{h}') for h in range(24)]
        elif self.kind in ("week", "month"):
            titles = [day_text((self.start + timedelta(days=i)).toordinal()) for i in range(len(labels))]
        else:
            titles = [f"{A.MONTHS[i]} {self.start.year}" for i in range(12)]
        self.activity.set_data(labels, rep["activity"], th.accent, titles=titles)

        # distribuzione dell'evento principale: periodo contro il solito
        ed = win.ed(main_ev) if main_ev else None
        if ed is not None:
            cur_v = ed.vals[ed.mask(rep["start"].timestamp(), rep["end"].timestamp())]
            base_v = ed.vals[A.baseline_mask(ed, self.kind, rep["start"])]
            edges = A.hist_bins([cur_v, base_v])
            groups = [HistGroup("periodo", th.accent, A.histogram(cur_v, edges), int(np.isfinite(cur_v).sum()))]
            if np.isfinite(base_v).any():
                groups.append(HistGroup(tr('solito'), th.alpha(th.muted, 0.75), A.histogram(base_v, edges),
                                        int(np.isfinite(base_v).sum())))
            ok = cur_v[np.isfinite(cur_v)]
            markers = [(tr('media periodo'), float(ok.mean()), th.text)] if ok.size else []
            self.hist.set_data(edges, groups, percent=True, markers=markers)
            self.hist_panel.head.setText(
                tr('DISTRIBUZIONE {0}: PERIODO E SOLITO', f'{get_event(main_ev).short_name.upper()}'))
        else:
            self.hist.set_data(np.zeros(0), [])

        # record battuti: una riga per evento e categoria (le medie lunghe migliorano a piccoli passi)
        rows, colors = [], {}
        for ev in [e for e in EVENT_ORDER if e in evs]:
            by_kind = {}
            for r in evs[ev]["pbs"]:
                by_kind.setdefault(r.kind, []).append(r)
            for k in A.PB_KINDS:
                recs = by_kind.get(k)
                if not recs:
                    continue
                first, last = recs[0], recs[-1]
                gain = first.prev - last.value if math.isfinite(first.prev) else math.nan
                rows.append([get_event(ev).short_name, A.KIND_LABELS[k], F(last.value),
                             F(first.prev) if math.isfinite(first.prev) else tr('primo'),
                             ("−" + F(gain)) if math.isfinite(gain) else "-", str(len(recs)),
                             fmt_date(last.date, True)])
                colors[(len(rows) - 1, 2)] = th.pb
        self.pb_empty.setVisible(not rows)
        self.pb_table.setVisible(bool(rows))
        if rows:
            fill_table(self.pb_table, rows, max_visible=9, colors=colors, bold_cols=(2,))


# ================================================================================ record
class RecordsPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        self.kind = "single"
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        sc, v = scroll_page()
        outer.addWidget(sc)
        self.cards: dict[str, StatTile] = {}
        for i, k in enumerate(A.PB_KINDS):
            t = StatTile(A.KIND_LABELS[k].upper(), big=17)
            t.setCursor(Qt.CursorShape.PointingHandCursor)
            t.setToolTip(tr('Clic per vedere lo storico di questo record'))
            t.clicked.connect(lambda k=k: self.select(k))
            self.cards[k] = t
        self.total = StatTile(tr('SOLVE TOTALI'), big=17)
        responsive_row(v, [*self.cards.values(), self.total], 4, 205)
        self.chart = TimeLineChart()
        self.chart.set_theme(win.theme)
        self.chart.fmt = win.fmt
        self.chart_panel = chart_panel(tr('STORICO'), self.chart, 320)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        self.table_head = heading(tr('STORICO DEI RECORD'))
        tl.addWidget(self.table_head)
        self.table = make_table([tr('Data'), tr('Tempo'), tr('Miglioramento'), tr('Sessione'), "Solve"])
        tl.addWidget(self.table, 1)
        responsive_row(v, [self.chart_panel, tp], 2, 425)
        ap = panel()
        al = QVBoxLayout(ap)
        al.setContentsMargins(14, 10, 14, 12)
        al.addWidget(heading(tr('RECORD DI TUTTI GLI EVENTI')))
        self.all_table = make_table([tr('Evento'), tr('Singolo'), "mo3", "ao5", "ao12", "ao50", "ao100", "ao1000", "Solve"])
        al.addWidget(self.all_table)
        v.addWidget(ap)
        v.addStretch(1)

    def select(self, kind: str):
        self.kind = kind
        self.refresh()

    def refresh(self):
        win = self.win
        th = win.theme
        F = win.fmt
        ed = win.ed()
        pbs = win.pbs.get(win.event, {})
        now = datetime.now().timestamp()
        for k, t in self.cards.items():
            recs = pbs.get(k, [])
            t.set_selected(k == self.kind, th)
            if not recs:
                need = "" if k == "single" else tr('servono {0} solve di fila in una sessione', f'{k[2:]}')
                t.set("-", "", None, need, th)
                continue
            r = recs[-1]
            days = int((now - r.date) // 86400)
            ago = tr('oggi') if days == 0 else (tr('ieri') if days == 1 else tr('{0} giorni fa', f'{days}'))
            t.set(F(r.value), f"{fmt_date(r.date)}  ·  {ago}", None,
                  tr('{0}, solve {1}  ·  migliorato {2} {3}', f'{win.session_name(ed, r.session)}', f'{r.pos + 1}', f'{len(recs)}', f"{(tr('volta') if len(recs) == 1 else tr('volte'))}"), th)
            t.value.setStyleSheet(f"color: {th.pb.name()};")
        if ed is not None:
            d_ok = int(np.isfinite(ed.vals).sum())
            self.total.set(fmt_count(ed.n), f"{fmt_count(ed.n - d_ok)} DNF", None,
                           tr('{0} di risoluzione  ·  ', f'{span_text(float(ed.raws.sum()))}')
                           + plural(sum(1 for s in ed.sessions if s.stats.count()), tr('sessione'), tr('sessioni')), th)
        recs = pbs.get(self.kind, [])
        label = A.KIND_LABELS[self.kind]
        self.chart_panel.head.setText(tr('STORICO {0}  ·  {1}', f'{label.upper()}', f'{get_event(win.event).name.upper()}'))
        self.table_head.setText(tr('STORICO {0}: {1} RECORD', f'{label.upper()}', f'{len(recs)}'))
        notes = []
        for r in recs:
            gain = r.prev - r.value
            notes.append((tr('migliorato di {0}\n', f'{F(gain)}') if math.isfinite(gain) else tr('primo record\n'))
                         + f"{win.session_name(ed, r.session)}, solve {r.pos + 1}")
        series = [TimeSeries(label, th.pb, np.array([r.date for r in recs]), np.array([r.value for r in recs]),
                             "step", notes)] if recs else []
        self.chart.set_series(series, x_end=now, robust=False)
        rows, colors = [], {}
        for r in reversed(recs):
            gain = r.prev - r.value
            rows.append([fmt_date(r.date, True), F(r.value), ("−" + F(gain)) if math.isfinite(gain) else tr('primo'),
                         win.session_name(ed, r.session), str(r.pos + 1)])
            colors[(len(rows) - 1, 1)] = th.pb
        fill_table(self.table, rows or [["-", "", "", "", ""]], max_visible=11, colors=colors, bold_cols=(1,))
        # tutti gli eventi
        rows = []
        for ev in win.events:
            h = win.pbs.get(ev, {})
            rows.append([get_event(ev).name] + [F(h[k][-1].value) if h.get(k) else "-" for k in A.PB_KINDS]
                        + [fmt_count(win.data[ev].n)])
        fill_table(self.all_table, rows, max_visible=None, bold_cols=(1,))


# ================================================================================ andamento
class TrendPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        self.kind = "month"
        self._group_cache = {}
        self._rolling_pb = {}
        self._rolling_key = None                    # (evento, periodo) del grafico solve dopo solve
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        ctrl = QHBoxLayout()
        ctrl.addWidget(QLabel(tr('Raggruppa per')))
        self.seg = Segmented([("day", tr('Giorno'), None), ("week", tr('Settimana'), None), ("month", tr('Mese'), None), ("year", tr('Anno'), None)],
                             compact=True)
        for b in self.seg.buttons.values():
            b.setMinimumWidth(0)
        self.seg.set_value(self.kind)
        self.seg.changed.connect(self._set_kind)
        ctrl.addWidget(self.seg)
        ctrl.addStretch(1)
        outer.addLayout(ctrl)
        outer.addSpacing(8)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)
        self.t_recent = StatTile(tr('MEDIA ULTIMI 30 GIORNI'))
        self.t_slope = StatTile(tr('TENDENZA (ULTIMI 6 MESI)'))
        self.t_best = StatTile(tr('PERIODO MIGLIORE'))
        self.t_year = StatTile(tr('ULTIMI 12 MESI'))
        responsive_row(v, [self.t_recent, self.t_slope, self.t_best, self.t_year], 4, 190)
        self.means = TimeLineChart()
        self.means.set_theme(win.theme)
        self.means.fmt = win.fmt
        trend_on = bool(win.main.settings["chart_trend"])
        self.means_trend = TrendPill(trend_on, small=True)
        self.means_trend.set_theme(win.theme)
        self.means_trend.setToolTip(tr('Retta di tendenza della media per periodo (regressione pesata sul numero di solve)'))
        self.means_trend.toggled.connect(self._trend_toggled)
        self.means_panel = chart_panel(tr('MEDIA, MEDIANA E MIGLIOR SINGOLO PER PERIODO'), self.means, 300,
                                       self.means_trend)
        v.addWidget(self.means_panel)
        self.rolling = SessionChart(compact=False)
        self.rolling.set_theme(win.theme)
        self.rolling.fmt = win.fmt
        self.rolling_pills = MetricPills(small=True)
        self.rolling_pills.set_theme(win.theme)
        self.rolling_pills.set_values(["ao50", "ao100"])
        self.rolling_pills.changed.connect(lambda _: self._refresh_rolling())
        self.rolling.set_trend(trend_on)
        self.rolling_trend = TrendPill(trend_on, small=True)
        self.rolling_trend.set_theme(win.theme)
        self.rolling_trend.toggled.connect(self._trend_toggled)
        self.rolling_pills.layout().addWidget(self.rolling_trend)
        self.rolling.setToolTip(tr("Tutte le solve dell'evento in ordine di data. Rotellina: zoom, trascina: sposta, doppio clic: tutto"))
        rolling_panel = chart_panel(tr('PROGRESSI SOLVE DOPO SOLVE'), self.rolling, 280, self.rolling_pills)
        self.counts = BarChart()
        self.counts.set_theme(win.theme)
        self.counts_panel = chart_panel(tr('SOLVE PER PERIODO'), self.counts, 260)
        responsive_row(v, [rolling_panel, self.counts_panel], 2, 425)
        self.hist = HistogramChart()
        self.hist.set_theme(win.theme)
        self.hist.fmt = win.fmt
        self.hist_panel = chart_panel(tr('DISTRIBUZIONE DEI TEMPI PER ANNO'), self.hist, 280)
        v.addWidget(self.hist_panel)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        self.table_head = heading(tr('DETTAGLIO PER PERIODO'))
        tl.addWidget(self.table_head)
        self.table = make_table([tr('Periodo'), "Solve", tr('Media'), tr('Δ media'), tr('Mediana'), "σ", tr('Singolo'), "ao5",
                                 "ao12", "ao100", tr('Tempo')])
        tl.addWidget(self.table)
        v.addWidget(tp)
        v.addStretch(1)
        self._job = LatestJob(self, overlay=True, background=win.main.settings.color("bg"))

    def _set_kind(self, k: str):
        self.kind = k
        self.refresh()

    def _trend_toggled(self, on: bool):
        # un'unica scelta per i due grafici (e per quelli della sessione)
        for pill in (self.means_trend, self.rolling_trend):
            pill.blockSignals(True)
            pill.setChecked(on)
            pill.blockSignals(False)
        self.rolling.set_trend(on)
        self.win.main.settings.set("chart_trend", on)
        self._refresh_means()

    def _refresh_rolling(self, reset: bool = False):
        """Tutte le solve dell'evento in fila (medie calcolate dentro ogni sessione)."""
        ed = self.win.ed()
        if ed is None:
            return
        lines = {k: ed.avgs[k] for k in ("ao5", "ao12", "ao50", "ao100")}
        pb = self._rolling_pb
        s = ChartSeries(key=ed.event, label=get_event(ed.event).name, vals=ed.vals, lines=lines,
                        show=set(self.rolling_pills.values()), dates=ed.dates, plus2=ed.pens == PEN_PLUS2, pb=pb)
        key = (ed.event, self.kind)
        self.rolling.set_series([s], keep_view=not reset and self._rolling_key == key)
        self._rolling_key = key

    def _refresh_means(self):
        """Media, mediana e miglior singolo per periodo (la linea si interrompe dove mancano
        periodi), con la retta di tendenza delle medie."""
        win = self.win
        th = win.theme
        ed = win.ed()
        if ed is None:
            return
        rows = self._group_rows(ed, self.kind)
        xs = np.array([r["mid"] for r in rows])
        means = np.array([r["mean"] for r in rows])
        gap = {"day": 1.5, "week": 11, "month": 45, "year": 550}[self.kind] * 86400
        series = [
            TimeSeries(tr('media'), th.accent, xs, means, "line+dots",
                       [f"{fmt_count(r['n'])} solve  ·  {self._period_name(r)}" for r in rows], 2.4, gap),
            TimeSeries(tr('mediana'), th.palette[2], xs, np.array([r["median"] for r in rows]), "line",
                       [self._period_name(r) for r in rows], 1.6, gap),
            TimeSeries(tr('miglior singolo'), th.pb, xs, np.array([r["best"] for r in rows]), "dots",
                       [self._period_name(r) for r in rows]),
        ]
        if self.means_trend.isChecked() and rows:
            # pesi: radice del numero di solve (una media su tante solve è più affidabile)
            fit = A.linear_trend(xs, means, weights=np.sqrt([max(1, r["ok"]) for r in rows]), min_points=3)
            if fit is not None:
                slope, icpt = fit
                period_s, unit = {"day": (86400, tr('al giorno')), "week": (7 * 86400, tr('a settimana')), "month": (30.44 * 86400, tr('al mese')),
                                  "year": (365.25 * 86400, tr("all'anno"))}[self.kind]
                ok = np.isfinite(means)
                ends = np.array([xs[ok].min(), xs[ok].max()])
                label = tr('tendenza {0} {1}', f'{fmt_trend(slope * period_s, win.fmt)}', f'{unit}')
                series.append(TimeSeries(label, th.trend, ends, icpt + slope * ends, "line",
                                         [tr('retta della media, pesata sul numero di solve')] * 2, 2.0,
                                         pen_style=Qt.PenStyle.DashLine))
        self.means.set_series(series)

    def _period_name(self, row: dict) -> str:
        st = row["start"]
        if self.kind == "day":
            return A.period_label("day", st)
        if self.kind == "week":
            return A.period_label("week", st)
        if self.kind == "month":
            return f"{A.MONTHS[st.month - 1]} {st.year}"
        return str(st.year)

    def _group_rows(self, ed: A.EventData, kind: str) -> list[dict]:
        # I dati del profilo sono uno snapshot: cambiar evento usa un EventData diverso.
        key = (id(ed), kind, self.win.millis)
        if key not in self._group_cache:
            self._group_cache[key] = A.group_stats(ed, kind, self.win.millis)
        return self._group_cache[key]

    def refresh(self):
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
        th = win.theme
        F = win.fmt
        ed = win.ed()
        if ed is None:
            return
        rows = self._group_rows(ed, self.kind)
        now = datetime.now()
        # riquadri
        m30 = ed.mask((now - timedelta(days=30)).timestamp(), now.timestamp() + 1)
        m60 = ed.mask((now - timedelta(days=60)).timestamp(), (now - timedelta(days=30)).timestamp())
        a, b = ed.vals[m30], ed.vals[m60]
        a, b = a[np.isfinite(a)], b[np.isfinite(b)]
        if a.size:
            if b.size:
                ch = (b.mean() - a.mean()) / b.mean() * 100
                self.t_recent.set(F(a.mean()), tr('{0} {1} dei 30 giorni prima', f'{pct(ch)}', f"{(tr('meglio') if ch >= 0 else tr('peggio'))}"),
                                  ch >= 0, tr('{0} solve  ·  prima {1}', f'{fmt_count(a.size)}', f'{F(b.mean())}'), th)
            else:
                self.t_recent.set(F(a.mean()), "", None, tr('{0} solve', f'{fmt_count(a.size)}'), th)
        else:
            last = ed.dates.max()
            self.t_recent.set("-", "", None, tr('ultima solve il {0}', f'{fmt_date(float(last))}'), th)
        monthly = self._group_rows(ed, "month")
        slope = A.monthly_slope(monthly)
        if math.isfinite(slope):
            self.t_slope.set(("−" if slope < 0 else "+") + F(abs(slope)) + tr(' al mese'),
                             tr('stai migliorando') if slope < 0 else tr('stai rallentando'), slope < 0,
                             tr('regressione sulle medie mensili (almeno 10 solve al mese)'), th)
        else:
            self.t_slope.set("-", "", None, tr('servono almeno 3 mesi con 10 solve'), th)
        good_rows = [r for r in rows if r["ok"] >= ({"day": 5, "week": 15}.get(self.kind, 30))]
        if good_rows:
            best = min(good_rows, key=lambda r: r["mean"])
            self.t_best.set(F(best["mean"]), self._period_name(best), None,
                            tr('media su {0} solve', f"{fmt_count(best['n'])}"), th)
        else:
            self.t_best.set("-", "", None, tr('pochi dati per periodo'), th)
        y12 = ed.mask((now - timedelta(days=365)).timestamp(), now.timestamp() + 1)
        y24 = ed.mask((now - timedelta(days=730)).timestamp(), (now - timedelta(days=365)).timestamp())
        c, d = ed.vals[y12], ed.vals[y24]
        c, d = c[np.isfinite(c)], d[np.isfinite(d)]
        if c.size:
            if d.size:
                ch = (d.mean() - c.mean()) / d.mean() * 100
                self.t_year.set(F(c.mean()), tr("{0} {1} dell'anno prima", f'{pct(ch)}', f"{(tr('meglio') if ch >= 0 else tr('peggio'))}"),
                                ch >= 0, tr('{0} solve  ·  anno prima {1}', f'{fmt_count(c.size)}', f'{F(d.mean())}'), th)
            else:
                self.t_year.set(F(c.mean()), "", None, tr('{0} solve', f'{fmt_count(c.size)}'), th)
        else:
            self.t_year.set("-", "", None, tr('nessuna solve negli ultimi 12 mesi'), th)
        self._refresh_means()
        self._refresh_rolling(reset=True)
        # solve per periodo: anche i periodi vuoti, così l'asse del tempo resta continuo
        by_key = {r["key"]: r for r in rows}
        keys = []
        if rows:
            k0, k1 = rows[0]["key"], rows[-1]["key"]
            keys = list(range(k0, k1 + 1, 7 if self.kind == "week" else 1))
        names, short, counts, extra = [], [], [], []
        for k in keys:
            st = A.key_start(self.kind, k)
            r = by_key.get(k)
            names.append(self._period_name({"start": st}))
            short.append(str(st.year) if self.kind == "year" else
                         (f"{A.MONTHS_SHORT[st.month - 1]} {st.year % 100:02d}" if self.kind == "month"
                          else f"{st.day}/{st.month}"))
            counts.append(r["n"] if r else 0)
            extra.append(tr('media {0}', f"{F(r['mean'])}") if r else tr('nessuna solve'))
        self.counts.set_data(short, counts, th.accent, titles=names, extra=extra)
        self.counts_panel.head.setText(
            {"day": tr('SOLVE PER GIORNO'), "week": tr('SOLVE PER SETTIMANA'), "month": tr('SOLVE PER MESE'), "year": tr('SOLVE PER ANNO')}[self.kind])
        # distribuzione per anno
        years = sorted({date.fromordinal(int(o)).year for o in np.unique(ed.days).tolist()})
        groups_v = []
        for y in years:
            m = ed.mask(datetime(y, 1, 1).timestamp(), datetime(y + 1, 1, 1).timestamp())
            v = ed.vals[m]
            if np.isfinite(v).sum() >= 30:
                groups_v.append((str(y), v))
        groups_v = groups_v[-4:]
        if groups_v:
            edges = A.hist_bins([v for _, v in groups_v])
            cols = [th.alpha(th.muted, 0.8), th.palette[1], th.palette[2], th.accent][-len(groups_v):]
            groups = [HistGroup(y, c, A.histogram(v, edges), int(np.isfinite(v).sum()))
                      for (y, v), c in zip(groups_v, cols)]
            self.hist.set_data(edges, groups, percent=True)
        else:
            self.hist.set_data(np.zeros(0), [])
        # tabella
        trows, colors = [], {}
        prev_mean = None
        tab = []
        for r in rows:
            dm = (r["mean"] - prev_mean) if prev_mean is not None and math.isfinite(r["mean"]) else math.nan
            tab.append((r, dm))
            if math.isfinite(r["mean"]):
                prev_mean = r["mean"]
        for r, dm in reversed(tab):
            trows.append([self._period_name(r), fmt_count(r["n"]), F(r["mean"]),
                          (("−" if dm < 0 else "+") + F(abs(dm))) if math.isfinite(dm) else "-",
                          F(r["median"]), F(r["sd"]), F(r["best"]), F(r["ao5_best"]), F(r["ao12_best"]),
                          F(r["ao100_best"]), span_text(r["time"])])
            if math.isfinite(dm):
                colors[(len(trows) - 1, 3)] = th.good if dm < 0 else th.bad
        self.table_head.setText(tr('DETTAGLIO PER {0}', f"{(tr('GIORNO') if self.kind == 'day' else tr('SETTIMANA') if self.kind == 'week' else tr('MESE') if self.kind == 'month' else tr('ANNO'))}"))
        fill_table(self.table, trows, max_visible=16, colors=colors, bold_cols=(2,))


# ================================================================================ confronto tra periodi
PRESETS = [("last7", tr('Ultimi 7 giorni')), ("last30", tr('Ultimi 30 giorni')), ("last90", tr('Ultimi 90 giorni')),
           ("week", tr('Questa settimana')), ("prevweek", tr('Settimana scorsa')), ("month", tr('Questo mese')),
           ("prevmonth", tr('Mese scorso')), ("year", tr("Quest'anno")), ("prevyear", tr('Anno scorso')),
           ("all", tr('Tutto lo storico')), ("custom", tr('Personalizzato'))]


def preset_range(key: str, first: date) -> tuple[date, date]:
    """Intervallo di giorni (inclusi) di una scelta rapida."""
    today = date.today()
    if key.startswith("last"):
        n = int(key[4:])
        return today - timedelta(days=n - 1), today
    if key in ("week", "prevweek"):
        mon = today - timedelta(days=today.weekday())
        if key == "prevweek":
            return mon - timedelta(days=7), mon - timedelta(days=1)
        return mon, today
    if key in ("month", "prevmonth"):
        m0 = today.replace(day=1)
        if key == "prevmonth":
            prev_end = m0 - timedelta(days=1)
            return prev_end.replace(day=1), prev_end
        return m0, today
    if key in ("year", "prevyear"):
        y0 = today.replace(month=1, day=1)
        if key == "prevyear":
            return y0.replace(year=today.year - 1), y0 - timedelta(days=1)
        return y0, today
    return first, today


class CalendarButton(QPushButton):
    dateChanged = pyqtSignal(QDate)

    def __init__(self):
        super().__init__()
        self._date = QDate.currentDate()
        self.setDate(self._date)
        self.clicked.connect(self.pick)

    def date(self):
        return self._date

    def setDate(self, value):
        changed = value != self._date
        self._date = value
        d = value.toPyDate()
        self.setText(f"{d.day} {A.MONTHS_SHORT[d.month - 1]} {d.year}  ▾")
        if changed:
            self.dateChanged.emit(value)

    def pick(self):
        dlg = QDialog(self)
        dlg.setWindowTitle(tr('Scegli il giorno'))
        lay = QVBoxLayout(dlg)
        calendar = QCalendarWidget()
        calendar.setLocale(QLocale(qt_locale_name()))
        calendar.setSelectedDate(self._date)
        calendar.setGridVisible(False)
        calendar.setVerticalHeaderFormat(QCalendarWidget.VerticalHeaderFormat.NoVerticalHeader)
        lay.addWidget(calendar)
        today = QPushButton(tr('Oggi'))
        today.clicked.connect(lambda: calendar.setSelectedDate(QDate.currentDate()))
        lay.addWidget(today)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        buttons.accepted.connect(dlg.accept)
        buttons.rejected.connect(dlg.reject)
        calendar.activated.connect(lambda _: dlg.accept())
        lay.addWidget(buttons)
        if dlg.exec():
            self.setDate(calendar.selectedDate())


class PeriodPicker(QFrame):
    changed = pyqtSignal()

    def __init__(self, title: str, color: QColor, preset: str, first: date, allow_prev: bool = False):
        super().__init__()
        self.setProperty("panel", True)
        self.first = first
        lay = QBoxLayout(QBoxLayout.Direction.TopToBottom, self)
        lay.setContentsMargins(12, 8, 12, 8)
        lay.setSpacing(5)
        self._picker_layout = lay
        upper = QHBoxLayout()
        upper.setSpacing(8)
        sw = QLabel()
        sw.setFixedSize(12, 12)
        sw.setStyleSheet(f"background: {color.name()}; border-radius: 3px;")
        upper.addWidget(sw)
        t = QLabel(f"<b>{title}</b>")
        upper.addWidget(t)
        self.combo = QComboBox()
        if allow_prev:
            self.combo.addItem(tr('Periodo precedente di A (stessa durata)'), "prev")
        for k, lab in PRESETS:
            self.combo.addItem(lab, k)
        self.combo.setCurrentIndex(max(0, self.combo.findData(preset)))
        upper.addWidget(self.combo, 1)
        lay.addLayout(upper)
        dates = QHBoxLayout()
        dates.setSpacing(8)
        dates.addWidget(QLabel("dal"))
        self.d0 = CalendarButton()
        self.d1 = CalendarButton()
        for d in (self.d0, self.d1):
            d.setMinimumWidth(110)
        dates.addWidget(self.d0)
        dates.addWidget(QLabel("al"))
        dates.addWidget(self.d1)
        dates.addStretch(1)
        lay.addLayout(dates)
        self._loading = False
        self.combo.currentIndexChanged.connect(self._preset)
        self.d0.dateChanged.connect(self._manual)
        self.d1.dateChanged.connect(self._manual)
        self.ref: tuple[date, date] | None = None

    def resizeEvent(self, event):
        super().resizeEvent(event)
        direction = (QBoxLayout.Direction.LeftToRight if self.width() >= 900 else
                     QBoxLayout.Direction.TopToBottom)
        if self._picker_layout.direction() != direction:
            self._picker_layout.setDirection(direction)

    def set_reference(self, ref: tuple[date, date]):
        self.ref = ref
        if self.combo.currentData() == "prev":
            self._preset()

    def _preset(self, *_):
        key = self.combo.currentData()
        if key == "custom":
            return
        if key == "prev":
            if self.ref is None:
                return
            a, b = self.ref
            n = (b - a).days + 1
            rng = (a - timedelta(days=n), a - timedelta(days=1))
        else:
            rng = preset_range(key, self.first)
        self._loading = True
        self.d0.setDate(QDate(rng[0].year, rng[0].month, rng[0].day))
        self.d1.setDate(QDate(rng[1].year, rng[1].month, rng[1].day))
        self._loading = False
        self.changed.emit()

    def _manual(self, *_):
        if self._loading:
            return
        if self.d0.date() > self.d1.date():
            self._loading = True
            if self.sender() is self.d0:
                self.d1.setDate(self.d0.date())
            else:
                self.d0.setDate(self.d1.date())
            self._loading = False
        self.combo.blockSignals(True)
        self.combo.setCurrentIndex(self.combo.findData("custom"))
        self.combo.blockSignals(False)
        self.changed.emit()

    def range(self) -> tuple[date, date]:
        a, b = self.d0.date().toPyDate(), self.d1.date().toPyDate()
        return (a, b) if a <= b else (b, a)

    def label(self) -> str:
        a, b = self.range()
        return f"{a.day} {A.MONTHS_SHORT[a.month - 1]} {a.year} – {b.day} {A.MONTHS_SHORT[b.month - 1]} {b.year}"


class ComparePage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        th = win.theme
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(8)
        first = date.fromordinal(int(win.data["all"].days.min())) if win.data["all"].n else date.today()
        self.col_a, self.col_b = th.accent, th.palette[1]
        self.pa = PeriodPicker(tr('Periodo A'), self.col_a, "month", first)
        self.pb = PeriodPicker(tr('Periodo B'), self.col_b, "prevmonth", first, allow_prev=True)
        outer.addWidget(self.pa)
        outer.addWidget(self.pb)
        self.pa.changed.connect(self._a_changed)
        self.pb.changed.connect(self.refresh)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)
        self.tiles = {}
        for key, cap in (("mean", tr('MEDIA')), ("median", tr('MEDIANA')), ("best", tr('MIGLIOR SINGOLO')),
                         ("ao5_best", tr('MIGLIOR AO5')), ("ao12_best", tr('MIGLIOR AO12')), ("sd", tr('COSTANZA (σ)'))):
            t = StatTile(cap)
            self.tiles[key] = t
        responsive_row(v, list(self.tiles.values()), 6, 170)
        tp = panel()
        tl = QVBoxLayout(tp)
        tl.setContentsMargins(14, 10, 14, 12)
        tl.addWidget(heading(tr('CONFRONTO COMPLETO')))
        self.empty = QLabel()
        self.empty.setProperty("hint", True)
        self.empty.setWordWrap(True)
        tl.addWidget(self.empty)
        self.table = make_table(["", "A", "B", tr('Differenza')])
        tl.addWidget(self.table)
        tl.addStretch(1)
        self.hist = HistogramChart()
        self.hist.set_theme(th)
        self.hist.fmt = win.fmt
        responsive_row(v, [tp, chart_panel(tr('DISTRIBUZIONE A CONFRONTO (% DELLE SOLVE)'), self.hist, 380)], 2, 425)
        v.addStretch(1)
        self._job = LatestJob(self, overlay=True, background=win.main.settings.color("bg"))
        self.pa._preset()
        self.pb.set_reference(self.pa.range())
        self.pb._preset()

    def _a_changed(self):
        self.pb.set_reference(self.pa.range())
        self.refresh()

    def _mask(self, ed: A.EventData, rng: tuple[date, date]):
        s = datetime.combine(rng[0], datetime.min.time()).timestamp()
        e = datetime.combine(rng[1] + timedelta(days=1), datetime.min.time()).timestamp()
        return ed.mask(s, e)

    def refresh(self):
        win = self.win
        ed = win.ed()
        if ed is None:
            return
        ma, mb = self._mask(ed, self.pa.range()), self._mask(ed, self.pb.range())

        def desc(m):
            d = A.describe(ed.vals[m], win.millis, ed.raws[m], ed.pens[m], ed.dates[m])
            d.update(A.best_avgs(ed, m))
            d["days"] = len(set(ed.days[m].tolist()))
            return d
        self.table.setRowCount(0)
        self._job.run(lambda: (desc(ma), desc(mb)), lambda result: self._render_comparison(result, ed, ma, mb))

    def _render_comparison(self, result, ed, ma, mb):
        win = self.win
        th = win.theme
        F = win.fmt
        da, db = result
        miss = [n for n, d in (("A", da), ("B", db)) if d["n"] == 0]
        self.empty.setText(tr('Nessuna solve di {0} nel periodo {1}: scegli altre date.', f'{get_event(win.event).name}', f"{tr(' e nel periodo ').join(miss)}") if miss else "")
        self.empty.setVisible(bool(miss))

        def delta_time(a, b):
            if not (math.isfinite(a) and math.isfinite(b)) or b == 0:
                return "", None
            ch = (b - a) / b * 100
            return f"{('−' if a < b else '+')}{F(abs(a - b))}  ({pct(ch)} {(tr('meglio') if ch >= 0 else tr('peggio'))})", ch >= 0

        for key, t in self.tiles.items():
            a, b = da[key], db[key]
            txt, good = delta_time(a, b)
            t.set(F(a), txt, good, f"B: {F(b)}", th)
        rows = [("Solve", fmt_count(da["n"]), fmt_count(db["n"]), None),
                (tr('Giorni attivi'), str(da["days"]), str(db["days"]), None),
                ("DNF", f"{da['dnf']} ({pct(100 - da['success']) if da['n'] else '-'})",
                 f"{db['dnf']} ({pct(100 - db['success']) if db['n'] else '-'})", None),
                ("+2", str(da["plus2"]), str(db["plus2"]), None)]
        for key, lab in (("best", tr('Miglior singolo')), ("worst", tr('Peggior singolo')), ("mean", tr('Media')),
                         ("avg", tr('Media con esclusione 5%')), ("median", tr('Mediana')), ("sd", tr('Deviazione standard')),
                         ("q1", tr('1° quartile')), ("q3", tr('3° quartile')), ("ao5_best", tr('Miglior ao5')),
                         ("ao12_best", tr('Miglior ao12')), ("ao100_best", tr('Miglior ao100'))):
            rows.append((lab, F(da[key]), F(db[key]), delta_time(da[key], db[key])))
        rows.append((tr('Coeff. di variazione'), pct(da["cv"]), pct(db["cv"]), None))
        rows.append((tr('Costanza (±10% mediana)'), pct(da["consistency"]), pct(db["consistency"]), None))
        rows.append((tr('Tempo di risoluzione'), span_text(da["total_time"]), span_text(db["total_time"]), None))
        ok_a = ed.vals[ma][np.isfinite(ed.vals[ma])]
        ok_b = ed.vals[mb][np.isfinite(ed.vals[mb])]
        both = np.concatenate([ok_a, ok_b]) if ok_a.size + ok_b.size else np.zeros(0)
        for x in A.subx_thresholds(both):
            lab = "sub-" + (f"{x / 1000:g}".replace(".", win.sep) if x < 60000 else F(x))
            fa = (ok_a < x).mean() * 100 if ok_a.size else math.nan
            fb = (ok_b < x).mean() * 100 if ok_b.size else math.nan
            d = (tr('{0}{1} punti', f"{('+' if fa >= fb else '−')}", f'{pct(abs(fa - fb), symbol=False)}'), fa >= fb) \
                if math.isfinite(fa) and math.isfinite(fb) else None
            rows.append((lab, pct(fa), pct(fb), d))
        trows, colors = [], {}
        for i, (lab, a, b, d) in enumerate(rows):
            txt, good = d if d else ("", None)
            trows.append([lab, a, b, txt])
            if good is not None:
                colors[(i, 3)] = th.good if good else th.bad
        fill_table(self.table, trows, max_visible=None, colors=colors, bold_cols=(1,))
        va, vb = ed.vals[ma], ed.vals[mb]
        edges = A.hist_bins([va, vb])
        self.hist.set_data(edges, [HistGroup(f"A · {self.pa.label()}", self.col_a, A.histogram(va, edges), ok_a.size),
                                   HistGroup(f"B · {self.pb.label()}", self.col_b, A.histogram(vb, edges), ok_b.size)],
                           percent=True)


# ================================================================================ attività
class ActivityPage(QWidget):
    def __init__(self, win: ProfileWindow):
        super().__init__()
        self.win = win
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        ctrl = QHBoxLayout()
        ctrl.addWidget(QLabel(tr('Periodo')))
        self.year = QComboBox()
        self.year.addItem(tr('Ultimi 12 mesi'), 0)
        all_ed = win.data["all"]
        years = sorted({date.fromordinal(int(o)).year for o in np.unique(all_ed.days).tolist()}, reverse=True)
        for y in years:
            self.year.addItem(str(y), y)
        self.year.currentIndexChanged.connect(lambda _: self.refresh())
        self.year.setMinimumWidth(160)
        ctrl.addWidget(self.year)
        ctrl.addStretch(1)
        outer.addLayout(ctrl)
        outer.addSpacing(8)
        sc, v = scroll_page()
        outer.addWidget(sc, 1)
        hp = panel()
        hl = QVBoxLayout(hp)
        hl.setContentsMargins(16, 12, 16, 12)
        self.heat_head = heading(tr('ATTIVITÀ'))
        hl.addWidget(self.heat_head)
        self.heat = CalendarHeatmap()
        self.heat.set_theme(win.theme)
        self.heat.setToolTip("")
        self.heat.day_clicked.connect(win.show_day)
        hl.addWidget(self.heat)
        hint = QLabel(tr('Clic su un giorno per aprirne il riepilogo.'))
        hint.setProperty("hint", True)
        hl.addWidget(hint)
        streak_panel = panel()
        streak_layout = QVBoxLayout(streak_panel)
        streak_layout.setContentsMargins(16, 12, 16, 12)
        streak_layout.setSpacing(8)
        streak_layout.addWidget(heading(tr('SERIE ATTUALE')))
        streak_layout.addStretch(1)
        streak_row = QHBoxLayout()
        streak_row.setSpacing(10)
        self.streak_flame = Flame()
        self.streak_flame.setFixedSize(96, 96)
        self.streak_flame.loop = True
        self.streak_flame.setCursor(Qt.CursorShape.ArrowCursor)
        self.streak_flame.animations = bool(win.main.settings["streak_animation"])
        streak_row.addWidget(self.streak_flame)
        streak_text = QVBoxLayout()
        streak_text.setSpacing(4)
        streak_text.addStretch(1)
        self.streak_days = title_label(tr('0 giorni'), 11)
        streak_text.addWidget(self.streak_days)
        self.streak_next = QLabel()
        self.streak_next.setProperty("hint", True)
        self.streak_next.setWordWrap(True)
        streak_text.addWidget(self.streak_next)
        streak_text.addStretch(1)
        streak_row.addLayout(streak_text, 1)
        streak_layout.addLayout(streak_row)
        streak_layout.addStretch(1)
        responsive_row(v, [hp, streak_panel], 2, 510, (3, 1))
        self.t = {k: StatTile(c) for k, c in (("n", tr('SOLVE')), ("days", tr('GIORNI ATTIVI')),
                                               ("long", tr('SERIE PIÙ LUNGA')), ("avg", tr('SOLVE PER GIORNO ATTIVO')),
                                               ("top", tr('GIORNO RECORD')))}
        responsive_row(v, list(self.t.values()), 5, 150)
        self.by_wd = BarChart()
        self.by_hour = BarChart()
        for c in (self.by_wd, self.by_hour):
            c.set_theme(win.theme)
        responsive_row(v, [chart_panel(tr('SOLVE PER GIORNO DELLA SETTIMANA'), self.by_wd, 220),
                           chart_panel(tr('SOLVE PER ORA DEL GIORNO'), self.by_hour, 220)], 2, 425)
        self.perf_wd = BarChart()
        self.perf_hour = BarChart()
        for c in (self.perf_wd, self.perf_hour):
            c.set_theme(win.theme)
        self.perf_wd_panel = chart_panel(tr('RENDIMENTO PER GIORNO'), self.perf_wd, 220)
        self.perf_hour_panel = chart_panel(tr('RENDIMENTO PER ORA'), self.perf_hour, 220)
        responsive_row(v, [self.perf_wd_panel, self.perf_hour_panel], 2, 425)
        note = QLabel(tr('Rendimento: quanto sei più veloce (verde) o più lento (rosso) rispetto alla tua ao100 del momento, così i progressi nel tempo non falsano il confronto. Le barre mancanti hanno meno di 15 solve.'))
        note.setProperty("hint", True)
        note.setWordWrap(True)
        v.addWidget(note)
        v.addStretch(1)
        self._job = LatestJob(self, overlay=True, background=win.main.settings.color("bg"))

    def refresh(self):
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
                        details.setdefault(o, []).append(f"{get_event(ev).short_name}\t{n}")
            perf = None if ed is None else (A.relative_performance(ed, ed.weekdays, 7),
                                           A.relative_performance(ed, ed.hours, 24))
            return counts, details, perf
        self._job.run(work, lambda result: self._render_activity(result, y, today, first, last))

    def _render_activity(self, result, y, today, first, last):
        win, th = self.win, self.win.theme
        all_ed = win.data["all"]
        o0, o1 = first.toordinal(), last.toordinal()
        counts, details, perf = result
        self.heat.set_data(counts, first, last, {o: "\n".join(v) for o, v in details.items()})
        sel = {o: n for o, n in counts.items() if o0 <= o <= o1}
        total = sum(sel.values())
        self.heat_head.setText(tr('ATTIVITÀ  ·  {0} SOLVE ', f'{fmt_count(total)}')
                               + (tr('NEGLI ULTIMI 12 MESI') if not y else tr('NEL {0}', f'{y}')))
        st = A.streaks(set(counts), today.toordinal())
        length, active = st["current"], today.toordinal() in counts
        self.streak_flame.active = active
        self.streak_flame.color = QColor(streak_color(length, active))
        self.streak_flame.animations = bool(win.main.settings["streak_animation"])
        if active and self.streak_flame.animations and self.streak_flame.isVisible():
            if not self.streak_flame.clock.isActive():
                self.streak_flame.play()
        else:
            self.streak_flame.clock.stop()
            self.streak_flame.frame = 0
        self.streak_flame.update()
        self.streak_flame.setToolTip((tr('Streak attiva · animazione continua') if self.streak_flame.animations else
                                      tr('Streak attiva')) if active else tr('Una solve oggi per accendere la fiamma'))
        self.streak_days.setText(plural(length, tr('giorno'), tr('giorni')))
        next_level = next((n for n, _ in STREAK_LEVELS if n > length), None)
        if next_level is None:
            note = tr('Colore massimo raggiunto')
        else:
            remaining = next_level - length
            next_color = tr('primo') if length == 0 else tr('prossimo')
            note = (tr('{0} {1} al {2} colore', f"{(tr('Manca') if remaining == 1 else tr('Mancano'))}", f"{plural(remaining, tr('giorno'), tr('giorni'))}", f'{next_color}'))
        if not active:
            note = tr('Una solve oggi per accendere la fiamma.\n') + note
        self.streak_next.setText(note)
        self.t["n"].set(fmt_count(total), "", None, tr('tutti gli eventi'), th)
        span_days = (min(last, today) - first).days + 1
        share = pct(len(sel) / max(1, span_days) * 100)
        self.t["days"].set(fmt_count(len(sel)), "", None, tr('su {0} giorni ({1})', f'{span_days}', f'{share}'), th)
        le = st["longest_end"]
        self.t["long"].set(f"{st['longest']} g", "", None,
                           tr('fino al {0}', f'{day_text(le, False)}') if le else "", th)
        self.t["avg"].set(f"{total / len(sel):.0f}" if sel else "-", "", None, tr('media nei giorni con almeno una solve'), th)
        if sel:
            o, n = max(sel.items(), key=lambda kv: kv[1])
            self.t["top"].set(fmt_count(n), "", None, day_text(o), th)
        else:
            self.t["top"].set("-", "", None, "", th)
        # distribuzione per giorno e ora (tutti gli eventi, periodo scelto)
        m = (all_ed.days >= o0) & (all_ed.days <= o1)
        wd = np.bincount(all_ed.weekdays[m], minlength=7)[:7] if m.any() else np.zeros(7, int)
        hr = np.bincount(all_ed.hours[m], minlength=24)[:24] if m.any() else np.zeros(24, int)
        self.by_wd.set_data(A.WEEKDAYS_SHORT, wd.tolist(), th.accent, titles=[w.capitalize() for w in A.WEEKDAYS])
        self.by_hour.set_data([str(h) for h in range(24)], hr.tolist(), th.accent,
                              titles=[tr('ore {0}:00–{1}:59', f'{h}', f'{h}') for h in range(24)])
        # rendimento dell'evento scelto (tutto lo storico)
        ed = win.ed()
        name = get_event(win.event).short_name.upper()
        self.perf_wd_panel.head.setText(tr('RENDIMENTO PER GIORNO  ·  {0}', f'{name}'))
        self.perf_hour_panel.head.setText(tr('RENDIMENTO PER ORA  ·  {0}', f'{name}'))
        if ed is not None:
            rw, rh = perf
            self.perf_wd.set_data(A.WEEKDAYS_SHORT, [r[0] for r in rw], diverging=True, unit="%",
                                  value_fmt=lambda v: pct(v, symbol=False),
                                  titles=[w.capitalize() for w in A.WEEKDAYS],
                                  extra=[tr('{0} solve', f'{fmt_count(r[1])}') for r in rw])
            self.perf_hour.set_data([str(h) for h in range(24)], [r[0] for r in rh], diverging=True, unit="%",
                                    value_fmt=lambda v: pct(v, symbol=False),
                                    titles=[tr('ore {0}:00–{1}:59', f'{h}', f'{h}') for h in range(24)],
                                    extra=[tr('{0} solve', f'{fmt_count(r[1])}') for r in rh])
