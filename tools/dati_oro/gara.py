"""Dati d'oro di `competition`: risultati WCA, cutoff, tempo limite, storico delle gare."""
import copy
import math

import numpy as np

from .base import enc, ms, write

from cstimerpro import competition as K  # noqa: E402
from cstimerpro import i18n  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402

NOW = 1_794_000_000.0


def attempt_cases():
    rng = np.random.default_rng(3001)
    raws = [0, 9, 10, 995, 12345, 57999, 58000, 58009, 59999, 60000, 119999, 598000, 599999, 600000, 600499, 600500, 601499,
            601500, 3599999, 3600000]
    raws += [int(x) for x in rng.integers(500, 700000, 60)]
    cases = []
    for raw in raws:
        for pen in (PEN_OK, PEN_PLUS2, PEN_DNF):
            for limit in (0, 60000, 600000, 602000):
                a = K.Attempt(raw, pen, "R U", NOW, "", limit)
                cases.append({"raw": raw, "penalty": pen, "limit": limit, "value": enc(a.value), "over_limit": a.over_limit})
    return cases


def random_values(rng, n, scale=15000, dnf=0.15, long_share=0.0):
    out = []
    for _ in range(n):
        if rng.random() < dnf:
            out.append(math.inf)
        elif rng.random() < long_share:
            out.append(float(int(rng.integers(590, 640)) * 1000 + (0 if rng.random() < 0.7 else int(rng.integers(0, 100)) * 10)))
        else:
            out.append(float(int(max(500, rng.normal(scale, scale * 0.15))) // 10 * 10))
    return [v if v < K.TEN_MINUTES or math.isinf(v) else float(math.floor(v / 1000 + 0.5) * 1000) for v in out]


def average_cases():
    rng = np.random.default_rng(3002)
    cases = []
    sets = [[12500.0, 11020.0, 13010.0, 14220.0, 11510.0], [600000.0, 601000.0, 602000.0, 603000.0, 590000.0],
            [599990.0, 600000.0, 600010.0, 1000.0, 900000.0], [10.0, 10.0, 20.0, 20.0, 20.0], [10.0, 20.0, 20.0, 20.0, 30.0],
            [599990.0, 599990.0, 600020.0, 0.0, math.inf], [601000.0, 599500.0, 600000.0, 0.0, math.inf]]
    for _ in range(200):
        sets.append(random_values(rng, 5, long_share=float(rng.choice([0.0, 0.0, 0.5, 1.0]))))
    for values in sets:
        cases.append({"values": [enc(v) for v in values], "average": enc(K.wca_average(values))})
    means = [[12340.0, 12350.0, 12360.0], [10.0, 10.0, 20.0], [600000.0, 600000.0, 599990.0], [600000.0, 601000.0, 600500.0],
             [12340.0, math.inf, 12360.0]]
    for _ in range(120):
        means.append(random_values(rng, 3, scale=90000, long_share=float(rng.choice([0.0, 0.5, 1.0]))))
    return cases, [{"values": [enc(v) for v in values], "mean": enc(K.wca_mean(values))} for values in means]


def round_cases():
    rng = np.random.default_rng(3003)
    cases = []
    for _ in range(400):
        fmt = str(rng.choice(["ao5", "bo3"]))
        n = int(rng.integers(0, K.ATTEMPTS[fmt] + 1))
        values = random_values(rng, n, dnf=0.25)
        cutoff = int(rng.choice([0, 0, 12000, 14000, 15000, 16000, 30000]))
        res = K.round_result(fmt, values, cutoff)
        cases.append({"fmt": fmt, "values": [enc(v) for v in values], "cutoff": cutoff,
                      "passed": K.cutoff_passed(fmt, values, cutoff), "finished": K.round_finished(fmt, values, cutoff),
                      "best": enc(res["best"]), "average": None if res["average"] is None else [enc(res["average"])],
                      "made_cutoff": bool(res["made_cutoff"])})
    return cases


def needed_cases():
    rng = np.random.default_rng(3004)
    cases = []
    for _ in range(300):
        values = random_values(rng, 4, dnf=0.2, long_share=float(rng.choice([0.0, 0.0, 0.0, 1.0])))
        bpa, wpa = K.bpa_wpa(values)
        row = {"values": [enc(v) for v in values], "bpa": enc(bpa), "wpa": enc(wpa), "needed": []}
        finite = [v for v in values if math.isfinite(v)]
        base = sum(finite) / len(finite) if finite else 15000.0
        for target in (int(base * 0.8) // 10 * 10, int(base * 0.95) // 10 * 10, int(base) // 10 * 10, int(base * 1.1) // 10 * 10,
                       int(base * 1.6) // 10 * 10, 10, 10 ** 9):
            need = K.needed_for(values, float(target))
            row["needed"].append([target, None if need is None else ("any" if math.isinf(need) else int(need))])
        cases.append(row)
    return cases


def text_cases():
    values = [None, math.nan, math.inf, 0.0, 10.0, 12340.0, 59990.0, 60000.0, 65210.0, 599990.0, 600000.0, 632000.0, 3600000.0,
              3723000.0, 36000000.0]
    formats = [{"value": enc(v), "sep": sep, "out": K.format_result(v, sep)} for v in values for sep in (".", ",")]
    rng = np.random.default_rng(3005)
    lines = []
    for _ in range(140):
        fmt = str(rng.choice(["ao5", "bo3"]))
        n = int(rng.integers(1, K.ATTEMPTS[fmt] + 1)) if rng.random() < 0.3 else K.ATTEMPTS[fmt]
        limit = int(rng.choice([0, 0, 17000, 600000]))
        cutoff = int(rng.choice([0, 0, 14000, 16000]))
        tie = rng.random() < 0.25
        attempts = []
        for i in range(n):
            raw = 12340 if tie and i % 2 == 0 else int(max(500, rng.normal(15000, 2500)))
            if rng.random() < 0.05:
                raw = int(rng.integers(590000, 700000))
            pen = int(rng.choice([PEN_OK] * 7 + [PEN_PLUS2, PEN_DNF, PEN_DNF]))
            attempts.append(K.Attempt(raw, pen, "R U", NOW + i, "", limit))
        sep = str(rng.choice([".", ","]))
        it = K.result_line("3x3", fmt, attempts, cutoff, sep)
        i18n.set_language("en")
        en = K.result_line("3x3", fmt, attempts, cutoff, sep)
        i18n.set_language("it")
        lines.append({"fmt": fmt, "cutoff": cutoff, "sep": sep, "attempts": [[a.raw, a.penalty, a.limit] for a in attempts],
                      "it": it, "en": en})
    return formats, lines


# -- storico delle gare dell'app Python -----------------------------------------------------

def attempt_doc(raw, pen=0, **extra):
    d = {"raw": raw, "penalty": pen, "scramble": "R U R'", "date": 1700000000.5, "extra": "", "limit": 0}
    d.update(extra)
    return d


def round_doc(rid="aaaaaaaaaaaa", **extra):
    d = {"id": rid, "date": 1700000100.25, "event": "333", "fmt": "ao5", "name": "Gara di prova", "round_name": "Primo turno",
         "competitor": "Alberto", "cutoff": 0, "limit": 600000,
         "attempts": [attempt_doc(12500, limit=600000), attempt_doc(11020, 2000, limit=600000), attempt_doc(13010, -1, limit=600000),
                      attempt_doc(14220, extra="E1", limit=600000), attempt_doc(11510, limit=600000)],
         "group": "A", "competitor_id": "2015ROSS01"}
    d.update(extra)
    return d


def without(d, *keys):
    return {k: v for k, v in d.items() if k not in keys}


def competition_docs():
    old_attempts = [without(attempt_doc(58500, 2000), "limit"), dict(without(attempt_doc(61000), "limit"), over_limit=True),
                    dict(without(attempt_doc(30000), "limit"), over_limit=True), dict(without(attempt_doc(30000), "limit"), over_limit=False),
                    without(attempt_doc(20000, -1), "limit", "extra")]
    return [
        {"rounds": [round_doc(), round_doc("bbbbbbbbbbbb", event="333bf", fmt="bo3", attempts=[attempt_doc(90000), attempt_doc(0, -1), attempt_doc(85000, 2000)])],
         "limits": {"333": [0, 600000], "444": [150000, 240000]}},
        {},
        {"rounds": []},
        {"rounds": [round_doc(), round_doc("cccccccccccc", challenge={"code": "x"}), round_doc("dddddddddddd", challenge=None),
                    round_doc("eeeeeeeeeeee", challenge="")], "received": {"a": 1}, "challenges": []},
        {"rounds": [round_doc(limit=60000, attempts=old_attempts)]},
        {"rounds": [without(round_doc(), "limit", "group", "competitor_id")]} if False else {"rounds": [without(round_doc(), "group", "competitor_id")]},
        {"rounds": [round_doc(attempts=[])]},
        {"rounds": [round_doc(), round_doc()]},
        {"limits": {"333": [0, 600000], "222": [0], "444": "no", "sq1": [1, 2, 3], "minx": [-1, 5], "pyram": [True, 5], "clock": [1.9, 2.9],
                    "skewb": [None, 5], "333oh": [10, 20]}},
        # rovinati
        [],
        "x",
        None,
        {"rounds": "no"},
        {"rounds": [5]},
        {"rounds": ["x"]},
        {"rounds": [without(round_doc(), "attempts")]},
        {"rounds": [without(round_doc(), "event")]},
        {"rounds": [without(round_doc(), "limit")]},
        {"rounds": [round_doc(attempts=[without(attempt_doc(1), "raw")])]},
        {"rounds": [round_doc(attempts=[without(attempt_doc(1), "date")])]},
        {"rounds": [round_doc(attempts=["x"])]},
        {"rounds": [round_doc(attempts=5)]},
        {"limits": []},
        {"limits": "x"},
    ]


def competition_case(doc):
    try:
        rounds, limits = K.parse_competitions(copy.deepcopy(doc))
    except K.DAMAGED:
        return {"doc": doc, "error": True}
    return {"doc": doc, "limits": {k: list(v) for k, v in limits.items()},
            "rounds": [{"id": r.id, "date": ms(r.date), "event": r.event, "fmt": r.fmt, "name": r.name, "round_name": r.round_name,
                        "competitor": r.competitor, "cutoff": r.cutoff, "limit": r.limit, "group": r.group,
                        "competitor_id": r.competitor_id,
                        "attempts": [[a.raw, a.penalty, a.scramble, ms(a.date), a.extra, a.limit, enc(a.value)] for a in r.attempts]}
                       for r in rounds]}


def export():
    averages, means = average_cases()
    formats, lines = text_cases()
    store = K.CompetitionStore.__new__(K.CompetitionStore)
    store.limits = {"333": [20000, 40000], "222": [0, 0], "444": "rotto", "sq1": [-5, 10]}
    events = ["333", "222", "444", "333bf", "333oh", "clock", "minx", "pyram", "skewb", "sq1", "333corners", "boh"]
    write("competition.json", {
        "attempts": attempt_cases(),
        "averages": averages,
        "means": means,
        "rounds": round_cases(),
        "needed": needed_cases(),
        "formats": formats,
        "lines": lines,
        "typical": [[e, list(K.TYPICAL_LIMITS.get(e, (0, 600_000)))] for e in events],
        "limits_for": [[e, list(store.limits_for(e))] for e in events],
        "saved_limits": {k: v for k, v in store.limits.items() if isinstance(v, list)},
        "history": [competition_case(d) for d in competition_docs()],
    })
