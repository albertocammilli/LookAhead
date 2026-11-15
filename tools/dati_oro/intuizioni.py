"""Dati d'oro di `insights`: le frasi del Riepilogo.

Le sessioni sono costruite con abitudini vere (più veloce la sera, più lento a freddo...) perché
le frasi compaiano; una terza è senza abitudini e non ne deve far comparire. Vanno esportati
su un PC con il fuso dell'Italia.
"""
import importlib
import math
from datetime import date, datetime, timedelta

import numpy as np

from .analisi import check_timezone
from .base import ms, write

from cstimerpro import analysis as an  # noqa: E402
from cstimerpro import i18n, timefmt  # noqa: E402
from cstimerpro import insights as ins  # noqa: E402
from cstimerpro.model import Session, Solve  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402


def fmt(v):
    return timefmt.format_value(v, False, ".")


def simulate(seed, days, effects, level=(17000, 13000), dnf=(0.03, 0.03), per_day=(1, 3), size=(8, 60), first=date(2025, 6, 2)):
    """Sedute simulate: ogni tempo è il livello del momento per gli effetti delle abitudini."""
    rng = np.random.default_rng(seed)
    s = Session(name=f"abitudini {seed}", event="333")
    last_stamp, was_dnf, was_bad, since_pb, best = None, False, False, 99, math.inf
    for d in range(days):
        if rng.random() < effects.get("skip", 0.3):
            continue
        day = first + timedelta(days=d)
        base = level[0] + (level[1] - level[0]) * d / days
        big = rng.random() < effects.get("big_days", 0.0)
        sittings = int(rng.integers(per_day[0], per_day[1] + 1)) + (2 if big else 0)
        hours = np.sort(rng.choice(np.arange(7, 24), size=min(sittings, 17), replace=False))
        in_day = 0
        for h in hours.tolist():
            t = datetime(day.year, day.month, day.day, h, int(rng.integers(0, 20))).timestamp()
            count = int(rng.integers(size[0], size[1] + 1)) * (3 if big else 1)
            for k in range(count):
                calm = rng.random() < 0.35
                idle = float(rng.integers(61, 200)) if calm else float(rng.integers(5, 25))
                factor = 1.0
                factor += effects.get("band", {}).get(h // 6, 0.0)
                factor += effects.get("weekday", {}).get(day.weekday(), 0.0)
                factor += effects.get("hour", {}).get(h, 0.0)
                if k < 5:
                    factor += effects.get("warm", 0.0)
                if k >= 30:
                    factor += effects.get("tired", 0.0)
                if last_stamp is not None and t - last_stamp > 2 * 86400 or (k < 10 and effects.get("_paused")):
                    factor += effects.get("pause", 0.0)
                if was_dnf:
                    factor += effects.get("after_dnf", 0.0)
                if was_bad:
                    factor += effects.get("after_bad", 0.0)
                if since_pb < 5:
                    factor += effects.get("after_pb", 0.0)
                if calm:
                    factor += effects.get("calm", 0.0)
                if big and in_day > 60:
                    factor += effects.get("long_day", 0.0)
                raw = int(max(900, base * factor * rng.normal(1.0, 0.11)))
                if k == 0:
                    effects["_paused"] = last_stamp is not None and t - last_stamp > 2 * 86400
                t += idle + raw / 1000.0
                share = dnf[0] + (dnf[1] - dnf[0]) * d / days
                u = rng.random()
                pen = PEN_DNF if u < share else (PEN_PLUS2 if u < share + 0.03 else PEN_OK)
                s.solves.append(Solve(raw, pen, "", round(t, 3)))
                was_dnf = pen == PEN_DNF
                was_bad = raw > base * 1.25
                since_pb = 0 if pen != PEN_DNF and raw < best else since_pb + 1
                if pen != PEN_DNF:
                    best = min(best, raw)
                last_stamp = t
                in_day += 1
    effects.pop("_paused", None)
    return s


FIRST = {
    "skip": 0.35, "big_days": 0.06,
    "band": {3: -0.05, 1: 0.04}, "weekday": {6: 0.06, 2: -0.05}, "hour": {20: -0.03},
    "warm": 0.07, "tired": 0.05, "pause": 0.06, "after_dnf": 0.08, "after_bad": 0.05, "after_pb": 0.05,
    "calm": -0.04, "long_day": 0.05,
}
OPPOSITE = {
    "skip": 0.35, "big_days": 0.06,
    "band": {1: -0.05, 3: 0.04}, "weekday": {5: -0.05, 6: -0.05, 0: 0.05},
    "warm": -0.06, "tired": -0.05, "pause": -0.06, "after_dnf": -0.07, "after_bad": -0.06, "after_pb": -0.05,
    "calm": 0.04, "long_day": -0.05,
}
NONE = {"skip": 0.35}


def rows(found):
    return [[i.family, i.text, i.tone, float(i.weight)] for i in found]


def session_cases():
    datasets = [
        ("abitudini", simulate(2001, 530, dict(FIRST), dnf=(0.06, 0.02))),
        ("al contrario", simulate(2002, 530, dict(OPPOSITE), level=(13000, 16500), dnf=(0.02, 0.07))),
        ("nessuna", simulate(2003, 300, dict(NONE), level=(15000, 15000))),
        ("poche", simulate(2004, 12, dict(FIRST), per_day=(1, 1), size=(3, 6))),
    ]
    periods = [("month", datetime(2026, 11, 1), datetime(2026, 11, 13, 18, 30)), ("week", datetime(2026, 11, 9), datetime(2026, 11, 13, 18, 30)),
               ("year", datetime(2026, 1, 1), datetime(2026, 11, 13, 18, 30)), ("day", datetime(2026, 11, 13), datetime(2026, 11, 13, 18, 30)),
               ("month", datetime(2026, 10, 1), datetime(2026, 11, 13, 18, 30)), ("month", datetime(2026, 6, 1), datetime(2026, 11, 13, 18, 30)),
               ("month", datetime(2026, 11, 1), datetime(2027, 3, 1, 9, 0)), ("week", datetime(2024, 2, 26), datetime(2026, 11, 13, 18, 30))]

    def compute(module, decimals):
        timefmt.set_pct_decimals(decimals == 2)
        try:
            out = []
            for _name, session in datasets:
                ed = an.collect([session], False).get("333")
                if ed is None:
                    out.append({"habits": [], "progress": [[] for _ in periods]})
                    continue
                out.append({"habits": rows(module.habits(ed)),
                            "progress": [rows(module.progress_insights(ed, kind, start, False, fmt, now)) for kind, start, now in periods]})
            return out
        finally:
            timefmt.set_pct_decimals(False)

    italian = compute(ins, 0)
    italian2 = compute(ins, 2)
    i18n.set_language("en")
    module = importlib.reload(ins)
    try:
        english = compute(module, 0)
    finally:
        i18n.set_language("it")
        importlib.reload(ins)
    return {
        "periods": [[kind, start.date().isoformat(), now.isoformat()] for kind, start, now in periods],
        "datasets": [{"name": name, "solves": [[x.raw, x.penalty, ms(x.date)] for x in session.solves],
                      "it": it, "it_2_decimals": it2, "en": en}
                     for (name, session), it, it2, en in zip(datasets, italian, italian2, english)],
    }


def small_cases():
    rng = np.random.default_rng(2005)
    compares = []
    for n_a, n_b, shift, sd, min_n in ((39, 500, 5.0, 10.0, 40), (40, 40, 5.0, 10.0, 40), (300, 300, 1.4, 5.0, 40), (300, 300, 1.6, 5.0, 40),
                                       (300, 300, 3.0, 40.0, 40), (60, 2000, -4.0, 9.0, 40), (30, 30, 8.0, 6.0, 30), (25, 500, 8.0, 6.0, 20),
                                       (50, 50, 0.0, 0.0, 40), (50, 50, 2.0, 0.0, 40)):
        a = rng.normal(shift, sd, n_a)
        b = rng.normal(0.0, sd, n_b)
        if n_a > 45:
            a[:3] = math.nan
        d = ins.compare(a, b, min_n)
        compares.append({"group": [None if math.isnan(x) else x for x in a.tolist()], "rest": b.tolist(), "min_n": min_n, "out": d})
    means = [0.0, 999.0, 1000.0, 1000.5, 12999.9, 13000.0, 13000.1, 59999.0, 60000.0, 61234.0, 64999.0, 65000.0, 179999.0, 180000.0,
             185000.0, 190000.0, 600000.0]
    milestones = [[m, ins.milestone(m), ins.sub_label(ins.milestone(m), fmt)] for m in means]
    labels = [[x, ins.sub_label(x, fmt)] for x in (13000.0, 13500.0, 13050.0, 90000.0, 90500.0, 3600000.0, 100.0, 0.0)]

    def cases(module):
        out = []
        names = {"pll_Ua": "Ua", "pll_T": "T", "pll_Z": "Z", "pll_H": "H", "pll_Y": "Y"}
        for label, case_means, selected in (
                ("tre lenti", {"pll_Ua": (2500.4, 5), "pll_T": (3100.0, 3), "pll_Z": (2900.9, 12), "pll_H": (1800.0, 7), "pll_Y": (3100.0, 4)}, 5),
                ("mancano", {"pll_Ua": (2500.0, 5), "pll_T": (3100.0, 3), "pll_Z": (2900.0, 12)}, 21),
                ("pochi", {"pll_Ua": (2500.0, 2), "pll_T": (3100.0, 3), "pll_Z": (math.inf, 12), "pll_H": (1800.0, 3)}, 4),
                ("due", {"pll_Ua": (2500.0, 5), "pll_T": (3100.0, 3)}, 2),
                ("niente", {}, 10),
                ("senza nome", {"x1": (2500.0, 5), "x2": (3100.0, 3), "x3": (2900.0, 12)}, 2)):
            found = module.case_insights("PLL", case_means, names, selected, fmt)
            out.append({"label": label, "selected": selected,
                        "cases": [[c, names.get(c, c), None if math.isinf(m) else m, n] for c, (m, n) in case_means.items()],
                        "out": rows(found)})
        return out

    italian = cases(ins)
    i18n.set_language("en")
    module = importlib.reload(ins)
    try:
        english = cases(module)
        families = dict(module.FAMILIES)
    finally:
        i18n.set_language("it")
        importlib.reload(ins)
    for it, en in zip(italian, english):
        it["out_en"] = en["out"]
    return {"compare": compares, "milestones": milestones, "labels": labels, "cases": italian,
            "families": {"it": dict(ins.FAMILIES), "en": families}}


def special_cases():
    """Frasi sui casi dalle sessioni di Algorithm trainer di un evento."""
    from cstimerpro.model import KIND_TRAINING, SessionView, Solve

    rng = np.random.default_rng(2006)

    def training(name, event, set_, chosen, plan, kind=KIND_TRAINING):
        """`plan`: (caso, quante solve, media, quanti DNF)."""
        s = Session(name=name, event=event)
        s.kind = kind
        s.training = {"set": set_, "cases": list(chosen)}
        order = [c for c, n, _mean, _dnf in plan for _ in range(n)]
        dnfs = {c: d for c, _n, _mean, d in plan}
        means = {c: m for c, _n, m, _d in plan}
        rng.shuffle(order)
        stamp = datetime(2026, 9, 1, 18, 0).timestamp()
        for c in order:
            stamp += 20
            dnf = dnfs[c] > 0
            dnfs[c] -= dnf
            plus = rng.random() < 0.1
            solve = Solve(int(means[c] + rng.integers(-300, 300)), -1 if dnf else 2000 if plus else 0, "", stamp)
            solve.case = c
            s.add_solve(solve)
        return s

    pll = ["pll_Ua", "pll_Ub", "pll_H", "pll_Z", "pll_T", "pll_Y", "pll_Aa"]
    sessions = [
        training("PLL lenti", "333", "pll", pll,
                 [("pll_Ua", 6, 2400, 1), ("pll_Ub", 5, 2100, 0), ("pll_H", 4, 1700, 0), ("pll_Z", 7, 3300, 2), ("pll_T", 3, 2900, 3),
                  ("pll_Y", 2, 4000, 0), ("boh", 4, 9000, 0), ("", 3, 500, 0)]),
        training("OLL pochi", "333", "oll", ["oll_1", "oll_2", "oll_27", "oll_26"], [("oll_27", 9, 1500, 0), ("oll_26", 2, 1600, 0)]),
        training("COLL vuota", "333", "coll", ["coll_S_B"], []),
        training("CLL", "222", "cll", ["cll_S_B", "cll_PBL_Adj", "cll_PBL_Diag", "cll_H_U", "cll_T_U"],
                 [("cll_S_B", 4, 2200, 0), ("cll_PBL_Adj", 5, 3100, 0), ("cll_PBL_Diag", 6, 2800, 1), ("cll_H_U", 3, 1900, 0)]),
        training("set sconosciuto", "333", "boh", pll, [("pll_Ua", 3, 2400, 0), ("pll_Ub", 3, 2100, 0), ("pll_H", 3, 1700, 0)]),
        training("senza set", "333oh", "", [], [("zbll_T1_3", 4, 5200, 0), ("zbll_T1_4", 4, 6100, 0), ("zbll_PLL_H", 5, 4000, 0)]),
        training("normale con i casi", "333", "pll", pll, [("pll_Ua", 4, 2400, 0), ("pll_Ub", 4, 2100, 0), ("pll_H", 4, 1700, 0)],
                 kind="normal"),
    ]
    events = ["333", "222", "333oh", "444"]

    def compute(module, millis):
        views = []
        for s in sessions:
            v = SessionView.of(s, millis)
            if s.kind != KIND_TRAINING:                      # una sessione normale non porta i casi
                v.cases, v.training = tuple(x.case for x in s.solves), dict(s.training)
            views.append(v)
        return {e: rows(module.special_insights(views, e, 0.0, 0.0, fmt)) for e in events}

    italian = compute(ins, False)
    from cstimerpro import cases as cases_module
    i18n.set_language("en")
    importlib.reload(cases_module)
    module = importlib.reload(ins)
    try:
        english = compute(module, False)
    finally:
        i18n.set_language("it")
        importlib.reload(cases_module)
        importlib.reload(ins)
    return {"special": {
        "sessions": [{"name": s.name, "event": s.event, "kind": s.kind, "set": s.training["set"], "chosen": s.training["cases"],
                      "solves": [[x.raw, x.penalty, ms(x.date), x.case] for x in s.solves]} for s in sessions],
        "it": italian, "en": english}}


def export():
    check_timezone()
    data = session_cases()
    data.update(small_cases())
    data.update(special_cases())
    for d in data["datasets"]:
        print(f"  {d['name']}: {len(d['solves'])} solve, {len(d['it']['habits'])} abitudini, "
              f"{sum(len(p) for p in d['it']['progress'])} frasi sui progressi")
    write("insights.json", data)
