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

# medie tenute sempre aggiornate (colonne della lista dei tempi, riquadri, ao100/ao1000
# costose da ricalcolare); le altre si calcolano su richiesta con `SessionStats.series`
AVG_SIZES = [5, 12, 100, 1000]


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
    """Cache delle statistiche di una sessione (aggiornamento incrementale)."""

    def __init__(self):
        self.millis = False
        self.vals = np.zeros(0)
        self.rolling: dict[int, np.ndarray] = {n: np.zeros(0) for n in AVG_SIZES}
        self._extra: dict[str, np.ndarray] = {}      # altre medie (ao50, mo3...) calcolate su richiesta

    def recompute(self, solves, millis: bool):
        self.millis = millis
        self.vals = np.array([solve_value(s.raw, s.penalty, millis) for s in solves], dtype=np.float64)
        self.rolling = {n: rolling_average(self.vals, n, millis) for n in AVG_SIZES}
        self._extra = {}

    def series(self, kind: str) -> np.ndarray:
        """Valori per ogni solve: "single", "ao5", "ao50", "mo3"..."""
        if kind == "single":
            return self.vals
        if kind.startswith("ao") and int(kind[2:]) in self.rolling:
            return self.rolling[int(kind[2:])]
        r = self._extra.get(kind)
        if r is None or r.size != self.vals.size:
            r = rolling_stat(self.vals, kind, self.millis)
            self._extra[kind] = r
        return r

    def append(self, solve):
        v = solve_value(solve.raw, solve.penalty, self.millis)
        self.vals = np.append(self.vals, v)
        m = self.vals.size
        for n in AVG_SIZES:
            new = math.nan
            if m >= n:
                new = average_of(self.vals[m - n:], self.millis)
            self.rolling[n] = np.append(self.rolling[n], new)
        # anche le altre medie già calcolate (mo3, ao25, ao50...) si allungano di un valore
        for kind, r in list(self._extra.items()):
            if r.size != m - 1:
                del self._extra[kind]
                continue
            n = kind_size(kind)
            new = window_value(kind, self.vals[m - n:], self.millis) if m >= n else math.nan
            self._extra[kind] = np.append(r, new)

    # -- interrogazioni -------------------------------------------------------------
    def count(self) -> int:
        return int(self.vals.size)

    def count_ok(self) -> int:
        return int(np.isfinite(self.vals).sum())

    def mean(self) -> float:
        ok = self.vals[np.isfinite(self.vals)]
        if ok.size == 0:
            return math.nan if self.vals.size == 0 else math.inf
        return float(round_avg(float(ok.mean()), self.millis))

    def single_current(self) -> float:
        return float(self.vals[-1]) if self.vals.size else math.nan

    def single_best(self) -> tuple[float, int]:
        if self.vals.size == 0:
            return math.nan, -1
        i = int(np.argmin(self.vals))
        return float(self.vals[i]), i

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

    def avg_best(self, n: int) -> tuple[float, int]:
        return self.best(f"ao{n}")

    def avg_at(self, n: int, i: int) -> float:
        r = self.rolling[n]
        return float(r[i]) if 0 <= i < r.size else math.nan

    def best_single_indices(self) -> set[int]:
        """Indici in cui il singolo è stato un PB al momento."""
        out = set()
        best = math.inf
        for i, v in enumerate(self.vals.tolist()):
            if v < best:
                best = v
                out.add(i)
        return out
