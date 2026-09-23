"""Analisi dei tempi per grafici, profilo e riepiloghi (senza Qt).

Tempi in ms (float), math.inf = DNF, math.nan = dato mancante. Le date sono
timestamp Unix; giorni, settimane e mesi seguono l'ora locale.

Le medie (ao5, ao12...) si calcolano sempre dentro una sessione, come nel
timer; lo storico dei PB di un evento mette in fila per data i valori di tutte
le sue sessioni e tiene quelli che hanno migliorato il record precedente.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta

import numpy as np

from .stats import average_of, rolling_stat, solve_value
from .timefmt import PEN_PLUS2, round_avg

AVG_KINDS = ["mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"]
PB_KINDS = ["single"] + AVG_KINDS
KIND_LABELS = {"single": "Singolo", "mo3": "mo3", "ao5": "ao5", "ao12": "ao12", "ao50": "ao50",
               "ao100": "ao100", "ao1000": "ao1000"}

MONTHS = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto",
          "settembre", "ottobre", "novembre", "dicembre"]
MONTHS_SHORT = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"]
WEEKDAYS = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"]
WEEKDAYS_SHORT = ["lun", "mar", "mer", "gio", "ven", "sab", "dom"]

PERIOD_KINDS = ["day", "week", "month", "year"]
# confronto "con il solito": finestra che precede il periodo
BASELINE_DAYS = {"day": 30, "week": 56, "month": 180, "year": 365}
BASELINE_MIN = 20                    # solve minime nella finestra, altrimenti tutto lo storico


# ============================================================================ statistiche descrittive
def nice_step(span: float, max_steps: int, steps=(0.1, 0.2, 0.25, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300,
                                                   600, 1800, 3600)) -> float:
    for st in steps:
        if span / st <= max_steps:
            return st
    return steps[-1]


def subx_thresholds(ok: np.ndarray, count: int = 6) -> list[float]:
    """Soglie "sub-X" (ms) attorno alla distribuzione: da vicino al 5° al 95° percentile."""
    if ok.size == 0:
        return []
    lo, hi = np.percentile(ok, [5, 95]) / 1000.0
    step = nice_step(max(hi - lo, 0.5), count - 1, (0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300))
    first = math.ceil(lo / step) * step
    if first <= ok.min() / 1000.0:
        first += step
    return [(first + k * step) * 1000.0 for k in range(count)]


def describe(vals, millis: bool, raws=None, pens=None, dates=None) -> dict:
    """Tutte le statistiche di un gruppo di solve consecutive."""
    v = np.asarray(vals, dtype=np.float64)
    n = int(v.size)
    ok = v[np.isfinite(v)]
    nan = math.nan
    d = {"n": n, "ok": int(ok.size), "dnf": n - int(ok.size),
         "plus2": int((np.asarray(pens) == PEN_PLUS2).sum()) if pens is not None else 0,
         "mean": nan, "avg": nan, "median": nan, "best": nan, "worst": nan, "sd": nan, "cv": nan,
         "p10": nan, "q1": nan, "q3": nan, "p90": nan, "consistency": nan,
         "trend": nan, "first_half": nan, "second_half": nan, "subx": [],
         "total_time": nan, "start": nan, "end": nan}
    d["success"] = d["ok"] / n * 100 if n else nan
    if ok.size:
        d["mean"] = float(round_avg(float(ok.mean()), millis))
        d["median"] = float(round_avg(float(np.median(ok)), millis))
        d["best"], d["worst"] = float(ok.min()), float(ok.max())
        d["p10"], d["q1"], d["q3"], d["p90"] = (float(x) for x in np.percentile(ok, [10, 25, 75, 90]))
        med = float(np.median(ok))
        d["consistency"] = float((np.abs(ok - med) <= med * 0.10).mean() * 100)
        if ok.size > 1:
            d["sd"] = float(ok.std(ddof=1))
            d["cv"] = d["sd"] / float(ok.mean()) * 100
        d["subx"] = [(x, int((ok < x).sum())) for x in subx_thresholds(ok)]
    elif n:
        d["mean"] = d["median"] = math.inf
    if n >= 3:
        d["avg"] = float(average_of(v, millis))
    for kind in AVG_KINDS:
        k = int(kind[2:])
        if n >= k:
            r = rolling_stat(v, kind, millis)
            d[f"{kind}_best"] = float(np.nanmin(r)) if not np.all(np.isnan(r)) else nan
            d[f"{kind}_cur"] = float(r[-1])
        else:
            d[f"{kind}_best"] = d[f"{kind}_cur"] = nan
    fit = linear_trend(np.arange(n), v)
    if fit is not None:
        d["trend"] = fit[0] * 100                          # ms ogni 100 solve
        half = n // 2
        a, b = v[:half], v[half:]
        a, b = a[np.isfinite(a)], b[np.isfinite(b)]
        if a.size and b.size:
            d["first_half"], d["second_half"] = float(a.mean()), float(b.mean())
    if raws is not None and n:
        d["total_time"] = float(np.asarray(raws, dtype=np.float64).sum())
    if dates is not None and n:
        dd = np.asarray(dates, dtype=np.float64)
        d["start"], d["end"] = float(dd.min()), float(dd.max())
    return d


def linear_trend(x, y, weights=None, min_points: int = 10) -> tuple[float, float] | None:
    """Retta dei minimi quadrati sui valori finiti: (pendenza, intercetta), con y = p * x + q.
    None se i punti validi sono meno di `min_points` o tutti con la stessa x.
    `weights` pesa i residui (per le medie di un periodo: la radice del numero di solve)."""
    x = np.asarray(x, dtype=np.float64)
    y = np.asarray(y, dtype=np.float64)
    ok = np.isfinite(x) & np.isfinite(y)
    if int(ok.sum()) < max(2, min_points):
        return None
    xs, ys = x[ok], y[ok]
    if float(np.ptp(xs)) == 0.0:
        return None
    x0 = float(xs.mean())                  # x centrate: timestamp grandi senza perdere precisione
    w = None if weights is None else np.asarray(weights, dtype=np.float64)[ok]
    slope, icpt = np.polyfit(xs - x0, ys, 1, w=w)
    return float(slope), float(icpt - slope * x0)


def values_of(solves, millis: bool) -> np.ndarray:
    return np.array([solve_value(s.raw, s.penalty, millis) for s in solves], dtype=np.float64)


def hist_bins(arrays: list[np.ndarray], target: int = 26) -> np.ndarray:
    """Bordi di classe "tondi" (in ms) che coprono dall'1° al 99° percentile di tutti i gruppi."""
    ok = [a[np.isfinite(a)] for a in arrays]
    ok = [a for a in ok if a.size]
    if not ok:
        return np.array([0.0, 1000.0])
    allv = np.concatenate(ok) / 1000.0
    lo, hi = np.percentile(allv, [1, 99])
    if hi - lo < 0.2:
        lo, hi = lo - 0.5, hi + 0.5
    w = nice_step(hi - lo, target)
    start = math.floor(lo / w) * w
    stop = math.ceil(hi / w) * w
    if stop <= start:
        stop = start + w
    k = int(round((stop - start) / w))
    return (start + np.arange(k + 1) * w) * 1000.0


def histogram(vals: np.ndarray, edges: np.ndarray) -> np.ndarray:
    """Conteggi per classe; i valori fuori scala finiscono nella prima o nell'ultima classe."""
    ok = vals[np.isfinite(vals)]
    if ok.size == 0:
        return np.zeros(edges.size - 1, dtype=np.int64)
    clipped = np.clip(ok, edges[0], edges[-1] - 1e-6)
    return np.histogram(clipped, bins=edges)[0]


# ============================================================================ dati per evento
@dataclass
class EventData:
    """Tutte le solve di un evento (tutte le sessioni) in ordine di data."""
    event: str
    sessions: list
    dates: np.ndarray
    vals: np.ndarray
    raws: np.ndarray
    pens: np.ndarray
    sess: np.ndarray                 # indice in `sessions`
    pos: np.ndarray                  # indice della solve nella sua sessione
    avgs: dict = field(default_factory=dict)     # tipo -> media che termina in quella solve
    days: np.ndarray = None          # giorno locale (ordinale)
    hours: np.ndarray = None
    weekdays: np.ndarray = None

    @property
    def n(self) -> int:
        return int(self.vals.size)

    def series(self, kind: str) -> np.ndarray:
        return self.vals if kind == "single" else self.avgs[kind]

    def mask(self, start: float, end: float) -> np.ndarray:
        return (self.dates >= start) & (self.dates < end)


def _local_parts(dates: np.ndarray):
    days = np.empty(dates.size, dtype=np.int64)
    hours = np.empty(dates.size, dtype=np.int64)
    wd = np.empty(dates.size, dtype=np.int64)
    for i, t in enumerate(dates.tolist()):
        dt = datetime.fromtimestamp(t)
        days[i] = dt.toordinal()
        hours[i] = dt.hour
        wd[i] = dt.weekday()
    return days, hours, wd


def build_event_data(event: str, sessions: list, millis: bool, with_avgs: bool = True) -> EventData:
    parts = {k: [] for k in ("dates", "vals", "raws", "pens", "sess", "pos")}
    avgs = {k: [] for k in AVG_KINDS} if with_avgs else {}
    for si, s in enumerate(sessions):
        if not s.solves:
            continue
        v = values_of(s.solves, millis)
        parts["vals"].append(v)
        parts["dates"].append(np.array([x.date for x in s.solves], dtype=np.float64))
        parts["raws"].append(np.array([x.raw for x in s.solves], dtype=np.float64))
        parts["pens"].append(np.array([x.penalty for x in s.solves], dtype=np.int64))
        parts["sess"].append(np.full(v.size, si, dtype=np.int64))
        parts["pos"].append(np.arange(v.size, dtype=np.int64))
        for k in avgs:
            cached = getattr(s, 'stats', None)
            if cached is not None and cached.millis == millis and np.array_equal(cached.vals, v):
                avgs[k].append(cached.series(k))
            else:
                avgs[k].append(rolling_stat(v, k, millis))
    if parts["vals"]:
        cat = {k: np.concatenate(a) for k, a in parts.items()}
        avg_cat = {k: np.concatenate(a) for k, a in avgs.items()}
    else:
        cat = {k: np.zeros(0, dtype=np.float64 if k in ("dates", "vals", "raws") else np.int64) for k in parts}
        avg_cat = {k: np.zeros(0) for k in avgs}
    order = np.argsort(cat["dates"], kind="mergesort")
    cat = {k: a[order] for k, a in cat.items()}
    avg_cat = {k: a[order] for k, a in avg_cat.items()}
    days, hours, wd = _local_parts(cat["dates"])
    return EventData(event, sessions, cat["dates"], cat["vals"], cat["raws"], cat["pens"], cat["sess"],
                     cat["pos"], avg_cat, days, hours, wd)


def collect(sessions: list, millis: bool) -> dict[str, EventData]:
    """Dati per evento, più "all" (tutti gli eventi, solo per conteggi e attività)."""
    by_event: dict[str, list] = {}
    for s in sessions:
        by_event.setdefault(s.event, []).append(s)
    out = {ev: build_event_data(ev, ss, millis) for ev, ss in by_event.items()}
    out = {ev: d for ev, d in out.items() if d.n}
    out["all"] = build_event_data("all", [s for s in sessions if s.solves], millis, with_avgs=False)
    return out


# ============================================================================ record personali
@dataclass
class PB:
    kind: str
    date: float
    value: float
    prev: float                      # record precedente (inf se è il primo)
    session: int
    pos: int


def pb_history(ed: EventData) -> dict[str, list[PB]]:
    out: dict[str, list[PB]] = {}
    for kind in PB_KINDS:
        arr = ed.series(kind)
        idx = np.nonzero(np.isfinite(arr))[0]
        recs: list[PB] = []
        if idx.size:
            a = arr[idx]
            runmin = np.minimum.accumulate(a)
            prev = np.concatenate([[math.inf], runmin[:-1]])
            for j in np.nonzero(a < prev)[0].tolist():
                i = int(idx[j])
                recs.append(PB(kind, float(ed.dates[i]), float(a[j]), float(prev[j]),
                               int(ed.sess[i]), int(ed.pos[i])))
        out[kind] = recs
    return out


# ============================================================================ periodi
def period_start(kind: str, dt: datetime) -> datetime:
    d = datetime(dt.year, dt.month, dt.day)
    if kind == "week":
        return d - timedelta(days=d.weekday())
    if kind == "month":
        return d.replace(day=1)
    if kind == "year":
        return d.replace(month=1, day=1)
    return d


def shift_period(kind: str, start: datetime, k: int) -> datetime:
    if kind == "day":
        return start + timedelta(days=k)
    if kind == "week":
        return start + timedelta(days=7 * k)
    if kind == "month":
        m = start.year * 12 + start.month - 1 + k
        return datetime(m // 12, m % 12 + 1, 1)
    return datetime(start.year + k, 1, 1)


def period_label(kind: str, start: datetime) -> str:
    if kind == "day":
        return f"{WEEKDAYS[start.weekday()]} {start.day} {MONTHS[start.month - 1]} {start.year}"
    if kind == "week":
        end = start + timedelta(days=6)
        if end.month == start.month:
            return f"{start.day}–{end.day} {MONTHS[start.month - 1]} {start.year}"
        if end.year == start.year:
            return f"{start.day} {MONTHS_SHORT[start.month - 1]} – {end.day} {MONTHS_SHORT[end.month - 1]} {end.year}"
        return (f"{start.day} {MONTHS_SHORT[start.month - 1]} {start.year} – "
                f"{end.day} {MONTHS_SHORT[end.month - 1]} {end.year}")
    if kind == "month":
        return f"{MONTHS[start.month - 1]} {start.year}"
    return str(start.year)


def bucket_keys(ed: EventData, kind: str) -> np.ndarray:
    """Chiave intera del periodo di ogni solve (non decrescente, le date sono ordinate)."""
    if kind == "day":
        return ed.days
    if kind == "week":
        return ed.days - ed.weekdays
    # Molte solve cadono nello stesso giorno: converti ogni data una sola volta.
    days, inverse = np.unique(ed.days, return_inverse=True)
    dates = (date.fromordinal(int(o)) for o in days)
    if kind == "month":
        vals = np.fromiter((d.year * 12 + d.month - 1 for d in dates), dtype=np.int64, count=days.size)
    else:
        vals = np.fromiter((d.year for d in dates), dtype=np.int64, count=days.size)
    return vals[inverse]


def key_start(kind: str, key: int) -> datetime:
    if kind in ("day", "week"):
        d = date.fromordinal(int(key))
        return datetime(d.year, d.month, d.day)
    if kind == "month":
        return datetime(int(key) // 12, int(key) % 12 + 1, 1)
    return datetime(int(key), 1, 1)


def group_stats(ed: EventData, kind: str, millis: bool) -> list[dict]:
    """Una riga per periodo con almeno una solve: n, media, mediana, σ, migliore..."""
    if ed.n == 0:
        return []
    keys = bucket_keys(ed, kind)
    uniq, first = np.unique(keys, return_index=True)
    bounds = list(first) + [ed.n]
    rows = []
    for j, key in enumerate(uniq.tolist()):
        a, b = bounds[j], bounds[j + 1]
        v = ed.vals[a:b]
        ok = v[np.isfinite(v)]
        start = key_start(kind, key)
        row = {"key": key, "start": start, "ts": start.timestamp(),
               "mid": (start.timestamp() + shift_period(kind, start, 1).timestamp()) / 2,
               "n": b - a, "ok": int(ok.size), "dnf": int(b - a - ok.size),
               "mean": float(round_avg(float(ok.mean()), millis)) if ok.size else math.nan,
               "median": float(np.median(ok)) if ok.size else math.nan,
               "sd": float(ok.std(ddof=1)) if ok.size > 1 else math.nan,
               "best": float(ok.min()) if ok.size else math.nan,
               "time": float(ed.raws[a:b].sum())}
        for k in ("ao5", "ao12", "ao100"):
            r = ed.avgs[k][a:b] if k in ed.avgs else np.zeros(0)
            r = r[np.isfinite(r)]
            row[f"{k}_best"] = float(r.min()) if r.size else math.nan
        rows.append(row)
    return rows


def monthly_slope(rows: list[dict], last: int = 6) -> float:
    """Variazione della media al mese (ms), regressione sugli ultimi `last` mesi con dati."""
    pts = [(r["key"], r["mean"]) for r in rows if r["ok"] >= 10 and math.isfinite(r["mean"])][-last:]
    if len(pts) < 3:
        return math.nan
    x = np.array([p[0] for p in pts], dtype=np.float64)
    y = np.array([p[1] for p in pts], dtype=np.float64)
    return float(np.polyfit(x, y, 1)[0])


# ============================================================================ attività
def daily_counts(ed: EventData) -> dict[int, int]:
    if ed.n == 0:
        return {}
    uniq, counts = np.unique(ed.days, return_counts=True)
    return dict(zip(uniq.tolist(), counts.tolist()))


def streaks(days: set[int], today: int) -> dict:
    """Serie di giorni consecutivi con almeno una solve."""
    out = {"current": 0, "longest": 0, "longest_end": None}
    if not days:
        return out
    srt = sorted(days)
    run = best = 1
    best_end = srt[0]
    for a, b in zip(srt, srt[1:]):
        run = run + 1 if b == a + 1 else 1
        if run > best:
            best, best_end = run, b
    out["longest"], out["longest_end"] = best, best_end
    # la serie attuale conta anche se oggi non si è ancora cubato
    d = today if today in days else today - 1
    cur = 0
    while d in days:
        cur += 1
        d -= 1
    out["current"] = cur
    return out


def relative_performance(ed: EventData, group: np.ndarray, n_groups: int, min_count: int = 15) -> list:
    """Per ogni gruppo (ora del giorno, giorno della settimana) quanto si è più veloci (%) rispetto
    alla propria media del momento (ao100, o ao12 all'inizio): così i progressi nel tempo non
    falsano il confronto. None per i gruppi con poche solve."""
    ref = ed.avgs.get("ao100", np.full(ed.n, np.nan)).copy()
    alt = ed.avgs.get("ao12", np.full(ed.n, np.nan))
    ref[~np.isfinite(ref)] = alt[~np.isfinite(ref)]
    ok = np.isfinite(ed.vals) & np.isfinite(ref) & (ref > 0)
    rel = np.full(ed.n, np.nan)
    rel[ok] = (ref[ok] - ed.vals[ok]) / ref[ok] * 100        # positivo = più veloce del solito
    out = []
    for g in range(n_groups):
        m = ok & (group == g)
        out.append((float(np.mean(rel[m])), int(m.sum())) if m.sum() >= min_count else (None, int(m.sum())))
    return out


# ============================================================================ riepilogo di un periodo
def period_report(data: dict[str, EventData], kind: str, start: datetime, millis: bool,
                  now: datetime | None = None) -> dict:
    """Tutto ciò che serve al riepilogo giornaliero/settimanale/mensile/annuale."""
    now = now or datetime.now()
    end = shift_period(kind, start, 1)
    prev = shift_period(kind, start, -1)
    s_ts, e_ts, p_ts = start.timestamp(), end.timestamp(), prev.timestamp()
    b_ts = (start - timedelta(days=BASELINE_DAYS[kind])).timestamp()
    events = {}
    for ev, ed in data.items():
        if ev == "all":
            continue
        m = ed.mask(s_ts, e_ts)
        pm = ed.mask(p_ts, s_ts)
        if not m.any() and not pm.any():
            continue
        d = describe(ed.vals[m], millis, ed.raws[m], ed.pens[m], ed.dates[m])
        bm = ed.mask(b_ts, s_ts)
        if int(np.isfinite(ed.vals[bm]).sum()) < BASELINE_MIN:
            bm = ed.dates < s_ts
        base_ok = ed.vals[bm][np.isfinite(ed.vals[bm])]
        base_mean = float(base_ok.mean()) if base_ok.size else math.nan
        base_sd = float(base_ok.std(ddof=1)) if base_ok.size > 1 else math.nan
        ok = ed.vals[m][np.isfinite(ed.vals[m])]
        pbs = [p for recs in pb_history(ed).values() for p in recs if s_ts <= p.date < e_ts]
        prev_ok = ed.vals[pm][np.isfinite(ed.vals[pm])]
        per = {"describe": d, "n": int(m.sum()), "prev_n": int(pm.sum()),
               "prev_mean": float(prev_ok.mean()) if prev_ok.size else math.nan,
               "base_mean": base_mean, "base_sd": base_sd, "base_n": int(base_ok.size),
               "below_base": int((ok < base_mean).sum()) if base_ok.size else 0,
               "vs_base": ((base_mean - float(ok.mean())) / base_mean * 100
                           if ok.size and base_ok.size else math.nan),
               "sd_vs_base": ((base_sd - d["sd"]) / base_sd * 100
                              if math.isfinite(d["sd"]) and math.isfinite(base_sd) and base_sd > 0 else math.nan),
               "pbs": sorted(pbs, key=lambda p: p.date)}
        for k in ("ao5", "ao12", "ao100"):
            r = ed.avgs[k][m]
            r = r[np.isfinite(r)]
            per[f"{k}_best"] = float(r.min()) if r.size else math.nan
        events[ev] = per
    all_ed = data.get("all")
    m = all_ed.mask(s_ts, e_ts) if all_ed is not None else np.zeros(0, dtype=bool)
    pm = all_ed.mask(p_ts, s_ts) if all_ed is not None else np.zeros(0, dtype=bool)
    # attività dentro il periodo: ore (giorno), giorni (settimana, mese), mesi (anno)
    if kind == "day":
        labels = [f"{h}" for h in range(24)]
        bucket = all_ed.hours[m] if m.any() else np.zeros(0, dtype=np.int64)
    elif kind == "year":
        labels = [MONTHS_SHORT[i] for i in range(12)]
        bucket = np.array([date.fromordinal(int(o)).month - 1 for o in all_ed.days[m]], dtype=np.int64)
    else:
        n_days = (end - start).days
        labels = []
        for i in range(n_days):
            d = start + timedelta(days=i)
            labels.append(WEEKDAYS_SHORT[d.weekday()] if kind == "week" else str(d.day))
        bucket = all_ed.days[m] - start.toordinal() if m.any() else np.zeros(0, dtype=np.int64)
    counts = np.bincount(bucket, minlength=len(labels))[:len(labels)] if bucket.size else np.zeros(len(labels), int)
    days_active = sorted(set(all_ed.days[m].tolist())) if m.any() else []
    all_days = set(all_ed.days.tolist()) if all_ed is not None else set()
    today = min(now, end - timedelta(seconds=1)).toordinal()
    by_day = {}
    if m.any():
        uniq, cnt = np.unique(all_ed.days[m], return_counts=True)
        by_day = dict(zip(uniq.tolist(), cnt.tolist()))
    return {"kind": kind, "start": start, "end": end, "prev_start": prev,
            "label": period_label(kind, start), "prev_label": period_label(kind, prev),
            "n": int(m.sum()), "prev_n": int(pm.sum()),
            "time": float(all_ed.raws[m].sum()) if m.any() else 0.0,
            "prev_time": float(all_ed.raws[pm].sum()) if pm.any() else 0.0,
            "days_active": len(days_active), "sessions": len(set(
                (int(s)) for s in all_ed.sess[m].tolist())) if m.any() else 0,
            "events": events, "activity_labels": labels, "activity": counts.tolist(),
            "busiest_day": max(by_day.items(), key=lambda kv: kv[1]) if by_day else None,
            "streak": streaks(all_days, today)["current"] if all_days else 0,
            "is_current": start <= now < end, "in_future": start > now}


def main_event(report: dict) -> str | None:
    """Evento con più solve nel periodo."""
    evs = [(p["n"], ev) for ev, p in report["events"].items() if p["n"]]
    return max(evs)[1] if evs else None
