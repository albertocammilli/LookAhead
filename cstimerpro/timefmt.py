"""Formattazione e parsing dei tempi.

Convenzioni (reg. WCA 9f1): i singoli tempi sono troncati al centesimo, le
medie arrotondate al centesimo. Con l'opzione "millesimi" si usa il ms.
Tutti i tempi sono interi in millisecondi. DNF = None nei valori di calcolo.
"""

from __future__ import annotations

import math
import re

PEN_OK = 0
PEN_PLUS2 = 2000
PEN_DNF = -1


def _split(ms: int, digits: int) -> tuple[str, str]:
    """ms -> 'h:mm:ss.cc' con `digits` cifre decimali (già arrotondato/troncato)."""
    unit = 1000 // (10 ** digits)
    total_units = ms // unit
    frac = total_units % (10 ** digits)
    secs = total_units // (10 ** digits)
    h, rem = divmod(secs, 3600)
    m, s = divmod(rem, 60)
    frac_s = f"{frac:0{digits}d}" if digits else ""
    if h:
        base = f"{h}:{m:02d}:{s:02d}"
    elif m:
        base = f"{m}:{s:02d}"
    else:
        base = f"{s}"
    return base, frac_s


def format_ms(ms: int | None, millis: bool = False, sep: str = ".", round_half: bool = False) -> str:
    """Formatta un tempo. Singoli: troncati; medie (round_half=True): arrotondate."""
    if ms is None:
        return "DNF"
    digits = 3 if millis else 2
    unit = 1000 // (10 ** digits)
    if round_half:
        ms = ((ms + unit // 2) // unit) * unit
    base, frac = _split(int(ms), digits)
    return f"{base}{sep}{frac}"


def truncate(ms: int, millis: bool) -> int:
    """Tronca al centesimo (o lascia i ms)."""
    return ms if millis else (ms // 10) * 10


def round_avg(ms: float, millis: bool) -> int:
    unit = 1 if millis else 10
    return int((ms + unit / 2) // unit) * unit


def format_solve(raw: int, penalty: int, millis: bool = False, sep: str = ".") -> str:
    """Tempo finale con penalità: '12.34', '14.34+', 'DNF'."""
    if penalty == PEN_DNF:
        return "DNF"
    s = format_ms(truncate(raw, millis) + (PEN_PLUS2 if penalty == PEN_PLUS2 else 0), millis, sep)
    return s + "+" if penalty == PEN_PLUS2 else s


def format_value(v: float | None, millis: bool, sep: str) -> str:
    """Valore di una statistica (float ms): "-" se manca (nan), "DNF" se infinito."""
    if v is None or (isinstance(v, float) and math.isnan(v)):
        return "-"
    if math.isinf(v):
        return "DNF"
    return format_ms(int(v), millis, sep)


def format_span(ms: float | None, seconds: bool = True) -> str:
    """Durata leggibile: "2 h 05 min", "12 min 30 s" (o "12 min" senza secondi), "45 s"."""
    if ms is None or not math.isfinite(ms):
        return "-"
    s = int(ms // 1000)
    h, rem = divmod(s, 3600)
    m, sec = divmod(rem, 60)
    if h:
        return f"{h} h {m:02d} min"
    if m:
        return f"{m} min {sec:02d} s" if seconds else f"{m} min"
    return f"{sec} s"


# cifre decimali delle percentuali in tutta l'app: 0 ("83%") o 2 ("83,33%"), dall'impostazione
# "pct_decimals" (la applica la finestra principale con `set_pct_decimals`)
_pct_digits = 0


def set_pct_decimals(two: bool):
    global _pct_digits
    _pct_digits = 2 if two else 0


def format_pct(v: float | None, sign: bool = False, symbol: bool = True) -> str:
    """Percentuale all'italiana, in valore assoluto ("12%" o "12,50%"); con `sign` anche il
    segno ("+3%" / "−3%"); senza `symbol` solo il numero. "-" se manca."""
    if v is None or not math.isfinite(v):
        return "-"
    s = f"{abs(v):.{_pct_digits}f}".replace(".", ",")
    if sign and round(v, _pct_digits):
        s = ("+" if v > 0 else "−") + s
    return s + "%" if symbol else s


_DNF_RE = re.compile(r"^dnf\s*(?:\((.*)\))?$|^(.*?)\s*dnf$", re.IGNORECASE)


def parse_time_text(text: str, int_unit: str = "cs") -> int | None:
    """Converte il testo in millisecondi (senza penalità).

    Senza separatore le ultime due cifre sono i centesimi (int_unit='cs'):
    1234 -> 12.34, 5 -> 0.05, 12345 -> 1:23.45, 1234567 -> 1:23:45.67.
    Con separatore ('.' o ','; ':' per minuti/ore): 12.3 -> 12.30,
    1:23,45 -> 83.45.
    """
    t = text.strip().replace(" ", "")
    if not t:
        return None
    t = t.replace(",", ".")
    if re.fullmatch(r"\d+", t):
        if int_unit == "s":
            return int(t) * 1000
        if int_unit == "ms":
            return int(t)
        digits = t
        cs = int(digits[-2:])
        rest = digits[:-2]
        s = int(rest[-2:]) if rest else 0
        rest = rest[:-2]
        m = int(rest[-2:]) if rest else 0
        rest = rest[:-2]
        h = int(rest) if rest else 0
        return ((h * 3600 + m * 60 + s) * 1000) + cs * 10
    m = re.fullmatch(r"(?:(\d+):)?(?:(\d+):)?(\d*)(?:\.(\d*))?", t)
    if not m or (not m.group(3) and not m.group(4)):
        return None
    a, b, secs, frac = m.groups()
    if a is not None and b is not None:
        h, mi = int(a), int(b)
    elif a is not None:
        h, mi = 0, int(a)
    else:
        h, mi = 0, 0
    s = int(secs) if secs else 0
    frac = (frac or "")[:3].ljust(3, "0")
    return (h * 3600 + mi * 60 + s) * 1000 + int(frac)


def parse_manual(text: str, int_unit: str = "cs") -> tuple[int, int] | None:
    """Inserimento manuale: restituisce (tempo grezzo ms, penalità) o None.

    Con il '+' finale il tempo scritto è quello finale, che comprende già i
    2 secondi: '1648+' -> (14480, +2), cioè 16.48+ con tempo del timer 14.48.
    Un tempo con '+' non superiore a 2 secondi non è valido.
    'DNF', 'DNF(12.34)', '1234dnf' -> DNF.
    """
    t = text.strip()
    if not t:
        return None
    m = _DNF_RE.match(t)
    if m:
        inner = m.group(1) if m.group(1) is not None else m.group(2)
        raw = parse_time_text(inner, int_unit) if inner else 0
        if raw is None:
            return None
        return raw, PEN_DNF
    pen = PEN_OK
    if t.endswith("+"):
        pen = PEN_PLUS2
        t = t[:-1]
    raw = parse_time_text(t, int_unit)
    if raw is not None and pen == PEN_PLUS2:
        raw -= PEN_PLUS2          # il tempo scritto comprende già la penalità
    if raw is None or raw <= 0:
        return None
    return raw, pen


def parse_manual_phases(text: str, phases: int, int_unit: str = "cs") -> tuple[int, int, list[int] | None] | None:
    """Inserimento manuale in una sessione a fasi: la durata di ogni fase, separate da
    spazi ("1.82 5.20 2.10 3.05"); il tempo è la loro somma. Un "+" finale aggiunge il +2
    (qui i tempi scritti sono quelli del timer). "DNF" da solo vale anche senza fasi.
    Restituisce (tempo grezzo, penalità, fasi) o None."""
    t = text.strip()
    if _DNF_RE.match(t):
        res = parse_manual(t, int_unit)
        return (res[0], res[1], None) if res else None
    pen = PEN_OK
    if t.endswith("+"):
        pen, t = PEN_PLUS2, t[:-1]
    parts = t.split()
    if len(parts) != phases:
        return None
    splits = [parse_time_text(p, int_unit) for p in parts]
    if any(s is None or s <= 0 for s in splits):
        return None
    return sum(splits), pen, splits
