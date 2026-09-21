"""Scrambler random-state 3x3x3 (algoritmo two-phase di Kociemba).

Come TNoodle (ThreeByThreeCubePuzzle + min2phase):
- stato casuale uniforme (permutazioni con la stessa parità, orientamenti
  con somma corretta);
- scartati gli stati risolvibili in meno di 2 mosse (reg. 4b3);
- scramble = soluzione invertita, al massimo 21 mosse; dopo aver trovato una
  soluzione valida la ricerca prosegue per un tempo minimo (200 ms in TNoodle)
  cercandone di più corte.

Per il 3BLD (NoInspectionThreeByThreeCubePuzzle) si aggiunge una delle 24
orientazioni con mosse wide, impedendo che l'ultima mossa dello scramble sia
sullo stesso asse della prima mossa di orientazione.

Le tabelle (mosse e pruning) sono costruite con numpy e salvate su disco. La
ricerca è vettorizzata: la fase 1 espande in blocchi tutti i nodi di un
livello con numpy (DFS a blocchi), i finali di fase 1 vengono filtrati con le
tabelle di fase 2 e la fase 2 viene esplorata allo stesso modo.
"""

from __future__ import annotations

import itertools
import math
import os
import time

import numpy as np

# -- cubie ---------------------------------------------------------------------------
# angoli: URF UFL ULB UBR DFR DLF DBL DRB ; spigoli: UR UF UL UB DR DF DL DB FR FL BL BR
_BASIC = {
    "U": ([3, 0, 1, 2, 4, 5, 6, 7], [0] * 8, [3, 0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11], [0] * 12),
    "R": ([4, 1, 2, 0, 7, 5, 6, 3], [2, 0, 0, 1, 1, 0, 0, 2], [8, 1, 2, 3, 11, 5, 6, 7, 4, 9, 10, 0], [0] * 12),
    "F": ([1, 5, 2, 3, 0, 4, 6, 7], [1, 2, 0, 0, 2, 1, 0, 0], [0, 9, 2, 3, 4, 8, 6, 7, 1, 5, 10, 11],
          [0, 1, 0, 0, 0, 1, 0, 0, 1, 1, 0, 0]),
    "D": ([0, 1, 2, 3, 5, 6, 7, 4], [0] * 8, [0, 1, 2, 3, 5, 6, 7, 4, 8, 9, 10, 11], [0] * 12),
    "L": ([0, 2, 6, 3, 4, 1, 5, 7], [0, 1, 2, 0, 0, 2, 1, 0], [0, 1, 10, 3, 4, 5, 9, 7, 8, 2, 6, 11], [0] * 12),
    "B": ([0, 1, 3, 7, 4, 5, 2, 6], [0, 0, 1, 2, 0, 0, 2, 1], [0, 1, 2, 11, 4, 5, 6, 10, 8, 9, 3, 7],
          [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 1]),
}
FACES = "URFDLB"
MOVE_NAMES = [f + s for f in FACES for s in ("", "2", "'")]
N_MOVES = 18
PHASE2_MOVES = [0, 1, 2, 4, 7, 9, 10, 11, 13, 16]     # U U2 U' R2 F2 D D2 D' L2 B2
QUARTER_RLFB = [3, 5, 6, 8, 12, 14, 15, 17]              # ultima mossa ammessa in fase 1

# facelet (ordine Kociemba U1..U9 R1..R9 F1..F9 D1..D9 L1..L9 B1..B9)
CORNER_FACELET = [[8, 9, 20], [6, 18, 38], [0, 36, 47], [2, 45, 11],
                  [29, 26, 15], [27, 44, 24], [33, 53, 42], [35, 17, 51]]
EDGE_FACELET = [[5, 10], [7, 19], [3, 37], [1, 46], [32, 16], [28, 25], [30, 43], [34, 52],
                [23, 12], [21, 41], [50, 39], [48, 14]]
CORNER_COLOR = [[0, 1, 2], [0, 2, 4], [0, 4, 5], [0, 5, 1], [3, 2, 1], [3, 4, 2], [3, 5, 4], [3, 1, 5]]
EDGE_COLOR = [[0, 1], [0, 2], [0, 4], [0, 5], [3, 1], [3, 2], [3, 4], [3, 5], [2, 1], [2, 4], [5, 4], [5, 1]]


class CubieCube:
    __slots__ = ("cp", "co", "ep", "eo")

    def __init__(self, cp=None, co=None, ep=None, eo=None):
        self.cp = list(cp) if cp is not None else list(range(8))
        self.co = list(co) if co is not None else [0] * 8
        self.ep = list(ep) if ep is not None else list(range(12))
        self.eo = list(eo) if eo is not None else [0] * 12

    def mul(self, b: "CubieCube") -> "CubieCube":
        """self * b = prima self, poi b."""
        cp = [self.cp[b.cp[i]] for i in range(8)]
        co = [(self.co[b.cp[i]] + b.co[i]) % 3 for i in range(8)]
        ep = [self.ep[b.ep[i]] for i in range(12)]
        eo = [(self.eo[b.ep[i]] + b.eo[i]) % 2 for i in range(12)]
        return CubieCube(cp, co, ep, eo)

    def inverse(self) -> "CubieCube":
        cp = [0] * 8
        co = [0] * 8
        ep = [0] * 12
        eo = [0] * 12
        for i in range(8):
            cp[self.cp[i]] = i
        for i in range(8):
            co[i] = (-self.co[cp[i]]) % 3
        for i in range(12):
            ep[self.ep[i]] = i
        for i in range(12):
            eo[i] = self.eo[ep[i]]
        return CubieCube(cp, co, ep, eo)

    def __eq__(self, other):
        return (self.cp == other.cp and self.co == other.co
                and self.ep == other.ep and self.eo == other.eo)

    def is_solved(self) -> bool:
        return self == SOLVED

    def apply_moves(self, moves: list[int]) -> "CubieCube":
        c = self
        for m in moves:
            c = c.mul(MOVE_CUBES[m])
        return c

    def to_facelets(self) -> list[int]:
        f = [0] * 54
        for i in range(6):
            f[9 * i + 4] = i
        for i in range(8):
            j, o = self.cp[i], self.co[i]
            for n in range(3):
                f[CORNER_FACELET[i][(n + o) % 3]] = CORNER_COLOR[j][n]
        for i in range(12):
            j, o = self.ep[i], self.eo[i]
            for n in range(2):
                f[EDGE_FACELET[i][(n + o) % 2]] = EDGE_COLOR[j][n]
        return f

    @staticmethod
    def from_facelets(f) -> "CubieCube":
        cc = CubieCube()
        for i in range(8):
            for ori in range(3):
                if f[CORNER_FACELET[i][ori]] in (0, 3):
                    break
            c1 = f[CORNER_FACELET[i][(ori + 1) % 3]]
            c2 = f[CORNER_FACELET[i][(ori + 2) % 3]]
            for j in range(8):
                if c1 == CORNER_COLOR[j][1] and c2 == CORNER_COLOR[j][2]:
                    cc.cp[i] = j
                    cc.co[i] = ori % 3
                    break
        for i in range(12):
            a, b = f[EDGE_FACELET[i][0]], f[EDGE_FACELET[i][1]]
            for j in range(12):
                if a == EDGE_COLOR[j][0] and b == EDGE_COLOR[j][1]:
                    cc.ep[i], cc.eo[i] = j, 0
                    break
                if a == EDGE_COLOR[j][1] and b == EDGE_COLOR[j][0]:
                    cc.ep[i], cc.eo[i] = j, 1
                    break
        return cc


SOLVED = CubieCube()
MOVE_CUBES: list[CubieCube] = []
for _f in FACES:
    _c = CubieCube(*_BASIC[_f])
    _c2 = _c.mul(_c)
    MOVE_CUBES += [_c, _c2, _c2.mul(_c)]


def parity(p) -> int:
    s = 0
    for i in range(len(p)):
        for j in range(i + 1, len(p)):
            if p[j] < p[i]:
                s ^= 1
    return s


def random_cube(rng) -> CubieCube:
    cp = list(range(8))
    ep = list(range(12))
    rng.shuffle(cp)
    while True:
        rng.shuffle(ep)
        if parity(ep) == parity(cp):
            break
    co = [rng.randrange(3) for _ in range(7)]
    co.append((-sum(co)) % 3)
    eo = [rng.randrange(2) for _ in range(11)]
    eo.append(sum(eo) % 2)
    return CubieCube(cp, co, ep, eo)


# -- coordinate -------------------------------------------------------------------------
_BINOM = [[math.comb(n, k) for k in range(5)] for n in range(12)]
_BINOM_NP = np.array(_BINOM, dtype=np.int64)


def perm_rank(p) -> int:
    n = len(p)
    r = 0
    for i in range(n):
        c = 0
        for j in range(i + 1, n):
            if p[j] < p[i]:
                c += 1
        r = r * (n - i) + c
    return r


def perm_rank_np(P: np.ndarray) -> np.ndarray:
    n = P.shape[1]
    r = np.zeros(P.shape[0], dtype=np.int64)
    for i in range(n):
        c = (P[:, i + 1:] < P[:, i:i + 1]).sum(axis=1)
        r = r * (n - i) + c
    return r


def twist_of(co) -> int:
    r = 0
    for i in range(7):
        r = 3 * r + co[i]
    return r


def flip_of(eo) -> int:
    r = 0
    for i in range(11):
        r = 2 * r + eo[i]
    return r


def combo_coord(ep, first: int) -> int:
    """Posizione + ordine dei 4 spigoli first..first+3 (0..11879)."""
    pos = [j for j in range(12) if first <= ep[j] < first + 4]
    qs = sorted(11 - j for j in pos)
    comb = sum(_BINOM[q][k + 1] for k, q in enumerate(qs))
    order = [ep[j] - first for j in pos]
    return comb * 24 + perm_rank(order)


def combo_coord_np(S: np.ndarray, first: int) -> np.ndarray:
    """Versione vettoriale: S (M,12) con l'id dello spigolo in ogni slot."""
    M = S.shape[0]
    mask = (S >= first) & (S < first + 4)
    rows, cols = np.nonzero(mask)
    cols = cols.reshape(M, 4)
    qs = (11 - cols)[:, ::-1]
    comb = np.zeros(M, dtype=np.int64)
    for k in range(4):
        comb += _BINOM_NP[qs[:, k], k + 1]
    labels = S[np.arange(M)[:, None], cols] - first
    return comb * 24 + perm_rank_np(labels)


# -- tabelle ------------------------------------------------------------------------------
N_TWIST, N_FLIP, N_SLICE, N_COMBO, N_PERM8 = 2187, 2048, 495, 11880, 40320
TABLE_VERSION = 3


class Tables:
    def __init__(self, cache_dir: str | None, log=None):
        self.log = log or (lambda msg: None)
        path = os.path.join(cache_dir, f"cube3_tables_v{TABLE_VERSION}.npz") if cache_dir else None
        if path and os.path.exists(path):
            try:
                with np.load(path) as z:
                    for k in z.files:
                        setattr(self, k, z[k])
                self._finish()
                return
            except Exception:
                pass
        t0 = time.perf_counter()
        self.log("Costruzione tabelle 3x3 (solo al primo avvio)...")
        self._build_move_tables()
        self._build_pruning()
        if path:
            os.makedirs(cache_dir, exist_ok=True)
            tmp = path + ".tmp.npz"
            np.savez_compressed(tmp, **{k: getattr(self, k) for k in self._keys()})
            os.replace(tmp, path)
        self.log(f"Tabelle 3x3 pronte in {time.perf_counter() - t0:.1f} s")
        self._finish()

    @staticmethod
    def _keys():
        return ["tw_mv", "fl_mv", "ss_mv", "ue_mv", "de_mv", "cp_mv", "ud_mv2", "ud_merge",
                "p_ts", "p_fs", "p_tf", "p_cs", "p_es"]

    def _finish(self):
        self.sl_mv = (self.ss_mv[np.arange(N_SLICE) * 24] // 24).astype(np.int32)
        self.sp_mv2 = self.ss_mv[:24][:, PHASE2_MOVES].astype(np.int32)
        self.cp_mv2 = self.cp_mv[:, PHASE2_MOVES].copy()

    def _build_move_tables(self):
        cps = [c.cp for c in MOVE_CUBES]
        cos = [c.co for c in MOVE_CUBES]
        eps = [c.ep for c in MOVE_CUBES]
        eos = [c.eo for c in MOVE_CUBES]
        # twist
        T = np.array(list(itertools.product(range(3), repeat=7)), dtype=np.int64)
        CO = np.concatenate([T, ((-T.sum(axis=1)) % 3)[:, None]], axis=1)
        self.tw_mv = np.empty((N_TWIST, N_MOVES), dtype=np.int32)
        for m in range(N_MOVES):
            new = (CO[:, cps[m]] + np.array(cos[m])) % 3
            r = np.zeros(N_TWIST, dtype=np.int64)
            for i in range(7):
                r = 3 * r + new[:, i]
            self.tw_mv[:, m] = r
        # flip
        F = np.array(list(itertools.product(range(2), repeat=11)), dtype=np.int64)
        EO = np.concatenate([F, (F.sum(axis=1) % 2)[:, None]], axis=1)
        self.fl_mv = np.empty((N_FLIP, N_MOVES), dtype=np.int32)
        for m in range(N_MOVES):
            new = (EO[:, eps[m]] + np.array(eos[m])) % 2
            r = np.zeros(N_FLIP, dtype=np.int64)
            for i in range(11):
                r = 2 * r + new[:, i]
            self.fl_mv[:, m] = r
        # posizione+ordine di 4 spigoli (slice, U, D)
        for name, first in (("ss_mv", 8), ("ue_mv", 0), ("de_mv", 4)):
            rows = []
            for pos in itertools.combinations(range(12), 4):
                for order in itertools.permutations(range(4)):
                    s = [-1] * 12
                    for p, o in zip(pos, order):
                        s[p] = first + o
                    rows.append(s)
            S = np.array(rows, dtype=np.int64)
            coord = combo_coord_np(S, first)
            tab = np.empty((N_COMBO, N_MOVES), dtype=np.int32)
            for m in range(N_MOVES):
                tab[coord, m] = combo_coord_np(S[:, eps[m]], first)
            setattr(self, name, tab)
        # permutazione degli angoli
        P = np.array(list(itertools.permutations(range(8))), dtype=np.int64)
        self.cp_mv = np.empty((N_PERM8, N_MOVES), dtype=np.int32)
        for m in range(N_MOVES):
            self.cp_mv[:, m] = perm_rank_np(P[:, cps[m]])
        # permutazione degli 8 spigoli U/D (solo mosse di fase 2)
        self.ud_mv2 = np.empty((N_PERM8, len(PHASE2_MOVES)), dtype=np.int32)
        for k, m in enumerate(PHASE2_MOVES):
            ep8 = eps[m][:8]
            self.ud_mv2[:, k] = perm_rank_np(P[:, ep8])
        # (u_edges, ordine d_edges) -> permutazione UD
        full = np.concatenate([P, np.tile(np.arange(8, 12), (N_PERM8, 1))], axis=1)
        ue = combo_coord_np(full, 0)
        de = combo_coord_np(full, 4)
        self.ud_merge = np.full((N_COMBO, 24), -1, dtype=np.int32)
        self.ud_merge[ue, de % 24] = np.arange(N_PERM8)

    @staticmethod
    def _bfs(n_a, n_b, tab_a, tab_b, moves, start=0):
        size = n_a * n_b
        dist = np.full(size, 255, dtype=np.uint8)
        dist[start] = 0
        frontier = np.array([start], dtype=np.int64)
        depth = 0
        ta = tab_a[:, moves].astype(np.int64)
        tb = tab_b[:, moves].astype(np.int64)
        while frontier.size:
            found = []
            for c0 in range(0, frontier.size, 300_000):
                f = frontier[c0:c0 + 300_000]
                a, b = f // n_b, f % n_b
                nxt = (ta[a] * n_b + tb[b]).ravel()
                nxt = nxt[dist[nxt] == 255]
                if nxt.size:
                    nxt = np.unique(nxt)
                    dist[nxt] = depth + 1
                    found.append(nxt)
            depth += 1
            frontier = np.concatenate(found) if found else np.array([], dtype=np.int64)
        return dist

    def _build_pruning(self):
        allm = list(range(N_MOVES))
        sl_mv = (self.ss_mv[np.arange(N_SLICE) * 24] // 24).astype(np.int32)
        self.p_ts = self._bfs(N_TWIST, N_SLICE, self.tw_mv, sl_mv, allm)
        self.p_fs = self._bfs(N_FLIP, N_SLICE, self.fl_mv, sl_mv, allm)
        self.p_tf = self._bfs(N_TWIST, N_FLIP, self.tw_mv, self.fl_mv, allm)
        sp_mv2 = self.ss_mv[:24][:, PHASE2_MOVES]
        k = list(range(len(PHASE2_MOVES)))
        self.p_cs = self._bfs(N_PERM8, 24, self.cp_mv[:, PHASE2_MOVES], sp_mv2, k)
        self.p_es = self._bfs(N_PERM8, 24, self.ud_mv2, sp_mv2, k)


# -- vincoli di sequenza --------------------------------------------------------------------
def _allowed_matrix(moves: list[int]) -> np.ndarray:
    """allowed[last+1, k]: la mossa moves[k] può seguire `last` (-1 = nessuna).
    Niente due mosse sulla stessa faccia; per facce opposte si ammette solo
    l'ordine U-D, R-L, F-B (evita doppioni come D U = U D)."""
    A = np.ones((N_MOVES + 1, len(moves)), dtype=bool)
    for last in range(N_MOVES):
        lf = last // 3
        for k, m in enumerate(moves):
            f = m // 3
            if f == lf or (f < 3 and lf == f + 3):
                A[last + 1, k] = False
    return A


_ALLOWED1 = _allowed_matrix(list(range(N_MOVES)))
_ALLOWED2 = _allowed_matrix(PHASE2_MOVES)
_P2_TO_MOVE = np.array(PHASE2_MOVES, dtype=np.int64)
_LAST_OK = np.zeros(N_MOVES, dtype=bool)
_LAST_OK[QUARTER_RLFB] = True


class TwoPhaseSolver:
    CHUNK = 60_000

    def __init__(self, cache_dir: str | None, log=None):
        self.t = Tables(cache_dir, log)

    # coordinate
    def _h1(self, tw, fl, sl):
        t = self.t
        return np.maximum(np.maximum(t.p_ts[tw * N_SLICE + sl], t.p_fs[fl * N_SLICE + sl]),
                          t.p_tf[tw * N_FLIP + fl])

    def _h2(self, cp, ud, sp):
        t = self.t
        return np.maximum(t.p_cs[cp * 24 + sp], t.p_es[ud * 24 + sp])

    def solve(self, cc: CubieCube, max_len: int = 21, time_min: float = 0.2,
              timeout: float = 120.0, first_axis_forbidden: int | None = None) -> list[int] | None:
        """Soluzione di al massimo `max_len` mosse (indici 0..17), o None.
        first_axis_forbidden: asse (0=U/D, 1=R/L, 2=F/B) vietato alla prima mossa."""
        t0 = time.perf_counter()
        root = {
            "tw": np.array([twist_of(cc.co)], dtype=np.int64),
            "fl": np.array([flip_of(cc.eo)], dtype=np.int64),
            "ss": np.array([combo_coord(cc.ep, 8)], dtype=np.int64),
            "ue": np.array([combo_coord(cc.ep, 0)], dtype=np.int64),
            "de": np.array([combo_coord(cc.ep, 4)], dtype=np.int64),
            "cp": np.array([perm_rank(cc.cp)], dtype=np.int64),
            "last": np.array([-1], dtype=np.int64),
            "path": np.array([0], dtype=np.int64),
        }
        first_mask = np.ones(N_MOVES, dtype=bool)
        if first_axis_forbidden is not None:
            for m in range(N_MOVES):
                if (m // 3) % 3 == first_axis_forbidden:
                    first_mask[m] = False
        h_root = int(self._h1(root["tw"], root["fl"], root["ss"] // 24)[0])
        best: list[int] | None = None
        target = max_len
        d1 = h_root
        while d1 <= target:
            for ends in self._phase1(root, d1, first_mask):
                sol = self._phase2(ends, d1, target - d1, first_mask)
                if sol is not None:
                    best = sol
                    target = len(sol) - 1
                    if time.perf_counter() - t0 >= time_min:
                        return best
                elapsed = time.perf_counter() - t0
                if best is not None and elapsed >= time_min:
                    return best
                if elapsed > timeout and best is not None:
                    return best
                if d1 > target:
                    break
            d1 += 1
        return best

    def _phase1(self, root, d1, first_mask):
        """Genera blocchi di finali di fase 1 di lunghezza esattamente d1."""
        t = self.t
        stack = [(0, root)]
        pending = []
        pending_n = 0
        while stack:
            level, nodes = stack.pop()
            if level == d1:
                pending.append(nodes)
                pending_n += nodes["tw"].size
                if pending_n >= 4000:
                    yield _concat(pending)
                    pending, pending_n = [], 0
                continue
            rem = d1 - level
            ntw = t.tw_mv[nodes["tw"]]
            nfl = t.fl_mv[nodes["fl"]]
            nss = t.ss_mv[nodes["ss"]]
            h = self._h1(ntw, nfl, nss // 24)
            ok = (h <= rem - 1) & _ALLOWED1[nodes["last"] + 1]
            if level == 0:
                ok &= first_mask
            if rem == 1:
                ok &= _LAST_OK
            r, m = np.nonzero(ok)
            if r.size == 0:
                continue
            child = {
                "tw": ntw[r, m].astype(np.int64),
                "fl": nfl[r, m].astype(np.int64),
                "ss": nss[r, m].astype(np.int64),
                "ue": t.ue_mv[nodes["ue"][r], m].astype(np.int64),
                "de": t.de_mv[nodes["de"][r], m].astype(np.int64),
                "cp": t.cp_mv[nodes["cp"][r], m].astype(np.int64),
                "last": m.astype(np.int64),
                "path": nodes["path"][r] * N_MOVES + m,
            }
            n = r.size
            for c0 in range(((n - 1) // self.CHUNK) * self.CHUNK, -1, -self.CHUNK):
                stack.append((level + 1, {k: v[c0:c0 + self.CHUNK] for k, v in child.items()}))
        if d1 == 0 and not pending:
            return
        if pending:
            yield _concat(pending)

    def _phase2(self, ends, d1, budget, first_mask):
        t = self.t
        if budget < 0:
            return None
        cp = ends["cp"]
        ud = t.ud_merge[ends["ue"], ends["de"] % 24].astype(np.int64)
        sp = ends["ss"] % 24
        h = self._h2(cp, ud, sp)
        keep = h <= budget
        if not keep.any():
            return None
        cp, ud, sp, h = cp[keep], ud[keep], sp[keep], h[keep]
        last = ends["last"][keep]
        path1 = ends["path"][keep]
        for d2 in range(int(h.min()), budget + 1):
            sel = h <= d2
            nodes = {"cp": cp[sel], "ud": ud[sel], "sp": sp[sel], "last": last[sel],
                     "path": np.zeros(int(sel.sum()), dtype=np.int64),
                     "org": np.nonzero(sel)[0]}
            found = self._phase2_dfs(nodes, d2, d1 == 0, first_mask)
            if found is not None:
                org, p2 = found
                moves1 = _decode_path(int(path1[org]), d1)
                moves2 = _decode_path(p2, d2)
                return moves1 + moves2
        return None

    def _phase2_dfs(self, root, d2, restrict_first, first_mask):
        t = self.t
        if d2 == 0:
            ok = (root["cp"] == 0) & (root["ud"] == 0) & (root["sp"] == 0)
            idx = np.nonzero(ok)[0]
            return (int(root["org"][idx[0]]), 0) if idx.size else None
        first_mask2 = first_mask[PHASE2_MOVES]
        stack = [(0, root)]
        while stack:
            level, nodes = stack.pop()
            rem = d2 - level
            ncp = t.cp_mv2[nodes["cp"]]
            nud = t.ud_mv2[nodes["ud"]]
            nsp = t.sp_mv2[nodes["sp"]]
            h = self._h2(ncp, nud, nsp)
            ok = (h <= rem - 1) & _ALLOWED2[nodes["last"] + 1]
            if level == 0 and restrict_first:
                ok &= first_mask2
            r, k = np.nonzero(ok)
            if r.size == 0:
                continue
            if rem == 1:
                return int(nodes["org"][r[0]]), int(nodes["path"][r[0]] * N_MOVES + _P2_TO_MOVE[k[0]])
            m = _P2_TO_MOVE[k]
            child = {
                "cp": ncp[r, k].astype(np.int64),
                "ud": nud[r, k].astype(np.int64),
                "sp": nsp[r, k].astype(np.int64),
                "last": m,
                "path": nodes["path"][r] * N_MOVES + m,
                "org": nodes["org"][r],
            }
            n = r.size
            for c0 in range(((n - 1) // self.CHUNK) * self.CHUNK, -1, -self.CHUNK):
                stack.append((level + 1, {kk: v[c0:c0 + self.CHUNK] for kk, v in child.items()}))
        return None


def _concat(parts):
    if len(parts) == 1:
        return parts[0]
    return {k: np.concatenate([p[k] for p in parts]) for k in parts[0]}


def _decode_path(code: int, length: int) -> list[int]:
    out = []
    for _ in range(length):
        code, m = divmod(code, N_MOVES)
        out.append(m)
    return out[::-1]


def invert_moves(moves: list[int]) -> list[int]:
    return [(m // 3) * 3 + (2 - m % 3) for m in reversed(moves)]


def moves_to_str(moves: list[int]) -> str:
    return " ".join(MOVE_NAMES[m] for m in moves)


def _within_one_move(cc: CubieCube) -> bool:
    if cc.is_solved():
        return True
    return any(cc == MOVE_CUBES[m] for m in range(N_MOVES))


# orientazioni casuali per il 3BLD (CubePuzzle.getRandomOrientationMoves)
_ORI_FIRST = [None, "Rw", "Rw2", "Rw'", "Fw", "Fw'"]
_ORI_SECOND = [None, "Uw", "Uw2", "Uw'"]
_AXIS_OF = {"U": 0, "R": 1, "F": 2}


class ThreeByThreeScrambler:
    MAX_LENGTH = 21
    TIME_MIN = 0.2

    def __init__(self, cache_dir: str | None, log=None):
        self.solver = TwoPhaseSolver(cache_dir, log)

    def _random_scramble(self, rng, first_axis_forbidden=None) -> str:
        while True:
            cc = random_cube(rng)
            if _within_one_move(cc):
                continue
            sol = self.solver.solve(cc, self.MAX_LENGTH, self.TIME_MIN,
                                    first_axis_forbidden=first_axis_forbidden)
            if sol is None:
                continue
            return moves_to_str(invert_moves(sol))

    def generate(self, rng) -> str:
        return self._random_scramble(rng)

    def generate_bld(self, rng) -> str:
        orient = [m for m in (rng.choice(_ORI_FIRST), rng.choice(_ORI_SECOND)) if m]
        forbidden = _AXIS_OF[orient[0][0]] if orient else None
        scr = self._random_scramble(rng, forbidden)
        return " ".join([scr] + orient) if orient else scr
