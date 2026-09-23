"""Attività e traguardi: logica indipendente dall'interfaccia."""

from __future__ import annotations

import math
import time
import uuid
from datetime import date, datetime, timedelta

import numpy as np

from .analysis import streaks

STREAK_LEVELS = ((1, "#ffd54f"), (3, "#ff963b"), (7, "#ff4b55"),
                 (14, "#b56aff"), (27, "#478cff"), (50, "#58e4ef"))
STREAK_OFF = "#858991"


def streak_color(length: int, active: bool) -> str:
    """Colore della fiamma: grigio finché oggi non c'è una solve, poi secondo la lunghezza."""
    if not active:
        return STREAK_OFF
    return next(c for n, c in reversed(STREAK_LEVELS) if length >= n)


def streak_state(days, today=None):
    today = today or date.today()
    ordinal = today.toordinal()
    length = streaks(set(days), ordinal)["current"]
    active = ordinal in days
    return length, active, streak_color(length, active)


REF_DAYS = {"week": 7, "month": 30, "year": 365}


def improvement_summary(days, values, today, ref="month"):
    """Media di oggi contro la media di riferimento, per il riquadro "Rispetto al solito".

    `days`: giorno (ordinale) di ogni solve dell'evento; `values`: tempi in ms (DNF = inf,
    esclusi dalle medie). `ref`: 'prev_day' (l'ultimo giorno con solve prima di oggi),
    'week' / 'month' / 'year' (i 7 / 30 / 365 giorni prima di oggi) o 'all' (tutto prima
    di oggi). `delta` è positivo quando oggi si va più veloci (in %).
    """
    days = np.asarray(days, dtype=np.int64)
    values = np.asarray(values, dtype=np.float64)
    ok = np.isfinite(values)
    days, values = days[ok], values[ok]
    today_vals = values[days == today]
    before = days < today
    base_day = None
    if ref == "prev_day":
        if before.any():
            base_day = int(days[before].max())
        base = values[days == base_day] if base_day is not None else values[:0]
    elif ref in REF_DAYS:
        base = values[before & (days >= today - REF_DAYS[ref])]
    else:
        base = values[before]
    out = dict(today_mean=math.nan, base_mean=math.nan, delta=math.nan,
               today_count=int(today_vals.size), base_count=int(base.size), base_day=base_day)
    if today_vals.size:
        out["today_mean"] = float(today_vals.mean())
    if base.size:
        out["base_mean"] = float(base.mean())
    if today_vals.size and base.size and out["base_mean"] > 0:
        out["delta"] = (1 - out["today_mean"] / out["base_mean"]) * 100
    return out


def new_goal(text, duration, now=None, event=None, session=None):
    """Obiettivo con scadenza. `event`: evento a cui appartiene (None = tutti gli eventi);
    `session`: id della sessione se vale solo lì (None = tutto l'evento)."""
    text = text.strip()
    if not text or not math.isfinite(duration) or duration <= 0:
        raise ValueError("Scrivi un obiettivo e scegli una durata positiva.")
    now = time.time() if now is None else now
    return dict(id=uuid.uuid4().hex, text=text, created=now, deadline=now + duration, done=False,
                event=event, session=session if event else None)


def goal_applies(goal, event, session_id):
    """L'obiettivo vale per questo evento e questa sessione? Quelli creati prima degli
    obiettivi per evento non hanno `event`: valgono per tutti."""
    if goal.get("event") not in (None, event):
        return False
    return goal.get("session") in (None, session_id)


def countdown(goal, now=None):
    if goal.get("done"):
        return "Completato"
    seconds = max(0, math.ceil(goal["deadline"] - (time.time() if now is None else now)))
    if not seconds:
        return "Scaduto"
    days, rest = divmod(seconds, 86400)
    hours, rest = divmod(rest, 3600)
    mins, secs = divmod(rest, 60)
    return (f"{days} g " if days else "") + f"{hours:02d}:{mins:02d}:{secs:02d}"


def record_hits(sessions, current, metrics, periods, ever_label=""):
    """Confronta l'ultima solve con record precedenti dello stesso evento.

    Le medie appartengono alla sessione; il periodo è quello della solve finale
    ('day', 'week', 'month') oppure 'ever', tutto lo storico passato in `sessions`:
    è il PB, e il messaggio lo dice senza elencare anche i periodi ("Nuovo PB ao5!",
    più `ever_label`, es. " della sessione"). La prima osservazione e i pareggi non
    producono notifiche. Restituisce [(tipo, messaggio)].

    Le statistiche delle altre sessioni restano in cache (`ensure_stats`): dalla
    seconda solve in poi il confronto non ricalcola più nessuna media.
    """
    if not current.solves:
        return []
    millis = current.stats.millis
    stamp = current.solves[-1].date
    now = datetime.fromtimestamp(stamp)
    midnight = now.replace(hour=0, minute=0, second=0, microsecond=0)
    starts = {"day": midnight.timestamp(), "week": (midnight - timedelta(days=now.weekday())).timestamp(),
              "month": midnight.replace(day=1).timestamp(), "ever": -math.inf}
    labels = {"day": "del giorno", "week": "della settimana", "month": "del mese", "ever": "di sempre"}
    result = []
    candidates = []
    for session in sessions:
        if session.event != current.event:
            continue
        st = session.ensure_stats(millis)
        limit = st.count() - (session is current)
        candidates.append((st.dates[:limit], {k: st.series(k)[:limit] for k in metrics}))
    for kind in metrics:
        value = current.stats.series(kind)[-1]
        if not math.isfinite(value):
            continue
        hits = []
        for period in periods:
            if period not in starts:
                continue
            start = starts[period]
            best = math.inf
            for dates, series in candidates:
                values = series[kind][(dates >= start) & (dates <= stamp)]
                values = values[np.isfinite(values)]
                if values.size:
                    best = min(best, float(values.min()))
            if math.isfinite(best) and value < best:
                hits.append(labels[period])
        if hits:
            label = "singolo" if kind == "single" else kind
            if labels["ever"] in hits:
                result.append((kind, f"Nuovo PB {label}{ever_label}!"))
            else:
                result.append((kind, f"Miglior {label} " + ", ".join(hits) + "!"))
    return result


def record_messages(sessions, current, metrics, periods, ever_label=""):
    """Solo i testi di `record_hits`."""
    return [m for _, m in record_hits(sessions, current, metrics, periods, ever_label)]
