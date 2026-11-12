"""Ricerca nella lista dei tempi (senza Qt).

Una sola riga di testo, con condizioni che si sommano:
- parole (o "frasi tra virgolette"): il commento le contiene (maiuscole e accenti non contano);
- tempi (i DNF no): "<12", ">15", "<=9.5", "10-12" (da 10.00 a 12.00 escluso), "12" (tutti i
  12.xx), "12.3" (12.30-12.39), "1:05" (1:05.xx);
- date: "21/09", "21/09/2026", "21/09-23/09", "oggi", "ieri";
- penalità: "dnf", "+2".
"""

from __future__ import annotations

import math
import re
import unicodedata
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta

import numpy as np

from .timefmt import PEN_DNF, PEN_PLUS2, parse_time_text
from .stats import best_values, ranks_of

_TIME = r"\d+(?::\d+)?(?:[.,]\d+)?"
_DATE = r"\d{1,2}/\d{1,2}(?:/\d{2,4})?"
_RANGE_TIME = re.compile(rf"^({_TIME})\s*[-–]\s*({_TIME})$")
_CMP_TIME = re.compile(rf"^(<=|>=|<|>)\s*({_TIME})$")
_ONE_TIME = re.compile(rf"^{_TIME}$")
_ONE_DATE = re.compile(rf"^{_DATE}$")
_RANGE_DATE = re.compile(rf"^({_DATE})\s*[-–]\s*({_DATE})$")
_TOKENS = re.compile(r'(?:[^\s"]+|"[^"]*")+')
_RANK = re.compile(r'^(?:(single|ao\d+|mo\d+):)?pb([1-9]\d*)?$')


def normalize(text: str) -> str:
    """Minuscole senza accenti."""
    return "".join(ch for ch in unicodedata.normalize("NFD", text.lower()) if unicodedata.category(ch) != "Mn")


@dataclass
class Query:
    words: list[str] = field(default_factory=list)
    time_ranges: list[tuple[float, float]] = field(default_factory=list)    # ms, [da, a)
    date_ranges: list[tuple[float, float]] = field(default_factory=list)    # timestamp, [da, a)
    dnf: bool = False
    plus2: bool = False
    clean: bool = False
    annotated: bool = False
    fields: list[tuple[str, str]] = field(default_factory=list)
    ranks: list[tuple[str, int]] = field(default_factory=list)

    @property
    def empty(self) -> bool:
        return not (self.words or self.time_ranges or self.date_ranges or self.dnf or self.plus2
                    or self.clean or self.annotated or self.fields or self.ranks)


# prima del 2 gennaio 1970 Windows non sa convertire le date locali (OSError): le date
# più vecchie non valgono come date, e "last:" parte da qui
FIRST_DAY = date(1970, 1, 2)


def _parse_date(text: str, today: date) -> date | None:
    """Data scritta ("21/09", "21/09/26", "21/09/2026"); None se non esiste o è fuori scala."""
    parts = [int(p) for p in text.split("/")]
    day, month = parts[0], parts[1]
    year = parts[2] if len(parts) > 2 else today.year
    if year < 100:
        year += 2000
    try:
        d = date(year, month, day)
        if len(parts) == 2 and d > today:
            d = d.replace(year=d.year - 1)      # "21/12" a gennaio: il dicembre scorso (29/02: ValueError)
    except ValueError:
        return None
    return d if d >= FIRST_DAY else None


def _day_range(a: date, b: date) -> tuple[float, float] | None:
    """Da mezzanotte di `a` alla fine di `b` (ora locale); None se non si può convertire."""
    a = max(a, FIRST_DAY)
    try:
        start = datetime(a.year, a.month, a.day)
        end = datetime(b.year, b.month, b.day) + timedelta(days=1)
        return start.timestamp(), end.timestamp()
    except (ValueError, OSError, OverflowError):
        return None


def _time_value(text: str) -> tuple[float, float] | None:
    """Tempo scritto -> (valore in ms, ampiezza della cifra meno significativa)."""
    ms = parse_time_text(text if re.search(r"[.,:]", text) else text + ".", "cs")
    if ms is None:
        return None
    frac = re.search(r"[.,](\d+)$", text)
    width = 10 ** (3 - len(frac.group(1))) if frac else 1000
    return float(ms), float(width)


def parse_query(text: str, today: date | None = None) -> Query:
    today = today or date.today()
    q = Query()
    for m in _TOKENS.finditer(text):
        tok = m.group()
        if tok.startswith('"'):
            if tok.strip('"').strip():
                q.words.append(normalize(tok.strip('"').strip()))
            continue
        low = normalize(tok)
        if (rank := _RANK.fullmatch(low)):
            kind, pos = rank.groups()
            kind = kind or "single"
            if kind == "single" or 3 <= int(kind[2:]) <= 100000:
                q.ranks.append((kind, int(pos or 1)))
        elif low == "*":
            q.annotated = True
        elif low == "clean":
            q.clean = True
        elif (f := re.fullmatch(r'(comment|recon|case|scramble):(.+)', tok, re.I)):
            q.fields.append((f[1].lower(), normalize(f[2].strip('"'))))
        elif (last := re.fullmatch(r'last:([1-9]\d*)d', low)):
            days = min(int(last[1]), today.toordinal() - FIRST_DAY.toordinal() + 1)
            span = _day_range(today - timedelta(days=max(days, 1) - 1), today)
            if span:
                q.date_ranges.append(span)
            else:
                q.words.append(low)
        elif low == "dnf":
            q.dnf = True
        elif low == "+2":
            q.plus2 = True
        elif low in ("oggi", "ieri", "today", "yesterday"):
            d = today - timedelta(days=0 if low in ("oggi", "today") else 1)
            if (span := _day_range(d, d)):
                q.date_ranges.append(span)
        elif (r := _RANGE_TIME.match(tok)) and (a := _time_value(r.group(1))) and (b := _time_value(r.group(2))):
            q.time_ranges.append((min(a[0], b[0]), max(a[0], b[0])))
        elif (c := _CMP_TIME.match(tok)) and (v := _time_value(c.group(2))):
            op, ms = c.group(1), v[0]
            q.time_ranges.append((-math.inf, ms + (1 if op == "<=" else 0)) if op[0] == "<"
                                 else (ms + (0 if op == ">=" else 1), math.inf))
        elif _ONE_TIME.match(tok) and (v := _time_value(tok)):
            q.time_ranges.append((v[0], v[0] + v[1]))
        elif ((r := _RANGE_DATE.match(tok)) and (a := _parse_date(r.group(1), today))
              and (b := _parse_date(r.group(2), today)) and (span := _day_range(min(a, b), max(a, b)))):
            q.date_ranges.append(span)
        elif _ONE_DATE.match(tok) and (d := _parse_date(tok, today)) and (span := _day_range(d, d)):
            q.date_ranges.append(span)
        else:
            q.words.append(low)
    return q


def matching(session, query: Query, millis: bool, rank_sessions=None) -> np.ndarray:
    """Indici delle solve della sessione che rispettano tutte le condizioni."""
    st = session.ensure_stats(millis)
    ok = np.ones(st.count(), dtype=bool)
    if query.time_ranges:
        ok &= np.isfinite(st.vals)
    for lo, hi in query.time_ranges:
        ok &= (st.vals >= lo) & (st.vals < hi)
    for lo, hi in query.date_ranges:
        ok &= (st.dates >= lo) & (st.dates < hi)
    if query.dnf:
        ok &= st.pens == PEN_DNF
    if query.plus2:
        ok &= st.pens == PEN_PLUS2
    if query.clean:
        ok &= st.pens == 0
    for kind, rank in query.ranks:
        pools = rank_sessions if rank_sessions is not None else [session]
        top = best_values([(x.series(kind), x.dates) for x in (s.ensure_stats(millis) for s in pools)], rank)
        ok &= ranks_of(st.series(kind), st.dates, top) == rank
    if query.words or query.fields or query.annotated:
        idx = np.flatnonzero(ok)
        def matches(solve):
            if query.annotated and not (solve.comment.strip() or solve.recon.strip()):
                return False
            for name, value in query.fields:
                content = str(getattr(solve, name, ""))
                if value == "*":
                    if not content.strip():
                        return False
                elif value not in normalize(content):
                    return False
            return all(w in normalize(solve.comment) for w in query.words)
        keep = [i for i in idx.tolist()
                if matches(session.solves[i])]
        ok[:] = False
        ok[keep] = True
    return np.flatnonzero(ok)
