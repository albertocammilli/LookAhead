"""Dati d'oro della macchina a stati del timer (`ui/timer_controller.py`).

Ogni scenario è una serie di passi con il loro istante (tasti, tick, pacchetti dello Stackmat):
si registra ciò che il timer emette a ogni passo. L'orologio è finto, il tick si chiama a mano.
"""
import random
from unittest.mock import patch

from .base import write

from PyQt6.QtCore import QCoreApplication  # noqa: E402

from cstimerpro.stackmat import StackmatState  # noqa: E402
from cstimerpro.ui import timer_controller as tc  # noqa: E402

SPACE, OTHER, ESC = 32, 65, 27


class Run:
    def __init__(self, name, config):
        self.name, self.config = name, list(config)
        self.now = 0.0
        self.steps = []
        self.events = []
        self.t = tc.TimerController()
        t = self.t
        t.display.connect(lambda text, key: self.events.append(["display", text, key]))
        t.finished.connect(lambda ms, pen: self.events.append(["finished", ms, pen]))
        t.started.connect(lambda: self.events.append(["started"]))
        t.state_changed.connect(lambda st: self.events.append(["state", st]))
        t.alert.connect(lambda sec: self.events.append(["alert", sec]))
        t.inspection_done.connect(lambda pen: self.events.append(["inspection_done", pen]))
        t.stackmat_lost.connect(lambda: self.events.append(["lost"]))
        t.stackmat_rejected.connect(lambda ms: self.events.append(["rejected", ms]))
        t.configure(*config)
        self.events.clear()

    def _log(self, op, args, result=None):
        self.steps.append({"t": self.now, "op": op, "args": args, "result": result, "events": self.events, "state": self.t.state,
                           "ignore": self.t.sm_ignore})
        self.events = []

    def at(self, t):
        self.now = float(t)
        return self

    def wait(self, dt):
        self.now += dt
        return self

    def press(self, key=SPACE):
        self._log("press", [key, key == SPACE], self.t.key_press(key, key == SPACE))

    def release(self, key=SPACE):
        self._log("release", [key, key == SPACE], self.t.key_release(key, key == SPACE))

    def tick(self):
        self.t._on_tick()
        self._log("tick", [])

    def cancel(self):
        self._log("cancel", [], self.t.cancel())

    def release_keys(self):
        self.t.release_keys()
        self._log("release_keys", [])

    def gone(self):
        self._log("gone", [], self.t.stackmat_gone())

    def idle_text(self, text):
        self.t.set_idle_text(text)
        self._log("idle_text", [text])

    def configure(self, *config):
        self.t.configure(*config)
        self._log("configure", list(config))

    def sm(self, head, ms=0, stamp=None, on=True):
        stamp = self.now if stamp is None else stamp
        st = StackmatState(on=on, time_ms=ms, head=head, running=head == " ", green=head == "A", left=head in "LAC",
                           right=head in "RAC", stamp=stamp)
        self.t.stackmat_state(st)
        self._log("sm", [on, ms, head, stamp])

    def off(self):
        self.sm("I", self.t.sm.time_ms, on=False)

    def run(self, t0, ms, start_ms=0, step=107, delay=0.02):
        """Pacchetti in corsa dall'istante t0 (Stackmat a zero) fino a `ms`."""
        for t in range(start_ms, ms, step):
            self.at(t0 + t / 1000 + delay).sm(" ", t)

    def data(self):
        return {"name": self.name, "config": self.config, "steps": self.steps}


def space(hold=0.3, stop="any", mode="realtime", millis=False, inspection=False, sep="."):
    return ("space", hold, stop, mode, millis, inspection, sep)


def stackmat(inspection=False, millis=False):
    return ("stackmat", 0.3, "any", "realtime", millis, inspection, ".")


def keyboard_scenarios():
    out = []
    for mode in ("realtime", "0.1", "seconds", "solve", "none"):
        for millis in (False, True):
            r = Run(f"barra {mode} {'ms' if millis else 'cs'}", space(mode=mode, millis=millis, sep="," if millis else "."))
            r.idle_text("12,34" if millis else "12.34")
            r.at(1.0).press()
            r.at(1.1).tick()
            r.at(1.2).release()                       # troppo presto: si torna a riposo
            r.at(2.0).press()
            r.at(2.29).tick()
            r.at(2.31).tick()                         # pronto
            r.at(2.5).press()                         # ripetizione del tasto
            r.at(2.6).release()                       # parte
            for dt in (0.004, 0.0999, 0.1, 0.999, 1.0, 9.999, 59.994, 60.0, 61.2345, 3599.99, 3600.5):
                r.at(2.6 + dt).tick()
            r.at(2.6 + 3723.4567).press(OTHER)        # qualsiasi tasto ferma
            r.at(2.6 + 3723.5).release()              # non è il tasto dello stop... ma è la barra
            out.append(r)
    r = Run("stop solo con la barra", space(stop="space"))
    r.at(1).press()
    r.at(1.4).tick()
    r.at(1.5).release()
    r.at(3).press(OTHER)
    r.at(3.1).release(OTHER)
    r.at(4.2071).press()
    r.at(4.3).release(OTHER)                          # altro tasto: si aspetta ancora la barra
    r.at(4.4).release()
    r.at(5).press(OTHER)
    r.at(5.1).release(OTHER)
    out.append(r)
    r = Run("stop con un tasto e rilascio di quello", space())
    r.at(1).press()
    r.at(1.4).tick()
    r.at(1.5).release()
    r.at(2.75).press(OTHER)
    r.at(2.8).release(ESC)                            # non è il tasto dello stop
    r.at(2.9).release(OTHER)
    out.append(r)
    r = Run("senza attesa", space(hold=0))
    r.at(1).press()
    r.at(1.01).tick()
    r.at(1.02).release()
    r.at(1.5).tick()
    r.at(2.345).press()
    r.at(2.4).release()
    out.append(r)
    r = Run("attesa esatta", space(hold=0.3))
    r.at(0.0).press()
    r.at(0.3).tick()                                  # esattamente il tempo di attesa: pronto
    r.at(0.5).release()
    r.at(1.5).press()
    r.at(1.6).release()
    out.append(r)
    r = Run("annulla e finestra che perde la tastiera", space())
    r.cancel()
    r.at(1).press()
    r.cancel()
    r.at(2).press()
    r.at(2.4).tick()
    r.cancel()
    r.at(3).press()
    r.release_keys()
    r.at(4).press()
    r.at(4.4).tick()
    r.release_keys()
    r.at(5).press()
    r.at(5.4).tick()
    r.at(5.5).release()
    r.release_keys()                                  # solve in corso: resta
    r.cancel()
    r.at(6.5).press()
    r.release_keys()                                  # fermato: a riposo senza aspettare il rilascio
    r.at(6.6).release()
    out.append(r)
    for hold in (0.3, 0):
        r = Run(f"ispezione con attesa {hold}", space(hold=hold, inspection=True))
        r.at(1).press()
        r.at(1.2).release()                           # parte l'ispezione
        for t in (1.3, 5.0, 9.19, 9.21, 13.19, 13.21, 16.19):
            r.at(t).tick()
        r.at(16.0).press()
        r.at(16.1).tick()
        r.at(16.15).release()                         # con attesa: troppo presto, si torna all'ispezione
        if hold:
            r.at(16.19).press()
            r.at(16.4).tick()
            r.at(16.5).tick()
            r.at(16.6).release()                      # parte, oltre i 15 secondi: +2
        r.at(17.0).tick()
        r.at(20.123).press()
        r.at(20.2).release()
        out.append(r)
    for late, label in ((14.99, "in tempo"), (15.0, "al limite"), (15.01, "+2"), (16.99, "+2 tardi"), (17.0, "DNF"), (25.0, "DNF tardi")):
        r = Run(f"ispezione, partenza {label}", space(hold=0, inspection=True))
        r.at(10).press()
        r.at(10.05).release()
        for t in (0.5, 7.99, 8.0, 11.99, 12.0, 14.0, 14.99, 15.0, 16.99, 17.0, 20.0):
            if t < late:
                r.at(10.05 + t).tick()
        r.at(10.05 + late - 0.2).press()
        r.at(10.05 + late - 0.1).tick()
        r.at(10.05 + late).release()
        r.at(10.05 + late + 4.56).press()
        r.at(10.05 + late + 4.6).release()
        out.append(r)
    r = Run("ispezione annullata e riconfigurata", space(inspection=True))
    r.at(1).press()
    r.cancel()
    r.at(2).press()
    r.at(2.1).release()
    r.at(3).tick()
    r.cancel()
    r.at(4).press()
    r.at(4.1).release()
    r.at(5).press()
    r.at(5.5).tick()
    r.release_keys()                                  # la barra non verrà rilasciata: resta l'ispezione
    r.at(6).tick()
    r.at(7).press()
    r.at(7.5).tick()
    r.configure(*space(inspection=False))             # impostazioni cambiate durante l'ispezione
    r.at(8).press()
    r.at(8.4).tick()
    r.at(8.5).release()
    r.configure(*space(mode="seconds"))               # durante la solve: resta in corsa
    r.at(9.9).tick()
    r.at(10).press()
    r.at(10.1).release()
    out.append(r)
    for inspection in (False, True):
        r = Run(f"manuale {'con' if inspection else 'senza'} ispezione", ("manual", 0.3, "any", "realtime", False, inspection, "."))
        r.at(1).press(OTHER)
        r.at(1.1).release(OTHER)
        r.at(2).press()
        r.at(2.1).release()
        r.at(5).tick()
        r.at(10.2).tick()
        r.at(12).press(OTHER)
        r.at(17.5).tick()
        r.at(17.6).press()                            # partenza: oltre i 15 secondi
        r.at(17.7).release()
        r.at(20).press()
        r.at(20.1).release()
        r.at(20.2).tick()
        r.cancel()
        r.at(30).press()
        r.at(47.5).press()                            # DNF
        r.at(50).press()
        r.at(55).press()                              # in tempo
        out.append(r)
    return out


def stackmat_scenarios():
    out = []
    r = Run("stackmat: solve normale", stackmat())
    r.idle_text("9.87")
    for t in (0.0, 0.1, 0.2):
        r.at(10 + t).sm("I", 0)
    r.at(10.3).sm("A", 0)
    r.at(10.4).sm("A", 0)
    r.run(10.5, 4380)
    r.at(10.5 + 2.0).tick()
    r.at(10.5 + 4.39).sm("S", 4385)
    r.at(15.0).sm("S", 4385)
    r.at(15.5).tick()
    r.at(16.0).sm("I", 0)                             # azzerato
    r.at(16.1).sm("C", 0)
    r.at(16.2).sm("A", 0)
    r.at(16.3).press()
    r.at(16.4).press(OTHER)
    r.at(16.5).release()
    out.append(r)
    r = Run("stackmat: tempo fermo riletto e salti", stackmat())
    r.at(10.0).sm("I", 5230)
    r.at(10.1).sm(" ", 5230)                          # fermo con l'intestazione sbagliata: non parte
    r.at(10.15).sm(" ", 5230)                         # ancora fermo, due volte "in corsa": non cresce
    r.at(10.2).sm(" ", 9000)                          # salto: non cresce quanto l'orologio
    r.at(10.3).sm(" ", 9100)                          # ora cresce: parte in ritardo
    r.at(10.41).sm(" ", 9207)
    r.at(10.5).sm("I", 9300)
    out.append(r)
    r = Run("stackmat: riferimento che scende e salto da confermare", stackmat())
    r.at(20.0).sm("I", 0)
    r.at(20.30).sm(" ", 107)                          # arrivato tardi
    r.at(20.35).sm(" ", 214)                          # meno ritardo: il riferimento scende
    r.at(20.44).sm(" ", 321)
    r.at(20.45).sm(" ", 2000)                         # salto indietro del riferimento: da confermare
    r.at(20.66).sm(" ", 535)                          # non confermato: il salto si dimentica
    r.at(20.68).sm(" ", 2180)                         # un altro salto simile, molto dopo: da capo
    r.at(20.69).tick()
    r.at(20.70).sm(" ", 3000)
    r.at(20.83).sm(" ", 3107)                         # confermato dal pacchetto dopo (vale il più alto)
    r.at(20.9).tick()
    r.at(21.0).sm("S", 3250)
    out.append(r)
    r = Run("stackmat: stop incoerenti", stackmat())
    r.at(30.0).sm("I", 0)
    r.run(30.1, 2000)
    r.at(32.2).sm("S", 9999)                          # oltre il tempo passato: si aspetta
    r.at(32.3).sm("S", 2090)                          # coerente: registrato
    r.at(33.0).sm("I", 0)
    r.run(33.1, 2000)
    r.at(35.2).sm("S", 1000)                          # sotto l'ultimo tempo in corsa
    r.at(35.3).sm("S", 1000)                          # due di fila: scartato
    r.at(36.0).sm("I", 0)
    r.run(36.1, 1500)
    r.at(37.7).sm("I", 0)                             # azzerato in corsa: niente tempo
    r.run(38.0, 1200)
    r.at(39.21).sm("S", 1150)                         # 50 ms sotto l'ultimo in corsa: ancora buono
    r.at(40.0).sm("I", 0)
    r.run(40.1, 1200)
    r.at(41.31).sm("S", 1019)                         # 51 ms sotto: no
    r.at(41.41).sm("S", 1120)                         # il secondo è buono: registrato
    out.append(r)
    r = Run("stackmat: segnale perso e ritrovato", stackmat())
    r.at(50.0).sm("I", 0)
    r.gone()                                          # a riposo: niente margine
    r.off()
    r.at(50.5).sm("I", 0)
    r.run(51.0, 1000)
    r.at(52.1).off()                                  # perso in corsa: si aspetta
    r.at(53.0).tick()
    r.at(54.0).gone()
    r.at(55.0).sm(" ", 3959, stamp=54.98)             # torna: si prosegue
    r.at(55.5).tick()
    r.at(56.0).sm("S", 4955)
    r.at(57.0).sm("I", 0)
    r.run(57.5, 1000)
    r.at(58.6).off()
    r.at(60.0).tick()
    r.at(63.59).tick()
    r.at(63.61).tick()                                # margine scaduto: annullata
    r.at(64.5).sm(" ", 7000)                          # torna ancora in corsa: non si riprende
    r.at(64.6).sm(" ", 7107)
    r.at(65.0).sm("I", 7500)                          # si ferma: mostrato, non registrato
    r.at(66.0).sm("I", 0)
    r.run(66.5, 800)
    r.at(67.4).sm("S", 850)
    out.append(r)
    r = Run("stackmat: Esc durante la solve", stackmat())
    r.at(70.0).sm("I", 0)
    r.run(70.5, 1000)
    r.cancel()
    r.at(71.7).sm(" ", 1177)
    r.at(72.0).sm("S", 1450)
    r.at(72.5).tick()
    r.at(73.0).sm("I", 0)
    r.cancel()
    r.run(73.5, 600)
    r.at(74.2).sm("S", 640)
    out.append(r)
    for millis in (False, True):
        r = Run(f"stackmat: ispezione dalle mani {'ms' if millis else 'cs'}", stackmat(inspection=True, millis=millis))
        r.at(80.0).sm("I", 0)
        r.at(80.1).sm("L", 0)                         # una mano: parte l'ispezione
        r.at(80.2).sm("C", 0)
        r.release_keys()                              # le mani sono sullo Stackmat, non sulla tastiera
        r.at(80.3).sm("A", 0)
        r.at(85.0).tick()
        r.at(88.2).tick()
        r.at(92.2).tick()
        r.at(92.3).sm("I", 0)
        r.at(95.3).sm("C", 0)
        r.at(95.4).sm("A", 0)
        r.at(95.5).tick()
        r.run(95.6, 1500)                             # partito a 95.6: oltre i 15 secondi dalle 80.1
        r.at(97.2).sm("S", 1567)
        r.at(98.0).sm("I", 0)
        r.at(98.1).press()                            # la barra avvia l'ispezione a Stackmat azzerato
        r.at(99.0).tick()
        r.at(100.0).off()                             # perso durante l'ispezione
        r.at(104.9).tick()
        r.at(105.1).tick()                            # scaduto: annullata, non c'era una solve
        r.at(106.0).sm("I", 0)
        r.at(106.1).sm("R", 0)
        r.cancel()
        r.at(107.0).sm("I", 1234)                     # tempo fermo: niente ispezione dalla barra
        r.at(107.1).press()
        r.at(107.2).sm("L", 1234)
        r.at(108.0).sm("I", 0)
        r.at(108.1).sm("R", 0)
        r.at(126.0).tick()
        r.run(125.2, 700)                             # partito oltre i 17 secondi: DNF
        r.at(126.0).sm("S", 730)
        out.append(r)
    r = Run("stackmat: partenza vista in ritardo e pacchetto dal futuro", stackmat(inspection=True))
    r.at(80.0).sm("I", 0)
    r.at(80.1).sm("L", 0)                             # ispezione dalle 80.1
    r.run(95.0, 1500, start_ms=321)                   # partito a 95.02 (14,92 s): in tempo, anche se visto dopo i 15
    r.at(96.7).sm("S", 1530)
    r.at(100.0).sm("I", 0)
    r.at(200.0).sm(" ", 0, stamp=200.4)               # istante del pacchetto più avanti dell'orologio
    r.at(200.1).tick()                                # non si mostra un tempo negativo
    r.at(200.6).tick()
    r.at(201.0).sm("S", 580)
    out.append(r)
    r = Run("stackmat mentre si usa la barra", space())
    r.at(1.0).sm("I", 0)
    r.at(1.1).sm(" ", 107)
    r.at(1.2).sm("S", 200)
    r.gone()
    r.at(2.0).press()
    r.at(2.4).tick()
    r.at(2.5).release()
    r.at(2.6).sm(" ", 50)
    r.at(3.0).press()
    r.at(3.1).release()
    r.configure(*stackmat())                          # si passa allo Stackmat a timer fermo
    r.at(4.0).sm("I", 0)
    r.run(4.5, 500)
    r.at(5.1).sm("S", 540)
    out.append(r)
    return out


def fuzz(seed, method):
    """Passi a caso: tutte le combinazioni di stato e di evento, anche quelle che non capitano."""
    rng = random.Random(seed)
    inspection = rng.random() < 0.6
    config = (method, rng.choice((0.0, 0.3, 0.55)), rng.choice(("any", "space")),
              rng.choice(("realtime", "0.1", "seconds", "solve", "none")), rng.random() < 0.5, inspection, rng.choice((".", ",")))
    r = Run(f"a caso {method} {seed}", config)
    sm_time, zero_at = 0, 0.0
    for _ in range(120):
        r.wait(rng.choice((0.01, 0.05, 0.11, 0.31, 0.7, 2.5, 6.0)))
        op = rng.random()
        if op < 0.2:
            r.press(rng.choice((SPACE, SPACE, OTHER)))
        elif op < 0.4:
            r.release(rng.choice((SPACE, SPACE, OTHER, ESC)))
        elif op < 0.6:
            r.tick()
        elif op < 0.64:
            r.cancel()
        elif op < 0.67:
            r.release_keys()
        elif op < 0.69:
            r.idle_text(rng.choice(("0.00", "1:02.345", "DNF")))
        elif op < 0.71:
            r.gone()
        elif op < 0.73:
            r.off()
        elif op < 0.75:
            new = list(config)
            new[0] = rng.choice(("space", "manual", "stackmat", method, method))
            new[5] = rng.random() < 0.5
            r.configure(*new)
        else:
            kind = rng.random()
            if kind < 0.45:                           # in corsa, coerente con l'orologio (più o meno)
                if sm_time == 0 or rng.random() < 0.1:
                    zero_at = r.now - rng.choice((0.0, 0.02, 0.107))
                sm_time = max(0, int((r.now - zero_at) * 1000) + rng.choice((0, 0, 0, -30, 40, 400, -400)))
                r.sm(" ", sm_time, stamp=r.now - rng.choice((0.0, 0.0, 0.01, 0.2)))
            elif kind < 0.6:                          # fermo con il tempo
                sm_time = max(0, sm_time + rng.choice((0, 0, 5, 60, -40, -200, 3000)))
                r.sm(rng.choice("SSI"), sm_time)
            elif kind < 0.8:                          # azzerato
                sm_time = 0
                r.sm("I", 0)
            else:                                     # mani
                r.sm(rng.choice("LRCA"), rng.choice((0, 0, 0, sm_time)))
    return r


# lo scenario in corso: l'orologio finto legge il suo istante (ogni scenario si costruisce e si
# esegue per intero prima del successivo)
CURRENT = []
_original_init = Run.__init__


def _tracked_init(self, name, config):
    CURRENT[:] = [self]
    _original_init(self, name, config)


Run.__init__ = _tracked_init


def export():
    QCoreApplication.instance() or QCoreApplication([])
    with patch("cstimerpro.ui.timer_controller.time.perf_counter", side_effect=lambda: CURRENT[0].now):
        runs = keyboard_scenarios() + stackmat_scenarios()
        for method in ("space", "manual", "stackmat"):
            runs += [fuzz(8000 + seed, method) for seed in range(25)]
    scenarios = [r.data() for r in runs]
    steps = sum(len(s["steps"]) for s in scenarios)
    events = sum(len(st["events"]) for s in scenarios for st in s["steps"])
    print(f"timer: {len(scenarios)} scenari, {steps} passi, {events} eventi")
    write("timer.json", {"constants": {"inspection": tc.INSPECTION_S, "inspection_dnf": tc.INSPECTION_DNF_S, "grace": tc.STACKMAT_GRACE_S,
                                       "start_ms": tc.SM_START_MS, "slack_ms": tc.SM_SLACK_MS, "back_ms": tc.SM_BACK_MS,
                                       "timing": sorted(tc.TIMING_STATES)},
                         "scenarios": scenarios})
