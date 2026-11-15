"""Dati d'oro di `analysis`.

Giorni, settimane e mesi seguono l'ora locale: questi dati vanno esportati su un PC con il fuso
dell'Italia (i test in Rust li rileggono con `Europe/Rome`, qualunque sia il fuso del PC).
"""
import math
from datetime import date, datetime, timedelta, timezone

import numpy as np

from .base import enc, enc_array, ms, write

from cstimerpro import analysis as an  # noqa: E402
from cstimerpro import stats  # noqa: E402
from cstimerpro.model import KIND_NORMAL, KIND_TRAINING, Session, Solve  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402

UTC = timezone.utc


def check_timezone():
    summer = datetime(2026, 7, 1, 12).timestamp() == datetime(2026, 7, 1, 10, tzinfo=UTC).timestamp()
    winter = datetime(2026, 1, 15, 12).timestamp() == datetime(2026, 1, 15, 11, tzinfo=UTC).timestamp()
    change = datetime(2026, 3, 29, 3, 30).timestamp() - datetime(2026, 3, 29, 1, 30).timestamp() == 3600
    if not (summer and winter and change):
        raise SystemExit("I dati d'oro di analysis vanno esportati con il fuso dell'Italia (Europe/Rome).")


def fnum(x):
    """Numero con la virgola per il JSON: null se manca."""
    if x is None:
        return None
    x = float(x)
    if math.isnan(x):
        return None
    assert math.isfinite(x), x
    return x


def utc(y, mo, d, h=0, mi=0, s=0.0):
    whole = int(s)
    return datetime(y, mo, d, h, mi, whole, tzinfo=UTC).timestamp() + round(s - whole, 3)


def make_session(rng, name, event, n, first, last, kind=KIND_NORMAL, dnf=0.03, mean=15000, sd=2500, drift=-2000):
    """`n` solve tra due date, a gruppi di poche decine per giorno, con i tempi che scendono."""
    s = Session(name=name, event=event, kind=kind)
    span = (last - first).days
    days = np.sort(rng.integers(0, span + 1, max(1, n // 18)))
    stamps = []
    for d in days:
        start = datetime(first.year, first.month, first.day) + timedelta(days=int(d), hours=int(rng.integers(7, 24)),
                                                                         minutes=int(rng.integers(0, 60)))
        t = start.timestamp()
        for _ in range(int(rng.integers(5, 32))):
            t += float(rng.integers(20, 240)) + int(rng.integers(0, 1000)) / 1000.0
            stamps.append(round(t, 3))
    stamps = sorted(stamps)[:n]
    for i, t in enumerate(stamps):
        u = rng.random()
        pen = PEN_DNF if u < dnf else (PEN_PLUS2 if u < dnf + 0.04 else PEN_OK)
        raw = int(max(600, rng.normal(mean + drift * i / max(1, n), sd)))
        s.solves.append(Solve(raw, pen, "", t))
    return s


def extra_solves(session, stamps, raw=14000):
    for i, t in enumerate(stamps):
        session.solves.append(Solve(raw + 13 * i, PEN_OK, "", round(t, 3)))
    session.solves.sort(key=lambda x: x.date)


def build_sessions():
    rng = np.random.default_rng(909)
    a = make_session(rng, "main", "333", 900, date(2024, 9, 2), date(2026, 11, 14))
    # solve a cavallo dei cambi d'ora e di mezzanotte
    extra_solves(a, [utc(2026, 3, 28, 22, 30), utc(2026, 3, 28, 23, 30), utc(2026, 3, 29, 0, 30), utc(2026, 3, 29, 0, 59, 59.999),
                     utc(2026, 3, 29, 1, 0), utc(2026, 3, 29, 1, 30), utc(2026, 3, 29, 21, 59, 59.5), utc(2026, 3, 29, 22, 0),
                     utc(2025, 10, 25, 21, 59), utc(2025, 10, 25, 22, 1), utc(2025, 10, 26, 0, 30), utc(2025, 10, 26, 0, 59, 59.9),
                     utc(2025, 10, 26, 1, 0), utc(2025, 10, 26, 1, 30), utc(2025, 10, 26, 22, 59, 59.999), utc(2025, 10, 26, 23, 0),
                     utc(2025, 12, 31, 22, 59, 59.999), utc(2025, 12, 31, 23, 0), utc(2026, 11, 15, 9, 0), utc(2026, 11, 15, 9, 1)])
    b = make_session(rng, "seconda", "333", 250, date(2026, 6, 1), date(2026, 11, 15), mean=13500, drift=-800)
    c = make_session(rng, "due", "222", 220, date(2025, 3, 1), date(2026, 11, 10), mean=4500, sd=900, drift=-600)
    d = make_session(rng, "Algorithm trainer PLL (3x3)", "333", 60, date(2026, 10, 1), date(2026, 11, 15), KIND_TRAINING,
                     mean=2500, sd=500, drift=0)
    e = make_session(rng, "sq1", "sq1", 12, date(2026, 11, 1), date(2026, 11, 12), mean=30000, sd=6000, drift=0)
    f = Session(name="vuota", event="444")
    g = make_session(rng, "tanti dnf", "pyram", 25, date(2026, 11, 9), date(2026, 11, 15), dnf=0.6, mean=6000, sd=1500, drift=0)
    h = make_session(rng, "solo dnf", "skewb", 6, date(2026, 11, 13), date(2026, 11, 14), dnf=1.0)
    return [a, d, c, b, f, e, g, h]


def session_row(s):
    return {"name": s.name, "event": s.event, "kind": s.kind,
            "solves": [[x.raw, x.penalty, ms(x.date)] for x in s.solves]}


# -- statistiche descrittive ----------------------------------------------------------------

def describe_row(d):
    out = {k: d[k] for k in ("n", "ok", "dnf", "plus2")}
    for k in ("mean", "avg", "median", "best", "worst"):
        out[k] = enc(d[k])
    for k in ("success", "sd", "cv", "p10", "q1", "q3", "p90", "consistency", "trend", "first_half", "second_half"):
        out[k] = fnum(d[k])
    out["subx"] = [[float(x), c] for x, c in d["subx"]]
    out["total_time"] = None if math.isnan(d["total_time"]) else int(d["total_time"])
    out["start"] = None if math.isnan(d["start"]) else ms(d["start"])
    out["end"] = None if math.isnan(d["end"]) else ms(d["end"])
    out["avgs"] = {k: [enc(d[f"{k}_best"]), enc(d[f"{k}_cur"])] for k in an.AVG_KINDS}
    return out


def describe_cases(sessions):
    st = sessions[0].ensure_stats(False)
    cases = []
    spans = [(0, 0), (0, 1), (0, 2), (0, 3), (0, 9), (0, 10), (0, 11), (5, 30), (100, 205), (0, 920), (300, 1400), (17, 18)]
    for a, b in spans:
        for millis in (False, True):
            for full in (True, False):
                vals = stats.solve_values(st.raws[a:b], st.pens[a:b], millis)
                extra = (st.raws[a:b], st.pens[a:b], st.dates[a:b]) if full else (None, None, None)
                d = an.describe(vals, millis, *extra, averages=full)
                cases.append({"millis": millis, "full": full, "raws": st.raws[a:b].tolist(), "pens": st.pens[a:b].tolist(),
                              "dates": [ms(x) for x in st.dates[a:b].tolist()], "out": describe_row(d)})
    for sess in (sessions[6], sessions[7], sessions[2]):
        s2 = sess.ensure_stats(False)
        d = an.describe(s2.vals, False, s2.raws, s2.pens, s2.dates)
        cases.append({"millis": False, "full": True, "raws": s2.raws.tolist(), "pens": s2.pens.tolist(),
                      "dates": [ms(x) for x in s2.dates.tolist()], "out": describe_row(d)})
    return cases


def trend_cases():
    rng = np.random.default_rng(910)
    cases = []
    for n, min_points, weighted, big in ((0, 10, False, False), (1, 2, False, False), (2, 2, False, False), (9, 10, False, False),
                                         (10, 10, False, False), (40, 10, False, False), (40, 10, True, False),
                                         (25, 3, True, True), (300, 10, False, True), (6, 2, True, False)):
        x = (1.7e9 + np.cumsum(rng.integers(1, 90000, n))).astype(float) if big else np.arange(n, dtype=float)
        y = 15000 + rng.normal(0, 2000, n) - 3.0 * np.arange(n)
        y = np.round(y)
        if n > 5:
            y[rng.integers(0, n, 2)] = math.inf
            y[int(rng.integers(0, n))] = math.nan
        w = np.sqrt(rng.integers(1, 60, n)).tolist() if weighted else None
        fit = an.linear_trend(x, y, w, min_points)
        cases.append({"x": x.tolist(), "y": [enc(v) for v in y.tolist()], "w": w, "min_points": min_points,
                      "out": None if fit is None else list(fit)})
    same_x = an.linear_trend(np.full(20, 5.0), np.arange(20.0), None, 10)
    cases.append({"x": [5.0] * 20, "y": list(range(20)), "w": None, "min_points": 10, "out": same_x})
    return cases


def hist_cases(sessions):
    groups = [[sessions[0]], [sessions[0], sessions[3]], [sessions[2]], [sessions[5]], [sessions[7]], [sessions[4]],
              [sessions[6], sessions[5]]]
    cases = []
    for group in groups:
        for target in (26, 8, 60):
            arrays = [s.ensure_stats(False).vals for s in group]
            edges = an.hist_bins(arrays, target)
            cases.append({"arrays": [enc_array(a) for a in arrays], "target": target, "edges": edges.tolist(),
                          "counts": [an.histogram(a, edges).tolist() for a in arrays]})
    same = np.full(40, 12340.0)
    edges = an.hist_bins([same])
    cases.append({"arrays": [enc_array(same)], "target": 26, "edges": edges.tolist(), "counts": [an.histogram(same, edges).tolist()]})
    return cases


# -- dati per evento ------------------------------------------------------------------------

def event_row(ed):
    return {"event": ed.event, "sessions": [s.name for s in ed.sessions], "dates": [ms(x) for x in ed.dates.tolist()],
            "vals": enc_array(ed.vals), "raws": [int(x) for x in ed.raws.tolist()], "pens": ed.pens.tolist(),
            "sess": ed.sess.tolist(), "pos": ed.pos.tolist(), "days": ed.days.tolist(), "hours": ed.hours.tolist(),
            "weekdays": ed.weekdays.tolist(), "avgs": {k: enc_array(v) for k, v in ed.avgs.items()}}


def pb_row(p):
    return [p.kind, ms(p.date), int(p.value), None if math.isinf(p.prev) else int(p.prev), p.session, p.pos]


# -- periodi --------------------------------------------------------------------------------

PERIOD_DATES = [date(2026, 11, 15), date(2026, 11, 16), date(2026, 11, 9), date(2026, 1, 1), date(2025, 12, 31),
                date(2024, 2, 29), date(2026, 3, 29), date(2026, 3, 1), date(2025, 12, 29), date(2026, 8, 31),
                date(2027, 1, 3), date(2026, 10, 25)]
KINDS = ("day", "week", "month", "year")


def period_cases():
    cases = []
    for d in PERIOD_DATES:
        dt = datetime(d.year, d.month, d.day, 17, 45)
        for kind in KINDS:
            start = an.period_start(kind, dt)
            cases.append({"date": d.isoformat(), "kind": kind, "start": start.date().isoformat(),
                          "shifts": [[k, an.shift_period(kind, start, k).date().isoformat()] for k in (-25, -13, -1, 0, 1, 2, 14)],
                          "label": an.period_label(kind, start)})
    return cases


def group_row(r):
    return {"key": int(r["key"]), "start": r["start"].date().isoformat(), "ts": ms(r["ts"]), "mid": r["mid"] * 1000.0,
            "n": int(r["n"]), "ok": r["ok"], "dnf": r["dnf"], "mean": enc(r["mean"]), "median": fnum(r["median"]),
            "sd": fnum(r["sd"]), "best": enc(r["best"]), "time": int(r["time"]),
            "best_avgs": [enc(r[f"{k}_best"]) for k in ("ao5", "ao12", "ao100")]}


def report_row(r):
    events = []
    for ev, p in r["events"].items():
        events.append([ev, {
            "describe": describe_row(p["describe"]), "n": p["n"], "prev_n": p["prev_n"], "prev_mean": fnum(p["prev_mean"]),
            "base_mean": fnum(p["base_mean"]), "base_sd": fnum(p["base_sd"]), "base_n": p["base_n"],
            "below_base": p["below_base"], "vs_base": fnum(p["vs_base"]), "sd_vs_base": fnum(p["sd_vs_base"]),
            "pbs": [pb_row(x) for x in p["pbs"]], "best_avgs": [enc(p[f"{k}_best"]) for k in ("ao5", "ao12", "ao100")]}])
    return {"kind": r["kind"], "start": r["start"].date().isoformat(), "end": r["end"].date().isoformat(),
            "prev_start": r["prev_start"].date().isoformat(), "label": r["label"], "prev_label": r["prev_label"],
            "n": r["n"], "prev_n": r["prev_n"], "time": int(r["time"]), "prev_time": int(r["prev_time"]),
            "days_active": r["days_active"], "sessions": r["sessions"], "events": events,
            "activity_labels": r["activity_labels"], "activity": [int(x) for x in r["activity"]],
            "busiest_day": None if r["busiest_day"] is None else [int(x) for x in r["busiest_day"]],
            "streak": r["streak"], "is_current": bool(r["is_current"]), "in_future": bool(r["in_future"]),
            "main_event": an.main_event(r)}


def export():
    check_timezone()
    sessions = build_sessions()
    data = an.collect(sessions, False)
    main = data["333"]

    rng = np.random.default_rng(911)
    loose = np.concatenate([main.dates[rng.integers(0, main.n, 80)], np.array([
        utc(2026, 3, 29, 0, 59, 59.999), utc(2026, 3, 29, 1, 0), utc(2025, 10, 26, 0, 59, 59.999), utc(2025, 10, 26, 1, 0),
        utc(2025, 10, 26, 0, 14, 59.999), utc(2025, 10, 26, 0, 15), utc(1999, 12, 31, 22, 59, 59.999), utc(1999, 12, 31, 23, 0),
        utc(1970, 1, 1, 0, 0, 0.001), utc(1970, 1, 2), utc(2038, 1, 19, 3, 14, 8), utc(2026, 7, 1, 21, 59, 59.999), utc(2026, 7, 1, 22, 0)])])
    days, hours, weekdays = an.local_parts(loose)

    groups = {}
    for ev in ("333", "222", "pyram", "skewb"):
        groups[ev] = {}
        for kind in KINDS:
            rows = an.group_stats(data[ev], kind, False)
            groups[ev][kind] = {"rows": [group_row(r) for r in rows],
                                "slopes": [[last, fnum(an.monthly_slope(rows, last))] for last in (6, 3, 100)]}
    keys = {kind: an.bucket_keys(main, kind).tolist() for kind in KINDS}

    all_days = set(data["all"].days.tolist())
    last_day = max(all_days)
    todays = [last_day, last_day + 1, last_day + 2, last_day - 3, min(all_days) - 1, min(all_days), sorted(all_days)[len(all_days) // 2]]
    streaks = [{"today": t, "out": an.streaks(all_days, t)} for t in todays]
    streaks.append({"today": 5, "out": an.streaks(set(), 5), "empty": True})

    now = datetime(2026, 11, 15, 18, 30)
    reports = []
    for kind, start, at in (("day", datetime(2026, 11, 15), now), ("day", datetime(2026, 11, 14), now),
                            ("day", datetime(2026, 11, 16), now), ("day", datetime(2026, 3, 29), now),
                            ("day", datetime(2025, 10, 26), now), ("day", datetime(2023, 1, 1), now),
                            ("week", datetime(2026, 11, 9), now), ("week", datetime(2026, 11, 2), now),
                            ("week", datetime(2025, 12, 29), now), ("week", datetime(2026, 3, 23), now),
                            ("month", datetime(2026, 11, 1), now), ("month", datetime(2026, 10, 1), now),
                            ("month", datetime(2026, 3, 1), now), ("month", datetime(2024, 9, 1), now),
                            ("month", datetime(2026, 12, 1), now), ("year", datetime(2026, 1, 1), now),
                            ("year", datetime(2025, 1, 1), now), ("year", datetime(2024, 1, 1), now),
                            ("week", datetime(2026, 11, 9), datetime(2026, 11, 9, 0, 0)),
                            ("month", datetime(2026, 11, 1), datetime(2026, 12, 25, 9, 0))):
        report = an.period_report(data, kind, start, False, now=at)
        reports.append({"kind": kind, "start": start.date().isoformat(), "now": at.isoformat(), "report": report_row(report)})
    with_pbs = {ev: an.pb_history(ed) for ev, ed in data.items() if ev != "all"}
    same = report_row(an.period_report(data, "month", datetime(2026, 11, 1), False, now=now, pbs=with_pbs))
    assert same == reports[10]["report"]

    write("analysis.json", {
        "sessions": [session_row(s) for s in sessions],
        "describe": describe_cases(sessions),
        "trend": trend_cases(),
        "hist": hist_cases(sessions),
        "local_parts": {"dates": [ms(x) for x in loose.tolist()], "days": days.tolist(), "hours": hours.tolist(),
                        "weekdays": weekdays.tolist()},
        "events": [event_row(ed) for ev, ed in data.items() if ev != "all"],
        "all": event_row(data["all"]),
        "pb_history": {ev: {k: [pb_row(p) for p in recs] for k, recs in an.pb_history(ed).items()}
                       for ev, ed in data.items() if ev != "all"},
        "periods": period_cases(),
        "keys": {"values": keys, "starts": {kind: [[k, an.key_start(kind, k).date().isoformat()] for k in sorted(set(v))]
                                            for kind, v in keys.items()}},
        "groups": groups,
        "daily_counts": [[int(d), int(c)] for d, c in sorted(an.daily_counts(data["all"]).items())],
        "streaks": streaks,
        "relative_speed": {ev: [fnum(x) for x in an.relative_speed(data[ev]).tolist()] for ev in ("333", "222", "pyram")},
        "relative_performance": [
            {"event": ev, "by": by, "min_count": mc,
             "out": [[fnum(a), b] for a, b in an.relative_performance(data[ev], getattr(data[ev], by), n, mc)]}
            for ev in ("333", "222") for by, n in (("hours", 24), ("weekdays", 7)) for mc in (15, 5)],
        "reports": reports,
    })
