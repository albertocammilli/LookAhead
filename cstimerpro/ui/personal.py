"""Profilo personale, obiettivi e riquadri della schermata principale."""

from __future__ import annotations

import json
import os
import time
from collections import Counter
from datetime import date, datetime, timedelta
from pathlib import Path

import numpy as np
from PyQt6.QtCore import QRectF, Qt, QTimer
from PyQt6.QtGui import QColor, QPainter, QPixmap
from PyQt6.QtWidgets import (QCheckBox, QComboBox, QDialog, QFileDialog, QFormLayout, QFrame, QGridLayout,
                             QHBoxLayout, QLabel, QLineEdit, QListWidget, QListWidgetItem, QMenu, QMessageBox,
                             QPlainTextEdit, QProgressBar, QPushButton, QSpinBox, QTabWidget, QVBoxLayout, QWidget)

from ..events import EVENT_ORDER, get_event
from ..model import atomic_write_json
from ..paths import data_dir
from ..progress import (GOAL_PERIODS, countdown, goal_applies, goal_progress, goal_sessions, improvement_summary,
                        new_goal, new_measurable_goal, period_deadline, streak_state)
from ..settings import IMPROVEMENT_REFS
from ..stats import solve_value
from ..timefmt import format_pct, format_value, parse_time_text
from .charts import ChartTheme
from .widgets import panel

NAMES = {"streak": "Streak", "improvement": "Rispetto al solito",
         "activity": "Attività", "goal": "Obiettivi"}
PAIR = ("streak", "improvement")


class DashboardCustomizeDialog(QDialog):
    """Visibilità e ordine dei riquadri, con i due progressi come coppia."""

    def __init__(self, parent, selected):
        super().__init__(parent)
        self.setWindowTitle("Personalizza il tuo spazio")
        self.setMinimumWidth(460)
        ordered = list(dict.fromkeys(k for k in selected if k in NAMES))
        ordered += [k for k in NAMES if k not in ordered]
        self._pair_order = [k for k in ordered if k in PAIR]
        self._order = list(dict.fromkeys("pair" if k in PAIR else k for k in ordered))
        self._rows = {}
        self._arrows = {}
        self._checks = {}

        root = QVBoxLayout(self)
        root.setContentsMargins(18, 18, 18, 18)
        root.setSpacing(12)
        title = QLabel("IL TUO SPAZIO")
        title.setProperty("heading", True)
        root.addWidget(title)
        hint = QLabel("Scegli cosa mostrare e usa le frecce per cambiare l’ordine. "
                      "Streak e Rispetto al solito restano affiancati.")
        hint.setProperty("hint", True)
        hint.setWordWrap(True)
        root.addWidget(hint)

        self.rows_layout = QVBoxLayout()
        self.rows_layout.setSpacing(8)
        root.addLayout(self.rows_layout)
        for block in self._order:
            row = panel()
            line = QVBoxLayout(row)
            line.setContentsMargins(12, 9, 12, 9)
            line.setSpacing(5)
            header = QHBoxLayout()
            header.setSpacing(4)
            if block == "pair":
                caption = QLabel("STREAK E CONFRONTO")
                caption.setProperty("heading", True)
                header.addWidget(caption)
            else:
                check = QCheckBox(NAMES[block])
                check.setChecked(block in selected)
                self._checks[block] = check
                header.addWidget(check)
            header.addStretch()
            arrows = []
            for label, step, description in (("↑", -1, "Sposta in alto"), ("↓", 1, "Sposta in basso")):
                button = QPushButton(label)
                button.setProperty("iconOnly", True)
                button.setFixedSize(28, 28)
                button.setToolTip(f"{description}: {'Streak e confronto' if block == 'pair' else NAMES[block]}")
                button.clicked.connect(lambda _checked=False, key=block, offset=step: self._move(key, offset))
                header.addWidget(button)
                arrows.append(button)
            self._arrows[block] = arrows
            line.addLayout(header)
            if block == "pair":
                self._pair_layout = QHBoxLayout()
                self._pair_layout.setSpacing(8)
                for key in self._pair_order:
                    check = QCheckBox(NAMES[key])
                    check.setChecked(key in selected)
                    self._checks[key] = check
                self._swap = QPushButton("⇄")
                self._swap.setProperty("iconOnly", True)
                self._swap.setFixedSize(28, 28)
                self._swap.setToolTip("Scambia la posizione dei due riquadri")
                self._swap.clicked.connect(self._swap_pair)
                self._fill_pair_layout()
                line.addLayout(self._pair_layout)
            self._rows[block] = row
            self.rows_layout.addWidget(row)

        actions = QHBoxLayout()
        actions.addStretch()
        cancel = QPushButton("Annulla")
        cancel.setProperty("ghost", True)
        cancel.clicked.connect(self.reject)
        save = QPushButton("Salva layout")
        save.setProperty("primary", True)
        save.setDefault(True)
        save.clicked.connect(self.accept)
        actions.addWidget(cancel)
        actions.addWidget(save)
        root.addLayout(actions)
        self._update_arrows()

    def _fill_pair_layout(self):
        while self._pair_layout.count():
            self._pair_layout.takeAt(0)
        self._pair_layout.addWidget(self._checks[self._pair_order[0]])
        self._pair_layout.addWidget(self._swap)
        self._pair_layout.addWidget(self._checks[self._pair_order[1]])
        self._pair_layout.addStretch()

    def _swap_pair(self):
        self._pair_order.reverse()
        self._fill_pair_layout()

    def _move(self, block, step):
        source = self._order.index(block)
        target = source + step
        if not 0 <= target < len(self._order):
            return
        self._order[source], self._order[target] = self._order[target], self._order[source]
        row = self._rows[block]
        self.rows_layout.removeWidget(row)
        self.rows_layout.insertWidget(target, row)
        self._update_arrows()

    def _update_arrows(self):
        for i, block in enumerate(self._order):
            self._arrows[block][0].setEnabled(i > 0)
            self._arrows[block][1].setEnabled(i < len(self._order) - 1)

    def selection(self):
        ordered = []
        for block in self._order:
            ordered.extend(self._pair_order if block == "pair" else (block,))
        return [key for key in ordered if self._checks[key].isChecked()]


def _ordinals(solves) -> np.ndarray:
    """Giorno locale (ordinale) di ogni solve."""
    return np.fromiter((date.fromtimestamp(v.date).toordinal() for v in solves),
                       dtype=np.int64, count=len(solves))


class PersonalData:
    """Nome, bio, immagine e obiettivi (personal.json)."""

    def __init__(self):
        self.path = os.path.join(data_dir(), "personal.json")
        self.data = dict(name="", bio="", avatar="", goals=[])
        if os.path.exists(self.path):
            try:
                with open(self.path, encoding="utf-8") as f:
                    loaded = json.load(f)
                if not isinstance(loaded, dict):
                    raise ValueError("formato non valido")
                self.data.update(loaded)
            except (OSError, ValueError):
                # file rovinato: l'app parte lo stesso e il file resta da parte, non sovrascritto
                try:
                    os.replace(self.path, self.path + ".rovinato")
                except OSError:
                    pass

    def save(self):
        atomic_write_json(self.path, self.data)


class Flame(QWidget):
    FRAMES = 90

    def __init__(self):
        super().__init__()
        self.sprite = QPixmap(str(Path(__file__).parents[1] / "assets" / "flame.png"))
        self.frame = 0
        self.color = QColor("#858991")
        self.active = False
        self.animations = True
        self.loop = False
        self.started = 0.0
        self._tinted: QPixmap | None = None       # sprite già colorato (si rifà solo se cambia il colore)
        self._tinted_color = None
        self.clock = QTimer(self, interval=33, timeout=self._step)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setMinimumSize(38, 38)

    def play(self):
        if self.active and self.animations:
            self.started = time.monotonic()
            self.frame = 0
            self.clock.start()

    def _step(self):
        elapsed = int((time.monotonic() - self.started) * 30)
        if self.loop:
            self.frame = elapsed % self.FRAMES
        else:
            self.frame = min(self.FRAMES - 1, elapsed)
            if self.frame >= self.FRAMES - 1:
                self.clock.stop()
                self.frame = 0
        self.update()

    def mouseReleaseEvent(self, event):
        if not self.loop and event.button() == Qt.MouseButton.LeftButton:
            self.play()

    def showEvent(self, event):
        super().showEvent(event)
        if self.loop:
            self.play()

    def hideEvent(self, event):
        self.clock.stop()
        self.frame = 0
        super().hideEvent(event)

    def _tinted_sprite(self) -> QPixmap:
        """Tutti i fotogrammi colorati insieme, una volta per colore (non a ogni fotogramma)."""
        if self._tinted is None or self._tinted_color != self.color.rgba():
            tinted = self.sprite.copy()
            p = QPainter(tinted)
            p.setCompositionMode(QPainter.CompositionMode.CompositionMode_Multiply)
            p.fillRect(tinted.rect(), self.color)
            p.setCompositionMode(QPainter.CompositionMode.CompositionMode_DestinationIn)
            p.drawPixmap(0, 0, self.sprite)
            p.end()
            self._tinted, self._tinted_color = tinted, self.color.rgba()
        return self._tinted

    def paintEvent(self, event):
        if self.sprite.isNull():
            return
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
        cell = self.sprite.width() // 10
        side = min(self.width(), self.height())
        p.drawPixmap(QRectF((self.width() - side) // 2, (self.height() - side) // 2, side, side),
                     self._tinted_sprite(),
                     QRectF((self.frame % 10) * cell, (self.frame // 10) * cell, cell, cell))


class MiniActivity(QWidget):
    def __init__(self):
        super().__init__()
        self.counts = {}
        self.accent = QColor("#6c8cff")
        self.setMouseTracking(True)
        self.setMinimumHeight(45)

    def cells(self):
        columns = max(4, min(53, int(self.width() / max(5, self.height() / 7))))
        today = date.today()
        start = today - timedelta(days=today.weekday() + (columns - 1) * 7)
        step = min(self.width() / columns, self.height() / 7)
        for col in range(columns):
            for row in range(7):
                day = start + timedelta(days=col * 7 + row)
                if day <= today:
                    yield day, QRectF(col * step, row * step, max(2, step - 2), max(2, step - 2))

    def paintEvent(self, event):
        p = QPainter(self)
        p.setPen(Qt.PenStyle.NoPen)
        peak = max(self.counts.values(), default=1)
        for day, rect in self.cells():
            n = self.counts.get(day.toordinal(), 0)
            c = QColor(self.accent)
            c.setAlphaF(0.10 if not n else 0.3 + 0.7 * min(1, (n / peak) ** 0.5))
            p.setBrush(c)
            p.drawRoundedRect(rect, 2, 2)

    def mouseMoveEvent(self, event):
        for day, rect in self.cells():
            if rect.contains(event.position()):
                self.setToolTip(f"{day:%d/%m/%Y} · {self.counts.get(day.toordinal(), 0)} solve")
                break


class Dashboard(QFrame):
    def __init__(self, main):
        # figlio della finestra (e le schede figlie sue) fin da subito: refresh() li rende
        # visibili prima che entrino nel layout, e un widget senza genitore visibile diventa
        # una finestra a sé (le finestrelle bianche che lampeggiavano all'avvio)
        super().__init__(main)
        self.main = main
        self.setFixedHeight(340)
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 8, 0, 0)
        head = QHBoxLayout()
        title = QLabel("IL TUO SPAZIO")
        title.setProperty("heading", True)
        head.addWidget(title)
        head.addStretch()
        edit = QPushButton("Personalizza")
        edit.setProperty("ghost", True)
        edit.clicked.connect(self.customize)
        head.addWidget(edit)
        root.addLayout(head)
        self.grid = QGridLayout()
        self.grid.setSpacing(8)
        root.addLayout(self.grid, 1)
        self.cards = {}
        for key, name in NAMES.items():
            card = panel(self)
            lay = QVBoxLayout(card)
            lay.setContentsMargins(10, 6, 10, 6)
            lay.setSpacing(1)
            caption = QLabel(name.upper())
            caption.setProperty("heading", True)
            lay.addWidget(caption)
            self.cards[key] = card
        self.flame = Flame()
        self.streak = QLabel("0 giorni")
        self.streak.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.cards["streak"].layout().addWidget(self.flame, 1)
        self.cards["streak"].layout().addWidget(self.streak)
        self.improvement = QLabel("—")
        self.improvement.setWordWrap(True)
        self.improvement.setTextFormat(Qt.TextFormat.RichText)
        self.improvement.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        self.cards["improvement"].layout().addWidget(self.improvement, 1)
        # clic destro sul riquadro: con cosa confrontare la media di oggi
        card = self.cards["improvement"]
        card.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        card.customContextMenuRequested.connect(self._improvement_menu)
        self.heat = MiniActivity()
        self.cards["activity"].layout().addWidget(self.heat, 1)
        self.goal = QLabel()
        self.goal.setTextFormat(Qt.TextFormat.PlainText)
        self.goal.setWordWrap(True)
        self.remaining = QLabel()
        self.remaining.setStyleSheet("font-size: 17px; font-weight: 600;")
        goal_head = QHBoxLayout()
        self.goal_select = QComboBox()
        self.goal_select.setSizeAdjustPolicy(QComboBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.goal_select.setMinimumContentsLength(8)
        self.goal_select.currentIndexChanged.connect(lambda _: self._show_goal())
        goal_head.addWidget(self.goal_select, 1)
        manage = QPushButton("Gestisci")
        manage.setProperty("ghost", True)
        manage.clicked.connect(lambda: self.open_personal(1))
        goal_head.addWidget(manage)
        self.goal_bar = QProgressBar()
        self.goal_bar.setTextVisible(False)
        self.goal_bar.setFixedHeight(8)
        self.goal_bar.setRange(0, 1000)
        self.goal_value = QLabel()
        self.goal_value.setProperty("hint", True)
        self.goal_value.setWordWrap(True)
        gl = self.cards["goal"].layout()
        gl.addLayout(goal_head)
        gl.addWidget(self.goal, 1)
        gl.addWidget(self.goal_value)
        gl.addWidget(self.goal_bar)
        gl.addWidget(self.remaining)
        self._layout_key = None
        self._day = None
        # solve per giorno e tempi dell'evento corrente: in cache finché non cambia nulla
        self._activity_signature = None
        self._activity_cache = None
        self._days_cache: dict[str, tuple] = {}
        self._tick = QTimer(self, interval=1000, timeout=self.tick)
        self._tick.start()
        self.refresh()

    def open_personal(self, tab=0):
        PersonalDialog(self.main, tab).exec()
        self.refresh()

    def customize(self):
        dlg = DashboardCustomizeDialog(self, self.main.settings["dashboard_widgets"])
        if dlg.exec():
            self.main.settings.set("dashboard_widgets", dlg.selection())
            self.refresh()

    def has_solves_today(self) -> bool:
        counts, _, _ = self._activity_data()
        return bool(counts[date.today().toordinal()])

    def refresh(self, celebrate=False):
        s = self.main.settings
        self.setVisible(s["dashboard_show"])
        keys = tuple(dict.fromkeys(k for k in s["dashboard_widgets"] if k in NAMES))
        if keys != self._layout_key:
            self._relayout(keys)
        counts, event_days, event_vals = self._activity_data()
        today = date.today()
        length, active, color = streak_state(counts, today)
        self.flame.active = active
        self.flame.animations = s["streak_animation"]
        self.flame.color = QColor(color)
        if not active or not self.flame.animations:
            self.flame.clock.stop()
            self.flame.frame = 0
        self.flame.update()
        self.streak.setText(f"{length} " + ("giorno" if length == 1 else "giorni"))
        self.flame.setToolTip("Streak attiva · clic per animare" if active else "Una solve oggi per accendere la streak")
        if celebrate:
            self.flame.play()
        self.heat.counts = counts
        self.heat.accent = QColor(s.color("accent"))
        self.heat.update()
        self._show_improvement(event_days, event_vals, today)
        old = self.goal_select.currentData()
        self.goal_select.blockSignals(True)
        self.goal_select.clear()
        # solo gli obiettivi dell'evento corrente (e della sessione aperta, se ne hanno una)
        store = self.main.store
        for goal in self.main.personal.data["goals"]:
            if not goal["done"] and goal_applies(goal, store.current.event, store.current_id):
                self.goal_select.addItem(goal["text"], goal["id"])
                self.goal_select.setItemData(self.goal_select.count() - 1, goal_scope_text(goal, store),
                                             Qt.ItemDataRole.ToolTipRole)
        self.goal_select.setCurrentIndex(max(0, self.goal_select.findData(old)))
        self.goal_select.blockSignals(False)
        self._day = today
        self._show_goal()

    def _selected_goal(self):
        return next((g for g in self.main.personal.data["goals"] if g["id"] == self.goal_select.currentData()), None)

    def _show_goal(self):
        """Obiettivo scelto: per quelli misurabili il valore raggiunto e la barra."""
        goal = self._selected_goal()
        progress = goal_progress(goal, self.main.store.sessions, self.main.settings["millis"]) if goal else None
        self.goal_bar.setVisible(progress is not None)
        self.goal_value.setVisible(progress is not None)
        if progress is not None:
            self.goal_bar.setValue(int(progress["fraction"] * 1000))
            self.goal_value.setText(goal_progress_text(goal, progress, self._fmt))
        self.tick()

    def _fmt(self, v):
        return format_value(v, self.main.settings["millis"], self.main.settings["decimal_sep"])

    def _relayout(self, keys):
        while self.grid.count():
            self.grid.takeAt(0)
        for row in range(4):
            self.grid.setRowStretch(row, 0)
        for k, card in self.cards.items():
            card.setVisible(k in keys)
        blocks = list(dict.fromkeys("pair" if k in PAIR else k for k in keys))
        for row, block in enumerate(blocks):
            if block == "pair":
                pair = [k for k in keys if k in PAIR]
                if len(pair) == 2:
                    for col, key in enumerate(pair):
                        self.grid.addWidget(self.cards[key], row, col)
                else:
                    self.grid.addWidget(self.cards[pair[0]], row, 0, 1, 2)
            else:
                self.grid.addWidget(self.cards[block], row, 0, 1, 2)
            self.grid.setRowStretch(row, 2 if block == "goal" else 1)
        self._layout_key = keys

    def _show_improvement(self, event_days, event_vals, today):
        """Media di oggi contro il riferimento scelto (impostazione `improvement_ref`)."""
        s = self.main.settings
        ref = s["improvement_ref"]
        ref_label, ref_text = IMPROVEMENT_REFS.get(ref, IMPROVEMENT_REFS["month"])
        r = improvement_summary(event_days, event_vals, today.toordinal(), ref)
        th = ChartTheme(s["colors"])
        muted = s.color("text_muted")

        def fmt(v):
            return format_value(v, s["millis"], s["decimal_sep"])

        # come si legge nel riquadro: "media ultimi 30 giorni", "media del 21/09"...
        phrase = {"prev_day": "media del giorno precedente", "week": "media ultimi 7 giorni",
                  "month": "media ultimi 30 giorni", "year": "media ultimi 12 mesi",
                  "all": "media di sempre"}.get(ref, "media ultimi 30 giorni")
        if ref == "prev_day" and r["base_day"] is not None:
            phrase = "media del " + date.fromordinal(r["base_day"]).strftime("%d/%m")
        small = f"<div style='font-size:11px; color:{muted};'>"
        if not r["today_count"]:
            head = "<div style='font-size:16px; font-weight:600;'>Nessuna solve oggi</div>"
            lines = [f"confronto con: {ref_label}"]
        elif not r["base_count"]:
            head = "<div style='font-size:16px; font-weight:600;'>Storico insufficiente</div>"
            lines = [f"media di oggi {fmt(r['today_mean'])}", f"nessuna solve: {ref_label}"]
        else:
            delta = r["delta"]
            if abs(delta) < 0.05:
                word, color = "in linea", s.color("text")
            else:
                word, color = ("più veloce", th.good.name()) if delta > 0 else ("più lento", th.bad.name())
            pct = format_pct(abs(delta))
            head = (f"<div style='font-weight:600; color:{color};'><span style='font-size:19px;'>{pct}</span>"
                    f"<span style='font-size:13px;'>&nbsp;{word}</span></div>")
            lines = [f"oggi {fmt(r['today_mean'])} · vs {fmt(r['base_mean'])}", phrase]
        self.improvement.setText(head + small + "<br>".join(lines) + "</div>")
        self.improvement.setToolTip(
            f"Media di oggi ({r['today_count']} solve) contro la media di confronto: {ref_text} "
            f"({r['base_count']} solve). Evento corrente, DNF esclusi.\n"
            "Clic destro per cambiare il confronto (anche in Impostazioni > Il tuo spazio).")

    def _improvement_menu(self, pos):
        s = self.main.settings
        m = QMenu(self)
        m.addSection("Confronta la media di oggi con")
        for key, (label, _text) in IMPROVEMENT_REFS.items():
            a = m.addAction(label.capitalize() if key != "prev_day" else "Giorno precedente con solve")
            a.setCheckable(True)
            a.setChecked(s["improvement_ref"] == key)
            a.triggered.connect(lambda _=False, k=key: s.set("improvement_ref", k))
        m.exec(self.cards["improvement"].mapToGlobal(pos))

    def _activity_signature_now(self):
        s = self.main.settings
        current_event = self.main.store.current.event
        return (date.today(), s["millis"], current_event,
                tuple((v.id, len(v.solves), id(v.stats.vals)) for v in self.main.store.sessions))

    def solve_added(self, solve):
        """Aggiorna la cache del riepilogo dopo una nuova solve."""
        if self._activity_cache is None:
            return
        s = self.main.settings
        counts, event_days, event_vals = self._activity_cache
        day = datetime.fromtimestamp(solve.date).date()
        counts[day.toordinal()] += 1
        if self.main.store.current.event == self._activity_signature[2] and self.main.store.current.is_normal:
            value = solve_value(solve.raw, solve.penalty, s["millis"])
            if np.isfinite(value):
                event_days.append(day.toordinal())
                event_vals.append(value)
        self._activity_signature = self._activity_signature_now()

    def _session_days(self, session):
        """Giorno (ordinale) di ogni solve della sessione, in cache: dopo un'aggiunta si
        convertono solo le solve nuove."""
        cache = self._days_cache
        solves = session.solves
        n = len(solves)
        first, last = (solves[0].date, solves[-1].date) if n else (None, None)
        hit = cache.get(session.id)
        if hit is not None:
            n0, first0, last0, days = hit
            if (n0, first0, last0) == (n, first, last):
                return days
            if 0 < n0 < n and first0 == first and solves[n0 - 1].date == last0:
                days = np.concatenate([days, _ordinals(solves[n0:])])
                cache[session.id] = (n, first, last, days)
                return days
        days = _ordinals(solves)
        cache[session.id] = (n, first, last, days)
        return days

    def _activity_data(self):
        """Solve per giorno (tutti gli eventi) e, per l'evento corrente, giorno e tempo
        delle solve valide (liste: dopo una solve si aggiungono in coda)."""
        signature = self._activity_signature_now()
        if signature == self._activity_signature:
            return self._activity_cache
        millis = self.main.settings["millis"]
        current_event = signature[2]
        counts = Counter()
        event_days, event_vals = [], []
        for session in self.main.store.sessions:
            days = self._session_days(session)
            if not days.size:
                continue
            unique, number = np.unique(days, return_counts=True)
            counts.update(dict(zip(unique.tolist(), number.tolist())))
            if session.event != current_event or not session.is_normal:
                continue
            values = session.ensure_stats(millis).vals
            ok = np.isfinite(values)
            event_days.extend(days[ok].tolist())
            event_vals.extend(values[ok].tolist())
        # la firma va ricalcolata: ensure_stats può aver sostituito gli array delle statistiche
        self._activity_signature = self._activity_signature_now()
        self._activity_cache = counts, event_days, event_vals
        return self._activity_cache

    def tick(self):
        if self._day is not None and self._day != date.today():
            self.refresh()
            return
        goal = self._selected_goal()
        self.goal.setText("" if goal else "Aggiungi un obiettivo")
        self.goal.setVisible(goal is None)
        self.remaining.setText(countdown(goal) if goal else "")
        self.remaining.setVisible(goal is not None)


def goal_progress_text(goal, progress, fmt) -> str:
    """"ao12: 16.20 → 15.00 · 45%" o "12 / 50 solve sotto 12.00"."""
    if goal.get("kind") == "record":
        label = "singolo" if goal["metric"] == "single" else goal["metric"]
        best = fmt(progress["value"]) if progress["value"] != float("inf") else "ancora nessuno"
        return f"{label}: {best} → {fmt(goal['target'])}  ·  {format_pct(progress['fraction'] * 100)}"
    under = f" sotto {fmt(goal['target'])}" if goal.get("target") is not None else ""
    return f"{progress['value']} / {goal['count']} solve{under}"


def goal_scope_text(goal, store) -> str:
    """"3x3 · Sessione 2 (3x3)", "3x3", "Tutti gli eventi"."""
    event = goal.get("event")
    if not event:
        return "Tutti gli eventi"
    text = get_event(event).name
    sid = goal.get("session")
    if sid:
        session = store.find(sid)
        text += " · " + (session.name if session is not None else "sessione eliminata")
    return text


class PersonalDialog(QDialog):
    def __init__(self, main, tab=0, parent=None):
        super().__init__(parent or main)
        self.main = main
        self.setWindowTitle("Il tuo profilo")
        self.resize(640, 560)
        root = QVBoxLayout(self)
        tabs = QTabWidget()
        root.addWidget(tabs)
        profile = QWidget()
        form = QFormLayout(profile)
        self.avatar = QLabel()
        self.avatar.setFixedSize(90, 90)
        self.avatar_path = main.personal.data["avatar"]
        self.show_avatar()
        form.addRow("Immagine", self.avatar)
        choose = QPushButton("Scegli immagine…")
        choose.clicked.connect(self.choose_avatar)
        form.addRow("", choose)
        remove = QPushButton("Rimuovi immagine")
        remove.clicked.connect(self.remove_avatar)
        form.addRow("", remove)
        self.name = QLineEdit(main.personal.data["name"])
        self.name.setMaxLength(80)
        self.bio = QLineEdit(main.personal.data["bio"])
        self.bio.setMaxLength(180)
        form.addRow("Nome", self.name)
        form.addRow("Bio", self.bio)
        save = QPushButton("Salva profilo")
        save.clicked.connect(self.save_profile)
        form.addRow("", save)
        tabs.addTab(profile, "Profilo")
        goals = QWidget()
        lay = QVBoxLayout(goals)
        self.list = QListWidget()
        self.list.currentRowChanged.connect(self.select_goal)
        lay.addWidget(self.list, 1)
        kind_row = QHBoxLayout()
        kind_row.addWidget(QLabel("Tipo"))
        self.kind = QComboBox()
        for key, label in (("text", "Testo libero"), ("record", "Record sotto un tempo (es. ao12 sotto 15)"),
                           ("count", "Solve sotto un tempo (es. 50 solve sub-12, o 100 solve)")):
            self.kind.addItem(label, key)
        self.kind.currentIndexChanged.connect(lambda _: self._kind_changed())
        kind_row.addWidget(self.kind, 1)
        lay.addLayout(kind_row)
        self.text = QPlainTextEdit()
        self.text.setPlaceholderText("Scrivi il tuo obiettivo")
        self.text.setMaximumHeight(80)
        lay.addWidget(self.text)
        self.suggestion = QComboBox()
        self.suggestion.addItems(["Idee per il tuo prossimo obiettivo…", "Allenare F2L senza pause",
                                  "Imparare 5 nuovi PLL", "Fare 100 solve consapevoli",
                                  "Portare la ao12 sotto 20 secondi"])
        self.suggestion.activated.connect(
            lambda i: self.text.setPlainText(self.suggestion.itemText(i)) if i else None)
        lay.addWidget(self.suggestion)
        # obiettivi misurabili: cosa, quanto e sotto che tempo
        self.measure = QWidget()
        mrow = QHBoxLayout(self.measure)
        mrow.setContentsMargins(0, 0, 0, 0)
        self.metric = QComboBox()
        self.metric.addItem("singolo", "single")
        self.metric.addItem("mo3", "mo3")
        for n in main.settings["stats_averages"]:
            self.metric.addItem(f"ao{n}", f"ao{n}")
        self.count = QSpinBox()
        self.count.setRange(1, 100000)
        self.count.setValue(50)
        self.count.setSuffix(" solve")
        self.target = QLineEdit()
        self.target.setPlaceholderText("tempo, es. 15.00")
        self.target.setMaximumWidth(140)
        self._under = QLabel("sotto")
        mrow.addWidget(self.metric)
        mrow.addWidget(self.count)
        mrow.addWidget(self._under)
        mrow.addWidget(self.target)
        mrow.addStretch(1)
        lay.addWidget(self.measure)
        # a cosa si riferisce: un evento (o tutti) e, volendo, una sola sessione
        scope = QHBoxLayout()
        scope.addWidget(QLabel("Vale per"))
        self.scope_event = QComboBox()
        self.scope_event.addItem("Tutti gli eventi", None)
        for e in EVENT_ORDER:
            self.scope_event.addItem(get_event(e).name, e)
        self.scope_session = QComboBox()
        self.scope_session.setMinimumContentsLength(14)
        self.scope_event.currentIndexChanged.connect(lambda _: self._fill_sessions())
        scope.addWidget(self.scope_event)
        scope.addWidget(self.scope_session, 1)
        lay.addLayout(scope)
        self._set_scope(main.store.current.event, None)
        row = QHBoxLayout()
        row.addWidget(QLabel("Periodo"))
        self.period = QComboBox()
        for key in ("duration", "day", "week", "month"):
            self.period.addItem({"duration": "Durata da adesso"}.get(key, GOAL_PERIODS[key].capitalize()), key)
        self.period.currentIndexChanged.connect(lambda _: self._kind_changed())
        row.addWidget(self.period)
        self.duration = QSpinBox()
        self.duration.setRange(1, 10000)
        self.duration.setValue(7)
        self.unit = QComboBox()
        for label, seconds in [("minuti", 60), ("ore", 3600), ("giorni", 86400), ("settimane", 604800)]:
            self.unit.addItem(label, seconds)
        self.unit.setCurrentIndex(2)
        row.addWidget(self.duration)
        row.addWidget(self.unit)
        self.add = QPushButton("Crea obiettivo")
        self.add.clicked.connect(self.add_goal)
        row.addWidget(self.add)
        lay.addLayout(row)
        self.clock_label = QLabel()
        lay.addWidget(self.clock_label)
        actions = QHBoxLayout()
        for label, fn in [("Salva modifiche", self.edit_goal), ("Ricomincia durata", self.restart_goal),
                          ("Completa", self.complete_goal), ("Elimina", self.delete_goal)]:
            b = QPushButton(label)
            b.clicked.connect(fn)
            actions.addWidget(b)
        lay.addLayout(actions)
        tabs.addTab(goals, "Obiettivi")
        tabs.setCurrentIndex(tab)
        close = QPushButton("Chiudi")
        close.clicked.connect(self.accept)
        root.addWidget(close)
        self._kind_changed()
        self.reload()
        self.clock = QTimer(self, interval=1000, timeout=self.tick)
        self.clock.start()

    def _kind_changed(self):
        kind = self.kind.currentData()
        text = kind == "text"
        self.text.setVisible(text)
        self.suggestion.setVisible(text)
        self.measure.setVisible(not text)
        self.metric.setVisible(kind == "record")
        self.count.setVisible(kind == "count")
        self._under.setText("sotto" if kind == "record" else "sotto (facoltativo)")
        self.target.setPlaceholderText("tempo, es. 15.00" if kind == "record" else "vuoto = qualsiasi tempo")
        by_duration = self.period.currentData() == "duration"
        self.duration.setVisible(by_duration)
        self.unit.setVisible(by_duration)

    def _fmt(self, v):
        return format_value(v, self.main.settings["millis"], self.main.settings["decimal_sep"])

    def show_avatar(self):
        self.avatar.setPixmap(QPixmap(self.avatar_path).scaled(90, 90, Qt.AspectRatioMode.KeepAspectRatio,
                                                              Qt.TransformationMode.SmoothTransformation))

    def choose_avatar(self):
        path, _ = QFileDialog.getOpenFileName(self, "Immagine profilo", "", "Immagini (*.png *.jpg *.jpeg *.webp)")
        if path:
            pm = QPixmap(path)
            if pm.isNull():
                QMessageBox.warning(self, "Immagine", "Impossibile aprire questa immagine.")
                return
            # Copia gestita: l'immagine rimane disponibile anche se l'originale viene spostato.
            target = os.path.join(data_dir(), "avatar.png")
            if not pm.scaled(512, 512, Qt.AspectRatioMode.KeepAspectRatio,
                             Qt.TransformationMode.SmoothTransformation).save(target):
                QMessageBox.warning(self, "Immagine", "Impossibile salvare questa immagine.")
                return
            self.avatar_path = target
            self.show_avatar()

    def remove_avatar(self):
        self.avatar_path = ""
        self.show_avatar()

    def persist(self):
        try:
            self.main.personal.save()
        except OSError as e:
            QMessageBox.warning(self, "Salvataggio", str(e))
            return False
        self.main.dashboard.refresh()
        return True

    def save_profile(self):
        self.main.personal.data.update(name=self.name.text().strip(), bio=self.bio.text().strip(),
                                       avatar=self.avatar_path)
        if self.persist():
            self.main.show_toast("Profilo salvato")

    def selected(self):
        item = self.list.currentItem()
        return next((g for g in self.main.personal.data["goals"]
                     if item and g["id"] == item.data(Qt.ItemDataRole.UserRole)), None)

    def _fill_sessions(self, session_id=None):
        event = self.scope_event.currentData()
        self.scope_session.clear()
        self.scope_session.addItem("Tutte le sessioni dell'evento" if event else "-", None)
        if event:
            for s in self.main.store.sessions:
                if s.event == event:
                    self.scope_session.addItem("Solo " + s.name, s.id)
        self.scope_session.setEnabled(bool(event))
        self.scope_session.setCurrentIndex(max(0, self.scope_session.findData(session_id)))

    def _set_scope(self, event, session_id):
        self.scope_event.blockSignals(True)
        self.scope_event.setCurrentIndex(max(0, self.scope_event.findData(event)))
        self.scope_event.blockSignals(False)
        self._fill_sessions(session_id)

    def _scope(self):
        event = self.scope_event.currentData()
        return event, (self.scope_session.currentData() if event else None)

    def reload(self):
        selected = self.selected()
        self.list.clear()
        for g in self.main.personal.data["goals"]:
            item = QListWidgetItem(("✓ " if g["done"] else "") + g["text"]
                                   + f"   ·   {goal_scope_text(g, self.main.store)}")
            item.setData(Qt.ItemDataRole.UserRole, g["id"])
            self.list.addItem(item)
            if selected and selected["id"] == g["id"]:
                self.list.setCurrentItem(item)
        self.tick()

    def select_goal(self, row):
        goal = self.selected()
        if goal:
            self.text.setPlainText(goal["text"])
            self._set_scope(goal.get("event"), goal.get("session"))
            self.kind.setCurrentIndex(max(0, self.kind.findData(goal.get("kind", "text"))))
        self.tick()

    def tick(self):
        g = self.selected()
        text = countdown(g) if g else ""
        progress = goal_progress(g, self.main.store.sessions, self.main.settings["millis"]) if g else None
        if progress is not None:
            text += "   ·   " + goal_progress_text(g, progress, self._fmt)
        self.clock_label.setText(text)

    def _duration(self, now: float) -> float:
        period = self.period.currentData()
        if period == "duration":
            return self.duration.value() * self.unit.currentData()
        return period_deadline(period, now) - now

    def add_goal(self):
        now = time.time()
        kind = self.kind.currentData()
        try:
            event, session = self._scope()
            if kind == "text":
                goal = new_goal(self.text.toPlainText(), self._duration(now), now=now, event=event, session=session)
            else:
                raw = self.target.text().strip()
                # "15" sono 15 secondi (non 15 centesimi come nell'inserimento dei tempi)
                target = parse_time_text(raw if any(c in raw for c in ".,:") else raw + ".") if raw else None
                if raw and not target:
                    raise ValueError("Tempo non valido (es. 15.00 o 1:05.30).")
                metric = self.metric.currentData()
                start = None
                if kind == "record" and event:
                    probe = dict(event=event, session=session)
                    millis = self.main.settings["millis"]
                    scope = goal_sessions(probe, self.main.store.sessions)
                    start = min((x.ensure_stats(millis).best(metric)[0] for x in scope if x.solves), default=None)
                goal = new_measurable_goal(kind, event, session, now, self.period.currentData(), self._duration(now),
                                           metric, float(target) if target else None, self.count.value(), start,
                                           self._fmt)
        except ValueError as e:
            QMessageBox.warning(self, "Obiettivo", str(e))
            return
        self.main.personal.data["goals"].append(goal)
        self.persist()
        self.reload()
        self.list.setCurrentRow(self.list.count() - 1)

    def edit_goal(self):
        g = self.selected()
        if g and g.get("kind", "text") == "text" and self.text.toPlainText().strip():
            g["text"] = self.text.toPlainText().strip()
            g["event"], g["session"] = self._scope()     # si può spostare su un altro evento o sessione
            self.persist()
            self.reload()

    def restart_goal(self):
        g = self.selected()
        if g:
            now = time.time()
            g.update(created=now, deadline=now + self._duration(now), done=False)
            g.pop("completed", None)
            if g.get("kind") == "record":
                millis = self.main.settings["millis"]
                g["start"] = min((x.ensure_stats(millis).best(g["metric"])[0]
                                  for x in goal_sessions(g, self.main.store.sessions) if x.solves), default=None)
            self.persist()
            self.reload()

    def complete_goal(self):
        g = self.selected()
        if g and not g["done"]:
            g["done"] = True
            g["completed"] = time.time()
            self.persist()
            self.reload()
            if self.main.settings["notify_goals"]:
                self.main.celebrate("Obiettivo completato!\n" + g["text"])

    def delete_goal(self):
        g = self.selected()
        if g:
            self.main.personal.data["goals"].remove(g)
            self.persist()
            self.reload()
