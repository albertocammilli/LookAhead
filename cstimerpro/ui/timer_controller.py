"""Macchina a stati del timer: barra spaziatrice, ispezione WCA e Stackmat.

Con l'inserimento manuale e l'ispezione obbligatoria della gara, SPAZIO avvia i 15 secondi
e SPAZIO di nuovo segna la partenza: `inspection_done` porta la penalità da applicare al
tempo scritto. Se il segnale dello Stackmat si perde durante ispezione o solve, il timer
torna a riposo senza registrare nulla (`stackmat_lost`)."""

from __future__ import annotations

import math
import time

from PyQt6.QtCore import QObject, QTimer, pyqtSignal

from ..stackmat import StackmatState
from ..timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, truncate

IDLE = "idle"
HOLD = "hold"                     # tasto premuto, non ancora pronto
READY = "ready"                   # pronto: al rilascio parte
RUNNING = "running"
STOPPED = "stopped"               # appena fermato: si aspetta il rilascio del tasto
INSPECT_PENDING = "insp_pending"  # tasto premuto a riposo con ispezione attiva
INSPECT = "inspect"
INSPECT_HOLD = "insp_hold"
INSPECT_READY = "insp_ready"

TIMING_STATES = {RUNNING, INSPECT, INSPECT_HOLD, INSPECT_READY}

INSPECTION_S = 15.0
INSPECTION_DNF_S = 17.0


class TimerController(QObject):
    display = pyqtSignal(str, str)          # testo, chiave colore (timer_idle, timer_hold...)
    finished = pyqtSignal(int, int)         # tempo grezzo ms, penalità
    started = pyqtSignal()
    state_changed = pyqtSignal(str)
    alert = pyqtSignal(int)                 # 8 o 12 secondi di ispezione
    inspection_done = pyqtSignal(int)       # manuale con ispezione: penalità alla partenza
    stackmat_lost = pyqtSignal()            # segnale perso durante ispezione o solve: annullata

    def __init__(self, parent=None):
        super().__init__(parent)
        self.method = "space"
        self.hold_time = 0.3
        self.stop_key = "any"
        self.update_mode = "realtime"
        self.millis = False
        self.inspection = False
        self.sep = "."
        self.state = IDLE
        self.t_press = 0.0
        self.t_start = 0.0
        self.t_insp = 0.0
        self.insp_penalty = PEN_OK
        self._alerts_done: set[int] = set()
        self._stop_key_code = None
        self.idle_text = "0.00"
        # stackmat
        self.sm = StackmatState()
        self.sm_ref = 0.0
        self.sm_shown_result = False
        self.sm_ignore = False           # solve dello Stackmat annullata: si aspetta che si fermi
        self._tick = QTimer(self)
        self._tick.setInterval(15)
        self._tick.timeout.connect(self._on_tick)

    # -- configurazione --------------------------------------------------------------------
    def configure(self, method, hold_time, stop_key, update_mode, millis, inspection, sep):
        self.method, self.hold_time, self.stop_key = method, float(hold_time), stop_key
        self.update_mode, self.millis, self.inspection, self.sep = update_mode, millis, inspection, sep
        if self.state not in (RUNNING, IDLE):
            self.reset()

    def set_idle_text(self, text: str):
        self.idle_text = text
        if self.state == IDLE and not (self.method == "stackmat" and self.sm.on):
            self.display.emit(text, "timer_idle")

    def _set_state(self, st: str):
        if st != self.state:
            self.state = st
            self.state_changed.emit(st)
        if st in (RUNNING, HOLD, INSPECT, INSPECT_HOLD, INSPECT_READY):
            if not self._tick.isActive():
                self._tick.start()
        else:
            self._tick.stop()

    def reset(self):
        self._set_state(IDLE)
        self.display.emit(self.idle_text, "timer_idle")

    # -- formattazione ---------------------------------------------------------------------------
    def _fmt_running(self, ms: int) -> str:
        m = self.update_mode
        if m == "0.1":
            s = format_ms((ms // 100) * 100, False, self.sep)
            return s[:-1]
        if m == "seconds":
            return format_ms((ms // 1000) * 1000, False, self.sep).split(self.sep)[0]
        if m == "solve":
            return "solve"                  # il tempo resta nascosto fino allo stop
        if m == "none":
            return ""
        return format_ms(truncate(ms, self.millis), self.millis, self.sep)

    def _insp_text(self, elapsed: float) -> tuple[str, str]:
        if elapsed < INSPECTION_S:
            return str(int(math.ceil(INSPECTION_S - elapsed))), "timer_inspect"
        if elapsed < INSPECTION_DNF_S:
            return "+2", "timer_inspect_late"
        return "DNF", "timer_inspect_late"

    # -- tastiera ----------------------------------------------------------------------------------
    def key_press(self, key: int, is_space: bool) -> bool:
        """Restituisce True se il tasto è stato gestito dal timer."""
        now = time.perf_counter()
        if self.state == RUNNING:
            if self.method == "stackmat":
                return is_space
            if self.stop_key == "any" or is_space:
                self._stop(now)
                self._stop_key_code = key
                return True
            return False
        if self.method == "manual":
            if not (self.inspection and is_space):
                return False
            if self.state == IDLE:
                self._start_inspection(now)
            elif self.state == INSPECT:
                self.insp_penalty = self._inspection_penalty(now)
                self.reset()
                self.inspection_done.emit(self.insp_penalty)
            return True
        if self.method == "stackmat":
            if is_space and self.inspection and self.state == IDLE and self.sm.on and self.sm.time_ms == 0:
                self._start_inspection(now)
                return True
            return is_space
        if not is_space:
            return False
        if self.state == IDLE:
            self.t_press = now
            if self.inspection:
                self._set_state(INSPECT_PENDING)
                self.display.emit(self.idle_text, "timer_ready")
            else:
                self._set_state(HOLD)
                self._refresh_hold(now)
            return True
        if self.state == INSPECT:
            self.t_press = now
            self._set_state(INSPECT_HOLD)
            self._refresh_inspection(now)
            return True
        return True

    def key_release(self, key: int, is_space: bool) -> bool:
        now = time.perf_counter()
        if self.state == STOPPED:
            if key == self._stop_key_code or is_space:
                self._set_state(IDLE)
            return True
        if self.method != "space" or not is_space:
            return self.state != IDLE and is_space
        if self.state in (HOLD, READY):
            if self.state == READY or self.hold_time <= 0:
                self._start_solve(now)
            else:
                self.reset()
            return True
        if self.state == INSPECT_PENDING:
            self._start_inspection(now)
            return True
        if self.state in (INSPECT_HOLD, INSPECT_READY):
            if self.state == INSPECT_READY or self.hold_time <= 0:
                self._start_solve(now)
            else:
                self._set_state(INSPECT)
                self._refresh_inspection(now)
            return True
        return False

    def cancel(self) -> bool:
        """Esc: annulla ispezione o preparazione; con lo Stackmat anche la solve in corso
        (il tempo che il timer mostrerà alla fine non si registra)."""
        if self.state == RUNNING and self.method == "stackmat":
            self.sm_ignore = True
            self.reset()
            return True
        if self.state in (HOLD, READY, INSPECT, INSPECT_HOLD, INSPECT_READY, INSPECT_PENDING):
            self.reset()
            return True
        return False

    def release_keys(self):
        """La finestra ha perso la tastiera (Alt+Tab): il rilascio del tasto non arriverà.
        La preparazione si annulla, l'ispezione continua; solve in corso intatta."""
        if self.state in (HOLD, READY, INSPECT_PENDING):
            self.reset()
        elif self.state in (INSPECT_HOLD, INSPECT_READY) and self.method == "space":
            self._set_state(INSPECT)
            self._refresh_inspection(time.perf_counter())
        elif self.state == STOPPED:
            self._set_state(IDLE)

    # -- transizioni ---------------------------------------------------------------------------------
    def _start_inspection(self, now):
        self.t_insp = now
        self._alerts_done = set()
        self._set_state(INSPECT)
        self._refresh_inspection(now)

    def _inspection_penalty(self, now) -> int:
        if self.state not in (INSPECT, INSPECT_HOLD, INSPECT_READY):
            return PEN_OK
        el = now - self.t_insp
        if el >= INSPECTION_DNF_S:
            return PEN_DNF
        if el > INSPECTION_S:
            return PEN_PLUS2
        return PEN_OK

    def _start_solve(self, now):
        self.insp_penalty = self._inspection_penalty(now)
        self.t_start = now
        self._set_state(RUNNING)
        self.started.emit()
        self.display.emit(self._fmt_running(0), "timer_running")

    def _stop(self, now):
        ms = int((now - self.t_start) * 1000)
        self._set_state(STOPPED)
        self.finished.emit(ms, self.insp_penalty)

    # -- tick ---------------------------------------------------------------------------------------------
    def _refresh_hold(self, now):
        if self.state == HOLD and self.hold_time > 0 and now - self.t_press >= self.hold_time:
            self._set_state(READY)
        if self.state == READY:
            self.display.emit(format_ms(0, self.millis, self.sep), "timer_ready")
        else:
            self.display.emit(self.idle_text, "timer_hold")

    def _refresh_inspection(self, now):
        el = now - self.t_insp
        for sec in (8, 12):
            if el >= sec and sec not in self._alerts_done:
                self._alerts_done.add(sec)
                self.alert.emit(sec)
        text, key = self._insp_text(el)
        if self.state == INSPECT_HOLD:
            if self.method == "space" and (self.hold_time <= 0 or now - self.t_press >= self.hold_time):
                self._set_state(INSPECT_READY)
            else:
                key = "timer_hold"
        if self.state == INSPECT_READY:
            key = "timer_ready"
        self.display.emit(text, key)

    def _on_tick(self):
        now = time.perf_counter()
        if self.state == RUNNING:
            if self.method == "stackmat":
                ms = int((now - self.sm_ref) * 1000)
            else:
                ms = int((now - self.t_start) * 1000)
            self.display.emit(self._fmt_running(max(0, ms)), "timer_running")
        elif self.state in (HOLD, READY):
            self._refresh_hold(now)
        elif self.state in (INSPECT, INSPECT_HOLD, INSPECT_READY):
            self._refresh_inspection(now)

    # -- stackmat ---------------------------------------------------------------------------------------------
    def stackmat_gone(self) -> bool:
        """Segnale perso o ingresso audio chiuso durante ispezione o solve dello Stackmat: il
        tempo non arriverà mai, si torna a riposo senza registrare nulla. True se annullata."""
        if self.method != "stackmat" or self.state not in (RUNNING, INSPECT, INSPECT_HOLD, INSPECT_READY):
            return False
        # se il segnale torna con lo Stackmat ancora in corsa, quella solve non si riprende
        self.sm_ignore = self.state == RUNNING
        self.reset()
        self.stackmat_lost.emit()
        return True

    def stackmat_state(self, st: StackmatState):
        if self.method != "stackmat":
            self.sm = st
            return
        now = time.perf_counter()
        prev = self.sm
        self.sm = st
        if not st.on:
            if not self.stackmat_gone() and self.state == IDLE:
                self.display.emit(self.idle_text, "timer_idle")
            return
        if self.sm_ignore:
            # solve annullata (Esc o segnale perso): si aspetta che lo Stackmat si fermi
            if st.running:
                return
            self.sm_ignore = False
            self.sm_shown_result = st.time_ms != 0
        if st.running:
            if self.state != RUNNING:
                self.insp_penalty = self._inspection_penalty(now)
                self.sm_shown_result = False
                self._set_state(RUNNING)
                self.started.emit()
            self.sm_ref = now - st.time_ms / 1000.0
            return
        if self.state == RUNNING and prev.running and st.time_ms != 0:
            self._set_state(IDLE)
            self.sm_shown_result = True
            self.finished.emit(int(st.time_ms), self.insp_penalty)
            return
        if self.state == RUNNING and not st.running:
            # fermato senza tempo (reset durante la corsa)
            self._set_state(IDLE)
        if (self.inspection and self.state == IDLE and st.time_ms == 0
                and st.head in ("L", "R") and prev.time_ms == 0):
            self._start_inspection(now)
            return
        if self.state in (INSPECT, INSPECT_HOLD, INSPECT_READY):
            if st.green:
                self._set_state(INSPECT_READY)
            elif st.left and st.right:
                self._set_state(INSPECT_HOLD)
            else:
                self._set_state(INSPECT)
            return
        # a riposo: mostra il tempo del timer (o il risultato appena registrato)
        if st.time_ms == 0:
            self.sm_shown_result = False
        key = "timer_ready" if st.green else ("timer_hold" if (st.left and st.right) else "timer_idle")
        if self.sm_shown_result:
            self.display.emit(self.idle_text, key)
        else:
            self.display.emit(format_ms(truncate(st.time_ms, self.millis), self.millis, self.sep), key)
