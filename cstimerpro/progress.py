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
# PBn si segnala solo con almeno RANK_HISTORY valori precedenti per posizione (PB3: 12):
# all'inizio di una sessione ogni tempo finirebbe nei primi posti
RANK_HISTORY = 4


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


# obiettivi misurabili: periodo (di calendario o una durata da adesso)
GOAL_PERIODS = {"day": "oggi", "week": "questa settimana", "month": "questo mese", "duration": "durata"}


def period_deadline(period: str, now: float, duration: float = 0.0) -> float:
    """Fine del periodo: mezzanotte di oggi, fine della settimana (domenica) o del mese,
    oppure `now + duration`."""
    if period == "duration":
        return now + duration
    d = datetime.fromtimestamp(now).replace(hour=0, minute=0, second=0, microsecond=0)
    if period == "day":
        end = d + timedelta(days=1)
    elif period == "week":
        end = d + timedelta(days=7 - d.weekday())
    else:
        end = (d.replace(day=28) + timedelta(days=4)).replace(day=1)
    return end.timestamp()


def goal_sessions(goal, sessions):
    """Sessioni in cui si misura l'obiettivo: quella indicata, o le sessioni normali
    dell'evento (di tutti gli eventi se non ne ha uno)."""
    if goal.get("session"):
        return [s for s in sessions if s.id == goal["session"]]
    return [s for s in sessions if s.is_normal and goal.get("event") in (None, s.event)]


def best_since(sessions, kind: str, since: float, millis: bool) -> float:
    """Miglior `kind` ("single", "ao12"...) tra le medie fatte tutte dopo `since`."""
    best = math.inf
    for s in sessions:
        st = s.ensure_stats(millis)
        first = int(np.searchsorted(st.dates, since, side="left"))
        n = 1 if kind == "single" else int(kind[2:])
        vals = st.series(kind)[first + n - 1:]
        vals = vals[np.isfinite(vals)]
        if vals.size:
            best = min(best, float(vals.min()))
    return best


def new_measurable_goal(kind, event, session, now, period, duration=0.0, metric="single", target=None,
                        count=1, start=None, fmt=str):
    """Obiettivo misurabile. `kind`: "record" (miglior `metric` sotto `target` ms) o "count"
    (`count` solve sotto `target` ms; senza `target` basta farle). `start`: miglior valore
    all'inizio, da cui parte la barra. `fmt` scrive i tempi nel testo."""
    if kind == "record" and (not event or target is None or target <= 0):
        raise ValueError("Scegli un evento e un tempo da battere.")
    if kind == "count" and (count < 1 or (target is not None and not event)):
        raise ValueError("Scegli quante solve servono (con un tempo, anche l'evento).")
    deadline = period_deadline(period, now, duration)
    if deadline <= now:
        raise ValueError("Scegli una durata positiva.")
    label = "singolo" if metric == "single" else metric
    if kind == "record":
        text = f"{label} sotto {fmt(target)}"
    else:
        text = f"{count} solve" + (f" sotto {fmt(target)}" if target is not None else "")
    if period != "duration":
        text += f" ({GOAL_PERIODS[period]})"
    return dict(id=uuid.uuid4().hex, text=text, created=now, deadline=deadline, done=False, event=event,
                session=session if event else None, kind=kind, metric=metric, target=target, count=count,
                start=start if start is None or math.isfinite(start) else None, period=period)


def goal_progress(goal, sessions, millis: bool) -> dict | None:
    """Avanzamento di un obiettivo misurabile (None per quelli testuali): valore raggiunto,
    frazione da 0 a 1 per la barra, e se il traguardo è raggiunto. Contano solo le solve
    fatte dopo la creazione."""
    kind = goal.get("kind", "text")
    if kind == "text":
        return None
    scope = goal_sessions(goal, sessions)
    since, target = goal["created"], goal.get("target")
    if kind == "record":
        best = best_since(scope, goal["metric"], since, millis)
        reached = best < target
        start = goal.get("start")
        if reached:
            frac = 1.0
        elif start is not None and start > target and math.isfinite(best):
            frac = min(1.0, max(0.0, (start - best) / (start - target)))
        else:
            frac = 0.0
        return {"value": best, "fraction": frac, "reached": reached}
    done = 0
    for s in scope:
        st = s.ensure_stats(millis)
        vals = st.vals[int(np.searchsorted(st.dates, since, side="left")):]
        done += int(vals.size if target is None else (vals < target).sum())
    return {"value": done, "fraction": min(1.0, done / goal["count"]), "reached": done >= goal["count"]}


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


def record_hits(sessions, current, metrics, periods, ever_label="", rank_max=1):
    """Confronta l'ultima solve con record precedenti dello stesso evento.

    Le medie appartengono alla sessione; il periodo è quello della solve finale
    ('day', 'week', 'month') oppure 'ever', tutto lo storico passato in `sessions`:
    è il PB, e il messaggio lo dice senza elencare anche i periodi ("Nuovo PB ao5!",
    più `ever_label`, es. " della sessione"). Con `rank_max` > 1 e 'ever' tra i periodi
    si segnala anche la posizione nella classifica di sempre fino a PB`rank_max`
    ("PB3 singolo!", pareggi alla stessa posizione), se i valori precedenti sono almeno
    RANK_HISTORY per posizione. La prima osservazione e i pareggi con il PB non producono
    notifiche. Restituisce [(tipo, messaggio)].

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
        label = "singolo" if kind == "single" else kind
        rank = _rank_before(candidates, kind, value) if rank_max > 1 and "ever" in periods else 0
        if labels["ever"] in hits:
            result.append((kind, f"Nuovo PB {label}{ever_label}!"))
        elif 2 <= rank <= rank_max:
            result.append((kind, f"PB{rank} {label}{ever_label}!"))
        elif hits:
            result.append((kind, f"Miglior {label} " + ", ".join(hits) + "!"))
    return result


def _rank_before(candidates, kind, value) -> int:
    """Posizione di `value` tra i valori precedenti (1 + quelli migliori); 0 se i valori
    precedenti sono meno di RANK_HISTORY per posizione."""
    better, seen = 0, 0
    for _dates, series in candidates:
        v = series[kind]
        v = v[np.isfinite(v)]
        seen += v.size
        better += int((v < value).sum())
    rank = better + 1
    return rank if seen >= RANK_HISTORY * rank else 0
