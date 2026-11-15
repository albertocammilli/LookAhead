"""Dati d'oro: ingressi e risultati dell'app Python, che il core in Rust deve riprodurre.

    .venv\\Scripts\\python.exe tools\\esporta_dati_oro.py

Scrive `lookahead/golden/*.json`. I dati sono sintetici e nascono da semi fissi: rilanciare lo
script deve dare gli stessi file (se cambiano, è cambiato il comportamento dell'app Python).
Nei JSON un DNF (infinito) è la stringa "DNF", un valore che manca (nan) è `null`, le date sono
millisecondi interi.
"""
import json
import math
import os
import sys

PROJECT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, PROJECT)
OUT = os.path.join(PROJECT, "lookahead", "golden")

import numpy as np  # noqa: E402

from cstimerpro import stats, timefmt  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402


def enc(v):
    """Valore di una statistica per il JSON."""
    if v is None:
        return None
    v = float(v)
    if math.isnan(v):
        return None
    if math.isinf(v):
        return "DNF"
    assert v == int(v), v
    return int(v)


def enc_array(a):
    return [enc(x) for x in np.asarray(a, dtype=np.float64).tolist()]


def write(name, data):
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, name)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
        f.write("\n")
    print(f"{name}: {os.path.getsize(path) / 1024:.0f} KB")


# -- timefmt --------------------------------------------------------------------------------

TEXTS = [
    "", " ", "5", "05", "50", "1234", "12345", "123456", "1234567", "123456789", "12.3", "12,3",
    "12.345", "12.3456", "12.3999", "1:23.45", "1:23,45", "1:02:03.4", "1:2:3", "10:00", "1:00:00",
    ".5", "5.", ".", ":", ":5", "1:", "1:.5", "1::5", "1:2:3:4", "12.3.4", "1.2,3", "abc", "12a",
    " 12 34 ", "0", "00", "000", "0.00", "0.001", "1 2", "12\t34", "-5", "+5", "5+", "1648+",
    "200+", "199+", "201+", "2.00+", "2.01+", "12.34+", "12.34 +", "+", "++", "1:00+", "dnf",
    "DNF", "DnF", "dnf(12.34)", "DNF (12.34)", "dnf  (1234)", "dnf()", "dnf( )", "dnf(abc)",
    "dnf(12.34", "dnf 12.34)", "1234dnf", "12.34 dnf", "12.34   DNF", "dnf12", "dnfdnf",
    "dnf(1)(2)", "x dnf", " dnf ", "dnf+", "12.34+dnf", "dnf(0)", "0dnf", "1e3", "1.5e3", "0x10",
    "99999999", "5959.99", "60.00", "3600", "1:60.00", "0:05", "00:00:01.5",
]


def timefmt_data():
    rng = np.random.default_rng(101)
    ms_list = [0, 1, 5, 9, 10, 15, 99, 100, 994, 995, 999, 1000, 9999, 59990, 59994, 59995, 59999,
               60000, 61234, 600000, 3599994, 3599995, 3599999, 3600000, 3661234, 36000000, 86399999]
    ms_list += [int(x) for x in rng.integers(0, 8_000_000, 120)]
    fmt = [{"ms": ms, "millis": millis, "sep": sep, "round_half": rh,
            "out": timefmt.format_ms(ms, millis, sep, rh)}
           for ms in ms_list for millis in (False, True) for sep in (".", ",") for rh in (False, True)]

    trunc = [{"ms": ms, "millis": millis, "out": timefmt.truncate(ms, millis)}
             for ms in ms_list for millis in (False, True)]

    pairs = [(0, 1), (5, 1), (14, 1), (15, 1), (25, 2), (35, 2), (45, 3), (12345, 1), (37035, 3),
             (37040, 3), (100, 3), (1, 3), (2, 3), (1, 2), (3, 2)]
    pairs += [(int(s), int(c)) for s, c in zip(rng.integers(0, 50_000_000, 300), rng.integers(1, 1001, 300))]
    # medie al confine dell'arrotondamento: somma = (10 q + 5) n, e un millesimo sopra e sotto
    for q, n in zip(rng.integers(1, 5000, 40).tolist(), rng.integers(1, 999, 40).tolist()):
        pairs += [((10 * q + 5) * n, n), ((10 * q + 5) * n - 1, n), ((10 * q + 5) * n + 1, n)]
    ravg = [{"sum": s, "count": c, "millis": millis, "out": timefmt.round_avg(s / c, millis)}
            for s, c in pairs for millis in (False, True)]

    solve = [{"raw": raw, "penalty": pen, "millis": millis, "sep": sep,
              "out": timefmt.format_solve(raw, pen, millis, sep)}
             for raw in ms_list[:40] for pen in (PEN_OK, PEN_PLUS2, PEN_DNF)
             for millis in (False, True) for sep in (".", ",")]

    values = [None, math.nan, math.inf, 0.0, 12345.0, 59999.0, 60000.0, 3723450.0]
    value = [{"value": enc(v), "millis": millis, "sep": sep, "out": timefmt.format_value(v, millis, sep)}
             for v in values for millis in (False, True) for sep in (".", ",")]

    spans = [None, math.inf, 0, 999, 1000, 59999, 60000, 61000, 3599999, 3600000, 3660000,
             7384000, 90000000]
    span = [{"ms": None if ms is None or not math.isfinite(ms) else int(ms), "seconds": sec,
             "out": timefmt.format_span(ms, sec)} for ms in spans for sec in (True, False)]

    pcts = [None, 0.0, 0.004, 0.005, 0.0051, 0.4, 0.5, 0.51, 1.5, 2.5, 3.5, 12.0, 12.345, 12.355,
            83.3333, 99.995, 100.0, 1234.5]
    pcts = pcts + [-p for p in pcts if p]
    pct = []
    for two in (False, True):
        timefmt.set_pct_decimals(two)
        pct += [{"value": v, "sign": sign, "symbol": symbol, "decimals": 2 if two else 0,
                 "out": timefmt.format_pct(v, sign, symbol)}
                for v in pcts for sign in (False, True) for symbol in (True, False)]
    timefmt.set_pct_decimals(False)

    parse = [{"text": t, "unit": unit, "out": timefmt.parse_time_text(t, unit)}
             for t in TEXTS for unit in ("cs", "s", "ms")]
    manual = []
    for t in TEXTS:
        for unit in ("cs", "s", "ms"):
            r = timefmt.parse_manual(t, unit)
            manual.append({"text": t, "unit": unit, "out": None if r is None else list(r)})

    return {"format_ms": fmt, "truncate": trunc, "round_avg": ravg, "format_solve": solve,
            "format_value": value, "format_span": span, "format_pct": pct,
            "parse_time_text": parse, "parse_manual": manual}


# -- stats ----------------------------------------------------------------------------------

KINDS = ["mo3", "mo5", "ao3", "ao5", "ao12", "ao25", "ao50", "ao100", "ao1000"]


class S:
    def __init__(self, raw, penalty, date):
        self.raw, self.penalty, self.date = int(raw), int(penalty), date


def make_session(rng, n, dnf=0.03, plus2=0.04, ties=False, mean=15000, sd=3000):
    if ties:
        raws = rng.choice(np.array([9990, 10000, 10010, 10020, 12340]), n)
    else:
        raws = np.clip(rng.normal(mean, sd, n), 400, None).astype(np.int64)
    u = rng.random(n)
    pens = np.where(u < dnf, PEN_DNF, np.where(u < dnf + plus2, PEN_PLUS2, PEN_OK)).astype(np.int64)
    raws = np.where((pens == PEN_DNF) & (rng.random(n) < 0.2), 0, raws)      # DNF senza tempo
    # date in ms crescenti, con qualche data ripetuta
    steps = rng.integers(0, 120_000, n)
    steps[rng.random(n) < 0.05] = 0
    dates = 1_700_000_000_000 + np.cumsum(steps)
    return raws.astype(np.int64), pens, dates.astype(np.int64)


def describe_session(name, raws, pens, dates, millis):
    st = stats.SessionStats()
    st.set_arrays(raws, pens, dates / 1000.0, millis)
    series = {k: enc_array(st.series(k)) for k in KINDS}
    best = {}
    for k in ["single"] + KINDS:
        v, i = st.best(k)
        best[k] = [enc(v), i]
    return {
        "name": name, "millis": millis, "raws": raws.tolist(), "pens": pens.tolist(),
        "dates": dates.tolist(), "vals": enc_array(st.vals), "series": series,
        "pb": {k: stats.pb_indices(st.series(k)).tolist() for k in ["single", "ao5", "ao12", "ao100"]},
        "best": best, "current": {k: enc(st.current(k)) for k in ["single"] + KINDS},
        "mean": enc(st.mean()), "count_ok": st.count_ok(), "raw_total": st.raw_total(),
    }


def stats_data():
    rng = np.random.default_rng(202)
    sessions = []
    for n in list(range(0, 14)) + [24, 25, 26, 49, 50, 51, 99, 100, 101]:
        for millis in (False, True):
            sessions.append(describe_session(f"piccola-{n}", *make_session(rng, n, dnf=0.12), millis))
    sessions.append(describe_session("pareggi", *make_session(rng, 400, ties=True), False))
    sessions.append(describe_session("pareggi-ms", *make_session(rng, 400, ties=True), True))
    sessions.append(describe_session("tanti-dnf", *make_session(rng, 300, dnf=0.35), False))
    sessions.append(describe_session("solo-dnf", *make_session(rng, 30, dnf=1.0), False))
    sessions.append(describe_session("senza-dnf", *make_session(rng, 300, dnf=0.0, plus2=0.0), True))
    sessions.append(describe_session("lenta", *make_session(rng, 200, mean=400_000, sd=90_000), False))
    sessions.append(describe_session("grande", *make_session(rng, 3200), False))
    sessions.append(describe_session("grande-ms", *make_session(rng, 2600), True))

    windows = []
    for n in (3, 4, 5, 12, 13, 20, 25, 50, 100, 101):
        for _ in range(6):
            raws, pens, _d = make_session(rng, n, dnf=float(rng.choice([0.0, 0.05, 0.3])))
            for millis in (False, True):
                vals = stats.solve_values(raws, pens, millis)
                windows.append({"millis": millis, "values": enc_array(vals),
                                "ao": enc(stats.average_of(vals, millis)),
                                "mo": enc(stats.window_value(f"mo{n}", vals, millis))})

    trims = [{"n": n, "k": stats.trim_count(n)} for n in list(range(3, 130)) + [200, 999, 1000, 1001, 100000]]
    return {"kinds": KINDS, "sessions": sessions, "windows": windows, "trim_count": trims}


def ops_data():
    """Modifiche una alla volta: dopo ognuna le medie in cache devono restare giuste."""
    rng = np.random.default_rng(303)
    cases = []
    kinds = ["mo3", "ao5", "ao12", "ao50"]
    for millis, n0, dnf in ((False, 0, 0.1), (False, 70, 0.1), (True, 70, 0.1), (False, 60, 0.4)):
        raws, pens, dates = make_session(rng, n0, dnf=dnf)
        st = stats.SessionStats()
        st.set_arrays(raws, pens, dates / 1000.0, millis)
        for k in kinds:
            st.series(k)
        steps = []
        last = int(dates[-1]) if n0 else 1_700_000_000_000
        for _ in range(90):
            m = st.count()
            choice = rng.random()
            raw = int(max(400, rng.normal(15000, 3000)))
            pen = int(rng.choice([PEN_OK, PEN_OK, PEN_OK, PEN_PLUS2, PEN_DNF]))
            if m == 0 or choice < 0.4:
                last += int(rng.integers(0, 60_000))
                st.append(S(raw, pen, last / 1000.0))
                op = {"op": "append", "raw": raw, "penalty": pen, "date": last}
            elif choice < 0.65:
                i = int(rng.integers(0, m))
                st.update(i, S(int(st.raws[i]) if rng.random() < 0.7 else raw, pen, 0.0))
                op = {"op": "update", "index": i, "raw": int(st.raws[i]), "penalty": pen}
            elif choice < 0.85:
                i = int(rng.integers(0, m))
                st.remove(i)
                op = {"op": "remove", "index": i}
            else:
                i = int(rng.integers(0, m + 1))
                date = int(rng.integers(1_600_000_000_000, 1_700_000_000_000))
                st.insert(i, S(raw, pen, date / 1000.0))
                op = {"op": "insert", "index": i, "raw": raw, "penalty": pen, "date": date}
            op["series"] = {k: enc_array(st._series[k]) for k in kinds}
            op["vals"] = enc_array(st.vals)
            op["dates"] = [round(d * 1000) for d in st.dates.tolist()]
            steps.append(op)
        cases.append({"millis": millis, "kinds": kinds, "raws": raws.tolist(), "pens": pens.tolist(),
                      "dates": dates.tolist(), "steps": steps})
    return {"cases": cases}


def ranks_data():
    rng = np.random.default_rng(404)
    cases = []
    for sizes, n, ties in (((0,), 5, False), ((3,), 5, False), ((40,), 5, False), ((40, 25, 60), 10, False),
                           ((80, 80), 10, True), ((200,), 1, True), ((30, 0, 30), 50, True), ((15,), 15, True)):
        pools = []
        for size in sizes:
            raws, pens, dates = make_session(rng, size, dnf=0.2, ties=ties)
            vals = stats.solve_values(raws, pens, False)
            if ties:
                dates = np.sort(rng.choice(dates, size)) if size else dates       # date ripetute
            pools.append((vals, dates))
        top = stats.best_values([(v, d / 1000.0) for v, d in pools], n)
        ranked = [stats.ranks_of(v, d / 1000.0, top).tolist() for v, d in pools]
        cases.append({"n": n,
                      "pools": [{"values": enc_array(v), "dates": d.tolist()} for v, d in pools],
                      "top": [[int(v) for v in top[0].tolist()], [round(d * 1000) for d in top[1].tolist()]],
                      "ranks": ranked})
    return {"cases": cases}


def main():
    write("timefmt.json", timefmt_data())
    write("stats.json", stats_data())
    write("stats_ops.json", ops_data())
    write("stats_ranks.json", ranks_data())


if __name__ == "__main__":
    main()
