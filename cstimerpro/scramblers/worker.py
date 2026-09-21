"""Processo separato che genera scramble in continuazione.

Gira in un processo a parte (multiprocessing) così il calcolo non tocca mai
il thread dell'interfaccia né la precisione del timer.

Protocollo (tuple sulle code):
  in : ("want", event_id, n)   -> genera altri n scramble per l'evento
       ("priority", event_id)  -> evento da servire per primo
       ("stop",)
  out: ("scr", event_id, scramble)
       ("status", testo)
       ("error", testo)
"""

from __future__ import annotations

import queue
import random
import sys
import traceback


def _lower_priority():
    try:
        if sys.platform == "win32":
            import ctypes
            BELOW_NORMAL = 0x00004000
            h = ctypes.windll.kernel32.GetCurrentProcess()
            ctypes.windll.kernel32.SetPriorityClass(h, BELOW_NORMAL)
        else:
            import os
            os.nice(5)
    except Exception:
        pass


class Generators:
    def __init__(self, cache_dir: str, status):
        self.cache_dir = cache_dir
        self.status = status
        self._g = {}

    def _get(self, kind: str):
        if kind not in self._g:
            if kind in ("333", "333ni"):
                if "333" not in self._g:
                    from .cube3 import ThreeByThreeScrambler
                    self._g["333"] = ThreeByThreeScrambler(self.cache_dir, log=self.status)
                return self._g["333"]
            if kind == "222":
                from .small import TwoByTwoScrambler
                self.status("Preparazione tabelle 2x2...")
                self._g[kind] = TwoByTwoScrambler(self.cache_dir)
            elif kind == "pyram":
                from .small import PyraminxScrambler
                self.status("Preparazione tabelle Pyraminx...")
                self._g[kind] = PyraminxScrambler(self.cache_dir)
            elif kind == "skewb":
                from .small import SkewbScrambler
                self.status("Preparazione tabelle Skewb...")
                self._g[kind] = SkewbScrambler(self.cache_dir)
            else:
                raise KeyError(kind)
            self.status("")
        return self._g[kind]

    def generate(self, kind: str, rng) -> str:
        g = self._get(kind)
        if kind == "333ni":
            return g.generate_bld(rng)
        return g.generate(rng)


def worker_main(cache_dir: str, in_q, out_q, event_kinds: dict[str, str]):
    _lower_priority()
    rng = random.SystemRandom()

    def status(msg):
        out_q.put(("status", msg))

    gens = Generators(cache_dir, status)
    wanted: dict[str, int] = {}
    priority = None
    while True:
        busy = any(v > 0 for v in wanted.values())
        try:
            cmd = in_q.get_nowait() if busy else in_q.get(timeout=0.5)
        except queue.Empty:
            cmd = None
        except (EOFError, OSError):
            return
        if cmd is not None:
            if cmd[0] == "stop":
                return
            if cmd[0] == "want":
                wanted[cmd[1]] = wanted.get(cmd[1], 0) + int(cmd[2])
            elif cmd[0] == "priority":
                priority = cmd[1]
            continue            # svuota prima tutta la coda dei comandi
        if not busy:
            continue
        ev = priority if wanted.get(priority, 0) > 0 else next(e for e, v in wanted.items() if v > 0)
        kind = event_kinds.get(ev)
        if kind is None:
            wanted[ev] = 0
            continue
        try:
            scr = gens.generate(kind, rng)
        except Exception:
            out_q.put(("error", traceback.format_exc()))
            wanted[ev] = 0
            continue
        wanted[ev] -= 1
        out_q.put(("scr", ev, scr))
