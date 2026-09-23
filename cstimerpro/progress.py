"""Attività e traguardi: logica indipendente dall'interfaccia."""
from datetime import date, datetime, timedelta
import math
import time
import uuid
import numpy as np

from .analysis import streaks
from .stats import solve_value, rolling_stat

STREAK_LEVELS = ((1, '#ffd54f'), (3, '#ff963b'), (7, '#ff4b55'),
                 (14, '#b56aff'), (27, '#478cff'), (50, '#58e4ef'))


def streak_state(days, today=None):
    today = today or date.today()
    ordinal = today.toordinal()
    length = streaks(set(days), ordinal)['current']
    active = ordinal in days
    color = '#858991'
    if active:
        color = next(c for n, c in reversed(STREAK_LEVELS) if length >= n)
    return length, active, color


REF_DAYS = {'week': 7, 'month': 30, 'year': 365}


def improvement_summary(days, values, today, ref='month'):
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
    if ref == 'prev_day':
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
        out['today_mean'] = float(today_vals.mean())
    if base.size:
        out['base_mean'] = float(base.mean())
    if today_vals.size and base.size and out['base_mean'] > 0:
        out['delta'] = (1 - out['today_mean'] / out['base_mean']) * 100
    return out


def new_goal(text, duration, now=None):
    text = text.strip()
    if not text or not math.isfinite(duration) or duration <= 0:
        raise ValueError('Scrivi un obiettivo e scegli una durata positiva.')
    now = time.time() if now is None else now
    return dict(id=uuid.uuid4().hex, text=text, created=now, deadline=now + duration, done=False)


def countdown(goal, now=None):
    if goal.get('done'):
        return 'Completato'
    seconds = max(0, math.ceil(goal['deadline'] - (time.time() if now is None else now)))
    if not seconds:
        return 'Scaduto'
    days, rest = divmod(seconds, 86400)
    hours, rest = divmod(rest, 3600)
    mins, secs = divmod(rest, 60)
    return (f'{days} g ' if days else '') + f'{hours:02d}:{mins:02d}:{secs:02d}'


def record_messages(sessions, current, metrics, periods):
    """Confronta l'ultima solve con record precedenti dello stesso evento.

    Le medie appartengono alla sessione; il periodo è quello della solve finale.
    La prima osservazione e i pareggi non producono notifiche.
    """
    if not current.solves:
        return []
    stamp = current.solves[-1].date
    now = datetime.fromtimestamp(stamp)
    midnight = now.replace(hour=0, minute=0, second=0, microsecond=0)
    starts = {'day': midnight, 'week': midnight - timedelta(days=now.weekday()),
              'month': midnight.replace(day=1)}
    labels = {'day': 'del giorno', 'week': 'della settimana', 'month': 'del mese'}
    result = []
    candidates = []
    for session in sessions:
        if session.event != current.event:
            continue
        limit = len(session.solves) - (session is current)
        dates = np.array([v.date for v in session.solves[:limit]])
        cached = session.stats
        valid = cached.count() == len(session.solves) and cached.millis == current.stats.millis
        vals = None if valid else np.array([solve_value(v.raw, v.penalty, current.stats.millis)
                                           for v in session.solves])
        series = {k: (cached.series(k) if valid else rolling_stat(vals, k, current.stats.millis))[:limit]
                  for k in metrics}
        candidates.append((dates, series))
    for kind in metrics:
        value = current.stats.series(kind)[-1]
        if not math.isfinite(value):
            continue
        hits = []
        for period in periods:
            if period not in starts:
                continue
            start = starts[period].timestamp()
            best = math.inf
            for dates, series in candidates:
                values = series[kind][(dates >= start) & (dates <= stamp)]
                values = values[np.isfinite(values)]
                if values.size:
                    best = min(best, float(values.min()))
            if math.isfinite(best) and value < best:
                hits.append(labels[period])
        if hits:
            label = 'singolo' if kind == 'single' else kind
            result.append(f'Miglior {label} ' + ', '.join(hits) + '!')
    return result
