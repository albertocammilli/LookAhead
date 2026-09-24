"""Modalità gara e sfide (senza Qt): formato WCA, cutoff, tempo limite, migliore e
peggiore media possibile, codici delle sfide e storico.

Formato (reg. 9b): media di 5 per tutti gli eventi, migliore di 3 per il 3BLD. Media: si
tolgono il migliore e il peggiore (un DNF è il peggiore; con due DNF la media è DNF) e si
arrotonda al centesimo; singoli troncati al centesimo; oltre i 10 minuti singoli e medie
arrotondati al secondo (reg. 9f1, 9f2).
Turno combinato (reg. 9g): senza un risultato sotto il cutoff nei primi 2 tentativi (1 per
il migliore di 3) il turno finisce lì. Oltre il tempo limite il tentativo è DNF (reg. A1a4).
"""

from __future__ import annotations

import base64
import json
import math
import os
import time
import uuid
import zlib
from dataclasses import asdict, dataclass

from .events import EVENTS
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
        head = f"{event_name} media {format_result(res['average'], sep)}"
    else:
        head = f"{event_name} migliore {format_result(res['best'], sep)}"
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
    """Gare giocate, ultimi cutoff e tempi limite per evento e risultati delle sfide ricevuti
    (competitions.json)."""

    def __init__(self, path: str | None = None):
        self.path = path or os.path.join(data_dir(), "competitions.json")
        self.rounds: list[Round] = []
        self.limits: dict[str, list[int]] = {}
        self.received: dict[str, list[dict]] = {}       # id sfida -> risultati degli altri
        self.challenges: dict[str, dict] = {}          # id sfida -> sfida (scramble)
        if os.path.exists(self.path):
            try:
                with open(self.path, encoding="utf-8") as f:
                    data = json.load(f)
                self.rounds = [Round.from_json(r) for r in data.get("rounds", [])]
                self.limits = {k: list(v) for k, v in data.get("limits", {}).items()}
                self.received = data.get("received", {})
                self.challenges = data.get("challenges", {})
            except (OSError, ValueError, KeyError, TypeError):
                # file rovinato: si riparte, lasciandolo da parte
                try:
                    os.replace(self.path, self.path + ".rovinato")
                except OSError:
                    pass

    def save(self):
        atomic_write_json(self.path, {"rounds": [r.to_json() for r in self.rounds], "limits": self.limits,
                                      "received": self.received, "challenges": self.challenges})

    def limits_for(self, event: str) -> tuple[int, int]:
        cutoff, limit = self.limits.get(event, TYPICAL_LIMITS.get(event, (0, 600_000)))
        return int(cutoff), int(limit)

    def add_round(self, rnd: Round):
        self.rounds.append(rnd)
        self.limits[rnd.event] = [rnd.cutoff, rnd.limit]

    def add_received(self, result: dict) -> bool:
        """Aggiunge il risultato di un altro; False se c'era già."""
        items = self.received.setdefault(result["id"], [])
        key = (result.get("n"), result.get("t"))
        if any((r.get("n"), r.get("t")) == key for r in items):
            return False
        items.append(result)
        return True


def new_round_id() -> str:
    return uuid.uuid4().hex[:12]


# ============================================================================ codici delle sfide
CHALLENGE_PREFIX = "SFIDA-"
RESULT_PREFIX = "RISULTATO-"
_SEP = 255                          # separatore tra gli scramble nel codice


def _vocabulary(event: str) -> list[str]:
    """Mosse possibili negli scramble dell'evento: una mossa = un byte nel codice. L'ordine
    non va mai cambiato (i codici già condivisi non si leggerebbero più)."""
    if event in ("333", "333oh", "333bf", "222", "444"):
        return [f + w + s for w in ("", "w") for f in "URFDLB" for s in ("", "2", "'")]
    if event == "pyram":
        return [f + s for f in "ULRBulrb" for s in ("", "'")]
    if event == "skewb":
        return [f + s for f in "RULB" for s in ("", "'")]
    if event == "minx":
        return ["R++", "R--", "D++", "D--", "U", "U'", "\n"]
    if event == "clock":
        from .puzzles.clock import TURNS
        out = [f"{t}{a}+" for t in TURNS for a in range(7)] + [f"{t}{a}-" for t in TURNS for a in range(1, 6)]
        return out + ["y2", "UR", "DR", "DL", "UL"]
    if event == "sq1":
        return ["/"] + [f"({a},{b})" for a in range(-5, 7) for b in range(-5, 7) if a or b]
    return []


def _tokens(scramble: str) -> list[str]:
    out = []
    for line in scramble.split("\n"):
        if out:
            out.append("\n")
        out.extend(line.replace("/", " / ").split())
    return out


def _pack(event: str, scrambles: list[str]) -> bytes | None:
    vocab = {t: i for i, t in enumerate(_vocabulary(event))}
    out = bytearray()
    for s in scrambles:
        for tok in _tokens(s):
            if tok not in vocab:
                return None
            out.append(vocab[tok])
        out.append(_SEP)
    return bytes(out)


def _unpack(event: str, data: bytes) -> list[str]:
    vocab = _vocabulary(event)
    scrambles, cur = [], []
    for b in data:
        if b == _SEP:
            scrambles.append(" ".join(cur).replace(" \n ", "\n"))
            cur = []
        else:
            cur.append(vocab[b])
    return scrambles


def _encode(prefix: str, payload: bytes) -> str:
    return prefix + base64.urlsafe_b64encode(zlib.compress(payload, 9)).decode().rstrip("=")


def _decode(prefix: str, code: str) -> bytes:
    """Contenuto di un codice; ValueError se non è un codice valido."""
    text = "".join(code.split())
    if not text.upper().startswith(prefix):
        raise ValueError("codice non valido")
    body = text[len(prefix):]
    try:
        return zlib.decompress(base64.urlsafe_b64decode(body + "=" * (-len(body) % 4)))
    except zlib.error as e:
        raise ValueError("codice incompleto") from e


def challenge_code(challenge: dict) -> str:
    """Codice di una sfida: {"id", "e" (evento), "n" (chi la crea), "s" (scramble), "x"
    (di riserva)}. Gli scramble sono compressi mossa per mossa (o come testo)."""
    head = {k: challenge[k] for k in ("id", "e", "n")}
    packed = _pack(challenge["e"], challenge["s"] + challenge["x"])
    if packed is None:
        head["t"] = challenge["s"] + challenge["x"]
        packed = b""
    head["k"] = len(challenge["s"])
    return _encode(CHALLENGE_PREFIX, json.dumps(head, separators=(",", ":")).encode() + b"\0" + packed)


def read_challenge(code: str) -> dict:
    """Sfida letta da un codice; ValueError se il codice non è valido."""
    raw = _decode(CHALLENGE_PREFIX, code)
    head_bytes, _, packed = raw.partition(b"\0")
    try:
        head = json.loads(head_bytes.decode())
        scrambles = head.pop("t", None) or _unpack(head["e"], packed)
        k = int(head.pop("k"))
    except (KeyError, IndexError, TypeError, UnicodeDecodeError) as e:
        raise ValueError("codice non valido") from e
    if head.get("e") not in EVENTS or len(scrambles) < k:
        raise ValueError("codice non valido")
    return {**head, "s": scrambles[:k], "x": scrambles[k:]}


def new_challenge(event: str, name: str, scrambles: list[str], extras: list[str]) -> dict:
    return {"id": uuid.uuid4().hex[:10], "e": event, "n": name, "s": scrambles, "x": extras}


def result_code(challenge_id: str, event: str, name: str, attempts: list[Attempt]) -> str:
    data = {"id": challenge_id, "e": event, "n": name, "t": round(time.time()),
            "a": [[a.raw, a.penalty, 1 if a.over_limit else 0] for a in attempts]}
    return _encode(RESULT_PREFIX, json.dumps(data, separators=(",", ":")).encode())


def read_result(code: str) -> dict:
    """Risultato di un altro concorrente; ValueError se il codice non è valido."""
    try:
        data = json.loads(_decode(RESULT_PREFIX, code).decode())
        valid = isinstance(data.get("a"), list) and "id" in data and all(len(a) == 3 for a in data["a"])
    except (UnicodeDecodeError, AttributeError, TypeError) as e:
        raise ValueError("codice non valido") from e
    if not valid:
        raise ValueError("codice non valido")
    return data


def result_attempts(result: dict) -> list[Attempt]:
    return [Attempt(int(raw), int(pen), "", 0.0, over_limit=bool(over)) for raw, pen, over in result["a"]]
