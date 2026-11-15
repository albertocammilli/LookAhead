"""Dati d'oro di `model`, `search`, dei file dell'app Python e degli export di csTimer."""
import copy
import json
import math
import os
import tempfile
import types
from datetime import date, datetime, timedelta, timezone

import numpy as np

from .base import ms, write

from cstimerpro import i18n, model, search  # noqa: E402
from cstimerpro.events import EVENT_ORDER, EVENTS  # noqa: E402
from cstimerpro.model import KIND_NORMAL, KIND_TRAINING, Session, Solve, Store  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402

NOW = 1_794_000_000.0
CLOCK = [NOW]
# l'orologio di model.py: così le date che nascono "adesso" sono sempre le stesse
model.time = types.SimpleNamespace(time=lambda: CLOCK[0])


def solve_row(s):
    return [s.raw, s.penalty, s.scramble, ms(s.date), s.comment, s.case, s.recon]


def session_row(s, dates=True):
    t = s.training if isinstance(s.training, dict) else {}
    row = {"name": s.name, "event": s.event, "kind": s.kind,
           "set": t.get("set") if isinstance(t.get("set"), str) else "",
           "cases": [c for c in t["cases"] if isinstance(c, str)] if isinstance(t.get("cases"), list) else [],
           "solves": [solve_row(x) for x in s.solves]}
    if dates:
        row["created"], row["used"] = ms(s.created), ms(s.used)
    return row


def store_in(folder, doc=None):
    path = os.path.join(folder, "sessions.json")
    if doc is not None:
        with open(path, "w", encoding="utf-8") as f:
            json.dump(doc, f)
    return Store(path)


def current_index(store):
    return next(i for i, s in enumerate(store.sessions) if s is store.current)


# -- nomi -----------------------------------------------------------------------------------

NAMES = [
    "Sessione 3 (2x2)", "Session 12 (3x3)", "Sessione 7", "Session 7", "Sessione 3 ()", "Sessione 3 (",
    "Sessione 3 (a", "Sessione 3(2x2)", "Sessione  3 (2x2)", "Sessione x", "sessione 3", "Sessione 3 (2x2) ",
    "Sessione 3 (a) (b)", "Sessione 03 (3x3)", "Sessione 0", "Sessione", "Sessione ", "main 3x3 session",
    "Sessione 3 x", "Session 99999999999 (3x3)", "Sessione 3  (2x2)", "Sessione 3 )", "Sessioni 3", "",
    "Algorithm trainer PLL (3x3)", " Sessione 3", "Sessione 12 (3x3 OH)", "Session 4 (LSLL 3x3)",
]


def names_data():
    numbers = [{"name": n, "number": model.default_name_number(n)} for n in NAMES]
    made = []
    for number in (1, 7, 123):
        for event in EVENT_ORDER + ["boh"]:
            row = {"number": number, "event": event}
            for lang in ("it", "en"):
                i18n.set_language(lang)
                row[lang] = model.session_name(number, event)
            made.append(row)
    i18n.set_language("it")
    return {"numbers": numbers, "session_names": made}


# -- file dell'app Python -------------------------------------------------------------------

def good_session(sid="aaaaaaaaaaaa", name="Sessione 1 (3x3)", event="333", **extra):
    d = {"id": sid, "name": name, "event": event, "created": 1700000000.5, "used": 1700009999.125,
         "solves": [[12340, 0, "R U R' U'", 1700000100.0, ""], [15670, 2000, "F2 D", 1700000200.25, "commento"],
                    [9990, -1, "L' B", 1700000300.0, "", {"case": "pll_Ua", "recon": "R U // croce"}]]}
    d.update(extra)
    return d


def legacy_docs():
    base = {"format": "cstimerpro", "version": 1}
    two = [good_session(), good_session("bbbbbbbbbbbb", "Gara", "222")]
    docs = [
        {**base, "current": "bbbbbbbbbbbb", "sessions": two},
        {**base, "current": "aaaaaaaaaaaa", "sessions": two},
        {**base, "current": "non-esiste", "sessions": two},
        {**base, "current": 7, "sessions": two},
        {**base, "sessions": two},
        {**base, "current": None, "sessions": []},
        {},
        {"sessions": []},
        {"sessions": "no"},
        {"sessions": None},
        {"sessions": {}},
        [],
        "testo",
        12,
        None,
        # sessioni di allenamento, tipi sconosciuti, eventi sconosciuti
        {**base, "current": "t1", "sessions": [
            good_session("t1", "Algorithm trainer PLL (3x3)", "333", kind="training",
                         training={"set": "pll", "cases": ["pll_Ua", "pll_T", 5, None]}),
            good_session("t2", "Rotta", "333", kind="training", training="no"),
            good_session("t3", "Normale con training", "333", training={"set": "oll", "cases": ["oll_1"]}),
            good_session("t4", "Tipo strano", "444", kind="boh"),
            good_session("t5", "Evento strano", "777"),
            good_session("t6", "Evento non testo", 5),
            good_session("t7", "Senza casi", "222", kind="training", training={"set": "cll"}),
            good_session("t8", "Set non testo", "222", kind="training", training={"set": 3, "cases": "x"}),
        ]},
        # sessioni tolte: a fasi, Cross, F2L; la sessione aperta era una di quelle
        {**base, "current": "r1", "sessions": [
            good_session("r1", "Fasi", "333", kind="phases"),
            good_session("r2", "Cross", "333cross"),
            good_session("r3", "Resta", "pyram"),
            good_session("r4", "F2L", "333f2l"),
            good_session("r5", "Resta anche", "skewb"),
        ]},
        {**base, "current": "r1", "sessions": [good_session("r1", "Fasi", "333", kind="phases")]},
        # voci che non sono sessioni
        {**base, "current": "ok", "sessions": [5, "x", None, [], good_session("ok", "Buona"), True]},
        # identificativi mancanti, vuoti, numerici, ripetuti
        {**base, "current": "dup", "sessions": [
            good_session("dup", "Prima"), good_session("dup", "Seconda"), good_session("", "Vuoto"),
            good_session(None, "Nullo"), good_session(7, "Numero"), good_session(0, "Zero"),
            {k: v for k, v in good_session().items() if k != "id"},
        ]},
        # nomi e date mancanti o del tipo sbagliato
        {**base, "sessions": [
            {k: v for k, v in good_session("n1").items() if k != "name"},
            good_session("n2", 5), good_session("n3", None), good_session("n4", True), good_session("n5", 2.5),
            good_session("d1", "Senza date", created=None, used=None),
            good_session("d2", "Date testo", created="ieri", used="oggi"),
            good_session("d3", "Date vere", created=True, used=False),
            good_session("d4", "Solo creata", used=None),
            {"id": "d5", "name": "Vuota senza date", "event": "333", "solves": []},
            {"id": "d6", "name": "Solve non lista", "event": "333", "solves": "no"},
            {"id": "d7", "name": "Senza solve", "event": "333"},
            {"id": "d8", "name": "Date intere", "event": "333", "created": 1700000000, "used": 1700000001, "solves": []},
        ]},
        # solve rovinate o incomplete
        {**base, "sessions": [{"id": "s1", "name": "Solve", "event": "333", "created": 1.0, "used": 2.0, "solves": [
            [], [12340], [12340, 2000], [12340, 0, "R"], [12340, 0, "R", 1700000000.0],
            [12340.9, 0, "float", 1700000000.5, ""], [-5, 0, "negativo", 1700000000.0, ""],
            [12340, 5, "penalità sconosciuta", 1700000000.0, ""], [12340, 2000.0, "più due float", 1700000000.0, ""],
            [12340, -1.0, "dnf float", 1700000000.0, ""], [0, -1, "dnf senza tempo", 1700000000.0, ""],
            ["12340", 0, "tempo testo", 1700000000.0, ""], [12340, "0", "penalità testo", 1700000000.0, ""],
            [12340, 0, "data testo", "ieri", ""], [True, 0, "tempo vero", 1700000000.0, ""],
            [12340, False, "penalità falsa", 1700000000.0, ""], [None, 0, "tempo nullo", 1700000000.0, ""],
            [12340, 0, "data nulla", None, ""], "non lista", 5, None, {"raw": 1},
            [12340, 0, 5, 1700000000.0, 7], [12340, 0, None, 1700000000.0, None], [12340, 0, True, 1700000000.0, False],
            [12340, 0, "extra non dict", 1700000000.0, "", "x"], [12340, 0, "extra vuoto", 1700000000.0, "", {}],
            [12340, 0, "splits", 1700000000.0, "", {"splits": [1, 2], "case": "oll_27"}],
            [12340, 0, "recon", 1700000000.0, "c", {"recon": "R U R'"}],
            [12340, 0, "campi in più", 1700000000.0, "", {"case": 5, "recon": None}, "altro", 9],
            [12340, 0, "uguale", 1700000050.0, ""], [12340, 0, "uguale", 1700000050.0, ""],
            [10 ** 12, 0, "enorme", 1700000000.0, ""], [12340, 0, "data con millesimi", 1700000000.1239, ""],
        ]}]},
    ]
    return docs


def legacy_case(doc):
    try:
        model.check_data(copy.deepcopy(doc))
    except ValueError:
        return {"doc": doc, "error": True}
    purged = copy.deepcopy(doc)
    model.purge_removed_sessions(purged)
    default = not model._sessions_from(purged)
    CLOCK[0] = NOW
    with tempfile.TemporaryDirectory() as folder:
        store = store_in(folder, doc)
    return {"doc": doc, "default": default, "current": current_index(store),
            "sessions": [session_row(s, dates=not default) for s in store.sessions]}


# -- elenco delle sessioni ------------------------------------------------------------------

CUSTOM_NAMES = ["Gara", "main", "Sessione 5 (3x3)", "Sessione 2 (2x2)", "", "Session 9 (3x3)", "Gara"]


def queries(store):
    combos = [("333", KIND_NORMAL, None), ("222", KIND_NORMAL, None), ("333", KIND_TRAINING, None),
              ("333", KIND_TRAINING, "pll"), ("222", KIND_TRAINING, "cll"), ("sq1", KIND_NORMAL, None),
              ("333oh", KIND_TRAINING, "oll")]
    found = []
    for event, kind, tset in combos:
        s = store.session_for_event(event, kind, tset)
        found.append([event, kind, tset, None if s is None else store.sessions.index(s)])
    return {
        "for_event": found,
        "unique": [[b, store.unique_name(b)] for b in ("Gara", "Sessione 1 (3x3)", "nuovo", "Gara (2)")],
        "default": [[e, k, t, store.default_name(e, k, t)] for e, k, t in
                    (("333", KIND_NORMAL, ""), ("sq1", KIND_NORMAL, ""), ("333bf", KIND_NORMAL, ""),
                     ("333", KIND_TRAINING, "pll"), ("222", KIND_TRAINING, "eg"))],
        "next": store.next_session_number(),
    }


def scenario(seed, lang):
    i18n.set_language(lang)
    rng = np.random.default_rng(seed)
    CLOCK[0] = NOW
    with tempfile.TemporaryDirectory() as folder:
        store = store_in(folder)
    store.sessions[0].created = store.sessions[0].used = CLOCK[0]
    steps = []
    for _ in range(80):
        CLOCK[0] += 60
        n = len(store.sessions)
        r = rng.random()
        i = int(rng.integers(0, n))
        if r < 0.35:
            event = str(rng.choice(EVENT_ORDER))
            name = None if rng.random() < 0.6 else CUSTOM_NAMES[int(rng.integers(0, len(CUSTOM_NAMES)))]
            kind, training = KIND_NORMAL, {}
            if EVENTS[event].training and rng.random() < 0.5:
                kind = KIND_TRAINING
                training = {"set": str(rng.choice(EVENTS[event].training)), "cases": ["a", "b"][:int(rng.integers(0, 3))]}
            s = store.new_session(event, name, kind, dict(training))
            s.created = s.used = CLOCK[0]
            op = {"op": "new", "event": event, "name": name, "kind": kind,
                  "set": training.get("set", ""), "cases": training.get("cases", [])}
        elif r < 0.5:
            store.delete_session(store.sessions[i].id)
            if n == 1:
                store.sessions[0].created = store.sessions[0].used = CLOCK[0]
            op = {"op": "delete", "index": i}
        elif r < 0.6:
            order = [int(x) for x in rng.permutation(n)[:int(rng.integers(0, n + 1))]]
            store.reorder([store.sessions[j].id for j in order])
            op = {"op": "reorder", "order": order}
        elif r < 0.7:
            current = bool(rng.random() < 0.3)
            store.touch(None if current else store.sessions[i].id)
            op = {"op": "touch", "index": None if current else i}
        elif r < 0.8:
            name = CUSTOM_NAMES[int(rng.integers(0, len(CUSTOM_NAMES)))] or "senza nome"
            store.sessions[i].name = name
            op = {"op": "rename", "index": i, "name": name}
        else:
            store.current_id = store.sessions[i].id
            op = {"op": "open", "index": i}
        op.update(now=ms(CLOCK[0]), current=current_index(store), queries=queries(store),
                  sessions=[[s.name, s.event, s.kind, s.training.get("set", ""), s.training.get("cases", []),
                             ms(s.created), ms(s.used)] for s in store.sessions])
        steps.append(op)
    i18n.set_language("it")
    return {"lang": lang, "now": ms(NOW), "steps": steps}


# -- csTimer --------------------------------------------------------------------------------

def times(n, start=1700000000, raw=12000):
    return [[[2000 if i % 7 == 3 else (-1 if i % 11 == 5 else 0), raw + 37 * i], f"R{i} U", "c" if i % 5 == 0 else "",
             start + 90 * i] for i in range(n)]


def cstimer_docs():
    session_data = {
        "1": {"name": 1, "opt": {}, "rank": 1},
        "2": {"name": "OH", "opt": {"scrType": "333oh"}, "rank": 2},
        "3": {"name": 3, "opt": {"scrType": "555wca"}, "rank": 3},
        "4": {"name": "vuota", "opt": {"scrType": "222so"}, "rank": 4},
        "5": {"name": "5", "opt": {"scrType": "222so"}, "rank": 5},
        "6": {"name": "Sessione 1 (3x3)", "scr": "pyrso", "rank": 6},
        "7": {"name": "007", "opt": {"scrType": "sqrs"}, "rank": 7},
    }
    typical = {"session1": json.dumps(times(6)), "session2": times(4, 1700100000), "session3": json.dumps(times(3)),
               "session4": "[]", "session5": json.dumps(times(2, 1699000000)), "session6": times(3, 1700200000),
               "session7": times(1, 1700300000),
               "properties": {"sessionData": json.dumps(session_data), "altro": 1}}
    as_text = dict(typical, properties=json.dumps({"sessionData": session_data}))
    reordered = copy.deepcopy(session_data)
    for k, rank in zip("1234567", (7, 6, 5, 4, 3, 2, 1)):
        reordered[k]["rank"] = rank
    reordered["2"]["rank"] = 2.5
    del reordered["5"]["rank"]
    odd = [
        [[0, 12340], "senza data", ""], [[0, 12350], "data zero", "", 0], [[0, 12360], "con data", "", 1700000500],
        [[0, 12370], "senza data dopo", ""], [[0, 12380], "data testo", "", "1700000600"],
        [[0, 12390], "data illeggibile", "", "ieri"], [["0", "12400"], "numeri come testo", "", 1700000700],
        [[2000.0, 12410.9], "numeri con la virgola", "", 1700000800.5], [[-1, 0], "dnf", "", 1700000900],
        [[5, 12420], "penalità sconosciuta", "", 1700001000], [[0], "corta", "", 1700001100], [], "x", 5, None,
        [[0, 12430]], [[0, 12440], 5, None, 1700001200], [[None, 12450], "nullo", "", 1700001300],
        [[0, 12460], "data nulla", "", None], [[0, 12470], "data falsa", "", False],
        [[True, 12480], "penalità vera", "", 1700001400], [12490, "tempo non lista", "", 1700001500],
    ]
    return [
        ("tipico", typical),
        ("proprietà come testo", as_text),
        ("ordine da rank", dict(typical, properties={"sessionData": reordered})),
        ("senza proprietà", {"session1": times(3), "session12": times(2, 1600000000), "session3": "[]", "altro": 5}),
        ("solve strane", {"session1": odd, "properties": {"sessionData": {"1": {"name": "strane"}}}}),
        ("tutte saltate", {"session1": times(2), "properties": {"sessionData": {"1": {"name": "6x6", "opt": {"scrType": "666wca"}}}}}),
        ("tutte vuote", {"session1": [], "session2": "[]"}),
        ("nomi ripetuti", {"session1": times(2), "session2": times(2, 1700050000), "session3": times(2, 1700060000),
                           "properties": {"sessionData": {"1": {"name": "Gara"}, "2": {"name": "Gara"}, "3": {"name": 1}}}}),
        ("nessuna sessione", {"properties": {}, "sessionX": [], "session": []}),
        ("non è un oggetto", [1, 2, 3]),
        ("solve illeggibili", {"session1": "[[[0, 12340]"}),
        ("proprietà illeggibili", {"session1": times(1), "properties": "{"}),
    ]


def start_store(folder, kind):
    CLOCK[0] = NOW
    store = store_in(folder)
    store.sessions[0].created = store.sessions[0].used = NOW
    if kind == "usato":
        store.current.add_solve(Solve(10000, PEN_OK, "R", NOW + 5))
    elif kind == "due":
        s = store.new_session("222")
        s.created = s.used = NOW
    elif kind == "evento":
        store.sessions[0].event = "pyram"
    return store


def cstimer_case(label, doc):
    text = json.dumps(doc)
    out = {"label": label, "text": text, "stores": {}}
    for kind in ("nuovo", "usato", "due", "evento"):
        with tempfile.TemporaryDirectory() as folder:
            store = start_store(folder, kind)
            path = os.path.join(folder, "cstimer.txt")
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            try:
                n_sess, n_solves, skipped = store.import_cstimer(path)
            except Exception:
                out["stores"][kind] = {"error": True}
                continue
            out["stores"][kind] = {"imported": [n_sess, n_solves], "skipped": skipped, "current": current_index(store),
                                   "sessions": [session_row(s) for s in store.sessions]}
    return out


# -- ricerca --------------------------------------------------------------------------------

TZ = timezone(timedelta(hours=1))


def fixed_day_range(a, b):
    """`search._day_range` con un fuso fisso (+01:00), così i dati non dipendono dal PC."""
    a = max(a, search.FIRST_DAY)
    try:
        start = datetime(a.year, a.month, a.day, tzinfo=TZ)
        end = datetime(b.year, b.month, b.day, tzinfo=TZ) + timedelta(days=1)
        return start.timestamp(), end.timestamp()
    except (ValueError, OverflowError):
        return None


QUERIES = [
    "", "dnf", "DNF", "+2", "clean", "*", "pb", "pb2", "PB3", "ao5:pb", "ao12:pb2", "mo3:pb", "single:pb4",
    "ao2:pb", "ao3:pb", "ao100000:pb", "ao100001:pb", "ao:pb", "pb0", "pbx", "x:pb", "pb:pb", "<12", "<=12", ">15",
    ">=15.5", "<1:05", "10-12", "12-10", "10–12", "12", "12.3", "12,34", "12.345", "12.3456", "1:05", "1:05.2",
    "< 12", "21/09", "21/9", "1/1", "31/12", "29/02", "29/02/2024", "30/02", "21/09/26", "21/09/2026",
    "21/09/1969", "01/01/1970", "02/01/1970", "21/09-23/09", "23/09-21/09", "21/09/2025-23/09/2026",
    "21/09–23/09", "32/01", "21/13", "oggi", "ieri", "today", "yesterday", "OGGI", "last:7d", "last:1d",
    "last:0d", "last:99999d", "last:7", "last:d", "LAST:3D", "comment:bello", "Comment:Bello", 'comment:"due parole"',
    "scramble:R2", "case:*", "recon:*", "case:pll_Ua", "comment:", "comment:a:b", "note:x", "bella solve",
    '"che solve"', '"  "', '""', "perché", "PERCHÉ così", 'abc"def ghi', 'x"y z"w', "12 dnf bella",
    "dnf +2 clean", "12.3.4", "1:2:3", "-5", "5-", "a-b", "12-", "<", "<=", ">x", "12x", "<12 >10", "10-12 dnf",
    '21/09 12 bella "due parole" comment:x', "21/09/999", "21/09/0099", "5", "0", "00", "1:5", "13/11-15/11",
    "14/11", "15/11/2026", "COMMENT:*", "scramble:*", '"perché così"', "È", "9.9-10.02", "<=9.99", ">=20",
]
TODAYS = [date(2026, 11, 15), date(2026, 1, 10), date(2024, 2, 29), date(1970, 1, 5)]


def bound(v):
    return None if math.isinf(v) else math.ceil(v)


def query_row(q):
    return {"words": q.words, "time_ranges": [[bound(a), bound(b)] for a, b in q.time_ranges],
            "date_ranges": [[ms(a), ms(b)] for a, b in q.date_ranges], "dnf": q.dnf, "plus2": q.plus2,
            "clean": q.clean, "annotated": q.annotated, "fields": [list(f) for f in q.fields],
            "ranks": [list(r) for r in q.ranks], "empty": q.empty}


COMMENTS = ["", "", "", "bella", "Perché così", "pop", "due parole qui", "PB!", "lock up", "che solve bella",
            "   ", "bello", "a:b", "x"]


def search_session(rng, name, event, n, today, kind=KIND_NORMAL):
    s = Session(name=name, event=event, kind=kind)
    noon = datetime(today.year, today.month, today.day, 12, tzinfo=TZ).timestamp()
    for i in range(n):
        day = int(rng.integers(0, 12))
        pen = int(rng.choice([PEN_OK] * 8 + [PEN_PLUS2, PEN_DNF]))
        raw = int(rng.choice([9990, 10000, 10020, 12000, 12340, 12345, 12399, 15000, 15500, 20000, 65200]))
        if rng.random() < 0.7:
            raw = int(max(500, rng.normal(13000, 2500)))
        solve = Solve(raw, pen, " ".join(rng.choice(["R", "U2", "F'", "R2", "D", "L'"], 6)),
                      noon - 86400 * day + int(rng.integers(-43000, 43000)) + i / 1000.0,
                      COMMENTS[int(rng.integers(0, len(COMMENTS)))])
        if rng.random() < 0.15:
            solve.recon = "R U R' // croce"
        if kind == KIND_TRAINING:
            solve.case = str(rng.choice(["pll_Ua", "pll_T", "pll_Z"]))
        s.solves.append(solve)
    s.solves.sort(key=lambda x: x.date)
    return s


def search_data():
    search._day_range = fixed_day_range
    parsed = [{"text": t, "today": today.isoformat(), "query": query_row(search.parse_query(t, today))}
              for today in TODAYS for t in QUERIES]
    rng = np.random.default_rng(505)
    today = TODAYS[0]
    sessions = {"A": search_session(rng, "A", "333", 170, today), "B": search_session(rng, "B", "333", 60, today),
                "C": search_session(rng, "C", "333", 40, today, KIND_TRAINING)}
    pool = [sessions["A"], sessions["B"]]
    matches = []
    for text in QUERIES:
        q = search.parse_query(text, today)
        matches.append({
            "text": text,
            "alone": {k: search.matching(s, q, False).tolist() for k, s in sessions.items()},
            "ranked": {k: search.matching(sessions[k], q, False, pool).tolist() for k in ("A", "B")},
        })
    return {"offset_seconds": 3600, "parsed": parsed, "today": today.isoformat(),
            "sessions": {k: session_row(s, dates=False) for k, s in sessions.items()}, "matches": matches,
            "normalize": [[t, search.normalize(t)] for t in
                          ["Perché È Così", "ÀÈÌÒÙ àèìòù", "Çà et là", "straße", "ŁÓDŹ", "naïve café", "ABC xyz 123", ""]]}


def export():
    write("model.json", {
        "names": names_data(),
        "legacy": [legacy_case(d) for d in legacy_docs()],
        "scenarios": [scenario(606, "it"), scenario(707, "en"), scenario(808, "it")],
        "now": ms(NOW),
    })
    write("cstimer.json", {"now": ms(NOW), "cases": [cstimer_case(label, doc) for label, doc in cstimer_docs()]})
    write("search.json", search_data())
