"""Risolutore generico a tabella di distanza completa per puzzle piccoli.

Le coordinate dei pezzi sono ricavate dal modello geometrico (vedi
puzzles/geometry.py): così le mosse del risolutore sono per costruzione le
stesse che vengono disegnate a schermo.

Lo spazio degli stati è il prodotto di "proiezioni" (permutazione e
orientamento per ogni classe di pezzi). Una BFS vettorizzata con numpy calcola
la distanza esatta di ogni stato dal risolto (2x2: 3.674.160 stati, Pyraminx
senza tip: 933.120, Skewb: 3.149.280). La tabella viene salvata su disco.
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import hashlib
import math
import os
from collections import deque

import numpy as np

from ..puzzles.geometry import GeoPuzzle

UNREACHED = 255


def _group_pieces(puzzle: GeoPuzzle) -> list[list[int]]:
    groups: dict[tuple, list[int]] = {}
    for i, st in enumerate(puzzle.stickers):
        key = tuple(int(np.dot(n, st.center) - d > 0) for n, d in puzzle.cut_planes)
        groups.setdefault(key, []).append(i)
    pieces = []
    for stickers in groups.values():
        if len(stickers) == 3:
            stickers = _cyclic_order(puzzle, stickers)
        pieces.append(stickers)
    return pieces


def _cyclic_order(puzzle: GeoPuzzle, stickers: list[int]) -> list[int]:
    """Ordina gli adesivi di un pezzo in senso orario visto dall'esterno."""
    cs = np.array([puzzle.stickers[i].center for i in stickers])
    axis = cs.mean(axis=0)
    axis /= np.linalg.norm(axis)
    ref = cs[0] - axis * np.dot(cs[0], axis)
    ref /= np.linalg.norm(ref)
    other = np.cross(axis, ref)
    angles = []
    for c in cs:
        v = c - axis * np.dot(c, axis)
        angles.append(-math.atan2(np.dot(v, other), np.dot(v, ref)) % (2 * math.pi))
    order = sorted(range(len(stickers)), key=lambda k: angles[k])
    return [stickers[k] for k in order]


class PieceSolver:
    """Tabella di distanza esatta sullo spazio di stati raggiungibile con i
    generatori indicati (es. ["U", "R", "F"] per il 2x2)."""

    def __init__(self, puzzle: GeoPuzzle, generators: list[str], order: int,
                 exclude_piece=None, cache_dir: str | None = None, tag: str = ""):
        self.puzzle = puzzle
        self.generators = generators
        self.order = order
        # elenco mosse: per ogni generatore le potenze 1..order-1
        self.move_names: list[str] = []
        self.move_gen: list[int] = []
        self.move_pow: list[int] = []
        for gi, g in enumerate(generators):
            for p in range(1, order):
                if order == 4:
                    name = g + {1: "", 2: "2", 3: "'"}[p]
                else:
                    name = g + {1: "", 2: "'"}[p]
                self.move_names.append(name)
                self.move_gen.append(gi)
                self.move_pow.append(p)
        self.n_moves = len(self.move_names)

        pieces = _group_pieces(puzzle)
        sticker_piece = {}
        for pi, st in enumerate(pieces):
            for k, s in enumerate(st):
                sticker_piece[s] = (pi, k)
        # azione di ogni generatore sui pezzi: slot s -> (slot t, rotazione r)
        gen_maps = []
        for g in generators:
            perm = puzzle.perms[g]
            mp = {}
            for pi, st in enumerate(pieces):
                t, r = sticker_piece[int(perm[st[0]])]
                k = len(st)
                for i in range(k):
                    assert sticker_piece[int(perm[st[i]])] == (t, (i + r) % k), tr('pezzo non rigido')
                mp[pi] = (t, r)
            gen_maps.append(mp)
        active = [pi for pi in range(len(pieces))
                  if any(m[pi] != (pi, 0) for m in gen_maps)
                  and not (exclude_piece and exclude_piece(puzzle, pieces[pi]))]
        self.pieces = pieces
        self.sticker_piece = sticker_piece
        sizes = sorted({len(pieces[pi]) for pi in active})
        # proiezioni: (tipo, slots)
        self.projections = []
        for sz in sizes:
            slots = [pi for pi in active if len(pieces[pi]) == sz]
            self.projections.append(("perm", sz, slots))
            if sz > 1:
                self.projections.append(("ori", sz, slots))

        key = hashlib.sha1((puzzle.kind + tag + repr(generators) + repr(
            [(t, s, sl) for t, s, sl in self.projections])).encode()).hexdigest()[:12]
        self._build_projection_tables(gen_maps)
        self.size = int(np.prod(self.proj_sizes))
        self.dist = None
        cache_file = os.path.join(cache_dir, f"dist_{puzzle.kind}_{key}.npz") if cache_dir else None
        if cache_file and os.path.exists(cache_file):
            try:
                with np.load(cache_file) as z:
                    d = z["dist"]
                if d.shape == (self.size,):
                    self.dist = d
            except Exception:
                self.dist = None
        if self.dist is None:
            self.dist = self._bfs()
            if cache_file:
                os.makedirs(cache_dir, exist_ok=True)
                tmp = cache_file + ".tmp.npz"
                np.savez_compressed(tmp, dist=self.dist)
                os.replace(tmp, cache_file)
        self.dist_bytes = self.dist.tobytes()
        self.max_depth = int(self.dist[self.dist != UNREACHED].max())

    # -- tabelle -------------------------------------------------------------------
    def _build_projection_tables(self, gen_maps):
        self.proj_states: list[list[tuple]] = []
        self.proj_index: list[dict] = []
        self.proj_tables: list[list[list[int]]] = []   # [proj][mossa] -> lista
        for kind, sz, slots in self.projections:
            pos = {pi: i for i, pi in enumerate(slots)}

            def act(state, gm, kind=kind, sz=sz, slots=slots, pos=pos):
                new = [0] * len(slots)
                for i, pi in enumerate(slots):
                    t, r = gm[pi]
                    j = pos[t]
                    if kind == "perm":
                        new[j] = state[i]
                    else:
                        new[j] = (state[i] + r) % sz
                return tuple(new)

            start = tuple(range(len(slots))) if kind == "perm" else tuple([0] * len(slots))
            index = {start: 0}
            states = [start]
            gen_table = [[] for _ in gen_maps]
            q = deque([start])
            while q:
                s = q.popleft()
                for gm in gen_maps:
                    ns = act(s, gm)
                    if ns not in index:
                        index[ns] = len(states)
                        states.append(ns)
                        q.append(ns)
            for gi, gm in enumerate(gen_maps):
                gen_table[gi] = [index[act(s, gm)] for s in states]
            tables = []
            for m in range(self.n_moves):
                g, p = self.move_gen[m], self.move_pow[m]
                t = list(range(len(states)))
                for _ in range(p):
                    t = [gen_table[g][x] for x in t]
                tables.append(t)
            self.proj_states.append(states)
            self.proj_index.append(index)
            self.proj_tables.append(tables)
        self.proj_sizes = [len(s) for s in self.proj_states]
        self.np_tables = [np.array(t, dtype=np.int32).T.copy() for t in self.proj_tables]  # (stati, mosse)
        # moltiplicatori della radice mista
        mult = []
        acc = 1
        for sz in reversed(self.proj_sizes):
            mult.append(acc)
            acc *= sz
        self.proj_mult = list(reversed(mult))

    def _bfs(self) -> np.ndarray:
        dist = np.full(self.size, UNREACHED, dtype=np.uint8)
        dist[0] = 0
        frontier = np.array([0], dtype=np.int64)
        depth = 0
        chunk = 400_000
        while frontier.size:
            nxt_all = []
            for c0 in range(0, frontier.size, chunk):
                f = frontier[c0:c0 + chunk]
                comps = self._decompose_np(f)
                for m in range(self.n_moves):
                    idx = np.zeros(f.size, dtype=np.int64)
                    for p, comp in enumerate(comps):
                        idx += self.np_tables[p][comp, m].astype(np.int64) * self.proj_mult[p]
                    idx = idx[dist[idx] == UNREACHED]
                    if idx.size:
                        idx = np.unique(idx)
                        dist[idx] = depth + 1
                        nxt_all.append(idx)
            depth += 1
            frontier = np.unique(np.concatenate(nxt_all)) if nxt_all else np.array([], dtype=np.int64)
        return dist

    def _decompose_np(self, idx: np.ndarray) -> list[np.ndarray]:
        comps = []
        rem = idx
        for m in self.proj_mult:
            comps.append((rem // m).astype(np.int64))
            rem = rem % m
        return comps

    # -- operazioni su singoli stati (Python puro, per la ricerca) ------------------
    def decompose(self, idx: int) -> list[int]:
        out = []
        for m in self.proj_mult:
            q, idx = divmod(idx, m)
            out.append(q)
        return out

    def compose(self, comps) -> int:
        return sum(c * m for c, m in zip(comps, self.proj_mult))

    def move(self, idx: int, m: int) -> int:
        comps = self.decompose(idx)
        return sum(self.proj_tables[p][m][c] * self.proj_mult[p] for p, c in enumerate(comps))

    def distance(self, idx: int) -> int:
        return self.dist_bytes[idx]

    def random_state(self, rng) -> int:
        while True:
            idx = rng.randrange(self.size)
            if self.dist_bytes[idx] != UNREACHED:
                return idx

    def index_from_sticker_perm(self, pstate) -> int:
        """Indice dello stato a partire da una permutazione di adesivi:
        pstate[posizione] = adesivo originale che ora si trova lì."""
        comps = []
        for (kind, sz, slots), index in zip(self.projections, self.proj_index):
            vals = []
            for pi in slots:
                first = self.pieces[pi][0]
                orig_piece, k = self.sticker_piece[int(pstate[first])]
                if kind == "perm":
                    vals.append(slots.index(orig_piece))
                else:
                    # il pezzo ha l'adesivo 0 nella posizione (−k) dello slot
                    vals.append((-k) % sz)
            comps.append(index[tuple(vals)])
        return self.compose(comps)

    def inverse_name(self, m: int) -> str:
        g, p = self.move_gen[m], self.move_pow[m]
        inv = self.order - p
        for k in range(self.n_moves):
            if self.move_gen[k] == g and self.move_pow[k] == inv:
                return self.move_names[k]
        raise ValueError

    def search_exact(self, idx: int, length: int, rng, axis_mode: bool = False) -> list[int] | None:
        """Soluzione di esattamente `length` mosse, con ordine delle mosse
        casuale come in TNoodle (Pyraminx: offset su tutte le mosse; Skewb:
        offset sugli assi, poi X prima di X')."""
        n_gen = len(self.generators)
        per_gen = self.order - 1
        sol: list[int] = []

        def rec(state: int, rem: int, last_gen: int) -> bool:
            if rem == 0:
                return state == 0
            if self.dist_bytes[state] > rem:
                return False
            if axis_mode:
                off = rng.randrange(n_gen)
                order = []
                for a in range(n_gen):
                    g = (a + off) % n_gen
                    order.extend(g * per_gen + p for p in range(per_gen))
            else:
                off = rng.randrange(self.n_moves)
                order = [(k + off) % self.n_moves for k in range(self.n_moves)]
            for m in order:
                if self.move_gen[m] == last_gen:
                    continue
                nxt = self.move(state, m)
                if self.dist_bytes[nxt] > rem - 1:
                    continue
                sol.append(m)
                if rec(nxt, rem - 1, self.move_gen[m]):
                    return True
                sol.pop()
            return False

        return list(sol) if rec(idx, length, -1) else None
