"""Modalità gara (senza Qt): formato WCA, cutoff, tempo limite, migliore e
peggiore media possibile, storico.

Formato (reg. 9b): media di 5 per tutti gli eventi, migliore di 3 per il 3BLD. Media: si
tolgono il migliore e il peggiore (un DNF è il peggiore; con due DNF la media è DNF) e si
arrotonda al centesimo; singoli troncati al centesimo; oltre i 10 minuti singoli e medie
arrotondati al secondo (reg. 9f1, 9f2).
Turno combinato (reg. 9g): senza un risultato sotto il cutoff nei primi 2 tentativi (1 per
il migliore di 3) il turno finisce lì. Oltre il tempo limite il tentativo è DNF (reg. A1a4).
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import json
import math
import os
import uuid
from dataclasses import asdict, dataclass

from .model import atomic_write_json
from .paths import data_dir
from .timefmt import PEN_DNF, PEN_PLUS2, format_ms

ATTEMPTS = {"ao5": 5, "bo3": 3}
CUTOFF_ATTEMPTS = {"ao5": 2, "bo3": 1}
EXTRAS = 2                         # scramble di riserva (E1, E2)
TEN_MINUTES = 600_000

# valori tipici delle gare (ms; 0 = nessun cutoff): proposti la prima volta per ogni evento
TYPICAL_LIMITS = {
    "333": (0, 600_000), "222": (0, 60_000), "444": (150_000, 240_000), "333bf": (0, 600_000),
    "333oh": (60_000, 120_000), "clock": (30_000, 60_000), "minx": (180_000, 300_000),
    "pyram": (30_000, 60_000), "skewb": (30_000, 60_000), "sq1": (60_000, 120_000),
}


@dataclass
class Attempt:
    raw: int                       # tempo del timer (ms)
    penalty: int                   # 0, +2 (2000) o DNF (-1)
    scramble: str
    date: float
    extra: str = ""                # "E1"/"E2" se ha sostituito uno scramble sbagliato
    over_limit: bool = False       # DNF perché oltre il tempo limite

    @property
    def value(self) -> float:
        """Risultato del tentativo come la WCA (ms, inf = DNF)."""
        if self.penalty == PEN_DNF or self.over_limit:
            return math.inf
        v = (self.raw // 10) * 10 + (PEN_PLUS2 if self.penalty == PEN_PLUS2 else 0)
        return float(math.floor(v / 1000 + 0.5) * 1000 if v >= TEN_MINUTES else v)


def wca_average(values: list[float]) -> float:
    """Media di 5 WCA (inf = DNF)."""
    s = sorted(values)
    mid = s[1:-1]
    if math.isinf(mid[-1]):
        return math.inf
    avg = sum(mid) / 3
    unit = 1000 if avg >= TEN_MINUTES else 10
    return float(math.floor(avg / unit + 0.5) * unit)


def wca_mean(values: list[float]) -> float:
    """Media semplice (mo3 del 3BLD): DNF se c'è un DNF."""
    if any(math.isinf(v) for v in values):
        return math.inf
    avg = sum(values) / len(values)
    unit = 1000 if avg >= TEN_MINUTES else 10
    return float(math.floor(avg / unit + 0.5) * unit)


def cutoff_passed(fmt: str, values: list[float], cutoff: int) -> bool | None:
    """True se uno dei primi tentativi è sotto il cutoff, False se non lo è nessuno, None se
    non si sa ancora (o se non c'è cutoff: allora True)."""
    if not cutoff:
        return True
    k = CUTOFF_ATTEMPTS[fmt]
    if any(v < cutoff for v in values[:k]):
        return True
    return False if len(values) >= k else None


def round_finished(fmt: str, values: list[float], cutoff: int) -> bool:
    return len(values) >= ATTEMPTS[fmt] or cutoff_passed(fmt, values, cutoff) is False


def round_result(fmt: str, values: list[float], cutoff: int = 0) -> dict:
    """Migliore e media (None se non calcolabile: turno incompleto o fermato dal cutoff)."""
    best = min(values) if values else math.nan
    complete = len(values) == ATTEMPTS[fmt]
    if fmt == "bo3":
        return {"best": best, "average": wca_mean(values) if complete else None, "made_cutoff": True}
    made = cutoff_passed(fmt, values, cutoff) is not False
    return {"best": best, "average": wca_average(values) if complete and made else None, "made_cutoff": made}


def bpa_wpa(values: list[float]) -> tuple[float, float]:
    """Migliore e peggiore media possibile dopo 4 tentativi della media di 5."""
    s = sorted(values)
    return wca_average(s + [0.0]), wca_average(s + [math.inf])


def needed_for(values: list[float], target: float) -> float | None:
    """Tempo da battere nell'ultimo tentativo per una media sotto `target`: inf se va bene
    qualsiasi risultato, None se è impossibile."""
    bpa, wpa = bpa_wpa(values)
    if not math.isfinite(target) or bpa >= target:
        return None
    if wpa < target:
        return math.inf
    s = sorted(values)
    return 3 * target - s[1] - s[2]


def format_result(v: float | None, sep: str = ".") -> str:
    """Risultato di gara: "12.34", "1:05.21", "10:32", "DNF"."""
    if v is None or (isinstance(v, float) and math.isnan(v)):
        return "-"
    if math.isinf(v):
        return "DNF"
    if v >= TEN_MINUTES:
        return format_ms(int(v), False, sep).rsplit(sep, 1)[0]
    return format_ms(int(v), False, sep)


def result_line(event_name: str, fmt: str, attempts: list[Attempt], cutoff: int, sep: str = ".") -> str:
    """Riga da copiare: "3x3 media 12.34: 12.50 (11.02) 13.01 (14.22) 11.51"."""
    values = [a.value for a in attempts]
    res = round_result(fmt, values, cutoff)
    shown = [format_result(v, sep) for v in values]
    if fmt == "ao5" and len(values) == 5:
        order = sorted(range(5), key=lambda i: (values[i], i))
        for i in (order[0], order[-1]):
            shown[i] = f"({shown[i]})"
    if res["average"] is not None and fmt == "ao5":
        head = tr('{0} media {1}', f'{event_name}', f"{format_result(res['average'], sep)}")
    else:
        head = tr('{0} migliore {1}', f'{event_name}', f"{format_result(res['best'], sep)}")
    return f"{head}: {' '.join(shown)}"


# ============================================================================ storico
@dataclass
class Round:
    """Una gara (o una sfida) giocata."""
    id: str
    date: float
    event: str
    fmt: str
    name: str                      # nome della gara
    round_name: str                # turno
    competitor: str
    cutoff: int
    limit: int
    attempts: list[Attempt]
    group: str = ""
    competitor_id: str = ""
    challenge: str = ""            # id della sfida, se lo è

    def values(self) -> list[float]:
        return [a.value for a in self.attempts]

    def to_json(self) -> dict:
        d = asdict(self)
        d["attempts"] = [asdict(a) for a in self.attempts]
        return d

    @staticmethod
    def from_json(d: dict) -> "Round":
        attempts = [Attempt(**{k: a[k] for k in Attempt.__dataclass_fields__ if k in a}) for a in d["attempts"]]
        fields = {k: d[k] for k in Round.__dataclass_fields__ if k in d and k != "attempts"}
        return Round(attempts=attempts, **fields)


class CompetitionStore:
    """Gare giocate, ultimi cutoff e tempi limite per evento (competitions.json).

    Al caricamento elimina i vecchi turni di sfida e i codici ricevuti.
    """

    def __init__(self, path: str | None = None):
        self.path = path or os.path.join(data_dir(), "competitions.json")
        self.rounds: list[Round] = []
        self.limits: dict[str, list[int]] = {}
        if os.path.exists(self.path):
            try:
                with open(self.path, encoding="utf-8") as f:
                    data = json.load(f)
                self.rounds = [Round.from_json(r) for r in data.get("rounds", []) if not r.get("challenge")]
                self.limits = {k: list(v) for k, v in data.get("limits", {}).items()}
            except (OSError, ValueError, KeyError, TypeError):
                # file rovinato: si riparte, lasciandolo da parte
                try:
                    os.replace(self.path, self.path + ".rovinato")
                except OSError:
                    pass
            else:
                if (any(r.get("challenge") for r in data.get("rounds", []))
                        or "received" in data or "challenges" in data):
                    self.save()

    def save(self):
        atomic_write_json(self.path, {"rounds": [r.to_json() for r in self.rounds if not r.challenge],
                                      "limits": self.limits})

    def limits_for(self, event: str) -> tuple[int, int]:
        cutoff, limit = self.limits.get(event, TYPICAL_LIMITS.get(event, (0, 600_000)))
        return int(cutoff), int(limit)

    def add_round(self, rnd: Round):
        self.rounds.append(rnd)
        self.limits[rnd.event] = [rnd.cutoff, rnd.limit]



def new_round_id() -> str:
    return uuid.uuid4().hex[:12]
