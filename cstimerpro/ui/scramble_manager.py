"""Gestione degli scramble: processo generatore, scorte per evento, storico."""

from __future__ import annotations

import json
import multiprocessing as mp
import os
import queue
from collections import deque

from PyQt6.QtCore import QObject, QTimer, pyqtSignal

from ..events import EVENTS
from ..model import atomic_write_json
from ..scramblers.worker import worker_main

BUFFER_TARGET = 10
HISTORY_MAX = 100


class ScrambleManager(QObject):
    changed = pyqtSignal(str)          # evento il cui scramble corrente è cambiato
    status = pyqtSignal(str)
    error = pyqtSignal(str)

    def __init__(self, cache_dir: str, store_path: str, parent=None):
        super().__init__(parent)
        self.store_path = store_path
        self.buffers: dict[str, deque] = {e: deque() for e in EVENTS}
        self.current: dict[str, str | None] = {e: None for e in EVENTS}
        self.history: dict[str, list[str]] = {e: [] for e in EVENTS}
        self.requested: dict[str, int] = {e: 0 for e in EVENTS}
        self.priority_event = None
        self._load()
        ctx = mp.get_context("spawn")
        self.in_q = ctx.Queue()
        self.out_q = ctx.Queue()
        kinds = {e: ev.scrambler for e, ev in EVENTS.items()}
        self.proc = ctx.Process(target=worker_main, args=(cache_dir, self.in_q, self.out_q, kinds),
                                daemon=True, name="scramble-worker")
        self.proc.start()
        self._poll = QTimer(self)
        self._poll.timeout.connect(self._drain)
        self._poll.start(40)
        self._save_timer = QTimer(self)
        self._save_timer.setSingleShot(True)
        self._save_timer.setInterval(800)
        self._save_timer.timeout.connect(self.save)

    # -- persistenza -------------------------------------------------------------------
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
        data = {"buffers": {e: list(b) for e, b in self.buffers.items()},
                "current": self.current,
                "history": self.history}
        try:
            atomic_write_json(self.store_path, data)
        except OSError:
            pass

    def _schedule_save(self):
        self._save_timer.start()

    # -- worker -----------------------------------------------------------------------------
    def _refill(self, event: str):
        need = BUFFER_TARGET - len(self.buffers[event]) - self.requested[event]
        if self.current[event] is None:
            need += 1
        if need > 0:
            self.requested[event] += need
            self.in_q.put(("want", event, need))

    def set_priority(self, event: str):
        if event != self.priority_event:
            self.priority_event = event
            self.in_q.put(("priority", event))
        self._refill(event)

    def warm_all(self):
        for e in EVENTS:
            self._refill(e)

    def _drain(self):
        for _ in range(50):
            try:
                msg = self.out_q.get_nowait()
            except queue.Empty:
                break
            except (EOFError, OSError):
                break
            kind = msg[0]
            if kind == "scr":
                _, ev, scr = msg
                self.requested[ev] = max(0, self.requested[ev] - 1)
                if self.current[ev] is None:
                    self.current[ev] = scr
                    self.changed.emit(ev)
                else:
                    self.buffers[ev].append(scr)
                self._schedule_save()
            elif kind == "status":
                self.status.emit(msg[1])
            elif kind == "error":
                self.error.emit(msg[1])
        if not self.proc.is_alive() and self._poll.isActive():
            self._poll.stop()
            self.error.emit("Il processo che genera gli scramble si è interrotto.")

    # -- API -------------------------------------------------------------------------------------
    def get(self, event: str) -> str | None:
        if self.current[event] is None and self.buffers[event]:
            self.current[event] = self.buffers[event].popleft()
            self._schedule_save()
        self._refill(event)
        return self.current[event]

    def next(self, event: str, record_history: bool = True):
        """Passa al prossimo scramble (dopo una solve o con Reroll)."""
        cur = self.current[event]
        if cur and record_history:
            self.history[event].append(cur)
            del self.history[event][:-HISTORY_MAX]
        self.current[event] = self.buffers[event].popleft() if self.buffers[event] else None
        self._refill(event)
        self._schedule_save()
        self.changed.emit(event)

    def previous(self, event: str) -> bool:
        """Torna allo scramble precedente (quello dell'ultima solve)."""
        if not self.history[event]:
            return False
        cur = self.current[event]
        if cur:
            self.buffers[event].appendleft(cur)
        self.current[event] = self.history[event].pop()
        self._schedule_save()
        self.changed.emit(event)
        return True

    def has_previous(self, event: str) -> bool:
        return bool(self.history[event])

    def buffered(self, event: str) -> int:
        return len(self.buffers[event])

    def shutdown(self):
        self._poll.stop()
        self.save()
        try:
            self.in_q.put(("stop",))
            self.proc.join(1.5)
        except Exception:
            pass
        if self.proc.is_alive():
            self.proc.terminate()
            self.proc.join(1.0)
