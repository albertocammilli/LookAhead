"""Profilo personale, obiettivi e riquadri della schermata principale."""

from __future__ import annotations

from cstimerpro.i18n import tr

import json
import os
import time
from collections import Counter
from datetime import date, datetime, timedelta
from pathlib import Path

import numpy as np
from PyQt6.QtCore import QEvent, QRectF, QSize, Qt, QTimer
from PyQt6.QtGui import QColor, QPainter, QPixmap
from PyQt6.QtWidgets import (QCheckBox, QComboBox, QFileDialog, QFormLayout, QFrame, QGridLayout,
                             QHBoxLayout, QLabel, QLineEdit, QListWidget, QListWidgetItem, QMenu,
                             QPlainTextEdit, QProgressBar, QPushButton, QSpinBox, QTabWidget, QToolButton,
                             QVBoxLayout, QWidget)

from ..events import EVENT_ORDER, get_event
from ..model import atomic_write_json
from ..paths import data_dir
from ..progress import (DAY_KINDS, GOAL_PERIODS, GOALS_VERSION, countdown, goal_applies, goal_archive_info,
                        goal_place, goal_progress, goal_sessions, goal_text, improvement_summary, metric_label,
                        migrate_goals, new_goal, new_measurable_goal, pb_and_baseline, period_deadline,
                        streak_state)
from ..settings import IMPROVEMENT_REFS
from ..stats import solve_value
from ..timefmt import format_pct, format_value, parse_time_text
from . import motion
from .charts import ChartTheme, fmt_day
from .dialogs import StyledDialog, hairline, message
from .dialogs import card as dialog_card
from .icons import ui_icon
from .theme import accent_text_color, mix, rgba
from .widgets import circle_pixmap, load_oriented, panel

NAMES = {"streak": "Streak", "improvement": tr('Rispetto al solito'),
         "activity": tr('Attività'), "goal": tr('Obiettivi')}
PAIR = ("streak", "improvement")


class DashboardCustomizeDialog(StyledDialog):
    """Visibilità e ordine dei riquadri, con i due progressi come coppia."""

    def __init__(self, parent, selected):
        super().__init__(parent, tr('Personalizza il tuo spazio'),
                         tr('Scegli cosa mostrare e usa le frecce per cambiare l’ordine. Streak e Rispetto al solito restano affiancati.'),
                         "dashboard", width=500)
        ordered = list(dict.fromkeys(k for k in selected if k in NAMES))
        ordered += [k for k in NAMES if k not in ordered]
        self._pair_order = [k for k in ordered if k in PAIR]
        self._order = list(dict.fromkeys("pair" if k in PAIR else k for k in ordered))
        self._rows = {}
        self._arrows = {}
        self._checks = {}

        self.rows_layout = QVBoxLayout()
        self.rows_layout.setSpacing(8)
        self.body.addLayout(self.rows_layout)
        for block in self._order:
            row = panel()
            line = QVBoxLayout(row)
            line.setContentsMargins(12, 9, 12, 9)
            line.setSpacing(5)
            header = QHBoxLayout()
            header.setSpacing(4)
            if block == "pair":
                caption = QLabel(tr('STREAK E CONFRONTO'))
                caption.setProperty("heading", True)
                header.addWidget(caption)
            else:
                check = QCheckBox(NAMES[block])
                check.setChecked(block in selected)
                self._checks[block] = check
                header.addWidget(check)
            header.addStretch()
            arrows = []
            for label, step, description in (("↑", -1, tr('Sposta in alto')), ("↓", 1, tr('Sposta in basso'))):
                button = QPushButton(label)
                button.setProperty("iconOnly", True)
                button.setFixedSize(28, 28)
                button.setToolTip(f"{description}: {(tr('Streak e confronto') if block == 'pair' else NAMES[block])}")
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
                self._swap.setToolTip(tr('Scambia la posizione dei due riquadri'))
                self._swap.clicked.connect(self._swap_pair)
                self._fill_pair_layout()
                line.addLayout(self._pair_layout)
            self._rows[block] = row
            self.rows_layout.addWidget(row)

        self.add_button(tr('Annulla'), "normal", self.reject)
        self.add_button(tr('Salva layout'), "primary", self.accept)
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
        self.data = dict(name="", bio="", avatar="", goals=[], goals_version=GOALS_VERSION)
        if os.path.exists(self.path):
            try:
                with open(self.path, encoding="utf-8") as f:
                    loaded = json.load(f)
                if not isinstance(loaded, dict):
                    raise ValueError(tr('formato non valido'))
                loaded.setdefault("goals_version", 1)
                self.data.update(migrate_goals(loaded))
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

    def mousePressEvent(self, event):
        if not self.loop and event.button() == Qt.MouseButton.LeftButton:
            event.accept()
        else:
            event.ignore()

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
                self.setToolTip(f"{fmt_day(day, True)} · {self.counts.get(day.toordinal(), 0)} solve")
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
        root.setContentsMargins(0, 0, 0, 0)     # lo spazio sopra lo mette la colonna
        head = QHBoxLayout()
        title = self.title = QLabel(tr('IL TUO SPAZIO'))
        title.setProperty("heading", True)
        head.addWidget(title)
        head.addStretch()
        edit = QPushButton(tr('Personalizza'))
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
        self.streak = QLabel(tr('0 giorni'))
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
        manage = QPushButton(tr('Gestisci'))
        manage.setProperty("ghost", True)
        manage.clicked.connect(lambda: self.open_personal(1))
        goal_head.addWidget(manage)
        # obiettivo non raggiunto: resta qui finché non lo si chiude (va nell'archivio)
        self.goal_dismiss = close_button(tr("Obiettivo non raggiunto: spostalo nell'archivio"))
        self.goal_dismiss.clicked.connect(self._dismiss_goal)
        self.goal_dismiss.hide()
        goal_head.addWidget(self.goal_dismiss)
        self._missed_shown = None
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
        # ogni riquadro è l'anteprima di una vista completa: un clic la apre
        self._card_actions = {}
        self._pressed_card = None
        today = lambda: date.today().toordinal()
        for key, action, tip in (
                ("activity", lambda: self.main.open_profile("activity"), tr('Clic: Profilo → Attività')),
                ("streak", lambda: self.main.open_profile("activity"), tr('Clic: Profilo → Attività')),
                ("improvement", lambda: self.main.open_profile("summary", day=today()),
                 tr('Clic: Profilo → Riepilogo di oggi')),
                ("goal", lambda: self.open_personal(1), tr('Clic: gestisci gli obiettivi'))):
            card = self.cards[key]
            card.setProperty("clickable", True)
            card.setCursor(Qt.CursorShape.PointingHandCursor)
            card.setToolTip(tip)
            card.installEventFilter(self)
            self._card_actions[card] = action
        self.refresh()

    def eventFilter(self, obj, event):
        action = self._card_actions.get(obj)
        if action is not None and event.type() in (QEvent.Type.MouseButtonPress, QEvent.Type.MouseButtonRelease) \
                and event.button() == Qt.MouseButton.LeftButton:
            if event.type() == QEvent.Type.MouseButtonPress:
                self._pressed_card = obj
            elif self._pressed_card is obj and obj.rect().contains(event.position().toPoint()):
                self._pressed_card = None
                action()
            return True
        return super().eventFilter(obj, event)

    def open_personal(self, tab=0):
        if not self.main._ui_free():          # mai una finestra durante la solve
            return
        PersonalDialog(self.main, tab).exec()
        self.refresh()

    def customize(self):
        if not self.main._ui_free():
            return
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
        self.streak.setText(f"{length} " + (tr('giorno') if length == 1 else tr('giorni')))
        self.flame.setToolTip(tr('Streak attiva · clic per animare') if active else tr('Una solve oggi per accendere la streak'))
        if celebrate:
            self.flame.play()
        self.heat.counts = counts
        self.heat.accent = QColor(s.color("accent"))
        self.heat.update()
        self._show_improvement(event_days, event_vals, today)
        old = self.goal_select.currentData()
        self.goal_select.blockSignals(True)
        self.goal_select.clear()
        # gli obiettivi dell'evento corrente (e della sessione aperta, se ne hanno una): quelli in
        # corso e quelli non raggiunti, che restano qui finché non si chiudono; gli altri in archivio
        store = self.main.store
        now = time.time()
        for goal in self.main.personal.data["goals"]:
            if goal_place(goal, now) != "archive" and goal_applies(goal, store.current.event, store.current_id):
                self.goal_select.addItem(goal["text"], goal["id"])
                self.goal_select.setItemData(self.goal_select.count() - 1, goal_scope_text(goal, store),
                                             Qt.ItemDataRole.ToolTipRole)
        self.goal_select.setCurrentIndex(max(0, self.goal_select.findData(old)))
        self.goal_select.blockSignals(False)
        self._day = today
        self._missed_shown = None               # colori del tema: scritta e × si rifanno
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
            paint_goal_bar(self.goal_bar, progress["fraction"], self.main.settings)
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
        phrase = {"prev_day": tr('media del giorno precedente'), "week": tr('media ultimi 7 giorni'),
                  "month": tr('media ultimi 30 giorni'), "year": tr('media ultimi 12 mesi'),
                  "all": tr('media di sempre')}.get(ref, tr('media ultimi 30 giorni'))
        if ref == "prev_day" and r["base_day"] is not None:
            phrase = tr('media del ') + fmt_day(date.fromordinal(r["base_day"]))
        small = f"<div style='font-size:11px; color:{muted};'>"
        if not r["today_count"]:
            head = tr("<div style='font-size:16px; font-weight:600;'>Nessuna solve oggi</div>")
            lines = [tr('confronto con: {0}', f'{ref_label}')]
        elif not r["base_count"]:
            head = tr("<div style='font-size:16px; font-weight:600;'>Storico insufficiente</div>")
            lines = [tr('media di oggi {0}', f"{fmt(r['today_mean'])}"), tr('nessuna solve: {0}', f'{ref_label}')]
        else:
            delta = r["delta"]
            if abs(delta) < 0.05:
                word, color = tr('in linea'), s.color("text")
            else:
                word, color = (tr('più veloce'), th.good.name()) if delta > 0 else (tr('più lento'), th.bad.name())
            pct = format_pct(abs(delta))
            head = (f"<div style='font-weight:600; color:{color};'><span style='font-size:19px;'>{pct}</span>"
                    f"<span style='font-size:13px;'>&nbsp;{word}</span></div>")
            lines = [tr('oggi {0} · {1} {2}', f"{fmt(r['today_mean'])}", phrase, f"{fmt(r['base_mean'])}")]
        self.improvement.setText(head + small + "<br>".join(lines) + "</div>")
        self.improvement.setToolTip(
            tr('Media di oggi ({0} solve) contro la media di confronto: {1} ({2} solve). Evento corrente, DNF esclusi.\nClic destro per cambiare il confronto (anche in Impostazioni > Il tuo spazio).', f"{r['today_count']}", f'{ref_text}', f"{r['base_count']}"))

    def _improvement_menu(self, pos):
        if not self.main._ui_free():
            return
        s = self.main.settings
        m = QMenu(self)
        m.addSection(tr('Confronta la media di oggi con'))
        for key, (label, _text) in IMPROVEMENT_REFS.items():
            a = m.addAction(label.capitalize() if key != "prev_day" else tr('Giorno precedente con solve'))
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
                # array numpy, non liste: improvement_summary li usa così come sono
                event_days = np.append(event_days, np.int64(day.toordinal()))
                event_vals = np.append(event_vals, np.float64(value))
                self._activity_cache = counts, event_days, event_vals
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
        delle solve valide, in array numpy (convertire da liste Python centinaia di migliaia
        di tempi costava parecchi millisecondi a ogni aggiornamento)."""
        signature = self._activity_signature_now()
        if signature == self._activity_signature:
            return self._activity_cache
        millis = self.main.settings["millis"]
        current_event = signature[2]
        counts = Counter()
        day_parts, val_parts = [], []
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
            day_parts.append(days[ok].astype(np.int64, copy=False))
            val_parts.append(values[ok].astype(np.float64, copy=False))
        event_days = np.concatenate(day_parts) if day_parts else np.zeros(0, np.int64)
        event_vals = np.concatenate(val_parts) if val_parts else np.zeros(0, np.float64)
        # la firma va ricalcolata: ensure_stats può aver sostituito gli array delle statistiche
        self._activity_signature = self._activity_signature_now()
        self._activity_cache = counts, event_days, event_vals
        return self._activity_cache

    def tick(self):
        if self._day is not None and self._day != date.today():
            self.refresh()
            return
        goal = self._selected_goal()
        # nessun obiettivo: al posto del menu vuoto, che cosa si può fare
        text = "" if goal else tr('Nessun obiettivo per {0}.\nClic qui per crearne uno: un tempo da battere, una media, tot solve al giorno…', self.main.current_event().name)
        # ogni secondo cambia solo il conto alla rovescia: il resto si tocca solo se cambia
        if self.goal.text() != text:
            self.goal.setText(text)
        if self.goal.property("hint") != (goal is None):
            self.goal.setProperty("hint", goal is None)
            self.goal.style().unpolish(self.goal)
            self.goal.style().polish(self.goal)
        self.goal.setVisible(goal is None)
        self.goal_select.setVisible(goal is not None)
        missed = goal is not None and goal_place(goal) == "missed"
        remaining = (tr('Obiettivo non raggiunto') if missed else countdown(goal)) if goal else ""
        if self.remaining.text() != remaining:
            self.remaining.setText(remaining)
        self.remaining.setVisible(goal is not None)
        if missed != self._missed_shown:
            self._missed_shown = missed
            color = f" color: {self.main.settings.color('timer_hold')};" if missed else ""
            self.remaining.setStyleSheet("font-size: 17px; font-weight: 600;" + color)
            self.goal_dismiss.setIcon(ui_icon("close", self.main.settings.color("text_muted")))
            self.goal_dismiss.setVisible(missed)

    def _dismiss_goal(self):
        """La × dell'obiettivo non raggiunto: va nell'archivio (da lì si può riprovare)."""
        goal = self._selected_goal()
        if goal is None or goal_place(goal) != "missed":
            return
        goal["archived"] = True
        try:
            self.main.personal.save()
        except OSError as e:
            self.main.show_toast(tr('Errore di salvataggio: {0}', f'{e}'), 5000)
        self.refresh()


def goal_progress_text(goal, progress, fmt) -> str:
    """"ao12: 16.20 → 15.00 · 45%", "3 / 10 ao5 sotto 12.00", "migliore 7 / 10 di fila · ora 3"..."""
    kind = goal.get("kind")
    under = tr(' sotto {0}', f"{fmt(goal['target'])}") if goal.get("target") is not None else ""
    if kind in ("record", "pb"):
        best = fmt(progress["value"]) if progress["value"] != float("inf") else tr('ancora nessuno')
        return f"{metric_label(goal['metric'])}: {best} → {fmt(goal['target'])}" \
               + (" (PB)" if kind == "pb" else "") + f"  ·  {format_pct(progress['fraction'] * 100)}"
    if kind == "success":
        text = tr('migliore {0} / {1} (ne servono {2})', f"{progress['value']}", f"{goal['count']}", f"{progress['needed']}")
        if progress["attempts"] < goal["count"]:
            return text + tr('  ·  {0} / {1} tentativi fatti', f"{progress['attempts']}", f"{goal['count']}")
        return text + tr('  ·  ultimi {0}: {1}', f"{goal['count']}", f"{progress['current']}")
    if kind == "daymean":
        best = fmt(progress["best"]) if progress["best"] != float("inf") else tr('ancora nessuna')
        text = tr('giornata migliore {0}', f'{best}')
        if goal["days"] > 1:
            text = tr('{0} / {1} giorni', f"{progress['value']}", f"{goal['days']}") \
                   + (tr(' di fila (ora {0})', f"{progress['current']}") if goal.get("consecutive") else "") + "  ·  " + text
        if progress["today_count"]:
            text += tr('  ·  oggi {0} su {1} / {2} solve', f"{fmt(progress['today_mean'])}", f"{progress['today_count']}", f"{goal['count']}")
        return text
    if kind == "streak":
        return tr('migliore {0} / {1} di fila  ·  ora {2}', f"{progress['value']}", f"{goal['count']}", f"{progress['current']}")
    if kind == "daily":
        text = tr('{0} / {1} giorni', f"{progress['value']}", f"{goal['days']}")
        if goal.get("consecutive"):
            text += tr(' di fila (ora {0})', f"{progress['current']}")
        return text + tr('  ·  oggi {0} / {1} solve{2}', f"{min(progress['today'], goal['count'])}", f"{goal['count']}", f'{under}')
    metric = goal.get("metric", "single")
    return f"{progress['value']} / {goal['count']} {'solve' if metric == 'single' else metric}{under}"


def goal_bar_color(fraction: float, settings) -> str:
    """Colore della barra: dall'accento verso il verde man mano che ci si avvicina al traguardo."""
    return mix(settings.color("accent"), settings.color("timer_ready"), max(0.0, min(1.0, fraction)))


def paint_goal_bar(bar: QProgressBar, fraction: float, settings):
    target = int(round(max(0.0, min(1.0, fraction)) * 1000))
    if target != bar.value():
        # la barra scorre fino al nuovo avanzamento
        motion.tween(bar, motion.SLOW + 240, lambda v: bar.setValue(int(round(v))), key="value",
                     start=max(0, bar.value()), end=target)
    bar.setStyleSheet(f"QProgressBar::chunk {{ background: {goal_bar_color(fraction, settings)};"
                      " border-radius: 4px; }")


def duration_text(seconds: float) -> str:
    """Durata dell'archivio, in secondi: "3 g 4 h", "4 h 05 min", "12 min", "45 s"
    (`profile_widgets.span_text` invece riceve millisecondi)."""
    s = int(seconds)
    days, rest = divmod(s, 86400)
    hours, rest = divmod(rest, 3600)
    mins, secs = divmod(rest, 60)
    if days:
        return tr('{0} g {1} h', days, hours) if hours else tr('{0} g', days)
    if hours:
        return f"{hours} h {mins:02d} min"
    return f"{mins} min" if mins else f"{secs} s"


def goal_archive_text(goal, progress, fmt) -> str:
    """"Completato il 25/09 · in 3 g 4 h · avanzato il 73% del tempo" o "Scaduto il 25/09 · 7 / 10 ao5"."""
    if goal.get("done"):
        info = goal_archive_info(goal)
        if info["elapsed"] is None:
            return tr('Completato')
        when = fmt_day(datetime.fromtimestamp(goal["completed"]))
        return (tr('Completato il {0}  ·  in {1}  ·  avanzato il {2} del tempo', f'{when}', f"{duration_text(info['elapsed'])}", f"{format_pct(info['left'] * 100)}"))
    text = tr('Scaduto il ') + fmt_day(datetime.fromtimestamp(goal["deadline"]))
    return text + (f"  ·  {goal_progress_text(goal, progress, fmt)}" if progress is not None else "")


def goal_scope_text(goal, store) -> str:
    """"3x3 · Sessione 2 (3x3)", "3x3", "Tutti gli eventi"."""
    event = goal.get("event")
    if not event:
        return tr('Tutti gli eventi')
    text = get_event(event).name
    sid = goal.get("session")
    if sid:
        session = store.find(sid)
        text += " · " + (session.name if session is not None else tr('sessione eliminata'))
    return text


ITEM_PAD = 20       # QListWidget::item nel QSS: padding 9 px e margine 1 px, sopra e sotto


def close_button(tip: str) -> QToolButton:
    """La × piccola di un obiettivo non raggiunto (icona e colore da `set_close_icon`)."""
    b = QToolButton()
    b.setProperty("ghost", True)
    b.setProperty("iconOnly", True)
    b.setFixedSize(22, 22)
    b.setIconSize(QSize(12, 12))
    b.setCursor(Qt.CursorShape.PointingHandCursor)
    b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
    b.setToolTip(tip)
    return b


class GoalRow(QWidget):
    """Riga della lista degli obiettivi: frase, tempo che resta (o esito), a cosa vale,
    avanzamento e barra per quelli misurabili. `missed`: colore della scritta "Obiettivo non
    raggiunto", con la × in alto a destra (`close_btn`) che lo sposta nell'archivio."""

    def __init__(self, title, meta, detail=None, fraction=None, settings=None, missed: str = ""):
        super().__init__()
        self._missed = missed
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)         # lo spazio intorno lo dà il padding della voce
        lay.setSpacing(3)
        top = QHBoxLayout()
        self.title = QLabel(title)
        self.title.setStyleSheet("font-weight: 600;")
        top.addWidget(self.title, 1)
        self.right = QLabel()
        self.right.setProperty("hint", True)
        top.addWidget(self.right)
        self.close_btn = None
        if missed:
            self.right.setText(tr('Obiettivo non raggiunto'))
            self.right.setStyleSheet(f"color: {missed}; font-weight: 600;")
            self.close_btn = close_button(tr("Sposta nell'archivio"))
            self.close_btn.setIcon(ui_icon("close", settings.color("text_muted")))
            top.addWidget(self.close_btn)
        lay.addLayout(top)
        self.meta = QLabel(meta)
        self.meta.setProperty("hint", True)
        lay.addWidget(self.meta)
        self.detail = QLabel(detail or "")
        self.detail.setProperty("hint", True)
        self.detail.setVisible(bool(detail))
        lay.addWidget(self.detail)
        self.bar = QProgressBar()
        self.bar.setTextVisible(False)
        self.bar.setFixedHeight(6)
        self.bar.setRange(0, 1000)
        self.bar.setVisible(fraction is not None)
        if fraction is not None:
            paint_goal_bar(self.bar, fraction, settings)
        lay.addWidget(self.bar)

    def set_selected(self, on: bool, color: str):
        """Sulla voce selezionata (sfumatura di accento) il grigio dei suggerimenti non si legge."""
        for label in (self.right, self.meta, self.detail):
            label.setStyleSheet(f"color: {color};" if on else "")
        if self._missed:                         # la scritta resta in evidenza
            self.right.setStyleSheet(f"color: {color if on else self._missed}; font-weight: 600;")


class PersonalDialog(StyledDialog):
    def __init__(self, main, tab=0, parent=None):
        super().__init__(parent or main, tr('Il tuo profilo'),
                         tr('Profilo, obiettivi da raggiungere e archivio di quelli conclusi.'), "user")
        self.main = main
        self.resize(720, 700)
        tabs = self.tabs = QTabWidget()
        # le pagine hanno già i loro riquadri: niente cornice attorno
        tabs.setStyleSheet("QTabWidget::pane { border: none; background: transparent; }"
                           " QTabBar::tab { min-width: 90px; }")
        self.body.addWidget(tabs, 1)

        # -- profilo: immagine a sinistra, nome e bio a destra
        profile = QWidget()
        play = QVBoxLayout(profile)
        play.setContentsMargins(0, 12, 0, 0)
        frame, flay = dialog_card(margins=(16, 16, 16, 16), spacing=12)
        top = QHBoxLayout()
        top.setSpacing(16)
        self.avatar = QLabel()
        self.avatar.setFixedSize(90, 90)
        self.avatar.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.avatar.setStyleSheet(f"background: {rgba(main.settings.color('text'), 0.05)}; border-radius: 45px;")
        self.avatar_path = main.personal.data["avatar"]
        self.show_avatar()
        top.addWidget(self.avatar)
        pics = QVBoxLayout()
        pics.setSpacing(6)
        cap = QLabel(tr('IMMAGINE'))
        cap.setProperty("heading", True)
        pics.addWidget(cap)
        choose = QPushButton(tr('Scegli immagine…'))
        choose.clicked.connect(self.choose_avatar)
        remove = QPushButton(tr('Rimuovi immagine'))
        remove.setProperty("ghost", True)
        remove.clicked.connect(self.remove_avatar)
        pics.addWidget(choose)
        pics.addWidget(remove)
        pics.addStretch(1)
        top.addLayout(pics)
        top.addStretch(1)
        flay.addLayout(top)
        flay.addWidget(hairline())
        form = QFormLayout()
        form.setSpacing(10)
        self.name = QLineEdit(main.personal.data["name"])
        self.name.setMaxLength(80)
        self.name.setPlaceholderText(tr('Come ti chiami?'))
        self.bio = QLineEdit(main.personal.data["bio"])
        self.bio.setMaxLength(180)
        self.bio.setPlaceholderText(tr('Metodo, cubo preferito, obiettivo della stagione…'))
        form.addRow(tr('Nome'), self.name)
        form.addRow("Bio", self.bio)
        flay.addLayout(form)
        save_row = QHBoxLayout()
        save_row.addStretch(1)
        save = QPushButton(tr('Salva profilo'))
        save.setProperty("primary", True)
        save.setMinimumHeight(34)
        save.clicked.connect(self.save_profile)
        save_row.addWidget(save)
        flay.addLayout(save_row)
        play.addWidget(frame)
        play.addStretch(1)
        tabs.addTab(profile, tr('Profilo'))

        # -- obiettivi: quelli attivi in alto, sotto la scheda per crearne (o modificarne) uno
        goals = QWidget()
        lay = QVBoxLayout(goals)
        lay.setContentsMargins(0, 12, 0, 0)
        lay.setSpacing(10)
        list_frame, list_lay = dialog_card(margins=(8, 10, 8, 8), spacing=6)
        list_head = QLabel(tr('OBIETTIVI ATTIVI'))
        list_head.setProperty("heading", True)
        list_head.setContentsMargins(6, 0, 0, 0)
        list_lay.addWidget(list_head)
        self.list = QListWidget()
        self.list.currentRowChanged.connect(self.select_goal)
        list_lay.addWidget(self.list, 1)
        self.list_empty = QLabel(tr('Nessun obiettivo attivo: creane uno qui sotto.'))
        self.list_empty.setProperty("emptyState", True)
        self.list_empty.setAlignment(Qt.AlignmentFlag.AlignCenter)
        list_lay.addWidget(self.list_empty, 1)
        lay.addWidget(list_frame, 1)
        editor, elay = dialog_card(margins=(14, 12, 14, 12), spacing=8)
        ehead = QLabel(tr('CREA O MODIFICA UN OBIETTIVO'))
        ehead.setProperty("heading", True)
        elay.addWidget(ehead)
        kind_row = QHBoxLayout()
        kind_row.addWidget(QLabel(tr('Tipo')))
        self.kind = QComboBox()
        for key, label in (("text", tr('Testo libero')),
                           ("record", tr('Tempo da battere (es. una ao12 sotto 15)')),
                           ("count", tr('Più volte sotto un tempo (es. 10 ao5 sub-12, o 100 solve)')),
                           ("streak", tr('Solve di fila (es. 10 sub-15 consecutive, o senza DNF)')),
                           ("daily", tr('Ogni giorno (es. 50 solve al giorno per 7 giorni)')),
                           ("pb", tr('Battere il PB (quello di adesso, di singolo o di una media)')),
                           ("daymean", tr('Media della giornata (es. sotto 13 con almeno 20 solve)')),
                           ("success", tr('Percentuale di successo (es. 80% di BLD riusciti su 10)'))):
            self.kind.addItem(label, key)
        self.kind.currentIndexChanged.connect(lambda _: self._kind_changed())
        kind_row.addWidget(self.kind, 1)
        elay.addLayout(kind_row)
        self.text = QPlainTextEdit()
        self.text.setPlaceholderText(tr('Scrivi il tuo obiettivo'))
        self.text.setMaximumHeight(70)
        elay.addWidget(self.text)
        self.suggestion = QComboBox()
        self.suggestion.addItems([tr('Idee per il tuo prossimo obiettivo…'), tr('Allenare F2L senza pause'),
                                  tr('Imparare 5 nuovi PLL'), tr('Fare 100 solve consapevoli'),
                                  tr('Portare la ao12 sotto 20 secondi')])
        self.suggestion.activated.connect(
            lambda i: self.text.setPlainText(self.suggestion.itemText(i)) if i else None)
        elay.addWidget(self.suggestion)
        # obiettivi misurabili: cosa, quante volte e sotto che tempo
        self.measure = QWidget()
        mlay = QVBoxLayout(self.measure)
        mlay.setContentsMargins(0, 0, 0, 0)
        mrow = QHBoxLayout()
        self.metric = QComboBox()
        self.metric.addItem(tr('singolo'), "single")
        self.metric.addItem("mo3", "mo3")
        for n in main.settings["stats_averages"]:
            self.metric.addItem(f"ao{n}", f"ao{n}")
        self.metric.addItem(tr('ao personalizzata…'), "custom")
        self.metric.currentIndexChanged.connect(lambda _: self._kind_changed())
        self.custom_n = QSpinBox()
        self.custom_n.setRange(3, 100000)
        self.custom_n.setValue(50)
        self.custom_n.setPrefix("ao")
        self.count = QSpinBox()
        self.count.setRange(1, 100000)
        self.count.setValue(50)
        self.target = QLineEdit()
        self.target.setPlaceholderText(tr('tempo, es. 15.00'))
        self.target.setMaximumWidth(150)
        self._under = QLabel(tr('sotto'))
        # solo per la percentuale di successo: quante riuscite servono
        self._at_least = QLabel(tr('almeno'))
        self.pct = QSpinBox()
        self.pct.setRange(1, 100)
        self.pct.setValue(80)
        self.pct.setSuffix(tr('% riuscite'))
        mrow.addWidget(self.count)
        mrow.addWidget(self.metric)
        mrow.addWidget(self.custom_n)
        mrow.addWidget(self._under)
        mrow.addWidget(self.target)
        mrow.addWidget(self._at_least)
        mrow.addWidget(self.pct)
        mrow.addStretch(1)
        mlay.addLayout(mrow)
        # solo per "ogni giorno" e "media della giornata": per quanti giorni, e se di fila
        self.daily = QWidget()
        drow = QHBoxLayout(self.daily)
        drow.setContentsMargins(0, 0, 0, 0)
        drow.addWidget(QLabel(tr('per')))
        self.days = QSpinBox()
        self.days.setRange(1, 3660)
        self.days.setValue(7)
        self.days.setSuffix(tr(' giorni'))
        drow.addWidget(self.days)
        self.consecutive = QCheckBox(tr('di fila (un giorno saltato azzera)'))
        drow.addWidget(self.consecutive)
        drow.addStretch(1)
        mlay.addWidget(self.daily)
        elay.addWidget(self.measure)
        # a cosa si riferisce: un evento (o tutti) e, volendo, una sola sessione
        scope = QHBoxLayout()
        scope.addWidget(QLabel(tr('Vale per')))
        self.scope_event = QComboBox()
        self.scope_event.addItem(tr('Tutti gli eventi'), None)
        for e in EVENT_ORDER:
            self.scope_event.addItem(get_event(e).name, e)
        self.scope_session = QComboBox()
        self.scope_session.setMinimumContentsLength(14)
        self.scope_event.currentIndexChanged.connect(lambda _: self._fill_sessions())
        scope.addWidget(self.scope_event)
        scope.addWidget(self.scope_session, 1)
        elay.addLayout(scope)
        self._set_scope(main.store.current.event, None)
        row = QHBoxLayout()
        row.addWidget(QLabel(tr('Entro')))
        self.period = QComboBox()
        for key in ("duration", "day", "week", "month"):
            self.period.addItem({"duration": tr('Durata da adesso')}.get(key, GOAL_PERIODS[key].capitalize()), key)
        self.period.currentIndexChanged.connect(lambda _: self._kind_changed())
        row.addWidget(self.period)
        self.duration = QSpinBox()
        self.duration.setRange(1, 10000)
        self.duration.setValue(7)
        self.unit = QComboBox()
        for label, seconds in [(tr('minuti'), 60), (tr('ore'), 3600), (tr('giorni'), 86400), (tr('settimane'), 604800)]:
            self.unit.addItem(label, seconds)
        self.unit.setCurrentIndex(2)
        row.addWidget(self.duration)
        row.addWidget(self.unit)
        row.addStretch(1)
        self.add = QPushButton(tr('Crea obiettivo'))
        self.add.setProperty("primary", True)
        self.add.setMinimumHeight(34)
        self.add.setIcon(ui_icon("plus", accent_text_color(main.settings["colors"])))
        self.add.clicked.connect(self.add_goal)
        row.addWidget(self.add)
        elay.addLayout(row)
        self.clock_label = QLabel()
        self.clock_label.setProperty("hint", True)
        elay.addWidget(self.clock_label)
        lay.addWidget(editor)
        actions = QHBoxLayout()
        actions.setSpacing(8)
        muted = main.settings.color("text_muted")
        for label, fn, icon in [(tr('Salva modifiche'), self.edit_goal, "pencil"),
                                (tr('Ricomincia durata'), self.restart_goal, "reroll"),
                                (tr('Completa'), self.complete_goal, "check"),
                                (tr('Elimina'), lambda: self.delete_goal(), "trash")]:
            b = QPushButton(label)
            b.setIcon(ui_icon(icon, muted))
            b.clicked.connect(fn)
            actions.addWidget(b)
        lay.addLayout(actions)
        tabs.addTab(goals, tr('Obiettivi'))

        # -- archivio: completati (con il tempo impiegato) e scaduti (con dove si era arrivati)
        archive = QWidget()
        alay = QVBoxLayout(archive)
        alay.setContentsMargins(0, 12, 0, 0)
        arch_frame, arch_lay = dialog_card(margins=(8, 8, 8, 8), spacing=6)
        self.archive = QListWidget()
        arch_lay.addWidget(self.archive, 1)
        self.archive_empty = QLabel(tr('Qui finiscono gli obiettivi completati e quelli non raggiunti che chiudi con la ×.'))
        self.archive_empty.setProperty("emptyState", True)
        self.archive_empty.setAlignment(Qt.AlignmentFlag.AlignCenter)
        arch_lay.addWidget(self.archive_empty, 1)
        alay.addWidget(arch_frame, 1)
        arow = QHBoxLayout()
        arow.addStretch(1)
        for label, fn, icon in [(tr('Riprova'), self.retry_goal, "reroll"),
                                (tr('Elimina'), lambda: self.delete_goal(self.archive), "trash")]:
            b = QPushButton(label)
            b.setIcon(ui_icon(icon, muted))
            b.clicked.connect(fn)
            arow.addWidget(b)
        alay.addLayout(arow)
        tabs.addTab(archive, tr('Archivio'))
        tabs.setCurrentIndex(tab)
        self.add_button(tr('Chiudi'), "primary", self.accept)
        self._rows: dict[str, GoalRow] = {}
        for lst in (self.list, self.archive):
            lst.currentItemChanged.connect(lambda cur, prev, lst=lst: self._selection_changed(lst, cur, prev))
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
        with_metric = kind in ("record", "count", "pb")
        self.metric.setVisible(with_metric)
        self.custom_n.setVisible(with_metric and self.metric.currentData() == "custom")
        self.count.setVisible(kind not in ("record", "pb"))
        self.count.setMinimum(2 if kind in ("streak", "success") else 1)
        self.count.setSuffix({"streak": tr(' solve di fila'), "daily": tr(' solve al giorno'),
                              "daymean": tr(' solve almeno'), "success": tr(' tentativi')}.get(kind, tr(' volte')))
        # il PB da battere lo decide l'app: niente tempo da scrivere
        required = kind in ("record", "daymean")
        self._under.setVisible(kind != "pb")
        self.target.setVisible(kind != "pb")
        self._under.setText(tr('sotto') if required else tr('sotto (facoltativo)'))
        self.target.setPlaceholderText(tr('tempo, es. 15.00') if required else {
            "streak": tr('vuoto = senza DNF'), "success": tr('vuoto = senza DNF')}.get(kind, tr('vuoto = qualsiasi tempo')))
        self._at_least.setVisible(kind == "success")
        self.pct.setVisible(kind == "success")
        self.daily.setVisible(kind in DAY_KINDS)
        by_duration = self.period.currentData() == "duration"
        self.duration.setVisible(by_duration)
        self.unit.setVisible(by_duration)

    def _metric(self) -> str:
        metric = self.metric.currentData()
        return f"ao{self.custom_n.value()}" if metric == "custom" else metric

    def _fmt(self, v):
        return format_value(v, self.main.settings["millis"], self.main.settings["decimal_sep"])

    def show_avatar(self):
        pm = circle_pixmap(self.avatar_path, 90, self.devicePixelRatioF())
        if pm is None:
            # nessuna immagine: la sagoma dell'icona profilo al posto del cerchio vuoto
            self.avatar.setPixmap(ui_icon("user", self.main.settings.color("text_muted")).pixmap(QSize(44, 44)))
            return
        self.avatar.setPixmap(pm)

    def choose_avatar(self):
        path, _ = QFileDialog.getOpenFileName(self, tr('Immagine profilo'), "", tr('Immagini (*.png *.jpg *.jpeg *.webp)'))
        if path:
            image = load_oriented(path)             # girata come la mostra il telefono (EXIF)
            if image.isNull():
                message(self, tr('Immagine'), tr('Impossibile aprire questa immagine.'), 'warning')
                return
            # Copia gestita: l'immagine rimane disponibile anche se l'originale viene spostato.
            target = os.path.join(data_dir(), "avatar.png")
            if not image.scaled(512, 512, Qt.AspectRatioMode.KeepAspectRatioByExpanding,
                                Qt.TransformationMode.SmoothTransformation).save(target):
                message(self, tr('Immagine'), tr('Impossibile salvare questa immagine.'), 'warning')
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
            message(self, tr('Salvataggio'), str(e), 'error')
            return False
        self.main.dashboard.refresh()
        return True

    def save_profile(self):
        self.main.personal.data.update(name=self.name.text().strip(), bio=self.bio.text().strip(),
                                       avatar=self.avatar_path)
        if self.persist():
            self.main.show_toast(tr('Profilo salvato'))

    def selected(self, source=None):
        item = (source or self.list).currentItem()
        return next((g for g in self.main.personal.data["goals"]
                     if item and g["id"] == item.data(Qt.ItemDataRole.UserRole)), None)

    def _fill_sessions(self, session_id=None):
        event = self.scope_event.currentData()
        self.scope_session.clear()
        self.scope_session.addItem(tr("Tutte le sessioni dell'evento") if event else "-", None)
        if event:
            for s in self.main.store.sessions:
                if s.event == event:
                    self.scope_session.addItem(tr('Solo ') + s.name, s.id)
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

    def _progress(self, goal):
        return goal_progress(goal, self.main.store.sessions, self.main.settings["millis"])

    def _add_row(self, target, goal, row):
        item = QListWidgetItem()
        item.setData(Qt.ItemDataRole.UserRole, goal["id"])
        item.setToolTip(goal["text"])
        target.addItem(item)
        target.setItemWidget(item, row)
        # misurata dopo lo stile (dentro la lista), più padding e margine delle voci del QSS
        # (9 + 1 px per lato): la riga sta dentro quello spazio, e senza le righe si sovrappongono
        row.ensurePolished()
        hint = row.sizeHint()
        item.setSizeHint(QSize(hint.width(), hint.height() + ITEM_PAD))
        return item

    def reload(self):
        selected, selected_old = self.selected(), self.selected(self.archive)
        now = time.time()
        self.list.blockSignals(True)
        self.list.clear()
        self.archive.clear()
        self._rows = {}
        self._missed = set()                    # obiettivi mostrati come non raggiunti
        store, settings = self.main.store, self.main.settings
        archived = []
        for g in self.main.personal.data["goals"]:
            place = goal_place(g, now)
            progress = self._progress(g)
            if place == "archive":
                archived.append((g, progress))
                continue
            # non raggiunto: resta al suo posto, con la scritta e la × che lo manda in archivio
            row = GoalRow(g["text"], goal_scope_text(g, store),
                          goal_progress_text(g, progress, self._fmt) if progress else None,
                          progress["fraction"] if progress else None, settings,
                          missed=settings.color("timer_hold") if place == "missed" else "")
            if row.close_btn is not None:
                self._missed.add(g["id"])
                row.close_btn.clicked.connect(lambda _=False, gid=g["id"]: self.archive_goal(gid))
            self._rows[g["id"]] = row
            item = self._add_row(self.list, g, row)
            if selected and selected["id"] == g["id"]:
                self.list.setCurrentItem(item)
        self.list.blockSignals(False)
        # i più recenti in cima: completati per data di completamento, scaduti per scadenza
        archived.sort(key=lambda gp: gp[0].get("completed") or gp[0]["deadline"], reverse=True)
        for g, progress in archived:
            row = GoalRow(("✓ " if g.get("done") else "") + g["text"], goal_scope_text(g, store),
                          goal_archive_text(g, progress, self._fmt))
            item = self._add_row(self.archive, g, row)
            if selected_old and selected_old["id"] == g["id"]:
                self.archive.setCurrentItem(item)
        for lst in (self.list, self.archive):          # la selezione ripristinata, senza segnali
            self._selection_changed(lst, lst.currentItem(), None)
        self.tabs.setTabText(2, tr('Archivio ({0})', f'{len(archived)}') if archived else tr('Archivio'))
        for lst, empty in ((self.list, self.list_empty), (self.archive, self.archive_empty)):
            lst.setVisible(lst.count() > 0)
            empty.setVisible(lst.count() == 0)
        self.tick()

    def _selection_changed(self, lst, current, previous):
        """Righe selezionate leggibili sulla sfumatura di accento."""
        color = accent_text_color({"accent": self.main.settings.color("accent")})
        for item, on in ((previous, False), (current, True)):
            row = lst.itemWidget(item) if item is not None else None
            if row is not None:
                row.set_selected(on, color)

    def select_goal(self, row):
        goal = self.selected()
        if goal:
            self.text.setPlainText(goal["text"])
            self._set_scope(goal.get("event"), goal.get("session"))
            self.kind.setCurrentIndex(max(0, self.kind.findData(goal.get("kind", "text"))))
            if goal.get("kind", "text") != "text":
                self._load_measure(goal)
        self.tick()

    def _load_measure(self, goal):
        """Riporta nel modulo i valori dell'obiettivo scelto (comodo per crearne uno simile)."""
        metric = goal.get("metric", "single")
        index = self.metric.findData(metric)
        if index < 0:
            index = self.metric.findData("custom")
            self.custom_n.setValue(int(metric[2:]))
        self.metric.setCurrentIndex(index)
        self.count.setValue(goal.get("count", 1))
        self.target.setText(self._fmt(goal["target"]) if goal.get("target") is not None else "")
        self.days.setValue(goal.get("days", 7))
        self.consecutive.setChecked(bool(goal.get("consecutive")))
        self.pct.setValue(goal.get("pct", 80))
        self.period.setCurrentIndex(max(0, self.period.findData(goal.get("period", "duration"))))

    def tick(self):
        now = time.time()
        goals = {g["id"]: g for g in self.main.personal.data["goals"]}
        for gid, row in self._rows.items():
            g = goals.get(gid)
            if g is None:
                continue
            place = goal_place(g, now)
            if place == "archive" or (place == "missed") != (gid in self._missed):
                self.reload()                   # appena scaduto: la riga diventa "non raggiunto"
                return
            if place == "active":
                row.right.setText(countdown(g, now))
        g = self.selected()
        text = (tr('Obiettivo non raggiunto') if goal_place(g, now) == "missed" else countdown(g, now)) if g else ""
        progress = self._progress(g) if g else None
        if progress is not None:
            text += "   ·   " + goal_progress_text(g, progress, self._fmt)
        self.clock_label.setText(text)

    def _duration(self, now: float) -> float:
        period = self.period.currentData()
        if period == "duration":
            return self.duration.value() * self.unit.currentData()
        return period_deadline(period, now) - now

    def _form_goal(self, now: float, period: str, duration: float, old=None):
        """Obiettivo descritto dal modulo (ValueError con il motivo se manca qualcosa).
        `old`: l'obiettivo che si sta modificando; se misura ed evento non cambiano tiene il
        valore di partenza della barra e, per "pb", il PB da battere di quando è nato."""
        kind = self.kind.currentData()
        event, session = self._scope()
        if kind == "text":
            return new_goal(self.text.toPlainText(), period_deadline(period, now, duration) - now,
                            now=now, event=event, session=session)
        # per "pb" il campo del tempo è nascosto: il suo vecchio testo non conta
        raw = self.target.text().strip() if kind != "pb" else ""
        # "15" sono 15 secondi (non 15 centesimi come nell'inserimento dei tempi)
        target = parse_time_text(raw if any(c in raw for c in ".,:") else raw + ".") if raw else None
        if raw and not target:
            raise ValueError(tr('Tempo non valido (es. 15.00 o 1:05.30).'))
        metric = self._metric() if kind in ("record", "count", "pb") else "single"
        target = float(target) if target else None
        start = None
        if kind in ("record", "pb") and event:
            same = old is not None and (old.get("kind"), old.get("metric"), old.get("event"), old.get("session")) \
                == (kind, metric, event, session)
            if same:
                start = old.get("start")
                if kind == "pb":
                    target = old.get("target")
            else:
                scope = goal_sessions(dict(event=event, session=session), self.main.store.sessions)
                best, typical = pb_and_baseline(scope, metric, self.main.settings["millis"])
                # record: la barra parte dal PB; PB: dal valore tipico recente, e il PB è il tempo da battere
                start, target = (best, target) if kind == "record" else (typical, best)
        return new_measurable_goal(kind, event, session, now, period, duration, metric, target,
                                   self.count.value(), start, self._fmt, days=self.days.value(),
                                   consecutive=self.consecutive.isChecked(), pct=self.pct.value())

    def add_goal(self):
        now = time.time()
        try:
            goal = self._form_goal(now, self.period.currentData(), self._duration(now))
        except ValueError as e:
            message(self, tr('Obiettivo'), str(e), 'warning')
            return
        self.main.personal.data["goals"].append(goal)
        self.persist()
        self.reload()
        self.list.setCurrentRow(self.list.count() - 1)

    def edit_goal(self):
        """Applica il modulo all'obiettivo scelto: tipo, misura, tempo ed evento cambiano, la
        scadenza resta la stessa (per spostarla c'è "Ricomincia durata")."""
        g = self.selected()
        if g is None:
            message(self, tr('Obiettivo'), tr("Scegli nella lista l'obiettivo da modificare."), 'info')
            return
        try:
            # stessa nascita e stessa scadenza: si misura sullo stesso intervallo di prima
            new = self._form_goal(g["created"], "duration", g["deadline"] - g["created"], old=g)
        except ValueError as e:
            message(self, tr('Obiettivo'), str(e), 'warning')
            return
        new.update(id=g["id"], done=g.get("done", False))
        if "kind" in new:                      # misurabile: periodo di calendario come prima
            new["period"] = g.get("period", "duration")
        if "completed" in g:
            new["completed"] = g["completed"]
        goals = self.main.personal.data["goals"]
        goals[goals.index(g)] = new
        if self.persist():
            self.main.show_toast(tr('Obiettivo aggiornato (la scadenza non cambia)'))
        self.reload()

    def _restart(self, g, duration):
        now = time.time()
        g.update(created=now, deadline=now + duration, done=False)
        g.pop("completed", None)
        g.pop("archived", None)
        if g.get("kind") in ("record", "pb"):
            best, typical = pb_and_baseline(goal_sessions(g, self.main.store.sessions), g["metric"],
                                            self.main.settings["millis"])
            if g["kind"] == "record":
                g["start"] = best
            elif best is not None:
                # si riparte dal PB di adesso, che magari è appena migliorato
                g.update(target=best, start=typical if typical is not None and typical > best else None)
                g["text"] = goal_text(g, self._fmt)
        self.persist()
        self.reload()

    def restart_goal(self):
        g = self.selected()
        if g:
            self._restart(g, self._duration(time.time()))

    def retry_goal(self):
        """Dall'archivio: di nuovo attivo, con la stessa durata di prima (o lo stesso periodo di
        calendario, da adesso)."""
        g = self.selected(self.archive)
        if g:
            now = time.time()
            period = g.get("period", "duration")
            duration = (period_deadline(period, now) - now) if period != "duration" else g["deadline"] - g["created"]
            self._restart(g, duration)
            self.tabs.setCurrentIndex(1)

    def archive_goal(self, goal_id: str):
        """La × di un obiettivo non raggiunto: passa nell'archivio, dove si può riprovare."""
        g = next((x for x in self.main.personal.data["goals"] if x["id"] == goal_id), None)
        if g is not None and goal_place(g) == "missed":
            g["archived"] = True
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
                self.main.celebrate(tr('Obiettivo completato!\n') + g["text"])

    def delete_goal(self, source=None):
        g = self.selected(source)
        if g:
            self.main.personal.data["goals"].remove(g)
            self.persist()
            self.reload()
