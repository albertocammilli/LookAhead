"""Dati d'oro di `progress`: streak, "rispetto al solito", obiettivi e notifiche dei record.

Come per `analysis`, vanno esportati su un PC con il fuso dell'Italia.
"""
import importlib
import math
from datetime import date, datetime, timedelta

import numpy as np

from .analisi import check_timezone, fnum
from .base import enc, ms, write

from cstimerpro import i18n, timefmt  # noqa: E402
from cstimerpro import progress as pr  # noqa: E402
from cstimerpro.model import KIND_NORMAL, KIND_TRAINING, Session, Solve  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402


def fmt(v):
    return timefmt.format_ms(int(v), False, ".")


def in_english(compute):
    """Il risultato di `compute(progress)` con i testi in inglese (anche quelli che il modulo
    prepara quando viene importato)."""
    i18n.set_language("en")
    module = importlib.reload(pr)
    try:
        return compute(module)
    finally:
        i18n.set_language("it")
        importlib.reload(pr)


def stamp(y, mo, d, h=12, mi=0, s=0):
    return datetime(y, mo, d, h, mi, s).timestamp()


# -- streak e rispetto al solito ------------------------------------------------------------

def streak_cases():
    rng = np.random.default_rng(1001)
    cases = []
    base = date(2026, 11, 15).toordinal()
    for n in (0, 1, 2, 5, 20, 60, 120):
        days = sorted(set((base - rng.integers(0, max(1, n * 2), n)).tolist()))
        for delta in (0, 1, 2, -3):
            today = base + delta
            length, active, color = pr.streak_state(set(days), date.fromordinal(today))
            cases.append({"days": days, "today": today, "out": [length, bool(active), color]})
    full = list(range(base - 59, base + 1))
    for cut in (1, 3, 7, 14, 27, 50, 60):
        length, active, color = pr.streak_state(set(full[-cut:]), date.fromordinal(base))
        cases.append({"days": full[-cut:], "today": base, "out": [length, bool(active), color]})
    return cases


def improvement_cases():
    rng = np.random.default_rng(1002)
    cases = []
    today = date(2026, 11, 15).toordinal()
    for n in (0, 1, 8, 60, 400):
        days = np.sort(today - rng.integers(0, 420, n))
        if n > 5:
            days[-3:] = today
        values = np.round(rng.normal(15000, 2500, n)).astype(float)
        if n > 5:
            values[rng.integers(0, n, max(1, n // 12))] = math.inf
        for ref in ("prev_day", "week", "month", "year", "all", "boh"):
            for t in (today, today + 1, today - 400):
                out = pr.improvement_summary(days, values, t, ref)
                cases.append({"days": days.tolist(), "values": [enc(v) for v in values.tolist()], "today": t, "ref": ref,
                              "out": {"today_mean": fnum(out["today_mean"]), "base_mean": fnum(out["base_mean"]),
                                      "delta": fnum(out["delta"]), "today_count": out["today_count"],
                                      "base_count": out["base_count"], "base_day": out["base_day"]}})
    return cases


# -- creazione degli obiettivi --------------------------------------------------------------

NOWS = [stamp(2026, 11, 15, 18, 30), stamp(2026, 11, 15, 0, 0), stamp(2026, 11, 15, 23, 59, 59), stamp(2026, 11, 16, 9, 0),
        stamp(2026, 11, 30, 23, 0), stamp(2026, 12, 31, 12, 0), stamp(2026, 3, 28, 22, 0), stamp(2026, 3, 29, 1, 30),
        stamp(2026, 10, 24, 23, 30), stamp(2026, 10, 25, 2, 30), stamp(2024, 2, 28, 10, 0), stamp(2026, 2, 28, 10, 0)]
DAY = 86400.0


def deadline_cases():
    cases = []
    for now in NOWS:
        for period in ("day", "week", "month", "duration"):
            for duration in (0.0, 3600.0, 3 * DAY, 40 * DAY):
                deadline = pr.period_deadline(period, now, duration)
                cases.append({"now": ms(now), "period": period, "duration": ms(duration), "deadline": ms(deadline),
                              "days": pr.goal_days_available(now, deadline) if deadline > now else None})
    return cases


def spec_variants():
    base = dict(event="333", session=None, period="duration", duration=7 * DAY, metric="single", target=15000, count=1,
                start=None, days=1, consecutive=False, pct=80)
    per_kind = {
        "record": [{}, {"metric": "ao5"}, {"metric": "ao12", "start": 16500.5}, {"start": math.inf}, {"event": None},
                   {"event": ""}, {"target": None}, {"target": 0}, {"target": -5}, {"metric": "ao2"}, {"metric": "mo3"},
                   {"session": "s1"}, {"period": "week"}, {"duration": 0.0}, {"duration": -5.0}],
        "count": [{"count": 10}, {"count": 10, "target": None}, {"count": 10, "target": None, "event": None},
                  {"count": 5, "event": None}, {"count": 0}, {"count": 3, "metric": "ao5"}, {"count": 3, "metric": "mo3", "target": None},
                  {"count": 50, "period": "month"}, {"count": 2, "metric": "ao1"}, {"count": 4, "target": -1},
                  {"count": 7, "session": "s1", "event": None, "target": None}, {"count": 1, "metric": "ao100"}],
        "streak": [{"count": 20}, {"count": 20, "target": None}, {"count": 1}, {"count": 2}, {"count": 5, "event": None},
                   {"count": 5, "metric": "ao5"}, {"count": 12, "period": "day"}, {"count": 3, "target": 0}],
        "daily": [{"count": 10, "days": 5}, {"count": 10, "days": 5, "consecutive": True}, {"count": 10, "days": 1, "consecutive": True},
                  {"count": 10, "days": 1}, {"count": 10, "days": 8}, {"count": 10, "days": 9}, {"count": 0, "days": 2}, {"count": 3, "days": 0},
                  {"count": 3, "days": 2, "target": None}, {"count": 3, "days": 2, "target": None, "event": None},
                  {"count": 3, "days": 2, "event": None}, {"count": 4, "days": 3, "period": "week"},
                  {"count": 4, "days": 3, "period": "day"}, {"count": 4, "days": 1, "period": "day"},
                  {"count": 2, "days": 2, "period": "month", "consecutive": True}, {"count": 2, "days": 40, "period": "month"},
                  {"count": 2, "days": 2, "duration": 3600.0}, {"count": 6, "days": 4, "metric": "ao12"}],
        "pb": [{}, {"metric": "ao5", "target": 14320}, {"metric": "ao12", "start": 15500.0}, {"start": 14000.0},
               {"target": None}, {"event": None}, {"metric": "ao5", "period": "month"}, {"target": 0}],
        "daymean": [{"count": 10, "days": 3}, {"count": 10, "days": 3, "consecutive": True}, {"count": 10, "days": 1},
                    {"count": 0, "days": 1}, {"count": 5, "days": 0}, {"count": 5, "days": 1, "target": None},
                    {"count": 5, "days": 1, "event": None}, {"count": 5, "days": 20}, {"count": 5, "days": 2, "period": "week"},
                    {"count": 5, "days": 1, "period": "day"}],
        "success": [{"count": 20}, {"count": 20, "target": None}, {"count": 20, "pct": 100}, {"count": 20, "pct": 1},
                    {"count": 20, "pct": 0}, {"count": 20, "pct": 101}, {"count": 1}, {"count": 2, "event": None},
                    {"count": 50, "pct": 90, "target": None, "period": "month"}, {"count": 12, "pct": 75, "metric": "ao5"}],
    }
    specs = []
    for kind, variants in per_kind.items():
        for i, v in enumerate(variants):
            spec = dict(base, kind=kind, now=NOWS[(len(specs) + i) % len(NOWS)])
            spec.update(v)
            specs.append(spec)
    return specs


def make_goal(module, spec):
    return module.new_measurable_goal(spec["kind"], spec["event"], spec["session"], spec["now"], spec["period"],
                                      spec["duration"], spec["metric"], spec["target"], spec["count"], spec["start"], fmt,
                                      spec["days"], spec["consecutive"], spec["pct"])


def create_cases():
    specs = spec_variants()

    def outcome(module):
        out = []
        for spec in specs:
            try:
                goal = make_goal(module, spec)
                out.append(("goal", goal))
            except ValueError as e:
                out.append(("error", str(e)))
        return out

    italian = outcome(pr)
    english = in_english(outcome)
    cases = []
    for spec, (what, value), (what_en, value_en) in zip(specs, italian, english):
        assert what == what_en
        row = {"spec": dict(spec, now=ms(spec["now"]), duration=ms(spec["duration"]),
                            start=None if spec["start"] is None or math.isinf(spec["start"]) else spec["start"],
                            start_infinite=spec["start"] is not None and math.isinf(spec["start"]))}
        if what == "error":
            row.update(error=value, error_en=value_en)
        else:
            g = value
            row["goal"] = {"created": ms(g["created"]), "deadline": ms(g["deadline"]), "event": g["event"], "session": g["session"],
                           "kind": g["kind"], "metric": g["metric"], "target": g["target"], "count": g["count"],
                           "start": g["start"], "period": g["period"], "days": g.get("days"),
                           "consecutive": g.get("consecutive"), "pct": g.get("pct")}
            row.update(text=g["text"], text_en=value_en["text"])
        cases.append(row)
    texts = []
    for text, duration, event, session in (("  arrivare a sub-15  ", 7 * DAY, "333", "s1"), ("ok", DAY, None, "s1"),
                                           ("", DAY, "333", None), ("   ", DAY, None, None), ("x", 0.0, None, None),
                                           ("x", -1.0, "333", None)):
        try:
            g = pr.new_goal(text, duration, NOWS[0], event, session)
            texts.append({"text": text, "duration": ms(duration), "event": event, "session": session,
                          "goal": {"text": g["text"], "created": ms(g["created"]), "deadline": ms(g["deadline"]),
                                   "event": g["event"], "session": g["session"]}})
        except ValueError as e:
            texts.append({"text": text, "duration": ms(duration), "event": event, "session": session, "error": str(e)})
    return cases, texts


# -- avanzamento ----------------------------------------------------------------------------

def make_session(rng, name, event, first, days, per_day, kind=KIND_NORMAL, mean=15000, sd=2500, dnf=0.05):
    s = Session(name=name, event=event, kind=kind)
    for d in range(days):
        if rng.random() < 0.25:
            continue
        t = (datetime(first.year, first.month, first.day) + timedelta(days=d, hours=int(rng.integers(8, 23)))).timestamp()
        for _ in range(int(rng.integers(1, per_day))):
            t += float(rng.integers(15, 200)) + int(rng.integers(0, 1000)) / 1000.0
            u = rng.random()
            pen = PEN_DNF if u < dnf else (PEN_PLUS2 if u < dnf + 0.05 else PEN_OK)
            s.solves.append(Solve(int(max(700, rng.normal(mean, sd))), pen, "", round(t, 3)))
    return s


def progress_sessions():
    rng = np.random.default_rng(1003)
    first = date(2026, 10, 1)
    return [make_session(rng, "main", "333", first, 46, 40), make_session(rng, "seconda", "333", date(2026, 10, 20), 27, 25, mean=14000),
            make_session(rng, "due", "222", first, 46, 30, mean=4500, sd=900),
            make_session(rng, "trainer", "333", date(2026, 11, 1), 15, 20, KIND_TRAINING, mean=2500, sd=500),
            Session(name="vuota", event="333"), make_session(rng, "dnf", "pyram", date(2026, 11, 10), 6, 12, dnf=0.7, mean=6000, sd=1200)]


def random_goal(rng, sessions):
    kind = str(rng.choice(pr.GOAL_KINDS))
    event = str(rng.choice(["333", "333", "222", "pyram", "sq1"]))
    target = {"333": 15000, "222": 4500, "pyram": 6000, "sq1": 20000}[event] + int(rng.integers(-3000, 3000))
    created = stamp(2026, 10, 1) + float(rng.integers(0, 40 * 86400)) + int(rng.integers(0, 1000)) / 1000.0
    goal = dict(id="g", created=created, deadline=created + float(rng.integers(3600, 30 * 86400)), done=False, event=event,
                session=None, kind=kind, metric="single", target=target, count=int(rng.integers(1, 30)), start=None,
                period="duration", text="")
    if rng.random() < 0.2:
        scoped = [s for s in sessions if s.event == event]
        if scoped:
            goal["session"] = scoped[int(rng.integers(0, len(scoped)))].id
    if rng.random() < 0.12:
        goal["event"] = None
        goal["session"] = None
    if kind in ("record", "count", "pb"):
        goal["metric"] = str(rng.choice(["single", "single", "mo3", "ao5", "ao12", "ao50"]))
    if kind in ("record", "pb") and rng.random() < 0.7:
        goal["start"] = float(target + int(rng.integers(-1000, 4000))) + (0.5 if rng.random() < 0.3 else 0.0)
    if kind in ("count", "streak", "daily", "success") and rng.random() < 0.4:
        goal["target"] = None
    if kind == "streak":
        goal["count"] = int(rng.integers(2, 25))
    if kind in ("daily", "daymean"):
        goal.update(days=int(rng.integers(1, 9)), consecutive=bool(rng.random() < 0.5), count=int(rng.integers(1, 15)))
    if kind == "success":
        goal.update(pct=int(rng.integers(1, 101)), count=int(rng.integers(2, 60)))
    return goal


def progress_row(kind, p):
    row = {"fraction": float(p["fraction"]), "reached": bool(p["reached"])}
    row["value"] = enc(p["value"]) if kind in ("record", "pb") else int(p["value"])
    for key in ("current", "today", "today_count", "needed", "attempts"):
        if key in p:
            row[key] = int(p[key])
    for key in ("best", "today_mean"):
        if key in p:
            row[key] = enc(p[key])
    return row


def progress_cases(sessions):
    rng = np.random.default_rng(1004)
    names = {s.id: s.name for s in sessions}
    todays = [date(2026, 11, 15), date(2026, 11, 1), date(2026, 10, 20)]
    cases = []
    for _ in range(420):
        goal = random_goal(rng, sessions)
        today = todays[int(rng.integers(0, len(todays)))]
        p = pr.goal_progress(goal, sessions, False, today)
        row = {k: goal.get(k) for k in ("kind", "event", "metric", "target", "count", "start", "days", "consecutive", "pct")}
        row.update(session=names.get(goal["session"]), created=ms(goal["created"]), deadline=ms(goal["deadline"]),
                   today=today.toordinal(), out=progress_row(goal["kind"], p))
        cases.append(row)
    text = dict(id="t", text="solo testo", created=0.0, deadline=1.0, done=False, event=None, session=None)
    assert pr.goal_progress(text, sessions, False, todays[0]) is None
    return cases


def best_cases(sessions):
    rng = np.random.default_rng(1005)
    names = [s.name for s in sessions]
    since_until = [(stamp(2026, 10, 1), math.inf), (stamp(2026, 11, 1), stamp(2026, 11, 8)), (stamp(2026, 11, 14), math.inf),
                   (stamp(2027, 1, 1), math.inf), (stamp(2026, 10, 10), stamp(2026, 10, 10, 23))]
    best = []
    for kind in ("single", "mo3", "ao5", "ao12", "ao100"):
        for since, until in since_until:
            for pick in ([0], [0, 1], [2], [4], [5], [0, 1, 2, 3, 4, 5]):
                scope = [sessions[i] for i in pick]
                best.append({"sessions": [names[i] for i in pick], "kind": kind, "since": ms(since),
                             "until": None if math.isinf(until) else ms(until),
                             "out": enc(pr.best_since(scope, kind, since, False, until))})
    baseline = []
    for kind in ("single", "mo3", "ao5", "ao12", "ao100", "ao1000"):
        for pick in ([0], [0, 1], [1, 0], [2], [4], [5], [0, 1, 2, 3, 4, 5]):
            b, typical = pr.pb_and_baseline([sessions[i] for i in pick], kind, False)
            baseline.append({"sessions": [names[i] for i in pick], "kind": kind,
                             "out": None if b is None else [int(b), float(typical)]})
    return best, baseline


# -- stato, archivio, conto alla rovescia ---------------------------------------------------

def status_cases():
    created = stamp(2026, 11, 1)
    goals = []
    for done in (False, True):
        for archived in (False, True):
            for completed in (None, created + 3600.0, created - 50.0, created + 20 * DAY):
                for length in (7 * DAY, 0.0, 90061.0):
                    for event, session in ((None, None), ("333", None), ("333", "s1")):
                        goals.append(dict(id="g", text="x", created=created, deadline=created + length, done=done,
                                          archived=archived, completed=completed, event=event, session=session))
    nows = [created - 10, created, created + 3600, created + 90060.2, created + 90061.0, created + 90061.001, created + 7 * DAY,
            created + 7 * DAY + 0.5, created + 30 * DAY]

    def rows(module):
        out = []
        for i, g in enumerate(goals):
            now = nows[i % len(nows)]
            info = module.goal_archive_info(g)
            out.append({"status": module.goal_status(g, now), "place": module.goal_place(g, now),
                        "archive": None if info["elapsed"] is None else [ms(info["elapsed"]), float(info["left"])],
                        "countdown": module.countdown(g, now),
                        "applies": [bool(module.goal_applies(g, e, s)) for e, s in (("333", "s1"), ("333", "s2"), ("222", "s1"))]})
        return out

    italian = rows(pr)
    english = in_english(rows)
    cases = []
    for i, (g, it, en) in enumerate(zip(goals, italian, english)):
        cases.append({"goal": {"created": ms(g["created"]), "deadline": ms(g["deadline"]), "done": g["done"],
                               "archived": g["archived"], "completed": None if g["completed"] is None else ms(g["completed"]),
                               "event": g["event"], "session": g["session"]},
                      "now": ms(nows[i % len(nows)]), "out": it, "countdown_en": en["countdown"]})
    return cases


# -- notifiche dei record -------------------------------------------------------------------

CONFIGS = [
    {"pool": "all", "metrics": ["single", "ao5", "ao12"], "periods": ["ever", "day", "week", "month"], "ever_label": "",
     "rank_max": 1, "rank_kinds": None},
    {"pool": "all", "metrics": ["single", "mo3", "ao5", "ao12", "ao50"], "periods": ["ever", "day", "week", "month"],
     "ever_label": "", "rank_max": 5, "rank_kinds": ["single", "ao5"]},
    {"pool": "own", "metrics": ["single", "ao5"], "periods": ["ever"], "ever_label": " della sessione", "rank_max": 3,
     "rank_kinds": None},
    {"pool": "all", "metrics": ["single", "ao5", "ao12"], "periods": ["day", "week", "month"], "ever_label": "", "rank_max": 5,
     "rank_kinds": None},
    {"pool": "all", "metrics": ["ao5", "single"], "periods": ["month", "ever", "boh", "day"], "ever_label": "", "rank_max": 2,
     "rank_kinds": []},
]


def record_cases():
    rng = np.random.default_rng(1006)
    other = Session(name="altra", event="333")
    t = stamp(2026, 9, 1, 15)
    for i in range(40):
        t += 40
        other.solves.append(Solve(int(max(700, rng.normal(16000, 2000))), PEN_OK, "", t))
    different = Session(name="due", event="222")
    for i in range(30):
        different.solves.append(Solve(int(max(700, rng.normal(4000, 500))), PEN_OK, "", stamp(2026, 9, 2, 10) + 30 * i))
    current = Session(name="corrente", event="333")
    for s in (other, different, current):
        s.ensure_stats(False)
    start = [{"name": s.name, "event": s.event, "solves": [[x.raw, x.penalty, ms(x.date)] for x in s.solves]}
             for s in (other, different, current)]
    pools = {"all": [other, different, current], "own": [current]}
    steps = []
    t = stamp(2026, 10, 26, 9)
    for i in range(260):
        gap = float(rng.choice([35, 60, 90, 3600, 20000, 90000, 400000], p=[0.4, 0.3, 0.15, 0.06, 0.04, 0.03, 0.02]))
        t += gap + int(rng.integers(0, 1000)) / 1000.0
        u = rng.random()
        pen = PEN_DNF if u < 0.05 else (PEN_PLUS2 if u < 0.1 else PEN_OK)
        raw = int(max(700, rng.normal(16500 - 12 * i, 2200)))
        if rng.random() < 0.08:
            raw = int(rng.choice([s.raw for s in current.solves] or [raw]))       # pareggi
        current.add_solve(Solve(raw, pen, "", round(t, 3)))
        results = []
        for c in CONFIGS:
            def run(module, c=c):
                hits = module.record_hits(pools[c["pool"]], current, c["metrics"], c["periods"], c["ever_label"], c["rank_max"],
                                          None if c["rank_kinds"] is None else set(c["rank_kinds"]), False)
                return [[k, m] for k, m in hits]
            it = run(pr)
            i18n.set_language("en")
            en = run(pr)
            i18n.set_language("it")
            results.append({"it": it, "en": en})
        steps.append({"solve": [raw, pen, ms(round(t, 3))], "hits": results})
    empty = Session(name="vuota", event="333")
    assert pr.record_hits([empty], empty, ["single"], ["ever"], millis=False) == []
    return {"configs": CONFIGS, "start": start, "steps": steps, "edges": rank_edges()}


# tempi scelti per toccare i confini della classifica: PBn vuole almeno RANK_HISTORY valori
# precedenti per posizione, e un pareggio con il PB è PB2
EDGE_RAWS = [10000, 12000, 13000, 14000, 11000, 15000, 16000, 17000, 11500, 10500, 18000, 19000, 10700, 10000, 9000,
             9000, 9500, 20000, 21000, 22000, 9200, 9100, 23000, 24000, 9050, 8000, 8000, 8000, 25000, 8500]


def rank_edges():
    session = Session(name="bordi", event="444")
    session.ensure_stats(False)
    steps = []
    for i, raw in enumerate(EDGE_RAWS):
        session.add_solve(Solve(raw, PEN_OK, "", stamp(2026, 11, 1, 10) + 60 * i))
        row = []
        for rank_max in (1, 2, 3, 5):
            hits = pr.record_hits([session], session, ["single"], ["ever"], "", rank_max, None, False)
            row.append([m for _k, m in hits])
        steps.append(row)
    return {"raws": EDGE_RAWS, "start": ms(stamp(2026, 11, 1, 10)), "rank_max": [1, 2, 3, 5], "steps": steps}


def export():
    check_timezone()
    sessions = progress_sessions()
    created, texts = create_cases()
    best, baseline = best_cases(sessions)
    write("progress.json", {
        "streaks": streak_cases(),
        "improvement": improvement_cases(),
        "deadlines": deadline_cases(),
        "create": created,
        "text_goals": texts,
        "sessions": [{"name": s.name, "event": s.event, "kind": s.kind,
                      "solves": [[x.raw, x.penalty, ms(x.date)] for x in s.solves]} for s in sessions],
        "progress": progress_cases(sessions),
        "best_since": best,
        "baseline": baseline,
        "status": status_cases(),
        "records": record_cases(),
    })
