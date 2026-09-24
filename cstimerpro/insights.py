"""Frasi del Riepilogo: cosa dicono i dati (senza Qt).

Quattro famiglie:
- quando vai meglio: fascia oraria, ora, giorno della settimana, fine settimana, dopo una
  pausa di qualche giorno, ritmo tra una solve e l'altra;
- fatica e riscaldamento: prime solve di ogni seduta, dopo quante solve di fila rallenti,
  dopo un PB, dopo un DNF, dopo una solve andata male, giornate lunghe;
- progressi e previsioni: sub-X, previsione del prossimo traguardo, un anno fa, DNF,
  periodo migliore di sempre, da quanto resiste il PB;
- fasi e casi: dalla sessione a fasi (fase che costa di più, migliorata, incostante) e
  dall'allenamento (casi più lenti, casi mai fatti).

Le abitudini usano tutto lo storico dell'evento e confrontano ogni solve con il livello
del momento (ao100, o ao12 all'inizio: `analysis.relative_performance`), così i progressi
nel tempo non falsano il confronto. Una frase compare solo se la differenza è di almeno
MIN_EFFECT punti e il test (Welch, approssimazione normale) dà p < MAX_P: niente
coincidenze presentate come abitudini. I testi usano **grassetto**.
"""

from __future__ import annotations

import math
import re
from dataclasses import dataclass
from datetime import datetime, timedelta

import numpy as np

from . import analysis as A
from .stats import pb_indices
from .timefmt import format_pct

MIN_EFFECT = 1.5          # punti percentuali
MAX_P = 0.01
MIN_GROUP = 40            # solve minime in un gruppo
SITTING_GAP = 30 * 60     # oltre mezz'ora senza solve comincia una nuova seduta
PAUSE_DAYS = 2            # "dopo una pausa": almeno 2 giorni senza quell'evento

FAMILIES = {"when": "Quando vai meglio", "fatigue": "Fatica e riscaldamento",
            "progress": "Progressi e previsioni", "phases": "Fasi e casi"}
BANDS = ((0, 6, "di notte"), (6, 12, "la mattina"), (12, 18, "il pomeriggio"), (18, 24, "la sera"))
WEEKDAY_NAMES = ("il lunedì", "il martedì", "il mercoledì", "il giovedì", "il venerdì", "il sabato",
                 "la domenica")


@dataclass
class Insight:
    family: str
    text: str
    tone: str = "neutral"          # good | bad | neutral
    weight: float = 0.0            # importanza: effetto per radice del numero di solve


def _p_value(a: np.ndarray, b: np.ndarray) -> float:
    va, vb = a.var(ddof=1) / a.size, b.var(ddof=1) / b.size
    if va + vb <= 0:
        return 1.0
    t = abs(a.mean() - b.mean()) / math.sqrt(va + vb)
    return math.erfc(t / math.sqrt(2))


def compare(group: np.ndarray, rest: np.ndarray, min_n: int = MIN_GROUP) -> float | None:
    """Differenza delle medie (punti) se è abbastanza grande e affidabile, altrimenti None."""
    group, rest = group[np.isfinite(group)], rest[np.isfinite(rest)]
    if group.size < min_n or rest.size < min_n:
        return None
    diff = float(group.mean() - rest.mean())
    if abs(diff) < MIN_EFFECT or _p_value(group, rest) >= MAX_P:
        return None
    return diff


def relative(ed: A.EventData) -> np.ndarray:
    """Quanto ogni solve è più veloce (%) del livello del momento; nan se non si sa."""
    ref = ed.avgs.get("ao100", np.full(ed.n, np.nan)).copy()
    alt = ed.avgs.get("ao12", np.full(ed.n, np.nan))
    ref[~np.isfinite(ref)] = alt[~np.isfinite(ref)]
    out = np.full(ed.n, np.nan)
    ok = np.isfinite(ed.vals) & np.isfinite(ref) & (ref > 0)
    out[ok] = (ref[ok] - ed.vals[ok]) / ref[ok] * 100
    return out


def _pct(v: float) -> str:
    return "**" + format_pct(abs(v)) + "**"


def _weight(diff: float, n: int) -> float:
    return abs(diff) * math.sqrt(n)


# ============================================================================ quando vai meglio
def when_insights(ed: A.EventData, rel: np.ndarray) -> list[Insight]:
    out = []
    # fascia oraria: la migliore e la peggiore rispetto al resto
    bands = []
    for lo, hi, name in BANDS:
        m = (ed.hours >= lo) & (ed.hours < hi)
        d = compare(rel[m], rel[~m])
        if d is not None:
            bands.append((d, name, int(m.sum())))
    if bands:
        d, name, n = max(bands)
        if d > 0:
            out.append(Insight("when", f"Sei più veloce **{name}**: in media {_pct(d)} sotto il tuo livello "
                               f"del momento. Se puoi, tieni lì le sessioni che contano.", "good", _weight(d, n)))
        d, name, n = min(bands)
        if d < 0:
            out.append(Insight("when", f"{name.capitalize()} vai più piano ({_pct(d)} sopra il tuo livello): "
                               "qualche solve di riscaldamento in più ti aiuta.", "bad", _weight(d, n)))
    # l'ora migliore
    hours = []
    for h in range(24):
        m = ed.hours == h
        d = compare(rel[m], rel[~m], min_n=60)
        if d is not None and d > 0:
            hours.append((d, h, int(m.sum())))
    if hours:
        d, h, n = max(hours)
        out.append(Insight("when", f"La tua ora d'oro è **tra le {h} e le {h + 1}**: {_pct(d)} più veloce del "
                           "solito.", "good", _weight(d, n) * 0.8))
    # giorni della settimana
    days = []
    for wd in range(7):
        m = ed.weekdays == wd
        d = compare(rel[m], rel[~m])
        if d is not None:
            days.append((d, wd, int(m.sum())))
    if days:
        d, wd, n = max(days)
        if d > 0:
            out.append(Insight("when", f"**{WEEKDAY_NAMES[wd].capitalize()}** è il tuo giorno migliore: {_pct(d)} "
                               "più veloce del solito.", "good", _weight(d, n)))
        d, wd, n = min(days)
        if d < 0:
            out.append(Insight("when", f"**{WEEKDAY_NAMES[wd].capitalize()}** vai più piano ({_pct(d)} sopra il "
                               "tuo livello).", "bad", _weight(d, n)))
    weekend = ed.weekdays >= 5
    d = compare(rel[weekend], rel[~weekend])
    if d is not None:
        where = "nel fine settimana" if d > 0 else "nei giorni feriali"
        out.append(Insight("when", f"Vai meglio **{where}**: {_pct(d)} di differenza.", "neutral",
                           _weight(d, int(weekend.sum())) * 0.7))
    # dopo una pausa di qualche giorno
    after = _after_pause(ed)
    d = compare(rel[after], rel[~after], min_n=30)
    if d is not None:
        if d < 0:
            out.append(Insight("when", f"Dopo **qualche giorno di pausa** le prime solve sono più lente del "
                               f"{_pct(d)}: riprendi con calma, poi torni al tuo livello.", "bad",
                               _weight(d, int(after.sum()))))
        else:
            out.append(Insight("when", f"Dopo **qualche giorno di pausa** torni più veloce ({_pct(d)}): il riposo "
                               "ti fa bene.", "good", _weight(d, int(after.sum()))))
    # ritmo: tempo tra la fine di una solve e la fine della successiva, tolto il tempo della solve
    gap = np.full(ed.n, np.nan)
    if ed.n > 1:
        gap[1:] = np.diff(ed.dates) - ed.raws[1:] / 1000
    quick, calm = gap < 25, (gap > 60) & (gap < SITTING_GAP)
    d = compare(rel[calm], rel[quick])
    if d is not None:
        if d > 0:
            text = (f"Quando ti prendi **più di un minuto** tra una solve e l'altra vai meglio del {_pct(d)} "
                    "che con un ritmo serrato.")
        else:
            text = f"Con un **ritmo serrato** (meno di 25 s tra una solve e l'altra) vai meglio del {_pct(d)}."
        out.append(Insight("when", text, "neutral", _weight(d, int(min(calm.sum(), quick.sum())))))
    return out


def _sittings(ed: A.EventData) -> tuple[np.ndarray, np.ndarray]:
    """Per ogni solve: numero della seduta e posizione nella seduta (da 1)."""
    if ed.n == 0:
        return np.zeros(0, dtype=np.int64), np.zeros(0, dtype=np.int64)
    new = np.ones(ed.n, dtype=bool)
    new[1:] = np.diff(ed.dates) > SITTING_GAP
    sitting = np.cumsum(new) - 1
    starts = np.flatnonzero(new)
    pos = np.arange(ed.n) - starts[sitting] + 1
    return sitting, pos


def _after_pause(ed: A.EventData, first: int = 10) -> np.ndarray:
    """Le prime `first` solve dopo almeno PAUSE_DAYS giorni senza solve dell'evento."""
    out = np.zeros(ed.n, dtype=bool)
    if ed.n < 2:
        return out
    back = np.flatnonzero(np.diff(ed.dates) > PAUSE_DAYS * 86400) + 1
    for i in back.tolist():
        out[i:i + first] = True
    return out


# ============================================================================ fatica e riscaldamento
FATIGUE_BINS = ((26, 50), (51, 100), (101, 200), (201, 10 ** 9))


def fatigue_insights(ed: A.EventData, rel: np.ndarray) -> list[Insight]:
    out = []
    _sit, pos = _sittings(ed)
    warm = pos <= 5
    steady = (pos > 5) & (pos <= 25)
    d = compare(rel[warm], rel[steady])
    if d is not None and d < 0:
        out.append(Insight("fatigue", f"Le **prime 5 solve** di ogni seduta sono più lente del {_pct(d)}: fai "
                           "qualche solve di riscaldamento prima di quelle che contano.", "bad",
                           _weight(d, int(warm.sum()))))
    elif d is not None:
        out.append(Insight("fatigue", f"Parti subito forte: le **prime 5 solve** di ogni seduta sono più veloci "
                           f"del {_pct(d)}.", "good", _weight(d, int(warm.sum()))))
    for lo, hi in FATIGUE_BINS:
        m = (pos >= lo) & (pos <= hi)
        d = compare(rel[m], rel[steady])
        if d is None:
            continue
        if d < 0:
            out.append(Insight("fatigue", f"Dopo circa **{lo - 1} solve di fila** rallenti del {_pct(d)}: una pausa "
                               "di qualche minuto ti rimette in forma.", "bad", _weight(d, int(m.sum()))))
        else:
            out.append(Insight("fatigue", f"Nelle sedute lunghe entri in ritmo: dopo **{lo - 1} solve di fila** vai "
                               f"meglio del {_pct(d)}.", "good", _weight(d, int(m.sum()))))
        break
    # dopo un PB singolo, dopo un DNF, dopo una solve andata male (le 5 / la solve successive)
    pbs = pb_indices(ed.vals)
    for name, idx, span in (("un **PB**", pbs, 5), ("un **DNF**", np.flatnonzero(np.isinf(ed.vals)), 1),
                            ("una **solve andata male**", np.flatnonzero(rel < -20), 1)):
        m = np.zeros(ed.n, dtype=bool)
        for i in idx.tolist():
            m[i + 1:i + 1 + span] = True
        d = compare(rel[m], rel[~m], min_n=30 if span == 1 else 20)
        if d is None:
            continue
        if span == 5:
            which, slow, fast, tip = ("le 5 solve successive sono", "più lente", "più veloci",
                                      "l'emozione conta, respira")
        else:
            which, slow, fast, tip = ("la solve successiva è", "più lenta", "più veloce",
                                      "prenditi qualche secondo prima di ripartire")
        if d < 0:
            out.append(Insight("fatigue", f"Dopo {name} {which} {slow} del {_pct(d)}: {tip}.", "bad",
                               _weight(d, int(m.sum()))))
        else:
            out.append(Insight("fatigue", f"Dopo {name} {which} {fast} del {_pct(d)}: non ti lasci condizionare.",
                               "good", _weight(d, int(m.sum()))))
    # giornate lunghe
    if ed.n:
        uniq, inv, counts = np.unique(ed.days, return_inverse=True, return_counts=True)
        per_day = counts[inv]
        long_days, short_days = per_day >= 100, per_day < 30
        d = compare(rel[long_days], rel[short_days])
        if d is not None:
            better = "meglio" if d > 0 else "peggio"
            out.append(Insight("fatigue", f"Nelle **giornate da 100 solve o più** vai {better} ({_pct(d)}) che in "
                               "quelle brevi.", "good" if d > 0 else "bad", _weight(d, int(long_days.sum())) * 0.7))
    return out


# ============================================================================ progressi e previsioni
def milestone(mean_ms: float) -> float:
    """Prossimo traguardo tondo sotto la media: sub-13, sub-30, sub-1:30..."""
    step = 1000 if mean_ms < 60_000 else 5000 if mean_ms < 180_000 else 10_000
    x = math.floor(mean_ms / step) * step
    return x - step if x >= mean_ms else x


def sub_label(x: float, fmt) -> str:
    """"sub-13", "sub-1:30" (senza i centesimi a zero)."""
    return "sub-" + re.sub(r"[.,]0+$", "", fmt(x))


def progress_insights(ed: A.EventData, kind: str, start: datetime, millis: bool, fmt, now=None) -> list[Insight]:
    now = now or datetime.now()
    end = A.shift_period(kind, start, 1)
    m = ed.mask(start.timestamp(), end.timestamp())
    base = A.baseline_mask(ed, kind, start)
    out = []
    ok = ed.vals[m][np.isfinite(ed.vals[m])]
    if ok.size >= 20:
        x = milestone(float(ok.mean()))
        label = sub_label(x, fmt)
        share = float((ed.vals[m] < x).mean() * 100)
        base_vals = ed.vals[base]
        if base_vals.size >= 20:
            before = float((base_vals < x).mean() * 100)
            if abs(share - before) >= 3:
                tone = "good" if share > before else "bad"
                out.append(Insight("progress", f"Il **{format_pct(share)}** delle solve del periodo è **{label}** "
                                   f"(prima era il {format_pct(before)}).", tone, abs(share - before)))
    # previsione: pendenza delle medie mensili
    rows = A.group_stats(ed, "month", millis)
    slope = A.monthly_slope(rows)
    recent = ed.vals[ed.mask((now - timedelta(days=30)).timestamp(), now.timestamp() + 1)]
    recent = recent[np.isfinite(recent)]
    if math.isfinite(slope) and slope < 0 and recent.size >= 30:
        cur = float(recent.mean())
        x = milestone(cur)
        months = (cur - x) / -slope
        if 0.25 <= months <= 36:
            when = (f"circa **{round(months * 4.35)} settimane**" if months < 2 else f"circa **{round(months)} mesi**")
            label = sub_label(x, fmt)
            out.append(Insight("progress", f"A questo ritmo arriverai a una media **{label}** tra {when} "
                               f"(stai migliorando di {fmt(-slope)} al mese).", "good", 6.0))
    elif math.isfinite(slope) and slope > 0 and recent.size >= 30:
        out.append(Insight("progress", f"Negli ultimi mesi la media sale di **{fmt(slope)} al mese**: prova a "
                           "cambiare qualcosa nell'allenamento (casi, fasi, ritmo).", "bad", 5.0))
    # un anno fa, stesso periodo
    if kind in ("week", "month", "year") and ok.size >= 20:
        leap_day = start.month == 2 and start.day == 29
        ago_start = start - timedelta(days=365) if leap_day else start.replace(year=start.year - 1)
        ago = ed.vals[ed.mask(ago_start.timestamp(), A.shift_period(kind, ago_start, 1).timestamp())]
        ago = ago[np.isfinite(ago)]
        if ago.size >= 20:
            diff = float(ago.mean() - ok.mean())
            word = "più veloce" if diff > 0 else "più lento"
            out.append(Insight("progress", f"Rispetto a un anno fa sei **{word} di {fmt(abs(diff))}** "
                               f"({format_pct(diff / ago.mean() * 100)}).", "good" if diff > 0 else "bad",
                               abs(diff) / ago.mean() * 100))
    # DNF
    if m.sum() >= 30 and base.sum() >= 30:
        dnf_now = float(np.isinf(ed.vals[m]).mean() * 100)
        dnf_before = float(np.isinf(ed.vals[base]).mean() * 100)
        if abs(dnf_now - dnf_before) >= 2 and abs(dnf_now - dnf_before) >= 0.3 * max(dnf_now, dnf_before):
            word = "scesi" if dnf_now < dnf_before else "saliti"
            out.append(Insight("progress", f"I DNF sono {word} al **{format_pct(dnf_now)}** (prima "
                               f"{format_pct(dnf_before)}).", "good" if dnf_now < dnf_before else "bad",
                               abs(dnf_now - dnf_before)))
    # periodo migliore di sempre
    if ok.size >= 30 and kind != "day":
        rows_k = A.group_stats(ed, kind, millis)
        others = [r["mean"] for r in rows_k if r["ok"] >= 30 and r["ts"] != start.timestamp()]
        if others and ok.mean() < min(others):
            name = {"week": "la tua settimana migliore", "month": "il tuo mese migliore",
                    "year": "il tuo anno migliore"}[kind]
            out.append(Insight("progress", f"È **{name} di sempre** per media.", "good", 8.0))
    # da quanto resiste il PB singolo
    pbs = pb_indices(ed.vals)
    if pbs.size and start <= now < end:
        days = (now.timestamp() - float(ed.dates[pbs[-1]])) / 86400
        if days >= 30:
            out.append(Insight("progress", f"Il tuo PB singolo ({fmt(float(ed.vals[pbs[-1]]))}) resiste da "
                               f"**{int(days)} giorni**: i singoli dipendono anche dalla fortuna, la media dice "
                               "di più.", "neutral", 2.0))
    return out


# ============================================================================ fasi e casi
def phase_insights(names: list[str], splits: np.ndarray, dates: np.ndarray, start: float, end: float,
                   fmt) -> list[Insight]:
    """`splits`: una riga per solve a fasi valida (durate in ms), stesse colonne di `names`."""
    out = []
    if splits.shape[0] < 20:
        return out
    means = splits.mean(axis=0)
    share = means / means.sum() * 100
    k = int(np.argmax(share))
    out.append(Insight("phases", f"La fase che ti costa di più è **{names[k]}**: il **{format_pct(share[k])}** del "
                       "tempo di una solve.", "neutral", 5.0))
    cv = splits.std(axis=0, ddof=1) / means * 100
    k = int(np.argmax(cv))
    out.append(Insight("phases", f"La fase più incostante è **{names[k]}** (±{fmt(float(splits[:, k].std(ddof=1)))}): "
                       "è lì che conviene allenarsi.", "neutral", 3.0))
    now_m, before_m = (dates >= start) & (dates < end), dates < start
    if now_m.sum() >= 15 and before_m.sum() >= 15:
        a, b = splits[now_m].mean(axis=0), splits[before_m].mean(axis=0)
        change = (b - a) / b * 100
        k = int(np.argmax(change))
        if change[k] >= 5:
            out.append(Insight("phases", f"**{names[k]}** è migliorata del {_pct(change[k])} ({fmt(float(b[k]))} → "
                               f"{fmt(float(a[k]))}).", "good", change[k]))
        k = int(np.argmin(change))
        if change[k] <= -5:
            out.append(Insight("phases", f"**{names[k]}** è peggiorata del {_pct(change[k])} ({fmt(float(b[k]))} → "
                               f"{fmt(float(a[k]))}).", "bad", -change[k]))
    return out


def case_insights(set_name: str, case_means: dict[str, tuple[float, int]], names: dict[str, str],
                  selected: int, fmt) -> list[Insight]:
    """`case_means`: caso -> (media, numero di solve); `selected`: casi scelti nell'allenamento."""
    out = []
    enough = {c: v for c, v in case_means.items() if v[1] >= 3 and math.isfinite(v[0])}
    if len(enough) >= 3:
        avg = sum(m for m, _ in enough.values()) / len(enough)
        slow = sorted(enough.items(), key=lambda kv: -kv[1][0])[:3]
        listed = ", ".join(f"**{names.get(c, c)}** ({fmt(m)})" for c, (m, _) in slow)
        out.append(Insight("phases", f"{set_name}: i casi più lenti sono {listed}, contro una media di {fmt(avg)}. "
                           "Ripassa questi.", "bad", 4.0))
    missing = selected - len(case_means)
    if missing > 0 and case_means:
        out.append(Insight("phases", f"{set_name}: non hai ancora fatto **{missing}** dei casi scelti.",
                           "neutral", 1.0))
    return out


def special_insights(views, event: str, start: float, end: float, fmt) -> list[Insight]:
    """Fasi e casi dell'evento, dalle sessioni a fasi e di allenamento (`model.SessionView`)."""
    from .cases import CASES, SET_NAMES, case_means
    out = []
    phase_views = sorted((v for v in views if v.event == event and v.kind == "phases" and v.phases),
                         key=lambda v: v.used)
    if phase_views:
        names = list(phase_views[-1].phases)          # fasi della sessione usata più di recente
        rows, dates = [], []
        for v in phase_views:
            if list(v.phases) == names:
                ok = np.isfinite(v.splits).all(axis=1) & np.isfinite(v.stats.vals)
                rows.append(v.splits[ok])
                dates.append(v.stats.dates[ok])
        out += phase_insights(names, np.concatenate(rows), np.concatenate(dates), start, end, fmt)
    for v in views:
        if v.event != event or v.kind != "training" or not v.cases:
            continue
        means = case_means(v.cases, v.stats.vals)
        set_name = SET_NAMES.get(v.training.get("set", ""), "Allenamento")
        out += case_insights(set_name, means, {c: CASES[c].name for c in means}, len(v.training.get("cases", [])),
                             fmt)
    return out


def habits(ed: A.EventData) -> list[Insight]:
    """Le abitudini (tutto lo storico): quando vai meglio, fatica e riscaldamento."""
    rel = relative(ed)
    return when_insights(ed, rel) + fatigue_insights(ed, rel)
