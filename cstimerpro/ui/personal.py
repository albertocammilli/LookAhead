"""Profilo personale, obiettivi e riquadri della schermata principale."""
import json
import os
import time
from collections import Counter
from datetime import date, datetime, timedelta
from pathlib import Path

import numpy as np
from PyQt6.QtCore import Qt, QTimer, QRectF, pyqtSignal
from PyQt6.QtGui import QColor, QPainter, QPixmap, QFont, QPainterPath
from PyQt6.QtWidgets import (QWidget, QFrame, QLabel, QPushButton, QVBoxLayout, QHBoxLayout,
    QGridLayout, QDialog, QLineEdit, QPlainTextEdit, QSpinBox, QComboBox, QFormLayout,
    QListWidget, QListWidgetItem, QCheckBox, QFileDialog,
    QMessageBox, QTabWidget, QProgressBar)

from ..model import atomic_write_json
from ..paths import data_dir
from ..progress import new_goal, countdown, streak_state
from .widgets import panel

NAMES = {'streak': 'Streak', 'improvement': 'Rispetto al solito',
         'activity': 'Attività', 'goal': 'Obiettivi'}
PAIR = ('streak', 'improvement')


class DashboardCustomizeDialog(QDialog):
    """Visibilità e ordine dei riquadri, con i due progressi come coppia."""

    def __init__(self, parent, selected):
        super().__init__(parent)
        self.setWindowTitle('Personalizza il tuo spazio')
        self.setMinimumWidth(460)
        ordered = list(dict.fromkeys(k for k in selected if k in NAMES))
        ordered += [k for k in NAMES if k not in ordered]
        self._pair_order = [k for k in ordered if k in PAIR]
        self._order = list(dict.fromkeys('pair' if k in PAIR else k for k in ordered))
        self._rows = {}
        self._arrows = {}
        self._checks = {}

        root = QVBoxLayout(self)
        root.setContentsMargins(18, 18, 18, 18)
        root.setSpacing(12)
        title = QLabel('IL TUO SPAZIO')
        title.setProperty('heading', True)
        root.addWidget(title)
        hint = QLabel('Scegli cosa mostrare e usa le frecce per cambiare l’ordine. '
                      'Streak e Rispetto al solito restano affiancati.')
        hint.setProperty('hint', True)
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
            if block == 'pair':
                caption = QLabel('STREAK E CONFRONTO')
                caption.setProperty('heading', True)
                header.addWidget(caption)
            else:
                check = QCheckBox(NAMES[block])
                check.setChecked(block in selected)
                self._checks[block] = check
                header.addWidget(check)
            header.addStretch()
            arrows = []
            for label, step, description in (('↑', -1, 'Sposta in alto'), ('↓', 1, 'Sposta in basso')):
                button = QPushButton(label)
                button.setProperty('iconOnly', True)
                button.setFixedSize(28, 28)
                button.setToolTip(f'{description}: {"Streak e confronto" if block == "pair" else NAMES[block]}')
                button.clicked.connect(lambda _checked=False, key=block, offset=step: self._move(key, offset))
                header.addWidget(button)
                arrows.append(button)
            self._arrows[block] = arrows
            line.addLayout(header)
            if block == 'pair':
                self._pair_layout = QHBoxLayout()
                self._pair_layout.setSpacing(8)
                for key in self._pair_order:
                    check = QCheckBox(NAMES[key])
                    check.setChecked(key in selected)
                    self._checks[key] = check
                self._swap = QPushButton('⇄')
                self._swap.setProperty('iconOnly', True)
                self._swap.setFixedSize(28, 28)
                self._swap.setToolTip('Scambia la posizione dei due riquadri')
                self._swap.clicked.connect(self._swap_pair)
                self._fill_pair_layout()
                line.addLayout(self._pair_layout)
            self._rows[block] = row
            self.rows_layout.addWidget(row)

        actions = QHBoxLayout()
        actions.addStretch()
        cancel = QPushButton('Annulla')
        cancel.setProperty('ghost', True)
        cancel.clicked.connect(self.reject)
        save = QPushButton('Salva layout')
        save.setProperty('primary', True)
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
            ordered.extend(self._pair_order if block == 'pair' else (block,))
        return [key for key in ordered if self._checks[key].isChecked()]


def _ordinals(solves) -> np.ndarray:
    """Giorno locale (ordinale) di ogni solve."""
    return np.fromiter((date.fromtimestamp(v.date).toordinal() for v in solves),
                       dtype=np.int64, count=len(solves))


class PersonalData:
    def __init__(self):
        self.path = os.path.join(data_dir(), 'personal.json')
        self.data = dict(name='', bio='', avatar='', goals=[])
        if os.path.exists(self.path):
            with open(self.path, encoding='utf-8') as f:
                self.data.update(json.load(f))

    def save(self):
        atomic_write_json(self.path, self.data)


class Flame(QWidget):
    def __init__(self):
        super().__init__()
        self.sprite = QPixmap(str(Path(__file__).parents[1] / 'assets' / 'flame.png'))
        self.frame = 0
        self.color = QColor('#858991')
        self.active = False
        self.animations = True
        self.clock = QTimer(self, interval=33, timeout=self._step)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setMinimumSize(38, 38)

    def play(self):
        if self.active and self.animations:
            self.started = time.monotonic()
            self.frame = 0
            self.clock.start()

    def _step(self):
        self.frame = min(89, int((time.monotonic() - self.started) * 30))
        if self.frame >= 89:
            self.clock.stop()
            self.frame = 0
        self.update()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.MouseButton.LeftButton:
            self.play()

    def hideEvent(self, event):
        self.clock.stop()
        self.frame = 0
        super().hideEvent(event)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
        if self.sprite.isNull():
            return
        cell = self.sprite.width() // 10
        frame = self.sprite.copy((self.frame % 10) * cell, (self.frame // 10) * cell, cell, cell)
        tint = QPainter(frame)
        mask = frame.copy()
        tint.setCompositionMode(QPainter.CompositionMode.CompositionMode_Multiply)
        tint.fillRect(frame.rect(), self.color)
        tint.setCompositionMode(QPainter.CompositionMode.CompositionMode_DestinationIn)
        tint.drawPixmap(0, 0, mask)
        tint.end()
        side = min(self.width(), self.height())
        p.drawPixmap((self.width()-side)//2, (self.height()-side)//2, side, side, frame)


class MiniActivity(QWidget):
    def __init__(self):
        super().__init__()
        self.counts = {}
        self.accent = QColor('#6c8cff')
        self.setMouseTracking(True)
        self.setMinimumHeight(45)

    def cells(self):
        columns = max(4, min(53, int(self.width() / max(5, self.height()/7))))
        today = date.today()
        start = today - timedelta(days=today.weekday() + (columns-1)*7)
        step = min(self.width()/columns, self.height()/7)
        for col in range(columns):
            for row in range(7):
                day = start + timedelta(days=col*7+row)
                if day <= today:
                    yield day, QRectF(col*step, row*step, max(2, step-2), max(2, step-2))

    def paintEvent(self, event):
        p = QPainter(self)
        p.setPen(Qt.PenStyle.NoPen)
        peak = max(self.counts.values(), default=1)
        for day, rect in self.cells():
            n = self.counts.get(day.toordinal(), 0)
            c = QColor(self.accent)
            c.setAlphaF(0.10 if not n else 0.3 + 0.7 * min(1, (n/peak)**0.5))
            p.setBrush(c)
            p.drawRoundedRect(rect, 2, 2)

    def mouseMoveEvent(self, event):
        for day, rect in self.cells():
            if rect.contains(event.position()):
                self.setToolTip(f'{day:%d/%m/%Y} · {self.counts.get(day.toordinal(), 0)} solve')
                break


class Dashboard(QFrame):
    def __init__(self, main):
        super().__init__()
        self.main = main
        self.setFixedHeight(340)
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 8, 0, 0)
        head = QHBoxLayout()
        title = QLabel('IL TUO SPAZIO')
        title.setProperty('heading', True)
        head.addWidget(title)
        head.addStretch()
        edit = QPushButton('Personalizza')
        edit.setProperty('ghost', True)
        edit.clicked.connect(self.customize)
        head.addWidget(edit)
        root.addLayout(head)
        self.grid = QGridLayout()
        self.grid.setSpacing(8)
        root.addLayout(self.grid, 1)
        self.cards = {}
        for key, name in NAMES.items():
            card = panel()
            lay = QVBoxLayout(card)
            lay.setContentsMargins(10, 6, 10, 6)
            lay.setSpacing(1)
            caption = QLabel(name.upper())
            caption.setProperty('heading', True)
            lay.addWidget(caption)
            self.cards[key] = card
        self.flame = Flame()
        self.streak = QLabel('0 giorni')
        self.streak.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.cards['streak'].layout().addWidget(self.flame, 1)
        self.cards['streak'].layout().addWidget(self.streak)
        self.improvement = QLabel('—')
        self.improvement.setWordWrap(True)
        self.improvement.setStyleSheet('font-size: 19px; font-weight: 600;')
        self.cards['improvement'].layout().addWidget(self.improvement, 1)
        self.heat = MiniActivity()
        self.cards['activity'].layout().addWidget(self.heat, 1)
        self.goal = QLabel()
        self.goal.setTextFormat(Qt.TextFormat.PlainText)
        self.goal.setWordWrap(True)
        self.remaining = QLabel()
        self.remaining.setStyleSheet('font-size: 17px; font-weight: 600;')
        goal_head = QHBoxLayout()
        self.goal_select = QComboBox()
        self.goal_select.setSizeAdjustPolicy(QComboBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.goal_select.setMinimumContentsLength(8)
        self.goal_select.currentIndexChanged.connect(self.tick)
        goal_head.addWidget(self.goal_select, 1)
        manage = QPushButton('Gestisci')
        manage.setProperty('ghost', True)
        manage.clicked.connect(lambda: self.open_personal(1))
        goal_head.addWidget(manage)
        gl = self.cards['goal'].layout()
        gl.addLayout(goal_head)
        gl.addWidget(self.goal, 1)
        gl.addWidget(self.remaining)
        self._layout_key = None
        self._day = None
        self._tick = QTimer(self, interval=1000, timeout=self.tick)
        self._tick.start()
        self.refresh()

    def open_personal(self, tab=0):
        PersonalDialog(self.main, tab).exec()
        self.refresh()

    def customize(self):
        dlg = DashboardCustomizeDialog(self, self.main.settings['dashboard_widgets'])
        if dlg.exec():
            self.main.settings.set('dashboard_widgets', dlg.selection())
            self.refresh()

    def refresh(self, celebrate=False):
        s = self.main.settings
        self.setVisible(s['dashboard_show'])
        keys = tuple(dict.fromkeys(k for k in s['dashboard_widgets'] if k in NAMES))
        if keys != self._layout_key:
            while self.grid.count():
                self.grid.takeAt(0)
            for row in range(4):
                self.grid.setRowStretch(row, 0)
            for k, card in self.cards.items():
                card.setVisible(k in keys)
            blocks = []
            for k in keys:
                block = 'pair' if k in PAIR else k
                if block not in blocks:
                    blocks.append(block)
            for row, block in enumerate(blocks):
                if block == 'pair':
                    pair = [k for k in keys if k in PAIR]
                    if len(pair) == 2:
                        for col, key in enumerate(pair):
                            self.grid.addWidget(self.cards[key], row, col)
                    else:
                        self.grid.addWidget(self.cards[pair[0]], row, 0, 1, 2)
                else:
                    self.grid.addWidget(self.cards[block], row, 0, 1, 2)
                self.grid.setRowStretch(row, 2 if block == 'goal' else 1)
            self._layout_key = keys
        counts, recent, baseline = self._activity_data()
        today = date.today()
        days = max(1, int(s['improvement_days']))
        length, active, color = streak_state(counts, today)
        self.flame.active = active
        self.flame.animations = s['streak_animation']
        self.flame.color = QColor(color)
        if not active or not self.flame.animations:
            self.flame.clock.stop()
            self.flame.frame = 0
        self.flame.update()
        self.streak.setText(f'{length} ' + ('giorno' if length == 1 else 'giorni'))
        self.flame.setToolTip('Streak attiva · clic per animare' if active else 'Una solve oggi per accendere la streak')
        if celebrate:
            self.flame.play()
        self.heat.counts = counts
        self.heat.accent = QColor(s.color('accent'))
        self.heat.update()
        text = 'Nessuna solve oggi' if not recent else 'Storico insufficiente'
        if recent and baseline and np.median(baseline) > 0:
            delta = (1 - np.median(recent)/np.median(baseline))*100
            text = f'{abs(delta):.1f}%\n' + ('più veloce' if delta > 0 else 'più lento' if delta < 0 else 'in linea')
        self.improvement.setText(text)
        self.improvement.setToolTip(f'Mediana di oggi rispetto ai {days} giorni precedenti · evento corrente')
        old = self.goal_select.currentData()
        self.goal_select.blockSignals(True)
        self.goal_select.clear()
        for goal in self.main.personal.data['goals']:
            if not goal['done']:
                self.goal_select.addItem(goal['text'], goal['id'])
        self.goal_select.setCurrentIndex(max(0, self.goal_select.findData(old)))
        self.goal_select.blockSignals(False)
        self._day = today
        self.tick()

    def _activity_signature_now(self):
        s = self.main.settings
        current_event = self.main.store.current.event
        return (date.today(), s['improvement_days'], s['millis'], current_event,
                tuple((v.id, len(v.solves), id(v.stats.vals)) for v in self.main.store.sessions))

    def solve_added(self, solve):
        """Aggiorna la cache del riepilogo dopo una nuova solve."""
        if not hasattr(self, '_activity_cache'):
            return
        s = self.main.settings
        counts, recent, baseline = self._activity_cache
        today = date.today()
        day = datetime.fromtimestamp(solve.date).date()
        counts[day.toordinal()] += 1
        if self.main.store.current.event == self._activity_signature[3]:
            from ..stats import solve_value
            value = solve_value(solve.raw, solve.penalty, s['millis'])
            if np.isfinite(value):
                if day == today:
                    recent.append(value)
                elif today-timedelta(days=max(1, int(s['improvement_days']))) <= day < today:
                    baseline.append(value)
        self._activity_signature = self._activity_signature_now()

    def _session_days(self, session):
        """Giorno (ordinale) di ogni solve della sessione, in cache: dopo un'aggiunta si
        convertono solo le solve nuove."""
        cache = self.__dict__.setdefault('_days_cache', {})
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
        s = self.main.settings
        signature = self._activity_signature_now()
        current_event = signature[3]
        if signature == getattr(self, '_activity_signature', None):
            return self._activity_cache
        from ..stats import solve_value
        counts = Counter()
        today = date.today().toordinal()
        start = today - max(1, int(s['improvement_days']))
        millis = s['millis']
        recent, baseline = [], []
        for session in self.main.store.sessions:
            days = self._session_days(session)
            if not days.size:
                continue
            unique, number = np.unique(days, return_counts=True)
            counts.update(dict(zip(unique.tolist(), number.tolist())))
            if session.event != current_event:
                continue
            st = session.stats
            if st.count() == days.size and st.millis == millis:
                values = st.vals
            else:
                values = np.array([solve_value(v.raw, v.penalty, millis) for v in session.solves])
            ok = np.isfinite(values)
            recent.extend(values[ok & (days == today)].tolist())
            baseline.extend(values[ok & (days >= start) & (days < today)].tolist())
        self._activity_signature = signature
        self._activity_cache = counts, recent, baseline
        return self._activity_cache

    def tick(self):
        if self._day is not None and self._day != date.today():
            self.refresh()
            return
        goal = next((g for g in self.main.personal.data['goals'] if g['id'] == self.goal_select.currentData()), None)
        self.goal.setText('' if goal else 'Aggiungi un obiettivo')
        self.goal.setVisible(goal is None)
        self.remaining.setText(countdown(goal) if goal else '')
        self.remaining.setVisible(goal is not None)


class PersonalDialog(QDialog):
    def __init__(self, main, tab=0, parent=None):
        super().__init__(parent or main)
        self.main = main
        self.setWindowTitle('Il tuo profilo')
        self.resize(640, 560)
        root = QVBoxLayout(self)
        tabs = QTabWidget()
        root.addWidget(tabs)
        profile = QWidget()
        form = QFormLayout(profile)
        self.avatar = QLabel()
        self.avatar.setFixedSize(90, 90)
        self.avatar_path = main.personal.data['avatar']
        self.show_avatar()
        form.addRow('Immagine', self.avatar)
        choose = QPushButton('Scegli immagine…')
        choose.clicked.connect(self.choose_avatar)
        form.addRow('', choose)
        remove = QPushButton('Rimuovi immagine')
        remove.clicked.connect(self.remove_avatar)
        form.addRow('', remove)
        self.name = QLineEdit(main.personal.data['name'])
        self.name.setMaxLength(80)
        self.bio = QLineEdit(main.personal.data['bio'])
        self.bio.setMaxLength(180)
        form.addRow('Nome', self.name)
        form.addRow('Bio', self.bio)
        save = QPushButton('Salva profilo')
        save.clicked.connect(self.save_profile)
        form.addRow('', save)
        tabs.addTab(profile, 'Profilo')
        goals = QWidget()
        lay = QVBoxLayout(goals)
        self.list = QListWidget()
        self.list.currentRowChanged.connect(self.select_goal)
        lay.addWidget(self.list, 1)
        self.text = QPlainTextEdit()
        self.text.setPlaceholderText('Scrivi il tuo obiettivo')
        self.text.setMaximumHeight(80)
        lay.addWidget(self.text)
        suggestion = QComboBox()
        suggestion.addItems(['Idee per il tuo prossimo obiettivo…', 'Allenare F2L senza pause',
            'Imparare 5 nuovi PLL', 'Fare 100 solve consapevoli', 'Portare la ao12 sotto 20 secondi'])
        suggestion.activated.connect(lambda i: self.text.setPlainText(suggestion.itemText(i)) if i else None)
        lay.addWidget(suggestion)
        row = QHBoxLayout()
        row.addWidget(QLabel('Durata'))
        self.duration = QSpinBox()
        self.duration.setRange(1, 10000)
        self.duration.setValue(7)
        self.unit = QComboBox()
        for label, seconds in [('minuti', 60), ('ore', 3600), ('giorni', 86400), ('settimane', 604800)]:
            self.unit.addItem(label, seconds)
        self.unit.setCurrentIndex(2)
        row.addWidget(self.duration)
        row.addWidget(self.unit)
        self.add = QPushButton('Crea obiettivo')
        self.add.clicked.connect(self.add_goal)
        row.addWidget(self.add)
        lay.addLayout(row)
        self.clock_label = QLabel()
        lay.addWidget(self.clock_label)
        actions = QHBoxLayout()
        for label, fn in [('Salva testo', self.edit_goal), ('Ricomincia durata', self.restart_goal),
                          ('Completa', self.complete_goal), ('Elimina', self.delete_goal)]:
            b = QPushButton(label)
            b.clicked.connect(fn)
            actions.addWidget(b)
        lay.addLayout(actions)
        tabs.addTab(goals, 'Obiettivi')
        tabs.setCurrentIndex(tab)
        close = QPushButton('Chiudi')
        close.clicked.connect(self.accept)
        root.addWidget(close)
        self.reload()
        self.clock = QTimer(self, interval=1000, timeout=self.tick)
        self.clock.start()

    def show_avatar(self):
        self.avatar.setPixmap(QPixmap(self.avatar_path).scaled(90, 90, Qt.AspectRatioMode.KeepAspectRatio,
                                                              Qt.TransformationMode.SmoothTransformation))

    def choose_avatar(self):
        path, _ = QFileDialog.getOpenFileName(self, 'Immagine profilo', '', 'Immagini (*.png *.jpg *.jpeg *.webp)')
        if path:
            pm = QPixmap(path)
            if pm.isNull():
                QMessageBox.warning(self, 'Immagine', 'Impossibile aprire questa immagine.')
                return
            # Copia gestita: l'immagine rimane disponibile anche se l'originale viene spostato.
            target = os.path.join(data_dir(), 'avatar.png')
            if not pm.scaled(512, 512, Qt.AspectRatioMode.KeepAspectRatio,
                             Qt.TransformationMode.SmoothTransformation).save(target):
                QMessageBox.warning(self, 'Immagine', 'Impossibile salvare questa immagine.')
                return
            self.avatar_path = target
            self.show_avatar()

    def remove_avatar(self):
        self.avatar_path = ''
        self.show_avatar()

    def persist(self):
        try:
            self.main.personal.save()
        except OSError as e:
            QMessageBox.warning(self, 'Salvataggio', str(e))
            return False
        self.main.dashboard.refresh()
        return True

    def save_profile(self):
        self.main.personal.data.update(name=self.name.text().strip(), bio=self.bio.text().strip(), avatar=self.avatar_path)
        if self.persist():
            self.main.show_toast('Profilo salvato')

    def selected(self):
        item = self.list.currentItem()
        return next((g for g in self.main.personal.data['goals']
                     if item and g['id'] == item.data(Qt.ItemDataRole.UserRole)), None)

    def reload(self):
        selected = self.selected()
        self.list.clear()
        for g in self.main.personal.data['goals']:
            item = QListWidgetItem(('✓ ' if g['done'] else '') + g['text'])
            item.setData(Qt.ItemDataRole.UserRole, g['id'])
            self.list.addItem(item)
            if selected and selected['id'] == g['id']:
                self.list.setCurrentItem(item)
        self.tick()

    def select_goal(self, row):
        goal = self.selected()
        if goal:
            self.text.setPlainText(goal['text'])
        self.tick()

    def tick(self):
        g = self.selected()
        self.clock_label.setText(countdown(g) if g else '')

    def add_goal(self):
        try:
            goal = new_goal(self.text.toPlainText(), self.duration.value()*self.unit.currentData())
        except ValueError as e:
            QMessageBox.warning(self, 'Obiettivo', str(e))
            return
        self.main.personal.data['goals'].append(goal)
        self.persist()
        self.reload()
        self.list.setCurrentRow(self.list.count()-1)

    def edit_goal(self):
        g = self.selected()
        if g and self.text.toPlainText().strip():
            g['text'] = self.text.toPlainText().strip()
            self.persist()
            self.reload()

    def restart_goal(self):
        g = self.selected()
        if g:
            now = time.time()
            g.update(created=now, deadline=now+self.duration.value()*self.unit.currentData(), done=False)
            g.pop('completed', None)
            self.persist()
            self.reload()

    def complete_goal(self):
        g = self.selected()
        if g and not g['done']:
            g['done'] = True
            g['completed'] = time.time()
            self.persist()
            self.reload()
            if self.main.settings['notify_goals']:
                self.main.celebrate('Obiettivo completato!\n' + g['text'])

    def delete_goal(self):
        g = self.selected()
        if g:
            self.main.personal.data['goals'].remove(g)
            self.persist()
            self.reload()
