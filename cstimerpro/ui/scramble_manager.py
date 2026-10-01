"""Gestione degli scramble: processo generatore, scorte per canale, storico.

Un canale è un evento ("333") o un caso dell'allenamento ("case:pll_Ua"). Per gli eventi
si tiene pronta una scorta di BUFFER_TARGET scramble (salvata su disco con lo storico);
per i casi basta un solo scramble in più, chiesto in anticipo per i prossimi casi.

Gli scramble già mostrati e rimessi da parte con "precedente" stanno in `returned`, separati
dalla scorta: le prenotazioni della gara prendono solo scramble mai visti. Se il processo
generatore muore si riavvia (al massimo MAX_RESTARTS volte in RESTART_WINDOW secondi) e gli
si richiede quello che mancava."""

from __future__ import annotations

from cstimerpro.i18n import tr

import json
import multiprocessing as mp
import os
import time
from collections import defaultdict, deque

from PyQt6.QtCore import QObject, QTimer, pyqtSignal

from ..events import EVENTS
from ..model import atomic_write_json
from ..scramblers.worker import worker_main
from .queue_reader import QueueReader

BUFFER_TARGET = 10
CASE_BUFFER_TARGET = 1
HISTORY_MAX = 100
MAX_RESTARTS = 3          # riavvii del generatore concessi in RESTART_WINDOW secondi
RESTART_WINDOW = 60.0


def is_case_channel(channel: str) -> bool:
    return channel.startswith("case:")


class ScrambleManager(QObject):
    changed = pyqtSignal(str)          # canale il cui scramble corrente è cambiato
    status = pyqtSignal(str)
    error = pyqtSignal(str)

    def __init__(self, cache_dir: str, store_path: str, parent=None):
        super().__init__(parent)
        self.store_path = store_path
        self.cache_dir = cache_dir
        self.buffers: dict[str, deque] = defaultdict(deque)        # scramble mai mostrati
        self.returned: dict[str, deque] = defaultdict(deque)       # già mostrati, rimessi da "precedente"
        self.current: dict[str, str | None] = defaultdict(lambda: None)
        self.history: dict[str, list[str]] = defaultdict(list)
        self.requested: dict[str, int] = defaultdict(int)
        self.priority_channel = None
        self._reservations: list[tuple[str, int, object]] = []    # (canale, quanti, callback)
        self._restarts: list[float] = []
        self._closing = False
        self._load()
        self._start_worker()
        self._save_timer = QTimer(self)
        self._save_timer.setSingleShot(True)
        self._save_timer.setInterval(800)
        self._save_timer.timeout.connect(self.save)

    def _start_worker(self):
        ctx = mp.get_context("spawn")
        self.in_q = ctx.Queue()
        self.out_q = ctx.Queue()
        kinds = {e: ev.scrambler for e, ev in EVENTS.items()}
        self.proc = ctx.Process(target=worker_main, args=(self.cache_dir, self.in_q, self.out_q, kinds),
                                daemon=True, name="scramble-worker")
        self.proc.start()
        # gli scramble arrivano con un segnale appena pronti (niente controllo periodico della coda)
        self._reader = QueueReader(self.out_q, self.proc, self)
        self._reader.received.connect(self._on_message)
        self._reader.died.connect(self._on_died)
        self._reader.start()

    def _on_died(self):
        """Il generatore è morto: avviso e, se non succede troppo spesso, un generatore nuovo
        a cui si richiede tutto quello che mancava."""
        self.error.emit(tr('Il processo che genera gli scramble si è interrotto.'))
        if self._closing:
            return
        now = time.monotonic()
        self._restarts = [t for t in self._restarts if now - t < RESTART_WINDOW]
        if len(self._restarts) >= MAX_RESTARTS:
            return
        self._restarts.append(now)
        pending = [ch for ch, n in self.requested.items() if n > 0]
        old_reader, old_queues = self._reader, (self.in_q, self.out_q)
        self.requested.clear()                   # le richieste al processo morto sono perse
        self._start_worker()
        old_reader.deleteLater()
        for q in old_queues:
            q.cancel_join_thread()
            q.close()
        if self.priority_channel is not None:
            self.in_q.put(("priority", self.priority_channel))
        for ch in dict.fromkeys(pending + [ch for ch, _, _ in self._reservations]):
            self._refill(ch)

    # -- persistenza (solo i canali degli eventi) ---------------------------------------
    def _load(self):
        if not os.path.exists(self.store_path):
            return
        try:
            with open(self.store_path, encoding="utf-8") as f:
                data = json.load(f)
        except Exception:
            return
        if not isinstance(data, dict):
            return

        def section(name) -> dict:
            value = data.get(name)
            return value if isinstance(value, dict) else {}

        def texts(value) -> list[str]:
            """Solo liste di testi non vuoti: il resto (file rovinato o scritto a mano) si ignora."""
            return [x for x in value if isinstance(x, str) and x] if isinstance(value, list) else []

        buffers, returned, current, history = (section(k) for k in ("buffers", "returned", "current", "history"))
        for e in EVENTS:
            self.buffers[e] = deque(texts(buffers.get(e)))
            self.returned[e] = deque(texts(returned.get(e)))
            cur = current.get(e)
            self.current[e] = cur if isinstance(cur, str) and cur else None
            self.history[e] = texts(history.get(e))[-HISTORY_MAX:]

    def save(self):
        data = {"buffers": {e: list(self.buffers[e]) for e in EVENTS},
                "returned": {e: list(self.returned[e]) for e in EVENTS},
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
        elif kind == "drop":
            # richieste abbandonate dal generatore (errore): si potranno rifare
            _, ch, n = msg
            self.requested[ch] = max(0, self.requested[ch] - int(n))
        elif kind == "status":
            self.status.emit(msg[1])
        elif kind == "error":
            self.error.emit(msg[1])

    # -- API -------------------------------------------------------------------------------------
    def _take(self, channel: str) -> str | None:
        """Il prossimo scramble da mostrare: prima quelli rimessi da "precedente"."""
        if self.returned[channel]:
            return self.returned[channel].popleft()
        return self.buffers[channel].popleft() if self.buffers[channel] else None

    def get(self, channel: str) -> str | None:
        if self.current[channel] is None and (self.returned[channel] or self.buffers[channel]):
            self.current[channel] = self._take(channel)
            self._schedule_save()
        self._refill(channel)
        return self.current[channel]

    def next(self, channel: str, record_history: bool = True):
        """Passa al prossimo scramble (dopo una solve o con Reroll)."""
        cur = self.current[channel]
        if cur and record_history:
            self.history[channel].append(cur)
            del self.history[channel][:-HISTORY_MAX]
        self.current[channel] = self._take(channel)
        self._refill(channel)
        self._schedule_save()
        self.changed.emit(channel)

    def previous(self, channel: str) -> bool:
        """Torna allo scramble precedente (quello dell'ultima solve)."""
        if not self.history[channel]:
            return False
        cur = self.current[channel]
        if cur:
            self.returned[channel].appendleft(cur)        # già visto: mai in una prenotazione
        self.current[channel] = self.history[channel].pop()
        self._schedule_save()
        self.changed.emit(channel)
        return True

    def has_previous(self, channel: str) -> bool:
        return bool(self.history[channel])

    def reserve(self, channel: str, n: int, callback):
        """`n` scramble nuovi del canale (per una gara), mai mostrati e senza toccare quello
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
        self._closing = True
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
