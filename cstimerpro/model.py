"""Sessioni, solve e salvataggio su disco (JSON, scrittura atomica)."""

from __future__ import annotations

from cstimerpro.i18n import tr

import json
import os
import re
import time
import uuid
from dataclasses import dataclass, field

import numpy as np

from .events import CSTIMER_SCRTYPE, DEFAULT_EVENT, EVENTS, get_event
from .stats import SessionStats
from .timefmt import PEN_DNF, PEN_OK, PEN_PLUS2

FORMAT = "cstimerpro"
FORMAT_VERSION = 1

# nome predefinito: "Sessione 3 (2x2)"
_DEFAULT_NAME_RE = re.compile(r"^(?:Sessione|Session) (\d+)(?: \((.*)\))?$")


def session_name(number: int, event: str) -> str:
    return tr('Sessione {0} ({1})', f'{number}', f'{get_event(event).short_name}')


def default_name_number(name: str) -> int | None:
    """Numero di un nome predefinito ("Sessione 3 (2x2)" -> 3), altrimenti None."""
    m = _DEFAULT_NAME_RE.match(name)
    return int(m.group(1)) if m else None


@dataclass
class Solve:
    raw: int                      # tempo del timer in ms, senza penalità
    penalty: int = PEN_OK         # 0, 2000 (+2) o -1 (DNF)
    scramble: str = ""
    date: float = field(default_factory=time.time)
    comment: str = ""
    splits: list[int] | None = None   # durata di ogni fase (sessioni a fasi): la somma è `raw`
    case: str = ""                    # caso dell'allenamento ("pll_Ua", "oll_27"...)
    recon: str = ""                   # ricostruzione: le mosse della solve

    def to_json(self):
        a = [self.raw, self.penalty, self.scramble, round(self.date, 3), self.comment]
        extra = {k: v for k, v in (("splits", self.splits), ("case", self.case), ("recon", self.recon)) if v}
        return a + [extra] if extra else a

    @staticmethod
    def from_json(a) -> "Solve":
        raw, pen, scr, date, comment = (list(a) + [0, 0, "", 0, ""][len(a):])[:5]
        pen = int(pen)
        if pen not in (PEN_OK, PEN_PLUS2, PEN_DNF):
            pen = PEN_OK
        extra = a[5] if len(a) > 5 and isinstance(a[5], dict) else {}
        splits = extra.get("splits")
        if not (isinstance(splits, list) and splits and all(isinstance(x, int) and x >= 0 for x in splits)):
            splits = None
        return Solve(int(raw), pen, str(scr), float(date), str(comment), splits,
                     str(extra.get("case", "")), str(extra.get("recon", "")))


# tipi di sessione: le normali; quelle a fasi (tempi divisi, record solo interni) e quelle
# di allenamento dei casi (escluse da record, notifiche e Profilo)
KIND_NORMAL, KIND_PHASES, KIND_TRAINING = "normal", "phases", "training"
SESSION_KINDS = (KIND_NORMAL, KIND_PHASES, KIND_TRAINING)


@dataclass
class Session:
    name: str
    event: str
    id: str = field(default_factory=lambda: uuid.uuid4().hex[:12])
    created: float = field(default_factory=time.time)
    used: float = field(default_factory=time.time)       # ultimo utilizzo
    solves: list[Solve] = field(default_factory=list)
    kind: str = KIND_NORMAL
    phases: list[str] = field(default_factory=list)      # nomi delle fasi (sessione a fasi)
    training: dict = field(default_factory=dict)         # {"set": "pll", "cases": [...]} (allenamento)
    stats: SessionStats = field(default_factory=SessionStats, repr=False)

    @property
    def is_normal(self) -> bool:
        return self.kind == KIND_NORMAL

    def to_json(self):
        d = {"id": self.id, "name": self.name, "event": self.event,
             "created": round(self.created, 3), "used": round(self.used, 3)}
        if self.kind == KIND_PHASES:
            d.update(kind=self.kind, phases=list(self.phases))
        elif self.kind == KIND_TRAINING:
            d.update(kind=self.kind, training=dict(self.training))
        d["solves"] = [s.to_json() for s in self.solves]
        return d

    def ensure_stats(self, millis: bool) -> SessionStats:
        """Statistiche aggiornate: si ricalcolano solo se non descrivono più le solve."""
        if not self.stats.valid_for(len(self.solves), millis):
            self.stats.recompute(self.solves, millis)
        return self.stats

    # modifiche che tengono allineate le statistiche già calcolate (senza ricalcolarle)
    def add_solve(self, solve: Solve):
        self.solves.append(solve)
        self.used = solve.date
        if self.stats.count() == len(self.solves) - 1:
            self.stats.append(solve)

    def set_penalty(self, i: int, penalty: int):
        self.solves[i].penalty = penalty
        if self.stats.count() == len(self.solves):
            self.stats.update(i, self.solves[i])

    def delete_solve(self, i: int):
        del self.solves[i]
        if self.stats.count() == len(self.solves) + 1:
            self.stats.remove(i)

    def insert_solve(self, i: int, solve: Solve):
        """Rimette una solve eliminata al suo posto (annulla)."""
        self.solves.insert(i, solve)
        if self.stats.count() == len(self.solves) - 1:
            self.stats.insert(i, solve)

    @staticmethod
    def from_json(d) -> "Session":
        ev = d.get("event", DEFAULT_EVENT)
        if ev not in EVENTS:
            ev = DEFAULT_EVENT
        kind = d.get("kind", KIND_NORMAL)
        if kind not in SESSION_KINDS:
            kind = KIND_NORMAL
        phases = [str(p) for p in d.get("phases", []) if str(p).strip()] if kind == KIND_PHASES else []
        training = d.get("training") if kind == KIND_TRAINING and isinstance(d.get("training"), dict) else {}
        return Session(name=str(d.get("name", tr('Sessione'))), event=ev,
                       id=str(d.get("id") or uuid.uuid4().hex[:12]),
                       created=float(d.get("created", time.time())),
                       used=float(d.get("used", d.get("created", 0.0))),
                       solves=[Solve.from_json(a) for a in d.get("solves", [])],
                       kind=kind, phases=phases, training=training)


@dataclass
class SessionView:
    """Copia leggera di una sessione per i thread di analisi (Profilo, grafico grande):
    niente oggetti Solve, solo gli array delle statistiche, che non cambiano più."""
    id: str
    name: str
    event: str
    used: float
    stats: SessionStats
    kind: str = KIND_NORMAL
    phases: tuple[str, ...] = ()
    splits: np.ndarray | None = None     # sessioni a fasi: durata di ogni fase (nan se manca)
    cases: tuple[str, ...] = ()          # allenamento: caso di ogni solve
    training: dict | None = None

    @property
    def is_normal(self) -> bool:
        return self.kind == KIND_NORMAL

    @staticmethod
    def of(session: Session, millis: bool) -> "SessionView":
        view = SessionView(session.id, session.name, session.event, session.used,
                           session.ensure_stats(millis).copy(), session.kind)
        if session.kind == KIND_PHASES:
            view.phases = tuple(session.phases)
            view.splits = phase_matrix(session)
        elif session.kind == KIND_TRAINING:
            view.cases = tuple(s.case for s in session.solves)
            view.training = dict(session.training)
        return view

    def ensure_stats(self, millis: bool) -> SessionStats:
        if self.stats.millis != millis:
            self.stats.set_arrays(self.stats.raws, self.stats.pens, self.stats.dates, millis)
        return self.stats


def phase_matrix(session: Session) -> np.ndarray:
    """Durate delle fasi di una sessione a fasi: una riga per solve (nan dove mancano o se
    il numero di fasi non è quello della sessione)."""
    k = len(session.phases)
    out = np.full((len(session.solves), k), np.nan)
    for i, s in enumerate(session.solves):
        if s.splits and len(s.splits) == k:
            out[i] = s.splits
    return out


def to_json_text(data) -> str:
    # dumps + una sola scrittura: json.dump scrive a pezzi ed è ~4 volte più lento
    return json.dumps(data, ensure_ascii=False, separators=(",", ":"))


def atomic_write_text(path: str, text: str):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def atomic_write_json(path: str, data):
    atomic_write_text(path, to_json_text(data))


def purge_removed_sessions(data: dict) -> bool:
    """Rimuove definitivamente le sessioni a fasi e i tempi divisi, anche dai backup."""
    old = data.get("sessions", [])
    kept = [s for s in old if s.get("kind") != KIND_PHASES]
    changed = len(old) != len(kept)
    for session in kept:
        for solve in session.get("solves", []):
            if len(solve) > 5 and isinstance(solve[5], dict) and "splits" in solve[5]:
                del solve[5]["splits"]
                changed = True
    if changed:
        data["sessions"] = kept
        if data.get("current") not in {s.get("id") for s in kept}:
            data["current"] = kept[0].get("id") if kept else None
    return changed


class Store:
    def __init__(self, path: str):
        self.path = path
        self.sessions: list[Session] = []
        self.current_id: str | None = None
        # salvataggio: JSON già pronto di ogni sessione (scritto solo dal thread di
        # salvataggio) e sessioni cambiate da allora; ogni solve riscrive solo la sua
        self._encoded: dict[str, str] = {}
        self._dirty: set[str] = set()
        self._dirty_all = True
        self.load()

    # -- persistenza ----------------------------------------------------------------
    def load(self):
        data = None
        for p in (self.path, self.path + ".bak"):
            if os.path.exists(p):
                try:
                    with open(p, encoding="utf-8") as f:
                        candidate = json.load(f)
                except (OSError, ValueError):
                    continue
                if purge_removed_sessions(candidate):
                    atomic_write_json(p, candidate)
                if data is None:
                    data = candidate
        self._from_data(data or {})

    def _from_data(self, data):
        purge_removed_sessions(data)
        self._encoded = {}
        self._dirty_all = True
        self.sessions = [Session.from_json(d) for d in data.get("sessions", [])]
        if not self.sessions:
            self.sessions = [Session(name=session_name(1, DEFAULT_EVENT), event=DEFAULT_EVENT)]
        self.current_id = data.get("current")
        if self.find(self.current_id) is None:
            self.current_id = self.sessions[0].id

    def to_data(self):
        return {"format": FORMAT, "version": FORMAT_VERSION, "current": self.current_id,
                "sessions": [s.to_json() for s in self.sessions]}

    def mark_dirty(self, sid: str | None = None):
        """Sessione `sid` cambiata (None: tutte, per esempio ordine o nomi)."""
        if sid is None:
            self._dirty_all = True
        else:
            self._dirty.add(sid)

    def save(self):
        self.write_snapshot(self.snapshot())

    def snapshot(self) -> tuple:
        """Sul thread dell'interfaccia: diventano dizionari solo le sessioni cambiate
        (None per le altre, già pronte in JSON)."""
        encoded = self._encoded
        parts = [(s.id, s.to_json() if self._dirty_all or s.id in self._dirty or s.id not in encoded else None)
                 for s in self.sessions]
        self._dirty = set()
        self._dirty_all = False
        return self.current_id, parts

    def write_snapshot(self, snapshot: tuple):
        """Scrive uno snapshot di `snapshot()`; gira anche nel thread di salvataggio."""
        current, parts = snapshot
        encoded = dict(self._encoded)
        for sid, d in parts:
            if d is not None:
                encoded[sid] = to_json_text(d)
        self._encoded = {sid: encoded[sid] for sid, _ in parts}
        head = to_json_text({"format": FORMAT, "version": FORMAT_VERSION, "current": current})
        text = head[:-1] + ',"sessions":[' + ",".join(self._encoded[sid] for sid, _ in parts) + "]}"
        if os.path.exists(self.path):
            try:
                os.replace(self.path, self.path + ".bak")
            except OSError:
                pass
        atomic_write_text(self.path, text)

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

    def next_session_number(self) -> int:
        """Numero della prossima sessione: uno in più del massimo tra i nomi predefiniti."""
        nums = [n for n in (default_name_number(s.name) for s in self.sessions) if n is not None]
        return max(nums, default=0) + 1

    def default_name(self, event: str, kind: str = KIND_NORMAL, training_set: str = "") -> str:
        """"Sessione 3 (2x2)"; per le sessioni speciali "Fasi (3x3)" e "Allenamento PLL (3x3)"."""
        short = get_event(event).short_name
        if kind == KIND_PHASES:
            return self.unique_name(tr('Fasi ({0})', f'{short}'))
        if kind == KIND_TRAINING:
            return self.unique_name(f"Algorithm trainer {training_set.upper()} ({short})")
        return self.unique_name(session_name(self.next_session_number(), event))

    def new_session(self, event: str, name: str | None = None, kind: str = KIND_NORMAL,
                    phases: list[str] | None = None, training: dict | None = None) -> Session:
        if kind == KIND_PHASES:
            raise ValueError(tr('La funzione Tempi divisi è stata rimossa'))
        s = Session(name=name or self.default_name(event, kind, (training or {}).get("set", "")), event=event,
                    kind=kind, phases=list(phases or []), training=dict(training or {}))
        self.sessions.append(s)
        self.current_id = s.id
        return s

    def delete_session(self, sid: str):
        self.sessions = [s for s in self.sessions if s.id != sid]
        if not self.sessions:
            self.sessions = [Session(name=session_name(1, DEFAULT_EVENT), event=DEFAULT_EVENT)]
        if self.find(self.current_id) is None:
            self.current_id = self.sessions[-1].id

    def reorder(self, ids: list[str]):
        """Nuovo ordine delle sessioni (le sessioni non elencate restano in fondo)."""
        pos = {sid: i for i, sid in enumerate(ids)}
        self.sessions.sort(key=lambda s: pos.get(s.id, len(pos)))

    def session_for_event(self, event: str, kind: str = KIND_NORMAL, training_set: str | None = None) -> Session | None:
        """Sessione dell'evento (di quel tipo, e per l'allenamento di quel gruppo di casi)
        usata più di recente."""
        cands = [s for s in self.sessions if s.event == event and s.kind == kind
                 and (training_set is None or s.training.get("set") == training_set)]
        return max(cands, key=lambda s: s.used) if cands else None

    def touch(self, sid: str | None = None):
        s = self.find(sid or self.current_id)
        if s is not None:
            s.used = time.time()

    # -- import / export ----------------------------------------------------------------
    def export_file(self, path: str, settings: dict | None = None, extras: dict | None = None):
        """Sessioni, più le impostazioni e le parti extra (profilo, obiettivi, immagini:
        backup.pack_extras) se date."""
        data = self.to_data()
        data["exported"] = time.time()
        if settings is not None:
            data["settings"] = settings
        if extras:
            data.update(extras)
        atomic_write_json(path, data)

    @staticmethod
    def read_backup(path: str) -> dict:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        if data.get("format") != FORMAT:
            raise ValueError(tr('Il file non è un backup di Look Ahead.'))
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
            raise ValueError(tr('Nessuna sessione di csTimer trovata nel file.'))

        def rank(k):
            meta = sdata.get(k[7:], {}) if isinstance(sdata, dict) else {}
            return (meta.get("rank", int(k[7:])), int(k[7:]))

        # prima si legge tutto, poi si modifica lo store (un file rovinato non lascia metà import)
        parsed: list[tuple[str, str, list[Solve]]] = []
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
                skipped.append(tr('{0} ({1}, {2} tempi)', f'{name}', f'{scr_type}', f'{len(times)}'))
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
            if solves:
                parsed.append((name, event, solves))

        # la sola sessione vuota creata all'avvio viene sostituita dalle sessioni importate
        placeholder = self.sessions[0] if len(self.sessions) == 1 and not self.sessions[0].solves else None
        if placeholder is not None and parsed:
            self.sessions.remove(placeholder)       # così il suo nome non occupa "Sessione 1"
        imported: list[Session] = []
        for name, event, solves in parsed:
            # csTimer numera le sessioni: "3" diventa "Sessione 3 (2x2)"; i nomi scelti
            # dall'utente restano invariati
            base = session_name(int(name), event) if name.isdigit() else name
            s = Session(name=self.unique_name(base), event=event, solves=solves,
                        created=solves[0].date, used=solves[-1].date)
            self.sessions.append(s)
            imported.append(s)
        if placeholder is not None and imported:
            same = [s for s in imported if s.event == placeholder.event]
            self.current_id = max(same or imported, key=lambda s: s.used).id
        n_sess, n_solves = len(imported), sum(len(s.solves) for s in imported)
        return n_sess, n_solves, skipped
