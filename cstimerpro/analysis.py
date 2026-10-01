"""Analisi dei tempi per grafici, profilo e riepiloghi (senza Qt).

Tempi in ms (float), math.inf = DNF, math.nan = dato mancante. Le date sono
timestamp Unix; giorni, settimane e mesi seguono l'ora locale.

Le medie (ao5, ao12...) si calcolano sempre dentro una sessione, come nel
timer; lo storico dei PB di un evento mette in fila per data i valori di tutte
le sue sessioni e tiene quelli che hanno migliorato il record precedente.
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import math
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta

import numpy as np

from .stats import average_of, pb_indices, rolling_stat
from .timefmt import PEN_PLUS2, round_avg

AVG_KINDS = ["mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"]
PB_KINDS = ["single"] + AVG_KINDS
KIND_LABELS = {"single": tr('Singolo'), "mo3": "mo3", "ao5": "ao5", "ao12": "ao12", "ao50": "ao50",
               "ao100": "ao100", "ao1000": "ao1000"}

MONTHS = [tr('gennaio'), tr('febbraio'), tr('marzo'), tr('aprile'), tr('maggio'), tr('giugno'), tr('luglio'), tr('agosto'),
          tr('settembre'), tr('ottobre'), tr('novembre'), tr('dicembre')]
MONTHS_SHORT = [tr('gen'), tr('feb'), tr('mar'), tr('apr'), tr('mag'), tr('giu'), tr('lug'), tr('ago'), tr('set'), tr('ott'), tr('nov'), tr('dic')]
WEEKDAYS = [tr('lunedì'), tr('martedì'), tr('mercoledì'), tr('giovedì'), tr('venerdì'), tr('sabato'), tr('domenica')]
WEEKDAYS_SHORT = [day[:3] for day in WEEKDAYS]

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


def describe(vals, millis: bool, raws=None, pens=None, dates=None, averages: bool = True) -> dict:
    """Tutte le statistiche di un gruppo di solve consecutive. Le medie mobili (mo3, ao5...,
    chiavi "ao5_best" e "ao5_cur") hanno senso solo dentro una sessione: con `averages=False`
    (solve di più sessioni messe insieme) restano nan, e le migliori si prendono da `best_avgs`."""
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
        if averages and n >= k:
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


# ora locale di molte date: lo scarto dall'UTC (ora legale compresa) si chiede al sistema una
# volta per giorno UTC; nei giorni in cui cambia (al massimo un cambio d'ora al giorno) una
# volta per quarto d'ora, perché i cambi d'ora cadono sempre a quarti d'ora esatti
_EPOCH = datetime(1970, 1, 1)
_OFFSET_STEP = 900


def _utc_offset(stamp: int) -> float:
    """Secondi da aggiungere al timestamp per avere l'ora locale (0 se il sistema non sa
    convertirlo: su Windows le date prima del 1970)."""
    try:
        return (datetime.fromtimestamp(stamp) - _EPOCH).total_seconds() - stamp
    except (OSError, OverflowError, ValueError):
        return 0.0


def _offsets(t: np.ndarray, step: int) -> tuple[np.ndarray, np.ndarray]:
    """Scarto dall'UTC all'inizio dell'intervallo di `step` secondi di ogni data: (scarti di
    ogni data, scarti all'inizio dell'intervallo successivo)."""
    buckets, inverse = np.unique(np.floor(t / step).astype(np.int64), return_inverse=True)
    edges = np.unique(np.concatenate([buckets, buckets + 1]))
    at = np.fromiter((_utc_offset(int(b) * step) for b in edges.tolist()), dtype=np.float64, count=edges.size)
    inverse = inverse.reshape(-1)
    start = at[np.searchsorted(edges, buckets)]
    end = at[np.searchsorted(edges, buckets + 1)]
    return start[inverse], end[inverse]


def local_parts(dates) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Giorno locale (ordinale), ora e giorno della settimana (0 = lunedì) di ogni data, come
    `datetime.fromtimestamp` ma senza convertirle una per una."""
    t = np.asarray(dates, dtype=np.float64)
    if t.size == 0:
        empty = np.zeros(0, dtype=np.int64)
        return empty, empty.copy(), empty.copy()
    offset, after = _offsets(t, 86400)
    change = offset != after                    # giorni con il cambio d'ora: quarto d'ora per quarto d'ora
    if change.any():
        offset[change] = _offsets(t[change], _OFFSET_STEP)[0]
    secs = np.floor(t + offset).astype(np.int64)
    days = secs // 86400 + _EPOCH.toordinal()
    return days, (secs % 86400) // 3600, (days - 1) % 7        # l'ordinale 1 è un lunedì


def local_days(dates) -> np.ndarray:
    """Giorno locale (ordinale) di ogni data."""
    return local_parts(dates)[0]


def build_event_data(event: str, sessions: list, millis: bool, with_avgs: bool = True) -> EventData:
    """`sessions`: Session o SessionView (le statistiche di ognuna danno gli array)."""
    parts = {k: [] for k in ("dates", "vals", "raws", "pens", "sess", "pos")}
    avgs = {k: [] for k in AVG_KINDS} if with_avgs else {}
    for si, s in enumerate(sessions):
        st = s.ensure_stats(millis)
        if not st.count():
            continue
        parts["vals"].append(st.vals)
        parts["dates"].append(st.dates)
        parts["raws"].append(st.raws.astype(np.float64))
        parts["pens"].append(st.pens)
        parts["sess"].append(np.full(st.count(), si, dtype=np.int64))
        parts["pos"].append(np.arange(st.count(), dtype=np.int64))
        for k in avgs:
            avgs[k].append(st.series(k))
    if parts["vals"]:
        cat = {k: np.concatenate(a) for k, a in parts.items()}
        avg_cat = {k: np.concatenate(a) for k, a in avgs.items()}
    else:
        cat = {k: np.zeros(0, dtype=np.float64 if k in ("dates", "vals", "raws") else np.int64) for k in parts}
        avg_cat = {k: np.zeros(0) for k in avgs}
    order = np.argsort(cat["dates"], kind="mergesort")
    cat = {k: a[order] for k, a in cat.items()}
    avg_cat = {k: a[order] for k, a in avg_cat.items()}
    days, hours, wd = local_parts(cat["dates"])
    return EventData(event, sessions, cat["dates"], cat["vals"], cat["raws"], cat["pens"], cat["sess"],
                     cat["pos"], avg_cat, days, hours, wd)


def collect(sessions: list, millis: bool) -> dict[str, EventData]:
    """Dati per evento (solo le sessioni normali: quelle di allenamento non entrano in record
    e statistiche), più "all" (tutte le solve di tutti gli eventi, per conteggi e attività)."""
    by_event: dict[str, list] = {}
    for s in sessions:
        if s.is_normal:
            by_event.setdefault(s.event, []).append(s)
    out = {ev: build_event_data(ev, ss, millis) for ev, ss in by_event.items()}
    out = {ev: d for ev, d in out.items() if d.n}
    out["all"] = build_event_data("all", [s for s in sessions if s.ensure_stats(millis).count()], millis,
                                  with_avgs=False)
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
        idx = pb_indices(arr)
        values = arr[idx]
        prev = np.concatenate([[math.inf], values[:-1]])      # il record battuto
        out[kind] = [PB(kind, float(ed.dates[i]), float(v), float(pv), int(ed.sess[i]), int(ed.pos[i]))
                     for i, v, pv in zip(idx.tolist(), values.tolist(), prev.tolist())]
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


def best_avgs(ed: EventData, sel, kinds=("ao5", "ao12", "ao100")) -> dict:
    """Migliore media di ogni tipo tra le solve `sel` (maschera o fetta): {"ao5_best": ...}."""
    out = {}
    for k in kinds:
        r = ed.avgs[k][sel] if k in ed.avgs else np.zeros(0)
        r = r[np.isfinite(r)]
        out[f"{k}_best"] = float(r.min()) if r.size else math.nan
    return out


def baseline_mask(ed: EventData, kind: str, start: datetime) -> np.ndarray:
    """Le solve "del solito" prima di un periodo: la finestra di BASELINE_DAYS che lo precede,
    o tutto lo storico precedente se lì ci sono meno di BASELINE_MIN solve valide."""
    s_ts = start.timestamp()
    m = ed.mask((start - timedelta(days=BASELINE_DAYS[kind])).timestamp(), s_ts)
    if int(np.isfinite(ed.vals[m]).sum()) < BASELINE_MIN:
        m = ed.dates < s_ts
    return m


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
        row.update(best_avgs(ed, slice(a, b)))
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


def relative_speed(ed: EventData) -> np.ndarray:
    """Quanto ogni solve è più veloce (%) della propria media del momento (ao100, o ao12
    all'inizio): così i progressi nel tempo non falsano i confronti. nan se non si sa."""
    ref = ed.avgs.get("ao100", np.full(ed.n, np.nan)).copy()
    alt = ed.avgs.get("ao12", np.full(ed.n, np.nan))
    ref[~np.isfinite(ref)] = alt[~np.isfinite(ref)]
    ok = np.isfinite(ed.vals) & np.isfinite(ref) & (ref > 0)
    rel = np.full(ed.n, np.nan)
    rel[ok] = (ref[ok] - ed.vals[ok]) / ref[ok] * 100        # positivo = più veloce del solito
    return rel


def relative_performance(ed: EventData, group: np.ndarray, n_groups: int, min_count: int = 15) -> list:
    """Per ogni gruppo (ora del giorno, giorno della settimana) quanto si è più veloci (%) rispetto
    alla propria media del momento (`relative_speed`). None per i gruppi con poche solve."""
    rel = relative_speed(ed)
    ok = np.isfinite(rel)
    out = []
    for g in range(n_groups):
        m = ok & (group == g)
        out.append((float(np.mean(rel[m])), int(m.sum())) if m.sum() >= min_count else (None, int(m.sum())))
    return out


# ============================================================================ riepilogo di un periodo
def period_report(data: dict[str, EventData], kind: str, start: datetime, millis: bool,
                  now: datetime | None = None, pbs: dict | None = None) -> dict:
    """Tutto ciò che serve al riepilogo giornaliero/settimanale/mensile/annuale.
    `pbs`: storico dei PB per evento già calcolato (`pb_history`), se disponibile."""
    now = now or datetime.now()
    end = shift_period(kind, start, 1)
    prev = shift_period(kind, start, -1)
    s_ts, e_ts, p_ts = start.timestamp(), end.timestamp(), prev.timestamp()
    events = {}
    for ev, ed in data.items():
        if ev == "all":
            continue
        m = ed.mask(s_ts, e_ts)
        pm = ed.mask(p_ts, s_ts)
        if not m.any() and not pm.any():
            continue
        # solve di più sessioni: le migliori medie vengono da best_avgs, calcolate nelle sessioni
        d = describe(ed.vals[m], millis, ed.raws[m], ed.pens[m], ed.dates[m], averages=False)
        bm = baseline_mask(ed, kind, start)
        base_ok = ed.vals[bm][np.isfinite(ed.vals[bm])]
        base_mean = float(base_ok.mean()) if base_ok.size else math.nan
        base_sd = float(base_ok.std(ddof=1)) if base_ok.size > 1 else math.nan
        ok = ed.vals[m][np.isfinite(ed.vals[m])]
        history = (pbs or {}).get(ev) or pb_history(ed)
        period_pbs = [p for recs in history.values() for p in recs if s_ts <= p.date < e_ts]
        prev_ok = ed.vals[pm][np.isfinite(ed.vals[pm])]
        per = {"describe": d, "n": int(m.sum()), "prev_n": int(pm.sum()),
               "prev_mean": float(prev_ok.mean()) if prev_ok.size else math.nan,
               "base_mean": base_mean, "base_sd": base_sd, "base_n": int(base_ok.size),
               "below_base": int((ok < base_mean).sum()) if base_ok.size else 0,
               "vs_base": ((base_mean - float(ok.mean())) / base_mean * 100
                           if ok.size and base_ok.size else math.nan),
               "sd_vs_base": ((base_sd - d["sd"]) / base_sd * 100
                              if math.isfinite(d["sd"]) and math.isfinite(base_sd) and base_sd > 0 else math.nan),
               "pbs": sorted(period_pbs, key=lambda p: p.date)}
        per.update(best_avgs(ed, m))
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
