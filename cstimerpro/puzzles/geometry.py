"""Modelli geometrici dei puzzle.

Ogni puzzle è descritto da adesivi (sticker) con un poligono 3D e un poligono
2D nel net. Le mosse sono rotazioni rigide di tutti gli adesivi che stanno da
una parte di un piano di taglio: la permutazione degli adesivi viene ricavata
numericamente dalla geometria. Lo stesso modello alimenta il net 2D, la vista
3D e (per 2x2, Pyraminx e Skewb) le tabelle dei risolutori, quindi lo stato
mostrato corrisponde per costruzione allo scramble applicato.

Nessuna dipendenza da Qt: il modulo viene usato anche dal processo che genera
gli scramble.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field

import numpy as np


def rotation_matrix(axis, angle: float) -> np.ndarray:
    """Matrice di rotazione (regola della mano destra) attorno ad `axis`."""
    a = np.asarray(axis, dtype=float)
    a = a / np.linalg.norm(a)
    x, y, z = a
    c, s = math.cos(angle), math.sin(angle)
    C = 1.0 - c
    return np.array([
        [c + x * x * C, x * y * C - z * s, x * z * C + y * s],
        [y * x * C + z * s, c + y * y * C, y * z * C - x * s],
        [z * x * C - y * s, z * y * C + x * s, c + z * z * C],
    ])


@dataclass
class Sticker:
    face: int                 # indice della faccia (e del colore) di partenza
    poly3: np.ndarray         # (k, 3) vertici 3D
    poly2: list               # [(x, y), ...] vertici nel net
    center: np.ndarray = field(default=None)

    def __post_init__(self):
        if self.center is None:
            self.center = self.poly3.mean(axis=0)


@dataclass
class MoveDef:
    """Mossa base: rotazione di `angle` attorno ad `axis` degli adesivi con
    dot(centro, asse) > threshold."""
    axis: np.ndarray
    threshold: float
    angle: float
    order: int                # quante volte va ripetuta per tornare all'identità


class GeoPuzzle:
    """Puzzle definito geometricamente."""

    def __init__(self, kind: str, face_names: list[str], stickers: list[Sticker],
                 move_defs: dict[str, MoveDef], cut_planes: list[tuple[np.ndarray, float]],
                 face_polys3: list[np.ndarray], face_polys2: list[list]):
        self.kind = kind
        self.face_names = face_names
        self.stickers = stickers
        self.cut_planes = cut_planes
        self.face_polys3 = face_polys3      # contorno di ogni faccia (per il corpo nero)
        self.face_polys2 = face_polys2
        self.n = len(stickers)
        self._centers = np.array([s.center for s in stickers])
        self.solved = np.array([s.face for s in stickers], dtype=np.int16)
        self.base_moves = move_defs
        self.perms: dict[str, np.ndarray] = {}
        for name, md in move_defs.items():
            p = self._compute_perm(md)
            self._register_powers(name, p, md.order)

    # -- costruzione permutazioni -------------------------------------------------
    def _compute_perm(self, md: MoveDef) -> np.ndarray:
        axis = md.axis / np.linalg.norm(md.axis)
        R = rotation_matrix(axis, md.angle)
        perm = np.arange(self.n)
        moving = self._centers @ axis > md.threshold
        rotated = self._centers[moving] @ R.T
        idx = np.nonzero(moving)[0]
        for i, c in zip(idx, rotated):
            d = np.linalg.norm(self._centers - c, axis=1)
            j = int(np.argmin(d))
            if d[j] > 1e-6:
                raise ValueError(f"{self.kind}: rotazione non chiusa")
            perm[i] = j
        if len(set(perm.tolist())) != self.n:
            raise ValueError(f"{self.kind}: permutazione non valida")
        return perm

    def _register_powers(self, name: str, p: np.ndarray, order: int):
        """Registra X, X2, X' (ordine 4) oppure X, X' (ordine 3)."""
        powers = [np.arange(self.n)]
        for _ in range(order - 1):
            powers.append(p[powers[-1]])
        self.perms[name] = powers[1]
        if order == 4:
            self.perms[name + "2"] = powers[2]
            self.perms[name + "'"] = powers[3]
            self.perms[name + "2'"] = powers[2]
        elif order == 3:
            self.perms[name + "'"] = powers[2]
            self.perms[name + "2"] = powers[2]

    # -- stato ---------------------------------------------------------------------
    def solved_state(self) -> np.ndarray:
        return self.solved.copy()

    def apply_move(self, state: np.ndarray, move: str) -> np.ndarray:
        p = self.perms.get(move)
        if p is None:
            raise KeyError(move)
        new = np.empty_like(state)
        new[p] = state
        return new

    def apply(self, state: np.ndarray, scramble: str | list[str]) -> np.ndarray:
        moves = scramble.split() if isinstance(scramble, str) else scramble
        for m in moves:
            state = self.apply_move(state, m)
        return state

    def state_for(self, scramble: str) -> np.ndarray:
        return self.apply(self.solved_state(), scramble)

    def is_valid_scramble(self, scramble: str) -> bool:
        return all(m in self.perms for m in scramble.split())


# ---------------------------------------------------------------------------------
# Cubi NxNxN (usato per 2x2 e 3x3)
# ---------------------------------------------------------------------------------
# Assi: x = R, y = U, z = F (terna destrorsa, z verso chi guarda).
# Per ogni faccia: normale, vettore "destra" e "su" come la si vede nel net
# standard (U sopra F, D sotto F, fila L F R B).
CUBE_FACES = {
    "U": ((0, 1, 0), (1, 0, 0), (0, 0, -1)),
    "R": ((1, 0, 0), (0, 0, -1), (0, 1, 0)),
    "F": ((0, 0, 1), (1, 0, 0), (0, 1, 0)),
    "D": ((0, -1, 0), (1, 0, 0), (0, 0, 1)),
    "L": ((-1, 0, 0), (0, 0, 1), (0, 1, 0)),
    "B": ((0, 0, -1), (-1, 0, 0), (0, 1, 0)),
}
CUBE_FACE_ORDER = ["U", "R", "F", "D", "L", "B"]   # ordine facelet di Kociemba
# posizione (colonna, riga) di ogni faccia nel net a croce, in unità di faccia
CUBE_NET_POS = {"U": (1, 0), "L": (0, 1), "F": (1, 1), "R": (2, 1), "B": (3, 1), "D": (1, 2)}


def build_cube(n: int) -> GeoPuzzle:
    stickers: list[Sticker] = []
    face_polys3, face_polys2 = [], []
    h = n / 2.0
    for fi, fname in enumerate(CUBE_FACE_ORDER):
        normal, right, up = (np.array(v, dtype=float) for v in CUBE_FACES[fname])
        ox, oy = CUBE_NET_POS[fname]
        ox *= n
        oy *= n
        corners = [(-h, h), (h, h), (h, -h), (-h, -h)]
        face_polys3.append(np.array([normal * h + right * u + up * v for u, v in corners]))
        face_polys2.append([(ox, oy), (ox + n, oy), (ox + n, oy + n), (ox, oy + n)])
        for r in range(n):
            for c in range(n):
                u0 = c - h
                v0 = h - r
                quad = [(u0, v0), (u0 + 1, v0), (u0 + 1, v0 - 1), (u0, v0 - 1)]
                poly3 = np.array([normal * h + right * u + up * v for u, v in quad])
                poly2 = [(ox + c, oy + r), (ox + c + 1, oy + r),
                         (ox + c + 1, oy + r + 1), (ox + c, oy + r + 1)]
                stickers.append(Sticker(fi, poly3, poly2))
    moves: dict[str, MoveDef] = {}
    for fname in CUBE_FACE_ORDER:
        normal = np.array(CUBE_FACES[fname][0], dtype=float)
        # orario visto dall'esterno = rotazione negativa attorno alla normale uscente
        moves[fname] = MoveDef(normal, h - 1 + 1e-6, -math.pi / 2, 4)
        if n >= 2:
            moves[fname + "w"] = MoveDef(normal, h - 2 + 1e-6, -math.pi / 2, 4)
    for rot, fname in (("x", "R"), ("y", "U"), ("z", "F")):
        normal = np.array(CUBE_FACES[fname][0], dtype=float)
        moves[rot] = MoveDef(normal, -1e9, -math.pi / 2, 4)
    planes = []
    for ax in np.eye(3):
        for k in range(1, n):
            planes.append((ax, -h + k))
    return GeoPuzzle(f"cube{n}", CUBE_FACE_ORDER, stickers, moves, planes,
                     face_polys3, face_polys2)


# ---------------------------------------------------------------------------------
# Pyraminx
# ---------------------------------------------------------------------------------
PYRA_FACE_ORDER = ["F", "L", "R", "D"]


def build_pyraminx() -> GeoPuzzle:
    s3 = math.sqrt(3.0)
    H = math.sqrt(6.0)                       # altezza del tetraedro di spigolo 3
    V = {
        "U": np.array([0.0, H, 0.0]),
        "L": np.array([-1.5, 0.0, s3 / 2]),
        "R": np.array([1.5, 0.0, s3 / 2]),
        "B": np.array([0.0, 0.0, -s3]),
    }
    cen = sum(V.values()) / 4.0
    V = {k: v - cen for k, v in V.items()}
    h2 = 3 * s3 / 2
    V2 = {"U": (0.0, 0.0), "L": (-1.5, h2), "R": (1.5, h2)}
    # net: F al centro con la punta in alto, L e R ai lati (punta in basso), D sotto
    faces = {
        "F": (("U", "L", "R"), (V2["U"], V2["L"], V2["R"])),
        "L": (("U", "B", "L"), (V2["U"], (-3.0, 0.0), V2["L"])),
        "R": (("U", "R", "B"), (V2["U"], V2["R"], (3.0, 0.0))),
        "D": (("L", "B", "R"), (V2["L"], (0.0, 2 * h2), V2["R"])),
    }
    stickers: list[Sticker] = []
    face_polys3, face_polys2 = [], []
    for fi, fname in enumerate(PYRA_FACE_ORDER):
        (a, b, c), (a2, b2, c2) = faces[fname]
        A, B, C = V[a], V[b], V[c]
        A2, B2, C2 = (np.array(p) for p in (a2, b2, c2))
        face_polys3.append(np.array([A, B, C]))
        face_polys2.append([tuple(A2), tuple(B2), tuple(C2)])

        def p3(i, j):
            return A + (i / 3.0) * (B - A) + (j / 3.0) * (C - A)

        def p2(i, j):
            q = A2 + (i / 3.0) * (B2 - A2) + (j / 3.0) * (C2 - A2)
            return (float(q[0]), float(q[1]))

        tris = []
        for i in range(3):
            for j in range(3 - i):
                tris.append(((i, j), (i + 1, j), (i, j + 1)))
                if i + j <= 1:
                    tris.append(((i + 1, j), (i + 1, j + 1), (i, j + 1)))
        for tri in tris:
            stickers.append(Sticker(fi, np.array([p3(*q) for q in tri]), [p2(*q) for q in tri]))
    moves: dict[str, MoveDef] = {}
    planes = []
    for vname in ("U", "L", "R", "B"):
        axis = V[vname] / np.linalg.norm(V[vname])
        tv = float(np.linalg.norm(V[vname]))
        moves[vname] = MoveDef(axis, tv - 2 * H / 3 + 1e-6, -2 * math.pi / 3, 3)
        moves[vname.lower()] = MoveDef(axis, tv - H / 3 + 1e-6, -2 * math.pi / 3, 3)
        planes.append((axis, tv - H / 3))
        planes.append((axis, tv - 2 * H / 3))
    return GeoPuzzle("pyraminx", PYRA_FACE_ORDER, stickers, moves, planes,
                     face_polys3, face_polys2)


# ---------------------------------------------------------------------------------
# Skewb
# ---------------------------------------------------------------------------------
# Notazione WCA (reg. 12h, orientamento reg. 4d5): bianco sopra, verde davanti.
# Le mosse girano la metà attorno a un vertice: R = DRB, U = UBL, L = DFL, B = DBL.
SKEWB_AXES = {
    "R": (1, -1, -1),
    "U": (-1, 1, -1),
    "L": (-1, -1, 1),
    "B": (-1, -1, -1),
}


def build_skewb() -> GeoPuzzle:
    stickers: list[Sticker] = []
    face_polys3, face_polys2 = [], []
    for fi, fname in enumerate(CUBE_FACE_ORDER):
        normal, right, up = (np.array(v, dtype=float) for v in CUBE_FACES[fname])
        ox, oy = CUBE_NET_POS[fname]
        ox *= 2
        oy *= 2

        def p3(u, v):
            return normal + right * u + up * v

        def p2(u, v):
            return (ox + (u + 1.0), oy + (1.0 - v))

        outline = [(-1, 1), (1, 1), (1, -1), (-1, -1)]
        face_polys3.append(np.array([p3(u, v) for u, v in outline]))
        face_polys2.append([p2(u, v) for u, v in outline])
        pieces = [
            [(-1, 0), (0, 1), (1, 0), (0, -1)],       # centro (quadrato ruotato)
            [(-1, 1), (0, 1), (-1, 0)],               # angolo in alto a sinistra
            [(1, 1), (1, 0), (0, 1)],                 # in alto a destra
            [(-1, -1), (-1, 0), (0, -1)],             # in basso a sinistra
            [(1, -1), (0, -1), (1, 0)],               # in basso a destra
        ]
        for pts in pieces:
            stickers.append(Sticker(fi, np.array([p3(u, v) for u, v in pts]),
                                    [p2(u, v) for u, v in pts]))
    moves: dict[str, MoveDef] = {}
    planes = []
    for name, ax in SKEWB_AXES.items():
        axis = np.array(ax, dtype=float) / math.sqrt(3.0)
        moves[name] = MoveDef(axis, 1e-6, -2 * math.pi / 3, 3)
        planes.append((axis, 0.0))
    return GeoPuzzle("skewb", CUBE_FACE_ORDER, stickers, moves, planes,
                     face_polys3, face_polys2)


_CACHE: dict[str, GeoPuzzle] = {}


def get_puzzle(kind: str) -> GeoPuzzle:
    """Restituisce (e memorizza) il modello: 'cube2', 'cube3', 'pyraminx', 'skewb'."""
    if kind not in _CACHE:
        if kind == "cube2":
            _CACHE[kind] = build_cube(2)
        elif kind == "cube3":
            _CACHE[kind] = build_cube(3)
        elif kind == "pyraminx":
            _CACHE[kind] = build_pyraminx()
        elif kind == "skewb":
            _CACHE[kind] = build_skewb()
        else:
            raise KeyError(kind)
    return _CACHE[kind]
