"""Statistiche: singolo, aoN (media con esclusione), moN, media di sessione.

aoN esclude i k tempi migliori e i k peggiori: k = 1 fino ad ao12, altrimenti il
5% arrotondato per eccesso (ao25: 2, ao50: 3, ao100: 5, ao1000: 50). moN è la
media semplice. Un DNF vale come il tempo peggiore: se i DNF sono più di k la
media è DNF (in moN basta un DNF). Le medie sono arrotondate al centesimo (reg. 9f1).
Valori: float ms, math.inf = DNF, math.nan = solve insufficienti.
"""

from __future__ import annotations

import math

import numpy as np
from numpy.lib.stride_tricks import sliding_window_view

from .timefmt import PEN_DNF, PEN_PLUS2, round_avg, truncate

# medie calcolate subito (colonne della lista dei tempi, riquadri ao5 / ao12); le altre
# (mo3, ao50, ao1000...) alla prima richiesta con `SessionStats.series`, poi restano
# aggiornate allo stesso modo
EAGER_KINDS = ("ao5", "ao12")


def trim_count(n: int) -> int:
    """Tempi esclusi da ciascun lato in aoN: il migliore e il peggiore fino ad ao12,
    poi il 5% (per eccesso)."""
    return 1 if n <= 12 else math.ceil(n * 0.05)


def kind_size(kind: str) -> int:
    """Numero di solve di una media: "ao50" -> 50, "mo3" -> 3."""
    return int(kind[2:])


def window_value(kind: str, window: np.ndarray, millis: bool) -> float:
    """Valore di una media ("aoN" / "moN") su una finestra di esattamente N solve."""
    if kind.startswith("mo"):
        if np.isinf(window).any():
            return math.inf
        return float(round_avg(float(window.mean()), millis))
    return average_of(window, millis)


def solve_value(raw: int, penalty: int, millis: bool) -> float:
    if penalty == PEN_DNF:
        return math.inf
    return float(truncate(raw, millis) + (PEN_PLUS2 if penalty == PEN_PLUS2 else 0))


def solve_values(raws: np.ndarray, pens: np.ndarray, millis: bool) -> np.ndarray:
    """`solve_value` per un'intera sessione, con numpy."""
    raws = np.asarray(raws, dtype=np.int64)
    pens = np.asarray(pens, dtype=np.int64)
    base = raws if millis else (raws // 10) * 10
    vals = (base + np.where(pens == PEN_PLUS2, PEN_PLUS2, 0)).astype(np.float64)
    vals[pens == PEN_DNF] = np.inf
    return vals


def pb_indices(arr: np.ndarray) -> np.ndarray:
    """Indici in cui il valore ha battuto il minimo precedente (record progressivi)."""
    idx = np.flatnonzero(np.isfinite(arr))
    if idx.size == 0:
        return idx
    a = arr[idx]
    prev = np.concatenate([[math.inf], np.minimum.accumulate(a)[:-1]])
    return idx[a < prev]


def pb_set(arr: np.ndarray) -> set[int]:
    """`pb_indices` come insieme (per sapere in fretta se una solve è un PB)."""
    return set(pb_indices(arr).tolist())


def best_values(pools, n: int) -> np.ndarray:
    """La classifica dei PB: i migliori `n` risultati tra più serie. `pools`: coppie
    (valori, date), anche classifiche già fatte. Restituisce un array (2, k), valori e date,
    in ordine di valore e, a parità, di data: tra due risultati uguali viene prima il più
    vecchio (il secondo non è un altro PB, è PB2)."""
    vals, dates = [], []
    for v, d in pools:
        v = np.asarray(v, dtype=np.float64)
        ok = np.isfinite(v)
        vals.append(v[ok])
        dates.append(np.asarray(d, dtype=np.float64)[ok])
    v = np.concatenate(vals) if vals else np.zeros(0)
    d = np.concatenate(dates) if dates else np.zeros(0)
    if v.size > n:
        keep = v <= np.partition(v, n - 1)[n - 1]      # i pareggi con l'ultimo posto restano
        v, d = v[keep], d[keep]
    order = np.lexsort((d, v))[:n]
    return np.vstack([v[order], d[order]])


def ranks_of(values: np.ndarray, dates: np.ndarray, top: np.ndarray) -> np.ndarray:
    """Posizione in classifica (1 = PB) di ogni risultato rispetto ai migliori `top` (da
    `best_values`); 0 se è fuori dai primi. A parità di valore il più vecchio sta davanti."""
    values = np.asarray(values, dtype=np.float64)
    dates = np.asarray(dates, dtype=np.float64)
    out = np.zeros(values.size, dtype=np.int64)
    if top.shape[1] == 0:
        return out
    tv, td = top
    idx = np.flatnonzero(np.isfinite(values) & (values <= tv[-1]))
    if idx.size == 0:
        return out
    v, d = values[idx, None], dates[idx, None]
    rank = ((tv[None, :] < v) | ((tv[None, :] == v) & (td[None, :] < d))).sum(axis=1) + 1
    rank[rank > tv.size] = 0
    out[idx] = rank
    return out


def average_of(values: list[float] | np.ndarray, millis: bool) -> float:
    """Media con esclusione di un gruppo di tempi (len = N)."""
    v = np.sort(np.asarray(values, dtype=np.float64))
    k = trim_count(v.size)
    mid = v[k:v.size - k]
    if mid.size == 0 or math.isinf(mid[-1]):
        return math.inf
    return float(round_avg(float(mid.mean()), millis))


def rolling_average(vals: np.ndarray, n: int, millis: bool) -> np.ndarray:
    """aoN che termina in ogni indice (nan se non ci sono ancora n solve)."""
    m = vals.size
    out = np.full(m, np.nan)
    if m < n:
        return out
    k = trim_count(n)
    win = sliding_window_view(vals, n)
    step = max(1, 400_000 // n)
    unit = 1.0 if millis else 10.0
    for c0 in range(0, win.shape[0], step):
        # Servono solo i due estremi della parte inclusa: partizionare evita
        # l'ordinamento completo di ogni finestra, soprattutto per ao1000.
        w = np.partition(win[c0:c0 + step], (k, n - k - 1), axis=1)
        mid = w[:, k:n - k]
        dnf = np.isinf(mid[:, -1])
        with np.errstate(invalid="ignore"):
            mean = np.where(dnf[:, None], 0.0, mid).mean(axis=1)
        avg = np.floor((mean + unit / 2) / unit) * unit
        avg[dnf] = np.inf
        out[n - 1 + c0:n - 1 + c0 + w.shape[0]] = avg
    return out


def rolling_mean(vals: np.ndarray, n: int, millis: bool) -> np.ndarray:
    """moN (media semplice, senza esclusioni) che termina in ogni indice; un DNF la rende DNF."""
    m = vals.size
    out = np.full(m, np.nan)
    if m < n:
        return out
    win = sliding_window_view(vals, n)
    dnf = np.isinf(win).any(axis=1)
    with np.errstate(invalid="ignore"):
        mean = np.where(np.isinf(win), 0.0, win).mean(axis=1)
    unit = 1.0 if millis else 10.0
    avg = np.floor((mean + unit / 2) / unit) * unit
    avg[dnf] = np.inf
    out[n - 1:] = avg
    return out


def rolling_stat(vals: np.ndarray, kind: str, millis: bool) -> np.ndarray:
    """"single", "mo3", "ao5", "ao50"... per ogni indice."""
    if kind == "single":
        return vals
    if kind.startswith("mo"):
        return rolling_mean(vals, int(kind[2:]), millis)
    return rolling_average(vals, int(kind[2:]), millis)


class SessionStats:
    """Array di una sessione (tempo del timer, penalità, data e valore di ogni solve) e
    medie in cache. Ogni modifica (solve aggiunta, penalità cambiata, solve eliminata)
    ricalcola solo le finestre che la contengono. Gli array non vengono mai modificati sul
    posto: le copie (`copy`) passate ai thread di analisi restano valide."""

    def __init__(self):
        self.millis = False
        self.raws = np.zeros(0, dtype=np.int64)
        self.pens = np.zeros(0, dtype=np.int64)
        self.dates = np.zeros(0, dtype=np.float64)
        self.vals = np.zeros(0, dtype=np.float64)
        self._series: dict[str, np.ndarray] = {}     # "ao5", "mo3", "ao1000"... -> valore per solve

    def valid_for(self, n: int, millis: bool) -> bool:
        """Le statistiche descrivono `n` solve con questa precisione?"""
        return self.vals.size == n and self.millis == millis

    def recompute(self, solves, millis: bool):
        n = len(solves)
        self.set_arrays(np.fromiter((s.raw for s in solves), np.int64, n),
                        np.fromiter((s.penalty for s in solves), np.int64, n),
                        np.fromiter((getattr(s, "date", 0.0) for s in solves), np.float64, n), millis)

    def set_arrays(self, raws: np.ndarray, pens: np.ndarray, dates: np.ndarray, millis: bool):
        self.millis = millis
        self.raws, self.pens, self.dates = raws, pens, dates
        self.vals = solve_values(raws, pens, millis)
        self._series = {k: rolling_stat(self.vals, k, millis) for k in EAGER_KINDS}

    def copy(self) -> "SessionStats":
        c = SessionStats.__new__(SessionStats)
        c.__dict__.update(self.__dict__)
        c._series = dict(self._series)
        return c

    def series(self, kind: str) -> np.ndarray:
        """Valori per ogni solve: "single", "ao5", "ao50", "mo3"..."""
        if kind == "single":
            return self.vals
        r = self._series.get(kind)
        if r is None or r.size != self.vals.size:
            r = rolling_stat(self.vals, kind, self.millis)
            self._series[kind] = r
        return r

    # -- modifiche ------------------------------------------------------------------
    def append(self, solve):
        self.raws = np.append(self.raws, solve.raw)
        self.pens = np.append(self.pens, solve.penalty)
        self.dates = np.append(self.dates, getattr(solve, "date", 0.0))
        self.vals = np.append(self.vals, solve_value(solve.raw, solve.penalty, self.millis))
        m = self.vals.size
        for kind, r in list(self._series.items()):
            if r.size != m - 1:
                del self._series[kind]
                continue
            n = kind_size(kind)
            new = window_value(kind, self.vals[m - n:], self.millis) if m >= n else math.nan
            self._series[kind] = np.append(r, new)

    def update(self, i: int, solve):
        """Tempo o penalità della solve `i` cambiati: si ricalcolano solo le medie che la contengono."""
        self.raws = self.raws.copy()
        self.raws[i] = solve.raw
        self.pens = self.pens.copy()
        self.pens[i] = solve.penalty
        self.vals = self.vals.copy()
        self.vals[i] = solve_value(solve.raw, solve.penalty, self.millis)
        m = self.vals.size
        for kind, r in list(self._series.items()):
            if r.size != m:
                del self._series[kind]
                continue
            n = kind_size(kind)
            a, b = max(0, i - n + 1), min(m, i + n)
            lo = max(i, n - 1)                        # prima finestra che contiene la solve
            if lo >= b:
                continue
            part = rolling_stat(self.vals[a:b], kind, self.millis)
            out = r.copy()
            out[lo:b] = part[lo - a:]
            self._series[kind] = out

    def remove(self, i: int):
        """Solve `i` eliminata: le medie che terminano prima restano, le altre si ricalcolano."""
        self.raws = np.delete(self.raws, i)
        self.pens = np.delete(self.pens, i)
        self.dates = np.delete(self.dates, i)
        self.vals = np.delete(self.vals, i)
        self._recompute_tail(i, self.vals.size + 1)

    def insert(self, i: int, solve):
        """Solve rimessa in posizione `i` (annulla dell'eliminazione): come `remove`, si
        ricalcolano solo le medie che terminano da lì in poi."""
        self.raws = np.insert(self.raws, i, solve.raw)
        self.pens = np.insert(self.pens, i, solve.penalty)
        self.dates = np.insert(self.dates, i, getattr(solve, "date", 0.0))
        self.vals = np.insert(self.vals, i, solve_value(solve.raw, solve.penalty, self.millis))
        self._recompute_tail(i, self.vals.size - 1)

    def _recompute_tail(self, i: int, old_size: int):
        """Medie in cache dopo un cambio del numero di solve in posizione `i`."""
        for kind, r in list(self._series.items()):
            if r.size != old_size:
                del self._series[kind]
                continue
            a = max(0, i - kind_size(kind) + 1)
            tail = rolling_stat(self.vals[a:], kind, self.millis)
            self._series[kind] = np.concatenate([r[:i], tail[i - a:]])

    # -- interrogazioni -------------------------------------------------------------
    def count(self) -> int:
        return int(self.vals.size)

    def count_ok(self) -> int:
        return int(np.isfinite(self.vals).sum())

    def raw_total(self) -> int:
        """Somma dei tempi del timer (DNF compresi, senza i +2)."""
        return int(self.raws.sum())

    def mean(self) -> float:
        ok = self.vals[np.isfinite(self.vals)]
        if ok.size == 0:
            return math.nan if self.vals.size == 0 else math.inf
        return float(round_avg(float(ok.mean()), self.millis))

    def current(self, kind: str) -> float:
        """Valore attuale di "single", "mo3", "ao5", "ao50"..."""
        r = self.series(kind)
        return float(r[-1]) if r.size else math.nan

    def best(self, kind: str) -> tuple[float, int]:
        """Valore migliore e indice della solve in cui termina (-1 se non c'è ancora)."""
        r = self.series(kind)
        if r.size == 0 or np.all(np.isnan(r)):
            return math.nan, -1
        rr = np.where(np.isnan(r), np.inf, r)
        i = int(np.argmin(rr))
        return float(rr[i]), i

    def avg_current(self, n: int) -> float:
        return self.current(f"ao{n}")

    def avg_at(self, n: int, i: int) -> float:
        r = self.series(f"ao{n}")
        return float(r[i]) if 0 <= i < r.size else math.nan
