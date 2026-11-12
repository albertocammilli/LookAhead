"""Processo separato che genera scramble in continuazione.

Gira in un processo a parte (multiprocessing) così il calcolo non tocca mai
il thread dell'interfaccia né la precisione del timer.

Se la finestra si chiude male (crash, processo terminato) il generatore se ne accorge
e si ferma: niente processi orfani.

Protocollo (tuple sulle code). Un "canale" è un evento ("333") oppure un caso
dell'allenamento ("case:pll_Ua@v2-yellow-green": i colori scelgono solo l'anteprima, le mosse
sono le stesse e lo strato risolto resta sotto):
  in : ("want", canale, n)     -> genera altri n scramble per il canale
       ("priority", canale)    -> canale da servire per primo
       ("stop",)
  out: ("scr", canale, scramble)
       ("drop", canale, n)     -> n scramble chiesti che non arriveranno (errore, canale ignoto)
       ("status", testo)
       ("error", testo)
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import multiprocessing as mp
import queue
import random
import sys
import traceback

from . import random_move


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
        if kind == "333ni":
            kind = "333"
        if kind not in self._g:
            if kind == "333":
                from .cube3 import ThreeByThreeScrambler
                self._g[kind] = ThreeByThreeScrambler(self.cache_dir, log=self.status)
                return self._g[kind]
            if kind == "222":
                from .small import TwoByTwoScrambler
                self.status(tr('Preparazione tabelle 2x2...'))
                self._g[kind] = TwoByTwoScrambler(self.cache_dir)
            elif kind == "pyram":
                from .small import PyraminxScrambler
                self.status(tr('Preparazione tabelle Pyraminx...'))
                self._g[kind] = PyraminxScrambler(self.cache_dir)
            elif kind == "skewb":
                from .small import SkewbScrambler
                self.status(tr('Preparazione tabelle Skewb...'))
                self._g[kind] = SkewbScrambler(self.cache_dir)
            elif kind == "sq1":
                from .square1 import Square1Scrambler
                self.status(tr('Preparazione tabelle Square-1...'))
                self._g[kind] = Square1Scrambler(self.cache_dir)
            else:
                raise KeyError(kind)
            self.status("")
        return self._g[kind]

    def generate(self, kind: str, rng) -> str:
        if kind in ("333corners", "333edges", "333lsls", "222nobar"):
            from .non_wca import generate
            return generate(kind, rng, self._get("222" if kind == "222nobar" else "333"))
        if kind.startswith("case:"):
            from ..cases import CASES, TWO_BY_TWO, parse_case_channel
            from .training import case_scramble
            case_id, _top = parse_case_channel(kind)          # i colori non cambiano le mosse
            small = CASES[case_id].set in TWO_BY_TWO          # solo le tabelle del puzzle che serve
            return case_scramble(case_id, rng, None if small else self._get("333"),
                                 self._get("222") if small else None)
        if kind == "444":
            return random_move.scramble_444(rng)
        if kind == "minx":
            return random_move.scramble_minx(rng)
        if kind == "clock":
            return random_move.scramble_clock(rng)
        g = self._get(kind)
        if kind == "333ni":
            return g.generate_bld(rng)
        return g.generate(rng)


def worker_main(cache_dir: str, in_q, out_q, event_kinds: dict[str, str]):
    _lower_priority()
    rng = random.SystemRandom()
    # all'uscita non si aspetta che la finestra svuoti la coda: il processo finisce comunque
    out_q.cancel_join_thread()

    def status(msg):
        out_q.put(("status", msg))

    gens = Generators(cache_dir, status)
    parent = mp.parent_process()           # la finestra (None se non è un processo figlio)
    wanted: dict[str, int] = {}
    priority = None
    while True:
        busy = any(v > 0 for v in wanted.values())
        try:
            cmd = in_q.get_nowait() if busy else in_q.get(timeout=0.5)
        except queue.Empty:
            # anche con richieste in sospeso: get_nowait arriva qui prima di ogni scramble
            if parent is not None and not parent.is_alive():
                return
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
        kind = ev if ev.startswith("case:") else event_kinds.get(ev)
        if kind is None:
            out_q.put(("drop", ev, wanted.pop(ev)))
            continue
        try:
            scr = gens.generate(kind, rng)
        except Exception:
            out_q.put(("error", traceback.format_exc()))
            out_q.put(("drop", ev, wanted.pop(ev)))
            continue
        wanted[ev] -= 1
        out_q.put(("scr", ev, scr))
