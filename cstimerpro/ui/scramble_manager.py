"""Gestione degli scramble: processo generatore, scorte per canale, storico.

Un canale è un evento ("333") o un caso dell'allenamento ("case:pll_Ua"). Per gli eventi
si tiene pronta una scorta di BUFFER_TARGET scramble (salvata su disco con lo storico);
per i casi basta un solo scramble in più, chiesto in anticipo per i prossimi casi."""

from __future__ import annotations

from cstimerpro.i18n import tr

import json
import multiprocessing as mp
import os
from collections import defaultdict, deque

from PyQt6.QtCore import QObject, QTimer, pyqtSignal

from ..events import EVENTS
from ..model import atomic_write_json
from ..scramblers.worker import worker_main
from .queue_reader import QueueReader

BUFFER_TARGET = 10
CASE_BUFFER_TARGET = 1
HISTORY_MAX = 100


def is_case_channel(channel: str) -> bool:
    return channel.startswith("case:")


class ScrambleManager(QObject):
    changed = pyqtSignal(str)          # canale il cui scramble corrente è cambiato
    status = pyqtSignal(str)
    error = pyqtSignal(str)

    def __init__(self, cache_dir: str, store_path: str, parent=None):
        super().__init__(parent)
        self.store_path = store_path
        self.buffers: dict[str, deque] = defaultdict(deque)
        self.current: dict[str, str | None] = defaultdict(lambda: None)
        self.history: dict[str, list[str]] = defaultdict(list)
        self.requested: dict[str, int] = defaultdict(int)
        self.priority_channel = None
        self._reservations: list[tuple[str, int, object]] = []    # (canale, quanti, callback)
        self._load()
        ctx = mp.get_context("spawn")
        self.in_q = ctx.Queue()
        self.out_q = ctx.Queue()
        kinds = {e: ev.scrambler for e, ev in EVENTS.items()}
        self.proc = ctx.Process(target=worker_main, args=(cache_dir, self.in_q, self.out_q, kinds),
                                daemon=True, name="scramble-worker")
        self.proc.start()
        # gli scramble arrivano con un segnale appena pronti (niente controllo periodico della coda)
        self._reader = QueueReader(self.out_q, self.proc, self)
        self._reader.received.connect(self._on_message)
        self._reader.died.connect(lambda: self.error.emit(tr('Il processo che genera gli scramble si è interrotto.')))
        self._reader.start()
        self._save_timer = QTimer(self)
        self._save_timer.setSingleShot(True)
        self._save_timer.setInterval(800)
        self._save_timer.timeout.connect(self.save)

    # -- persistenza (solo i canali degli eventi) ---------------------------------------
    def _load(self):
        if not os.path.exists(self.store_path):
            return
        try:
            with open(self.store_path, encoding="utf-8") as f:
                data = json.load(f)
        except Exception:
            return
        for e in EVENTS:
            self.buffers[e] = deque(str(s) for s in data.get("buffers", {}).get(e, []) if s)
            cur = data.get("current", {}).get(e)
            self.current[e] = str(cur) if cur else None
            self.history[e] = [str(s) for s in data.get("history", {}).get(e, [])][-HISTORY_MAX:]

    def save(self):
        data = {"buffers": {e: list(self.buffers[e]) for e in EVENTS},
                "current": {e: self.current[e] for e in EVENTS},
                "history": {e: self.history[e] for e in EVENTS}}
        try:
            atomic_write_json(self.store_path, data)
        except OSError:
            pass

    def _schedule_save(self):
        self._save_timer.start()

    # -- worker -----------------------------------------------------------------------------
    def _target(self, channel: str) -> int:
        return CASE_BUFFER_TARGET if is_case_channel(channel) else BUFFER_TARGET

    def _refill(self, channel: str):
        need = self._target(channel) - len(self.buffers[channel]) - self.requested[channel]
        if self.current[channel] is None:
            need += 1
        need += sum(n for ch, n, _ in self._reservations if ch == channel)
        if need > 0:
            self.requested[channel] += need
            self.in_q.put(("want", channel, need))

    def set_priority(self, channel: str):
        if channel != self.priority_channel:
            self.priority_channel = channel
            self.in_q.put(("priority", channel))
        self._refill(channel)

    def prefetch(self, channel: str):
        """Prepara in anticipo lo scramble di un canale (il prossimo caso dell'allenamento)."""
        self._refill(channel)

    def warm_all(self):
        for e in EVENTS:
            self._refill(e)

    def _on_message(self, msg):
        kind = msg[0]
        if kind == "scr":
            _, ch, scr = msg
            self.requested[ch] = max(0, self.requested[ch] - 1)
            if self.current[ch] is None:
                self.current[ch] = scr
                self.changed.emit(ch)
            else:
                self.buffers[ch].append(scr)
            self._serve_reservations()
            if not is_case_channel(ch):
                self._schedule_save()
        elif kind == "status":
            self.status.emit(msg[1])
        elif kind == "error":
            self.error.emit(msg[1])

    # -- API -------------------------------------------------------------------------------------
    def get(self, channel: str) -> str | None:
        if self.current[channel] is None and self.buffers[channel]:
            self.current[channel] = self.buffers[channel].popleft()
            self._schedule_save()
        self._refill(channel)
        return self.current[channel]

    def next(self, channel: str, record_history: bool = True):
        """Passa al prossimo scramble (dopo una solve o con Reroll)."""
        cur = self.current[channel]
        if cur and record_history:
            self.history[channel].append(cur)
            del self.history[channel][:-HISTORY_MAX]
        self.current[channel] = self.buffers[channel].popleft() if self.buffers[channel] else None
        self._refill(channel)
        self._schedule_save()
        self.changed.emit(channel)

    def previous(self, channel: str) -> bool:
        """Torna allo scramble precedente (quello dell'ultima solve)."""
        if not self.history[channel]:
            return False
        cur = self.current[channel]
        if cur:
            self.buffers[channel].appendleft(cur)
        self.current[channel] = self.history[channel].pop()
        self._schedule_save()
        self.changed.emit(channel)
        return True

    def has_previous(self, channel: str) -> bool:
        return bool(self.history[channel])

    def reserve(self, channel: str, n: int, callback):
        """`n` scramble nuovi del canale (per una gara o una sfida), senza toccare quello
        corrente: `callback(lista)` appena ci sono tutti (subito, se sono già pronti)."""
        self._reservations.append((channel, n, callback))
        self._serve_reservations()
        self._refill(channel)

    def cancel_reservations(self):
        self._reservations.clear()

    def _serve_reservations(self):
        for item in list(self._reservations):
            channel, n, callback = item
            if len(self.buffers[channel]) >= n:
                self._reservations.remove(item)
                taken = [self.buffers[channel].popleft() for _ in range(n)]
                self._refill(channel)
                callback(taken)

    def shutdown(self):
        self._reader.stop()
        self.save()
        try:
            self.in_q.put(("stop",))
            self.proc.join(1.5)
        except Exception:
            pass
        if self.proc.is_alive():
            self.proc.terminate()
            self.proc.join(1.0)
