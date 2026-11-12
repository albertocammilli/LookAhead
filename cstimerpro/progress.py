"""Attività e traguardi: logica indipendente dall'interfaccia."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math
import time
import uuid
from datetime import date, datetime, timedelta

import numpy as np

from .analysis import local_days, streaks
from .timefmt import round_avg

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
        raise ValueError(tr('Scrivi un obiettivo e scegli una durata positiva.'))
    now = time.time() if now is None else now
    return dict(id=uuid.uuid4().hex, text=text, created=now, deadline=now + duration, done=False,
                event=event, session=session if event else None)


# obiettivi misurabili: periodo (di calendario o una durata da adesso)
GOAL_PERIODS = {"day": tr('oggi'), "week": tr('questa settimana'), "month": tr('questo mese'), "duration": "durata"}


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


def best_since(sessions, kind: str, since: float, millis: bool, until: float = math.inf) -> float:
    """Miglior `kind` ("single", "ao12"...) tra le medie fatte tutte tra `since` e `until`."""
    best = math.inf
    for s in sessions:
        st = s.ensure_stats(millis)
        first, last = _bounds(st, since, until)
        n = 1 if kind == "single" else int(kind[2:])
        vals = st.series(kind)[first + n - 1:last]
        vals = vals[np.isfinite(vals)]
        if vals.size:
            best = min(best, float(vals.min()))
    return best


# Tipi di obiettivo misurabile. Ognuno è una regola sulle solve fatte tra la creazione e la
# scadenza (i tempi sono sempre "sotto" in senso stretto):
#   record  il miglior `metric` (singolo, moN, aoN) scende sotto `target`, una volta
#   count   `count` volte `metric` sotto `target` (senza `target`: basta farle); le medie
#           non si sovrappongono: dopo una ao5 valida ne servono 5 nuove
#   streak  `count` solve di fila sotto `target` (senza `target`: senza DNF), anche tra
#           sessioni diverse dello stesso evento
#   daily   `count` solve al giorno (sotto `target`, se c'è) per `days` giorni, di fila se
#           `consecutive`
#   pb      battere il PB di `metric` che c'era alla creazione (`target`); la barra parte
#           da `start`, il valore tipico di allora (`pb_and_baseline`)
#   daymean media di una giornata (DNF esclusi, come la media della sessione) sotto `target`
#           con almeno `count` solve, per `days` giorni (di fila se `consecutive`)
#   success almeno `pct`% di solve riuscite (senza DNF, o sotto `target`) in `count`
#           tentativi consecutivi, anche tra sessioni diverse dello stesso evento
GOAL_KINDS = ("record", "count", "streak", "daily", "pb", "daymean", "success")
# tipi con i giorni (`days`, `consecutive`)
DAY_KINDS = ("daily", "daymean")
# PB e valore tipico: quanti valori recenti guardare per il valore tipico
BASELINE_WINDOW = 50


def metric_label(metric: str) -> str:
    return tr('singolo') if metric == "single" else metric


def goal_days_available(now: float, deadline: float) -> int:
    """Giorni di calendario toccati dal periodo, compreso quello di partenza."""
    first = date.fromtimestamp(now).toordinal()
    last = date.fromtimestamp(max(now, deadline - 1e-3)).toordinal()
    return last - first + 1


def _days_text(goal, prefix="", always=False) -> str:
    """" per 5 giorni di fila"; vuoto per un giorno solo, se non `always`."""
    days = goal["days"]
    if days == 1 and not always:
        return ""
    return (f"{prefix}{days} " + (tr('giorno') if days == 1 else tr('giorni'))
            + (tr(' di fila') if goal.get("consecutive") and days > 1 else ""))


def goal_text(goal, fmt=str) -> str:
    """Frase dell'obiettivo: "ao12 sotto 15.00", "10 ao5 sotto 12.00", "20 solve di fila senza DNF"..."""
    kind, metric, target, count = goal["kind"], goal.get("metric", "single"), goal.get("target"), goal["count"]
    under = tr(' sotto {0}', f'{fmt(target)}') if target is not None else ""
    if kind == "record":
        text = f"{metric_label(metric)}{under}"
    elif kind == "count":
        text = f"{count} {'solve' if metric == 'single' else metric}{under}"
    elif kind == "streak":
        text = tr('{0} solve di fila', f'{count}') + (under or tr(' senza DNF'))
    elif kind == "pb":
        text = tr('Battere il PB {0} ({1})', f'{metric_label(metric)}', f'{fmt(target)}')
    elif kind == "success":
        text = tr('{0}% di solve {1} su {2} tentativi', f"{goal['pct']}", f"{under.strip() or tr('riuscite')}", f'{count}')
    elif kind == "daymean":
        text = tr('media della giornata{0} (almeno {1} solve)', f'{under}', f'{count}') + _days_text(goal, prefix=tr(' per '))
    else:
        text = tr('{0} solve{1} al giorno', f'{count}', f'{under}') + _days_text(goal, prefix=tr(' per '), always=True)
    period = goal.get("period", "duration")
    if period != "duration":
        text += f" ({GOAL_PERIODS[period]})"
    return text


def new_measurable_goal(kind, event, session, now, period, duration=0.0, metric="single", target=None,
                        count=1, start=None, fmt=str, days=1, consecutive=False, pct=80):
    """Obiettivo misurabile di tipo `kind` (vedi GOAL_KINDS). `start`: valore all'inizio, da
    cui parte la barra di record e PB; per "pb" `target` è il PB attuale (`pb_and_baseline`).
    `fmt` scrive i tempi nel testo."""
    if kind not in GOAL_KINDS:
        raise ValueError(tr('Tipo di obiettivo sconosciuto.'))
    if kind == "record" and (not event or target is None or target <= 0):
        raise ValueError(tr('Scegli un evento e un tempo da battere.'))
    if kind == "count" and (count < 1 or (target is not None and not event)):
        raise ValueError(tr("Scegli quante volte serve (con un tempo, anche l'evento)."))
    if kind == "streak" and (count < 2 or not event):
        raise ValueError(tr('Scegli un evento e almeno 2 solve di fila.'))
    if kind == "daily" and (count < 1 or days < 1 or (target is not None and not event)):
        raise ValueError(tr("Scegli quante solve al giorno e per quanti giorni (con un tempo, anche l'evento)."))
    if kind == "pb" and (not event or target is None or not math.isfinite(target)):
        raise ValueError(tr('Scegli un evento con almeno un PB da battere per questa media.'))
    if kind == "daymean" and (not event or target is None or count < 1 or days < 1):
        raise ValueError(tr('Scegli un evento, il tempo e quante solve servono almeno nella giornata.'))
    if kind == "success" and (not event or count < 2 or not 1 <= pct <= 100):
        raise ValueError(tr('Scegli un evento, almeno 2 tentativi e una percentuale da 1 a 100.'))
    if target is not None and target <= 0:
        raise ValueError(tr('Il tempo deve essere positivo.'))
    if metric != "single" and not (metric[:2] in ("ao", "mo") and metric[2:].isdigit() and int(metric[2:]) >= 3):
        raise ValueError(tr('Media non valida (almeno 3 solve).'))
    deadline = period_deadline(period, now, duration)
    if deadline <= now:
        raise ValueError(tr('Scegli una durata positiva.'))
    if kind in DAY_KINDS and days > goal_days_available(now, deadline):
        raise ValueError(tr('Nel periodo scelto ci sono solo {0} giorni.', f'{goal_days_available(now, deadline)}'))
    if kind not in ("record", "count", "pb"):
        metric = "single"
    goal = dict(id=uuid.uuid4().hex, created=now, deadline=deadline, done=False, event=event,
                session=session if event else None, kind=kind, metric=metric, target=target, count=count,
                start=start if kind in ("record", "pb") and start is not None and math.isfinite(start) else None,
                period=period)
    if kind in DAY_KINDS:
        goal.update(days=days, consecutive=bool(consecutive and days > 1))
    if kind == "success":
        goal["pct"] = int(pct)
    goal["text"] = goal_text(goal, fmt)
    return goal


def _bounds(st, since: float, until: float) -> tuple[int, int]:
    """Indici delle solve di una sessione fatte tra `since` e `until` (compresi)."""
    return (int(np.searchsorted(st.dates, since, side="left")),
            int(np.searchsorted(st.dates, until, side="right")))


def _merged(scope, since, until, millis):
    """Tempi e date delle solve del periodo in tutte le sessioni, in ordine di data."""
    vals, dates = [np.zeros(0)], [np.zeros(0)]
    for s in scope:
        st = s.ensure_stats(millis)
        a, b = _bounds(st, since, until)
        vals.append(st.vals[a:b])
        dates.append(st.dates[a:b])
    vals, dates = np.concatenate(vals), np.concatenate(dates)
    order = np.argsort(dates, kind="stable")
    return vals[order], dates[order]


def _separate_hits(ok: np.ndarray, n: int) -> int:
    """Quante finestre di `n` solve valide senza sovrapposizioni: `ok[i]` dice se la media che
    finisce alla solve i va bene. Prendere sempre la prima disponibile dà il massimo."""
    hits, free = 0, 0
    for i in np.flatnonzero(ok):
        if i >= free:
            hits += 1
            free = i + n
    return hits


def _runs(ok: np.ndarray) -> tuple[int, int]:
    """Serie più lunga di True e serie ancora aperta alla fine."""
    if not ok.any():
        return 0, 0
    edges = np.diff(np.concatenate(([0], ok.astype(np.int8), [0])))
    starts, ends = np.flatnonzero(edges == 1), np.flatnonzero(edges == -1)
    lengths = ends - starts
    return int(lengths.max()), int(lengths[-1] if ends[-1] == ok.size else 0)


def _good(vals: np.ndarray, target) -> np.ndarray:
    return np.isfinite(vals) if target is None else vals < target


def goal_progress(goal, sessions, millis: bool, today: date | None = None) -> dict | None:
    """Avanzamento di un obiettivo misurabile (None per quelli testuali): `value` raggiunto,
    `fraction` da 0 a 1 per la barra, `reached`; per le serie anche `current` (serie aperta),
    per quelli giornalieri `today` (solve valide di oggi) e `current` (giorni di fila ancora
    aperti). Contano solo le solve fatte tra la creazione e la scadenza."""
    kind = goal.get("kind", "text")
    if kind == "text":
        return None
    scope = goal_sessions(goal, sessions)
    since, until, target = goal["created"], goal.get("deadline", math.inf), goal.get("target")
    if kind in ("record", "pb"):
        best = best_since(scope, goal["metric"], since, millis, until)
        reached = best < target
        start = goal.get("start")
        if reached:
            frac = 1.0
        elif start is not None and start > target and math.isfinite(best):
            frac = min(1.0, max(0.0, (start - best) / (start - target)))
        else:
            frac = 0.0
        return {"value": best, "fraction": frac, "reached": reached}
    need = goal["count"]
    if kind == "count":
        metric = goal.get("metric", "single")
        done = 0
        for s in scope:
            st = s.ensure_stats(millis)
            a, b = _bounds(st, since, until)
            if metric == "single":
                vals = st.vals[a:b]
                # senza tempo contano tutte, anche i DNF
                done += int(vals.size if target is None else (vals < target).sum())
            else:
                n = int(metric[2:])
                if b - a >= n:
                    done += _separate_hits(_good(st.series(metric)[a + n - 1:b], target), n)
        return {"value": done, "fraction": min(1.0, done / need), "reached": done >= need}
    vals, dates = _merged(scope, since, until, millis)
    if kind == "streak":
        best, current = _runs(_good(vals, target))
        return {"value": best, "current": current, "fraction": min(1.0, best / need), "reached": best >= need}
    if kind == "success":
        return _success_progress(_good(vals, target), need, goal["pct"])
    today_ord = (today or date.today()).toordinal()
    if kind == "daymean":
        return _daymean_progress(goal, vals, dates, millis, today_ord)
    # daily: giorni con almeno `count` solve valide
    ok = _good(vals, target) if target is not None else np.ones(vals.size, dtype=bool)
    days, per_day = np.unique(local_days(dates[ok]), return_counts=True)
    good_days = days[per_day >= need].tolist()
    value, current = _day_progress(goal, good_days, today_ord)
    today_count = int(per_day[days == today_ord].sum())
    return {"value": value, "current": current, "today": today_count,
            "fraction": min(1.0, value / goal["days"]), "reached": value >= goal["days"]}


def _day_progress(goal, good_days: list[int], today_ord: int) -> tuple[int, int]:
    """Giorni buoni che contano (tutti, o la serie di fila più lunga) e serie ancora aperta."""
    if not goal.get("consecutive"):
        return len(good_days), 0
    run, best = 0, 0
    for i, d in enumerate(good_days):
        run = run + 1 if i and d == good_days[i - 1] + 1 else 1
        best = max(best, run)
    # la serie è ancora viva se l'ultimo giorno buono è oggi o ieri
    return best, (run if good_days and good_days[-1] >= today_ord - 1 else 0)


def _daymean_progress(goal, vals, dates, millis, today_ord) -> dict:
    """Media di ogni giornata (DNF esclusi, arrotondata come le altre medie) con almeno
    `count` solve: `best` = la giornata migliore, `today_mean` / `today_count` = oggi."""
    days, inverse, counts = np.unique(local_days(dates), return_inverse=True, return_counts=True)
    inverse = inverse.reshape(-1)
    ok = np.isfinite(vals)
    n_ok = np.bincount(inverse[ok], minlength=days.size)
    sums = np.bincount(inverse[ok], weights=vals[ok], minlength=days.size)
    # tempi interi in ms: le somme sono esatte, come con mean()
    means = {int(d): float(round_avg(float(t / k), millis)) if k else math.inf
             for d, t, k in zip(days.tolist(), sums.tolist(), n_ok.tolist())}
    counts = dict(zip(days.tolist(), counts.tolist()))
    need, target = goal["count"], goal["target"]
    full = [d for d in means if counts[d] >= need]
    good_days = sorted(d for d in full if means[d] < target)
    value, current = _day_progress(goal, good_days, today_ord)
    return {"value": value, "current": current, "best": min((means[d] for d in full), default=math.inf),
            "today_mean": means.get(today_ord, math.nan), "today_count": counts.get(today_ord, 0),
            "fraction": min(1.0, value / goal["days"]), "reached": value >= goal["days"]}


def _success_progress(ok: np.ndarray, n: int, pct: int) -> dict:
    """Riuscite nella finestra migliore di `n` tentativi di fila (`value`) e nelle ultime `n`
    (`current`), contro le `needed` che servono per arrivare a `pct`%. Finché i tentativi sono
    meno di `n` conta tutto quello che c'è, ma il traguardo vuole una finestra completa."""
    needed = math.ceil(pct * n / 100 - 1e-9)
    if ok.size >= n:
        sums = np.convolve(ok.astype(np.int64), np.ones(n, dtype=np.int64), mode="valid")
        best, current, reached = int(sums.max()), int(sums[-1]), int(sums.max()) >= needed
    else:
        best = current = int(ok.sum())
        reached = False
    frac = min(best / needed, 1.0 if reached else 0.99)
    return {"value": best, "current": current, "needed": needed, "attempts": int(ok.size),
            "fraction": frac, "reached": reached}


def pb_and_baseline(sessions, metric: str, millis: bool) -> tuple[float | None, float | None]:
    """PB di `metric` nelle sessioni e valore tipico recente (mediana degli ultimi
    BASELINE_WINDOW valori validi, in ordine di data), da cui parte la barra di "Battere il PB".
    (None, None) se non c'è ancora nessun valore."""
    best, recent = math.inf, []
    for s in sessions:
        st = s.ensure_stats(millis)
        series = st.series(metric)
        ok = np.isfinite(series)
        if ok.any():
            best = min(best, float(series[ok].min()))
            recent.append((st.dates[ok][-BASELINE_WINDOW:], series[ok][-BASELINE_WINDOW:]))
    if not math.isfinite(best):
        return None, None
    dates = np.concatenate([d for d, _ in recent])
    values = np.concatenate([v for _, v in recent])
    last = values[np.argsort(dates, kind="stable")][-BASELINE_WINDOW:]
    return best, float(np.median(last))


def goal_status(goal, now=None) -> str:
    """"active", "done" o "expired" (dove sta l'obiettivo lo dice `goal_place`)."""
    if goal.get("done"):
        return "done"
    return "expired" if (time.time() if now is None else now) > goal["deadline"] else "active"


def goal_place(goal, now=None) -> str:
    """Dove si mostra l'obiettivo: "active" (in corso), "missed" (scaduto senza riuscirci:
    resta al suo posto con la scritta "Obiettivo non raggiunto" finché non lo si chiude con
    la ×, che mette `archived`) o "archive" (completato, oppure scaduto e chiuso)."""
    status = goal_status(goal, now)
    if status == "active":
        return "active"
    return "missed" if status == "expired" and not goal.get("archived") else "archive"


GOALS_VERSION = 2


def migrate_goals(data: dict, now=None) -> dict:
    """Dati di prima che gli obiettivi scaduti restassero al loro posto (file o backup senza
    `goals_version`): quelli già scaduti erano nell'archivio e ci restano."""
    version = data.get("goals_version", 1)
    if isinstance(version, bool) or not isinstance(version, int) or version < GOALS_VERSION:
        goals = data.get("goals")
        for goal in goals if isinstance(goals, list) else []:
            try:
                if isinstance(goal, dict) and goal_status(goal, now) == "expired":
                    goal["archived"] = True
            except (KeyError, TypeError):
                continue
        data["goals_version"] = GOALS_VERSION
    return data


def goal_archive_info(goal) -> dict:
    """Per l'archivio: quanto è durato (`elapsed`, secondi; None se non si sa) e che parte
    del tempo a disposizione è avanzata (`left`, da 0 a 1)."""
    total = goal["deadline"] - goal["created"]
    done_at = goal.get("completed")
    if not goal.get("done") or done_at is None:
        return {"elapsed": None, "left": None}
    elapsed = max(0.0, done_at - goal["created"])
    return {"elapsed": elapsed, "left": max(0.0, 1 - elapsed / total) if total > 0 else 0.0}


def goal_applies(goal, event, session_id):
    """L'obiettivo vale per questo evento e questa sessione? Quelli creati prima degli
    obiettivi per evento non hanno `event`: valgono per tutti."""
    if goal.get("event") not in (None, event):
        return False
    return goal.get("session") in (None, session_id)


def countdown(goal, now=None):
    if goal.get("done"):
        return tr('Completato')
    seconds = max(0, math.ceil(goal["deadline"] - (time.time() if now is None else now)))
    if not seconds:
        return tr('Scaduto')
    days, rest = divmod(seconds, 86400)
    hours, rest = divmod(rest, 3600)
    mins, secs = divmod(rest, 60)
    return (tr('{0} g', f'{days}') + " " if days else "") + f"{hours:02d}:{mins:02d}:{secs:02d}"


def record_hits(sessions, current, metrics, periods, ever_label="", rank_max=1, rank_kinds=None, millis=None):
    """Confronta l'ultima solve con record precedenti dello stesso evento.

    Le medie appartengono alla sessione; il periodo è quello della solve finale
    ('day', 'week', 'month') oppure 'ever', tutto lo storico passato in `sessions`:
    è il PB, e il messaggio lo dice senza elencare anche i periodi ("Nuovo PB ao5!",
    più `ever_label`, es. " della sessione"). Con `rank_max` > 1 e 'ever' tra i periodi
    si segnala anche la posizione nella classifica di sempre fino a PB`rank_max`
    ("PB3 singolo!"), se i valori precedenti sono almeno RANK_HISTORY per posizione. Un
    risultato uguale a uno precedente sta dopo di lui: il pareggio con il PB è PB2, mai un
    altro PB. La prima osservazione non produce notifiche. `rank_kinds` (None: tutti) limita PB2, PB3... a quei tipi: per le medie
    lunghe si segnala solo il PB. `millis`: precisione dei tempi (None: quella delle
    statistiche già calcolate di `current`). Restituisce [(tipo, messaggio)].

    Le statistiche delle altre sessioni restano in cache (`ensure_stats`): dalla
    seconda solve in poi il confronto non ricalcola più nessuna media.
    """
    if not current.solves:
        return []
    if millis is None:
        millis = current.stats.millis
    own = current.ensure_stats(millis)
    stamp = current.solves[-1].date
    now = datetime.fromtimestamp(stamp)
    midnight = now.replace(hour=0, minute=0, second=0, microsecond=0)
    starts = {"day": midnight.timestamp(), "week": (midnight - timedelta(days=now.weekday())).timestamp(),
              "month": midnight.replace(day=1).timestamp(), "ever": -math.inf}
    labels = {"day": tr('del giorno'), "week": tr('della settimana'), "month": tr('del mese'), "ever": tr('di sempre')}
    result = []
    candidates = []
    for session in sessions:
        if session.event != current.event:
            continue
        st = session.ensure_stats(millis)
        limit = st.count() - (session is current)
        candidates.append((st.dates[:limit], {k: st.series(k)[:limit] for k in metrics}))
    for kind in metrics:
        value = own.series(kind)[-1]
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
        label = tr('singolo') if kind == "single" else kind
        ranked = rank_max > 1 and "ever" in periods and (rank_kinds is None or kind in rank_kinds)
        rank = _rank_before(candidates, kind, value) if ranked else 0
        if labels["ever"] in hits:
            result.append((kind, tr('Nuovo PB {0}{1}!', f'{label}', f'{ever_label}')))
        elif 2 <= rank <= rank_max:
            result.append((kind, f"PB{rank} {label}{ever_label}!"))
        elif hits:
            result.append((kind, tr('Miglior {0} ', f'{label}') + ", ".join(hits) + "!"))
    return result


def _rank_before(candidates, kind, value) -> int:
    """Posizione di `value` tra i valori precedenti (1 + quelli migliori o uguali: a parità
    viene prima chi l'ha fatto prima); 0 se i valori precedenti sono meno di RANK_HISTORY
    per posizione."""
    better, seen = 0, 0
    for _dates, series in candidates:
        v = series[kind]
        v = v[np.isfinite(v)]
        seen += v.size
        better += int((v <= value).sum())
    rank = better + 1
    return rank if seen >= RANK_HISTORY * rank else 0
