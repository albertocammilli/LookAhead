"""Gestione delle sessioni: ordine con trascinamento, rinomina, apertura."""

from __future__ import annotations

from cstimerpro.i18n import tr

from datetime import datetime

from PyQt6.QtCore import QSize, Qt
from PyQt6.QtWidgets import QAbstractItemView, QComboBox, QHBoxLayout, QLabel, QListWidget, QListWidgetItem

from ..analysis import MONTHS_SHORT
from ..cases import SET_NAMES
from ..events import EVENT_ORDER, EVENTS, get_event
from .dialogs import StyledDialog, card, get_text
from .icons import event_icon


class SessionManagerDialog(StyledDialog):
    def __init__(self, main):
        super().__init__(main, tr('Gestisci sessioni'),
                         tr("Trascina le sessioni per cambiarne l'ordine (anche Alt+↑ / Alt+↓). L'ordine vale per il menu delle sessioni e per il confronto nei grafici."),
                         "sort")
        self.main = main
        self.store = main.store
        self.resize(580, 640)
        frow = QHBoxLayout()
        frow.setSpacing(10)
        show = QLabel(tr('MOSTRA'))
        show.setProperty("heading", True)
        frow.addWidget(show)
        self.filter = QComboBox()
        self.filter.addItem(tr('Tutti gli eventi'), "")
        cols = main.settings.icon_colors()
        for eid in EVENT_ORDER:
            if any(s.event == eid for s in self.store.sessions):
                self.filter.addItem(event_icon(eid, cols), EVENTS[eid].name, eid)
        self.filter.setCurrentIndex(max(0, self.filter.findData(self.store.current.event))
                                    if main.settings["sessions_filter_event"] else 0)
        self.filter.currentIndexChanged.connect(lambda _: self._fill())
        frow.addWidget(self.filter, 1)
        self.body.addLayout(frow)
        frame, lay = card(margins=(6, 6, 6, 6), spacing=0)
        self.list = QListWidget()
        self.list.setIconSize(QSize(26, 26))
        self.list.setDragDropMode(QAbstractItemView.DragDropMode.InternalMove)
        self.list.setDefaultDropAction(Qt.DropAction.MoveAction)
        self.list.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.list.setSpacing(1)
        self.list.model().rowsMoved.connect(lambda *_: self._apply_order())
        self.list.itemDoubleClicked.connect(lambda it: self._open(it))
        lay.addWidget(self.list)
        self.body.addWidget(frame, 1)
        self.btn_up = self.add_button(tr('Su'), "normal", lambda: self._move(-1), left=True)
        self.btn_down = self.add_button(tr('Giù'), "normal", lambda: self._move(1), left=True)
        self.btn_rename = self.add_button(tr('Rinomina...'), "normal", self._rename, icon="pencil", left=True)
        self.btn_open = self.add_button(tr('Apri'), "normal", lambda: self._open(self.list.currentItem()))
        self.add_button(tr('Chiudi'), "primary", self.accept)
        self._fill()

    def _fill(self, select_id: str | None = None):
        ev = self.filter.currentData()
        cols = self.main.settings.icon_colors()
        self.list.blockSignals(True)
        self.list.clear()
        for s in self.store.sessions:
            if ev and s.event != ev:
                continue
            last = ""
            if s.solves:
                d = datetime.fromtimestamp(s.solves[-1].date)
                last = tr('  ·  ultima {0} {1} {2}', f'{d.day}', f'{MONTHS_SHORT[d.month - 1]}', f'{d.year}')
            cur = tr('  ·  in uso') if s.id == self.store.current_id else ""
            kind = {"training": f"  ·  Algorithm trainer {SET_NAMES.get(s.training.get(tr('set')), '')}"}.get(s.kind, "")
            it = QListWidgetItem(event_icon(s.event, cols),
                                 tr('{0}\n{1}{2}  ·  {3} tempi{4}{5}', f'{s.name}', f'{get_event(s.event).name}', f'{kind}', f'{len(s.solves)}', f'{last}', f'{cur}'))
            it.setData(Qt.ItemDataRole.UserRole, s.id)
            it.setFlags(it.flags() | Qt.ItemFlag.ItemIsDragEnabled)
            self.list.addItem(it)
            if s.id == (select_id or self.store.current_id):
                self.list.setCurrentItem(it)
        self.list.blockSignals(False)

    def _ids(self) -> list[str]:
        return [self.list.item(i).data(Qt.ItemDataRole.UserRole) for i in range(self.list.count())]

    def _apply_order(self):
        ids = self._ids()
        if not self.filter.currentData():
            self.store.reorder(ids)
        else:
            # solo le sessioni di un evento: si scambiano tra loro nelle stesse posizioni
            wanted = set(ids)
            slots = [i for i, s in enumerate(self.store.sessions) if s.id in wanted]
            by_id = {s.id: s for s in self.store.sessions}
            new = list(self.store.sessions)
            for slot, sid in zip(slots, ids):
                new[slot] = by_id[sid]
            self.store.sessions[:] = new
        self.main.sessions_reordered()

    def _move(self, delta: int):
        row = self.list.currentRow()
        target = row + delta
        if row < 0 or not (0 <= target < self.list.count()):
            return
        sid = self.list.item(row).data(Qt.ItemDataRole.UserRole)
        ids = self._ids()
        ids.insert(target, ids.pop(row))
        self.list.blockSignals(True)
        it = self.list.takeItem(row)
        self.list.insertItem(target, it)
        self.list.setCurrentRow(target)
        self.list.blockSignals(False)
        self._apply_order()
        self._fill(sid)

    def _rename(self):
        it = self.list.currentItem()
        if it is None:
            return
        s = self.store.find(it.data(Qt.ItemDataRole.UserRole))
        text, ok = get_text(self, tr('Rinomina sessione'), tr('Nuovo nome:'), s.name,
                            f"{get_event(s.event).name}  ·  {len(s.solves)} solve")
        if ok and text.strip():
            s.name = text.strip()
            self.main.sessions_reordered()
            self._fill(s.id)

    def _open(self, it):
        if it is None:
            return
        self.main.switch_session(it.data(Qt.ItemDataRole.UserRole))
        self.accept()

    def keyPressEvent(self, e):
        if e.modifiers() & Qt.KeyboardModifier.AltModifier and e.key() in (Qt.Key.Key_Up, Qt.Key.Key_Down):
            self._move(-1 if e.key() == Qt.Key.Key_Up else 1)
            return
        super().keyPressEvent(e)
