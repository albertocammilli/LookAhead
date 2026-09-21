"""Sessioni, solve e salvataggio su disco (JSON, scrittura atomica)."""

from __future__ import annotations

import json
import os
import time
import uuid
from dataclasses import dataclass, field

from .events import CSTIMER_SCRTYPE, DEFAULT_EVENT, EVENTS, get_event
from .stats import SessionStats
from .timefmt import PEN_DNF, PEN_OK, PEN_PLUS2

FORMAT = "cstimerpro"
FORMAT_VERSION = 1


@dataclass
class Solve:
    raw: int                      # tempo del timer in ms, senza penalità
    penalty: int = PEN_OK         # 0, 2000 (+2) o -1 (DNF)
    scramble: str = ""
    date: float = field(default_factory=time.time)
    comment: str = ""

    def to_json(self):
        return [self.raw, self.penalty, self.scramble, round(self.date, 3), self.comment]

    @staticmethod
    def from_json(a) -> "Solve":
        raw, pen, scr, date, comment = (list(a) + [0, 0, "", 0, ""][len(a):])[:5]
        pen = int(pen)
        if pen not in (PEN_OK, PEN_PLUS2, PEN_DNF):
            pen = PEN_OK
        return Solve(int(raw), pen, str(scr), float(date), str(comment))


@dataclass
class Session:
    name: str
    event: str
    id: str = field(default_factory=lambda: uuid.uuid4().hex[:12])
    created: float = field(default_factory=time.time)
    used: float = field(default_factory=time.time)       # ultimo utilizzo
    solves: list[Solve] = field(default_factory=list)
    stats: SessionStats = field(default_factory=SessionStats, repr=False)

    def to_json(self):
        return {"id": self.id, "name": self.name, "event": self.event,
                "created": round(self.created, 3), "used": round(self.used, 3),
                "solves": [s.to_json() for s in self.solves]}

    @staticmethod
    def from_json(d) -> "Session":
        ev = d.get("event", DEFAULT_EVENT)
        if ev not in EVENTS:
            ev = DEFAULT_EVENT
        return Session(name=str(d.get("name", "Sessione")), event=ev,
                       id=str(d.get("id") or uuid.uuid4().hex[:12]),
                       created=float(d.get("created", time.time())),
                       used=float(d.get("used", d.get("created", 0.0))),
                       solves=[Solve.from_json(a) for a in d.get("solves", [])])


def atomic_write_json(path: str, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


class Store:
    def __init__(self, path: str):
        self.path = path
        self.sessions: list[Session] = []
        self.current_id: str | None = None
        self.load()

    # -- persistenza ----------------------------------------------------------------
    def load(self):
        data = None
        for p in (self.path, self.path + ".bak"):
            if os.path.exists(p):
                try:
                    with open(p, encoding="utf-8") as f:
                        data = json.load(f)
                    break
                except Exception:
                    data = None
        self._from_data(data or {})

    def _from_data(self, data):
        self.sessions = [Session.from_json(d) for d in data.get("sessions", [])]
        if not self.sessions:
            self.sessions = [Session(name=EVENTS[DEFAULT_EVENT].name, event=DEFAULT_EVENT)]
        self.current_id = data.get("current")
        if self.find(self.current_id) is None:
            self.current_id = self.sessions[0].id

    def to_data(self):
        return {"format": FORMAT, "version": FORMAT_VERSION, "current": self.current_id,
                "sessions": [s.to_json() for s in self.sessions]}

    def save(self):
        if os.path.exists(self.path):
            try:
                os.replace(self.path, self.path + ".bak")
            except OSError:
                pass
        atomic_write_json(self.path, self.to_data())

    # -- sessioni ---------------------------------------------------------------------
    def find(self, sid) -> Session | None:
        return next((s for s in self.sessions if s.id == sid), None)

    @property
    def current(self) -> Session:
        return self.find(self.current_id) or self.sessions[0]

    def unique_name(self, base: str) -> str:
        names = {s.name for s in self.sessions}
        if base not in names:
            return base
        k = 2
        while f"{base} ({k})" in names:
            k += 1
        return f"{base} ({k})"

    def new_session(self, event: str, name: str | None = None) -> Session:
        s = Session(name=name or self.unique_name(get_event(event).name), event=event)
        self.sessions.append(s)
        self.current_id = s.id
        return s

    def delete_session(self, sid: str):
        self.sessions = [s for s in self.sessions if s.id != sid]
        if not self.sessions:
            self.sessions = [Session(name=EVENTS[DEFAULT_EVENT].name, event=DEFAULT_EVENT)]
        if self.find(self.current_id) is None:
            self.current_id = self.sessions[-1].id

    def session_for_event(self, event: str) -> Session | None:
        """Sessione dell'evento usata più di recente."""
        cands = [s for s in self.sessions if s.event == event]
        return max(cands, key=lambda s: s.used) if cands else None

    def touch(self, sid: str | None = None):
        s = self.find(sid or self.current_id)
        if s is not None:
            s.used = time.time()

    # -- import / export ----------------------------------------------------------------
    def export_file(self, path: str, settings: dict | None = None):
        data = self.to_data()
        data["exported"] = time.time()
        if settings is not None:
            data["settings"] = settings
        atomic_write_json(path, data)

    @staticmethod
    def read_backup(path: str) -> dict:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        if data.get("format") != FORMAT:
            raise ValueError("Il file non è un backup di csTimer Pro.")
        return data

    def replace_with(self, data: dict):
        self._from_data(data)

    def import_cstimer(self, path: str) -> tuple[int, int, list[str]]:
        """Aggiunge le sessioni di un export di csTimer.
        Restituisce (sessioni importate, solve importate, sessioni saltate)."""
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        props = data.get("properties", {})
        if isinstance(props, str):
            props = json.loads(props)
        sdata = props.get("sessionData", {})
        if isinstance(sdata, str):
            sdata = json.loads(sdata)
        keys = [k for k in data if k.startswith("session") and k[7:].isdigit()]
        if not keys:
            raise ValueError("Nessuna sessione di csTimer trovata nel file.")

        def rank(k):
            meta = sdata.get(k[7:], {}) if isinstance(sdata, dict) else {}
            return (meta.get("rank", int(k[7:])), int(k[7:]))

        n_sess = n_solves = 0
        skipped: list[str] = []
        for key in sorted(keys, key=rank):
            idx = key[7:]
            times = data[key]
            if isinstance(times, str):
                times = json.loads(times)
            meta = sdata.get(idx, {}) if isinstance(sdata, dict) else {}
            name = str(meta.get("name", idx))
            opt = meta.get("opt", {}) or {}
            scr_type = opt.get("scrType", meta.get("scr", "333"))
            if not times:
                continue
            event = CSTIMER_SCRTYPE.get(scr_type)
            if event is None:
                skipped.append(f"{name} ({scr_type}, {len(times)} tempi)")
                continue
            solves = []
            for t in times:
                try:
                    tm = t[0]
                    pen, raw = int(tm[0]), int(tm[1])
                    penalty = PEN_DNF if pen == -1 else (PEN_PLUS2 if pen == 2000 else PEN_OK)
                    solves.append(Solve(raw, penalty, str(t[1] if len(t) > 1 else ""),
                                        float(t[3]) if len(t) > 3 and t[3] else time.time(),
                                        str(t[2] if len(t) > 2 else "")))
                except (TypeError, ValueError, IndexError):
                    continue
            if not solves:
                continue
            base = name if not name.isdigit() else f"csTimer {name}"
            s = Session(name=self.unique_name(base), event=event, solves=solves,
                        created=solves[0].date, used=solves[-1].date)
            self.sessions.append(s)
            n_sess += 1
            n_solves += len(solves)
        return n_sess, n_solves, skipped
