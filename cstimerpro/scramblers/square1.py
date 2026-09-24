"""Scrambler random-state dello Square-1: porting di sq12phase (Chen Shuang), il
risolutore di TNoodle.

Uno Square-1 ha centinaia di miliardi di stati: una tabella di distanza completa non si
può fare. Come TNoodle si risolve in due fasi:
1. forma e parità: si arriva a uno dei quadrati (tabella di distanza sulle 3678 forme x 2);
2. permutazione a forma di cubo: angoli ed spigoli (8! ciascuno) con lo strato centrale,
   tabella di distanza comune e IDA*.
Lo stato casuale (`random_cube`) è quello di TNoodle: forma uniforme tra le 3678 (quelle
in cui si può fare "/"), pezzi e strato centrale a caso. Lo scramble è la soluzione
invertita, nel formato WCA "(1,0) / (-3,3) / ...".

I pezzi di `FullCube` stanno in quattro interi da 24 bit (6 posizioni da 4 bit per metà
strato): come nell'originale, per non cambiarne la logica.
"""

from __future__ import annotations

import os

import numpy as np

from ..puzzles.square1 import norm_turn

HALF_LAYERS = (0x00, 0x03, 0x06, 0x0c, 0x0f, 0x18, 0x1b, 0x1e, 0x30, 0x33, 0x36, 0x3c, 0x3f)
N_SHAPE = 3678
TABLE_VERSION = 1
_FACT = (1, 1, 2, 6, 24, 120, 720, 5040)


def _bits(v: int) -> int:
    return bin(v).count("1")


# ============================================================================ cubo completo
class FullCube:
    __slots__ = ("ul", "ur", "dl", "dr", "ml")

    def __init__(self, ul=0x011233, ur=0x455677, dl=0x998bba, dr=0xddcffe, ml=0):
        self.ul, self.ur, self.dl, self.dr, self.ml = ul, ur, dl, dr, ml

    def copy(self) -> "FullCube":
        return FullCube(self.ul, self.ur, self.dl, self.dr, self.ml)

    def __eq__(self, other):
        return (self.ul, self.ur, self.dl, self.dr, self.ml) == (other.ul, other.ur, other.dl, other.dr, other.ml)

    def is_solved(self) -> bool:
        return self == FullCube()

    def do_move(self, move: int):
        """0 = "/", 1..11 = strato sopra, -1..-11 = strato sotto (in dodicesimi di giro)."""
        move <<= 2
        if move > 24:
            move = 48 - move
            temp = self.ul
            self.ul = (self.ul >> move | self.ur << (24 - move)) & 0xffffff
            self.ur = (self.ur >> move | temp << (24 - move)) & 0xffffff
        elif move > 0:
            temp = self.ul
            self.ul = (self.ul << move | self.ur >> (24 - move)) & 0xffffff
            self.ur = (self.ur << move | temp >> (24 - move)) & 0xffffff
        elif move == 0:
            self.ur, self.dl = self.dl, self.ur
            self.ml = 1 - self.ml
        elif move >= -24:
            move = -move
            temp = self.dl
            self.dl = (self.dl << move | self.dr >> (24 - move)) & 0xffffff
            self.dr = (self.dr << move | temp >> (24 - move)) & 0xffffff
        else:
            move = 48 + move
            temp = self.dl
            self.dl = (self.dl >> move | self.dr << (24 - move)) & 0xffffff
            self.dr = (self.dr >> move | temp << (24 - move)) & 0xffffff

    def piece_at(self, idx: int) -> int:
        if idx < 6:
            return (self.ul >> ((5 - idx) << 2)) & 0xf
        if idx < 12:
            return (self.ur >> ((11 - idx) << 2)) & 0xf
        if idx < 18:
            return (self.dl >> ((17 - idx) << 2)) & 0xf
        return (self.dr >> ((23 - idx) << 2)) & 0xf

    def set_piece(self, idx: int, value: int):
        if idx < 6:
            s = (5 - idx) << 2
            self.ul = (self.ul & ~(0xf << s)) | value << s
        elif idx < 12:
            s = (11 - idx) << 2
            self.ur = (self.ur & ~(0xf << s)) | value << s
        elif idx < 18:
            s = (17 - idx) << 2
            self.dl = (self.dl & ~(0xf << s)) | value << s
        elif idx < 24:
            s = (23 - idx) << 2
            self.dr = (self.dr & ~(0xf << s)) | value << s
        else:
            self.ml = value

    def parity(self) -> int:
        seq = [self.piece_at(0)]
        for i in range(1, 24):
            p = self.piece_at(i)
            if p != seq[-1]:
                seq.append(p)
        p = 0
        for a in range(16):
            for b in range(a + 1, 16):
                if seq[a] > seq[b]:
                    p ^= 1
        return p

    def shape_idx(self, tables: "Tables") -> int:
        def half(v):
            x = v & 0x111111
            x |= x >> 3
            x |= x >> 6
            return (x & 0xf) | ((x >> 12) & 0x30)
        shp = half(self.ul) << 18 | half(self.ur) << 12 | half(self.dl) << 6 | half(self.dr)
        return tables.shape_index[shp] << 1 | self.parity()

    def square(self) -> tuple[int, int, bool, bool, int]:
        """(permutazione degli spigoli, degli angoli, strato sopra che inizia con uno spigolo,
        strato sotto che inizia con uno spigolo, strato centrale): lo stato della fase 2."""
        corners = [self.piece_at(a * 3 + 1) >> 1 for a in range(8)]
        top_edge_first = self.piece_at(0) == self.piece_at(1)
        a = 2 if top_edge_first else 0
        edges = []
        for _ in range(4):
            edges.append(self.piece_at(a) >> 1)
            a += 3
        bot_edge_first = self.piece_at(12) == self.piece_at(13)
        a = 14 if bot_edge_first else 12
        for _ in range(4):
            edges.append(self.piece_at(a) >> 1)
            a += 3
        return get8perm(edges), get8perm(corners), top_edge_first, bot_edge_first, self.ml


def random_cube(rng, tables: "Tables") -> FullCube:
    """Stato casuale come FullCube.randomCube di TNoodle."""
    shape = tables.shapes[rng.randrange(N_SHAPE)]
    f = FullCube()
    corner = [1, 3, 5, 7, 9, 11, 13, 15]
    edge = [0, 2, 4, 6, 8, 10, 12, 14]
    i = 0
    while i < 24:
        if (shape >> i) & 1 == 0:
            f.set_piece(23 - i, edge.pop(rng.randrange(len(edge))))
        else:
            piece = corner.pop(rng.randrange(len(corner)))
            f.set_piece(23 - i, piece)
            f.set_piece(22 - i, piece)
            i += 1
        i += 1
    f.ml = rng.randrange(2)
    return f


# ============================================================================ permutazioni di 8
def set8perm(idx: int) -> list[int]:
    val = list(range(8))
    out = []
    for i in range(7):
        p = _FACT[7 - i]
        v, idx = divmod(idx, p)
        out.append(val.pop(v))
    out.append(val[0])
    return out


def get8perm(arr) -> int:
    val = list(range(8))
    idx = 0
    for i in range(7):
        v = val.index(arr[i])
        idx = (8 - i) * idx + v
        val.pop(v)
    return idx


# ============================================================================ tabelle
class _Shape:
    """Forma di sopra e di sotto (12 bit ciascuna, 1 = mezzo angolo) e parità."""
    __slots__ = ("top", "bottom", "parity")

    def set_idx(self, idx: int, shapes):
        self.parity = idx & 1
        v = shapes[idx >> 1]
        self.top, self.bottom = v >> 12, v & 0xfff

    def top_move(self) -> int:
        move, move_parity = 0, 0
        while True:
            if self.top & 0x800 == 0:
                move += 1
                self.top <<= 1
            else:
                move += 2
                self.top = (self.top << 2) ^ 0x3003
            move_parity = 1 - move_parity
            if _bits(self.top & 0x3f) & 1 == 0:
                break
        if _bits(self.top) & 2 == 0:
            self.parity ^= move_parity
        return move

    def bottom_move(self) -> int:
        move, move_parity = 0, 0
        while True:
            if self.bottom & 0x800 == 0:
                move += 1
                self.bottom <<= 1
            else:
                move += 2
                self.bottom = (self.bottom << 2) ^ 0x3003
            move_parity = 1 - move_parity
            if _bits(self.bottom & 0x3f) & 1 == 0:
                break
        if _bits(self.bottom) & 2 == 0:
            self.parity ^= move_parity
        return move

    def twist(self):
        temp = self.top & 0x3f
        p1 = _bits(temp)
        p3 = _bits(self.bottom & 0xfc0)
        self.parity ^= 1 & ((p1 & p3) >> 1)
        self.top = (self.top & 0xfc0) | ((self.bottom >> 6) & 0x3f)
        self.bottom = (self.bottom & 0x3f) | temp << 6


class Tables:
    """Tabelle delle due fasi, costruite una volta e salvate su disco."""

    def __init__(self, cache_dir: str | None):
        path = os.path.join(cache_dir, f"sq1_tables_v{TABLE_VERSION}.npz") if cache_dir else None
        self.shapes = [value for value in self._all_shapes()]
        self.shape_index = {v: i for i, v in enumerate(self.shapes)}
        data = None
        if path and os.path.exists(path):
            try:
                with np.load(path) as z:
                    data = {k: z[k] for k in z.files}
            except Exception:
                data = None
        if data is None:
            data = self._build()
            if path:
                os.makedirs(cache_dir, exist_ok=True)
                tmp = path + ".tmp.npz"
                np.savez_compressed(tmp, **data)
                os.replace(tmp, path)
        # liste Python: nella ricerca l'accesso a un elemento è molto più veloce che con numpy
        for k, v in data.items():
            setattr(self, k, v.tolist())

    @staticmethod
    def _all_shapes():
        for i in range(13 ** 4):
            dr = HALF_LAYERS[i % 13]
            dl = HALF_LAYERS[i // 13 % 13]
            ur = HALF_LAYERS[i // 169 % 13]
            ul = HALF_LAYERS[i // 2197]
            value = ul << 18 | ur << 12 | dl << 6 | dr
            if _bits(value) == 16:
                yield value

    def _build(self) -> dict:
        n = N_SHAPE * 2
        top_move = np.zeros(n, dtype=np.int32)
        bottom_move = np.zeros(n, dtype=np.int32)
        twist_move = np.zeros(n, dtype=np.int32)
        s = _Shape()

        def idx_of(shape):
            return self.shape_index[shape.top << 12 | shape.bottom] << 1 | shape.parity

        for i in range(n):
            s.set_idx(i, self.shapes)
            m = s.top_move()
            top_move[i] = m | idx_of(s) << 4
            s.set_idx(i, self.shapes)
            m = s.bottom_move()
            bottom_move[i] = m | idx_of(s) << 4
            s.set_idx(i, self.shapes)
            s.twist()
            twist_move[i] = idx_of(s)
        shape_prun = np.full(n, -1, dtype=np.int8)
        for target in (0x0db66db, 0x1db6db6, 0x16db6db, 0x06dbdb6):
            shape_prun[self.shape_index[target & 0xffffff] << 1 | target >> 24] = 0
        tm, bm, tw = top_move.tolist(), bottom_move.tolist(), twist_move.tolist()
        depth = 0
        while True:
            frontier = np.flatnonzero(shape_prun == depth).tolist()
            if not frontier:
                break
            for i in frontier:
                nxt = [tw[i]]
                for table in (tm, bm):
                    m, idx = 0, i
                    while m != 12:
                        idx = table[idx]
                        m += idx & 0xf
                        idx >>= 4
                        nxt.append(idx)
                for j in nxt:
                    if shape_prun[j] == -1:
                        shape_prun[j] = depth + 1
            depth += 1

        # fase 2: permutazioni di 8 pezzi (angoli o spigoli) con lo strato centrale
        perms = np.array([set8perm(i) for i in range(40320)], dtype=np.int64)

        def perm_index(p):
            return np.array([get8perm(r) for r in p.tolist()], dtype=np.int32)

        sq_twist = perm_index(perms[:, [0, 1, 4, 5, 2, 3, 6, 7]])
        sq_top = perm_index(perms[:, [1, 2, 3, 0, 4, 5, 6, 7]])
        sq_bottom = perm_index(perms[:, [0, 1, 2, 3, 5, 6, 7, 4]])
        sq_prun = np.full(40320 * 2, -1, dtype=np.int8)
        sq_prun[0] = 0
        frontier = np.array([0], dtype=np.int64)
        depth = 0
        while frontier.size:
            perm, ml = frontier >> 1, frontier & 1
            nxt = [sq_twist[perm].astype(np.int64) << 1 | (1 - ml)]
            for table in (sq_top, sq_bottom):
                p = perm
                for _ in range(3):
                    p = table[p].astype(np.int64)
                    nxt.append(p << 1 | ml)
            cand = np.unique(np.concatenate(nxt))
            cand = cand[sq_prun[cand] == -1]
            sq_prun[cand] = depth + 1
            frontier = cand
            depth += 1
        return {"top_move": top_move, "bottom_move": bottom_move, "twist_move": twist_move,
                "shape_prun": shape_prun, "sq_twist": sq_twist, "sq_top": sq_top,
                "sq_bottom": sq_bottom, "sq_prun": sq_prun}


# ============================================================================ ricerca
class Square1Solver:
    def __init__(self, cache_dir: str | None):
        self.t = Tables(cache_dir)
        self.moves: list[int] = [0] * 100

    def solve(self, cube: FullCube) -> list[int]:
        """Soluzione (mosse come in `FullCube.do_move`)."""
        self.cube = cube
        shape = cube.shape_idx(self.t)
        prun = self.t.shape_prun
        self.solution = None
        length1 = prun[shape]
        while length1 < 100:
            self.maxlen2 = min(31 - length1, 17)
            if self._phase1(shape, prun[shape], length1, 0, -1):
                break
            length1 += 1
        return self.solution

    def _phase1(self, shape: int, prunvalue: int, maxl: int, depth: int, lm: int) -> bool:
        t = self.t
        if prunvalue == 0 and maxl < 4:
            return maxl == 0 and self._init_phase2(depth)
        if lm != 0:
            shapex = t.twist_move[shape]
            prun = t.shape_prun[shapex]
            if prun < maxl:
                self.moves[depth] = 0
                if self._phase1(shapex, prun, maxl - 1, depth + 1, 0):
                    return True
        for table, limit, sign, last in ((t.top_move, 12, 1, 1), (t.bottom_move, 6, -1, 2)):
            if lm > last - 1:
                continue
            m, shapex = 0, shape
            while True:
                m += table[shapex]
                shapex = m >> 4
                m &= 0xf
                if m >= limit:
                    break
                prun = t.shape_prun[shapex]
                if prun > maxl:
                    break
                if prun < maxl:
                    self.moves[depth] = sign * m
                    if self._phase1(shapex, prun, maxl - 1, depth + 1, last):
                        return True
        return False

    def _init_phase2(self, movelen1: int) -> bool:
        d = self.cube.copy()
        for i in range(movelen1):
            d.do_move(self.moves[i])
        edge, corner, top_first, bot_first, ml = d.square()
        prun = max(self.t.sq_prun[edge << 1 | ml], self.t.sq_prun[corner << 1 | ml])
        for i in range(prun, self.maxlen2):
            if self._phase2(edge, corner, top_first, bot_first, ml, i, movelen1, 0):
                self.solution = self.moves[:movelen1 + i]
                return True
        return False

    def _phase2(self, edge, corner, top_first, bot_first, ml, maxl, depth, lm) -> bool:
        t = self.t
        prun_t = t.sq_prun
        if maxl == 0 and not top_first and bot_first:
            return True
        if lm != 0 and top_first == bot_first:
            edgex, cornerx = t.sq_twist[edge], t.sq_twist[corner]
            if prun_t[edgex << 1 | (1 - ml)] < maxl and prun_t[cornerx << 1 | (1 - ml)] < maxl:
                self.moves[depth] = 0
                if self._phase2(edgex, cornerx, top_first, bot_first, 1 - ml, maxl - 1, depth + 1, 0):
                    return True
        for table, sign, last in ((t.sq_top, 1, 1), (t.sq_bottom, -1, 2)):
            if lm > last - 1:
                continue
            first = bot_first if sign < 0 else top_first
            firstx = not first
            edgex = table[edge] if firstx else edge
            cornerx = corner if firstx else table[corner]
            m = 1 if firstx else 2
            prun1 = prun_t[edgex << 1 | ml]
            prun2 = prun_t[cornerx << 1 | ml]
            limit = 12 if sign > 0 else (6 if maxl > 6 else 12)
            while m < limit and prun1 <= maxl:
                if prun1 < maxl and prun2 < maxl:
                    self.moves[depth] = sign * m
                    if sign > 0:
                        found = self._phase2(edgex, cornerx, firstx, bot_first, ml, maxl - 1, depth + 1, 1)
                    else:
                        found = self._phase2(edgex, cornerx, top_first, firstx, ml, maxl - 1, depth + 1, 2)
                    if found:
                        return True
                firstx = not firstx
                if firstx:
                    edgex = table[edgex]
                    prun1 = prun_t[edgex << 1 | ml]
                    m += 1
                else:
                    cornerx = table[cornerx]
                    prun2 = prun_t[cornerx << 1 | ml]
                    m += 2
        return False


def moves_to_string(moves: list[int]) -> str:
    """Mosse di `FullCube.do_move` nel formato WCA: "(1,0) / (-3,3) / ..."."""
    parts = []
    top = bottom = 0
    for m in moves:
        if m > 0:
            top += m
        elif m < 0:
            bottom -= m
        else:
            parts.append(_pair(top, bottom) + " /" if top % 12 or bottom % 12 else "/")
            top = bottom = 0
    if top % 12 or bottom % 12:
        parts.append(_pair(top, bottom))
    return " ".join(parts)


def _pair(top: int, bottom: int) -> str:
    return f"({norm_turn(top)},{norm_turn(bottom)})"


def invert_moves(moves: list[int]) -> list[int]:
    return [(12 - m) if m > 0 else (-12 - m) if m < 0 else 0 for m in reversed(moves)]


class Square1Scrambler:
    def __init__(self, cache_dir: str | None):
        self.solver = Square1Solver(cache_dir)

    def generate(self, rng) -> str:
        cube = random_cube(rng, self.solver.t)
        return moves_to_string(invert_moves(self.solver.solve(cube)))
