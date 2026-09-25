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

from cstimerpro.i18n import tr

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


# suffissi delle mosse secondo l'ordine della rotazione: (suffisso, passi con il segno)
SUFFIXES = {
    3: (("", 1), ("'", -1), ("2", -1)),
    4: (("", 1), ("2", 2), ("'", -1), ("2'", -2)),
    5: (("", 1), ("2", 2), ("2'", -2), ("'", -1)),
}


@dataclass
class MoveDef:
    """Mossa base: rotazione di `angle` attorno ad `axis` degli adesivi con
    threshold < dot(centro, asse) < upper. `suffixes` sostituisce quelli dell'ordine
    (es. "++" e "--" del Megaminx)."""
    axis: np.ndarray
    threshold: float
    angle: float
    order: int                # quante volte va ripetuta per tornare all'identità
    upper: float = math.inf
    suffixes: tuple = ()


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
        self.centers = np.array([s.center for s in stickers])
        self.solved = np.array([s.face for s in stickers], dtype=np.int16)
        self.base_moves = move_defs
        self.perms: dict[str, np.ndarray] = {}
        # mossa -> (mossa base, passi con il segno): serve all'animazione dei giri
        self.turns: dict[str, tuple[MoveDef, int]] = {}
        for name, md in move_defs.items():
            p = self._compute_perm(md)
            self._register_powers(name, md, p)

    # -- costruzione permutazioni -------------------------------------------------
    def moving_mask(self, md: MoveDef) -> np.ndarray:
        """Adesivi mossi da `md`."""
        d = self.centers @ (md.axis / np.linalg.norm(md.axis))
        return (d > md.threshold) & (d < md.upper)

    def _compute_perm(self, md: MoveDef) -> np.ndarray:
        axis = md.axis / np.linalg.norm(md.axis)
        R = rotation_matrix(axis, md.angle)
        perm = np.arange(self.n)
        moving = self.moving_mask(md)
        rotated = self.centers[moving] @ R.T
        idx = np.nonzero(moving)[0]
        for i, c in zip(idx, rotated):
            d = np.linalg.norm(self.centers - c, axis=1)
            j = int(np.argmin(d))
            if d[j] > 1e-6:
                raise ValueError(tr('{0}: rotazione non chiusa', f'{self.kind}'))
            perm[i] = j
        if len(set(perm.tolist())) != self.n:
            raise ValueError(tr('{0}: permutazione non valida', f'{self.kind}'))
        return perm

    def _register_powers(self, name: str, md: MoveDef, p: np.ndarray):
        """Registra X, X2, X', X2' (ordine 4), X, X' (ordine 3; X2 = X'), X, X2, X2', X'
        (ordine 5), o i suffissi propri della mossa."""
        powers = [np.arange(self.n)]
        for _ in range(md.order - 1):
            powers.append(p[powers[-1]])
        for suffix, steps in md.suffixes or SUFFIXES[md.order]:
            self.perms[name + suffix] = powers[steps % md.order]
            self.turns[name + suffix] = (md, steps)

    def turn_rotation(self, move: str, fraction: float = 1.0) -> tuple[np.ndarray, np.ndarray]:
        """Adesivi mossi da `move` e rotazione (matrice) dopo la frazione `fraction` del giro."""
        md, steps = self.turns[move]
        axis = md.axis / np.linalg.norm(md.axis)
        return self.moving_mask(md), rotation_matrix(axis, md.angle * steps * fraction)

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


# ---------------------------------------------------------------------------------
# Cubi NxNxN (2x2, 3x3 e 4x4)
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
NET_GAP = 0.12            # spazio tra le facce del net, in adesivi


def net_origin(fname: str, size: float) -> tuple[float, float]:
    """Angolo in alto a sinistra della faccia nel net a croce (facce di lato `size`)."""
    col, row = CUBE_NET_POS[fname]
    return col * (size + NET_GAP), row * (size + NET_GAP)


def build_cube(n: int) -> GeoPuzzle:
    stickers: list[Sticker] = []
    face_polys3, face_polys2 = [], []
    h = n / 2.0
    for fi, fname in enumerate(CUBE_FACE_ORDER):
        normal, right, up = (np.array(v, dtype=float) for v in CUBE_FACES[fname])
        ox, oy = net_origin(fname, n)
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
        moves[fname + "w"] = MoveDef(normal, h - 2 + 1e-6, -math.pi / 2, 4)
        if n >= 4:
            moves["3" + fname + "w"] = MoveDef(normal, h - 3 + 1e-6, -math.pi / 2, 4)
    for rot, fname in (("x", "R"), ("y", "U"), ("z", "F")):
        normal = np.array(CUBE_FACES[fname][0], dtype=float)
        moves[rot] = MoveDef(normal, -1e9, -math.pi / 2, 4)
    if n == 3:
        # strato centrale: M come L, E come D, S come F
        for sl, fname in (("M", "L"), ("E", "D"), ("S", "F")):
            normal = np.array(CUBE_FACES[fname][0], dtype=float)
            moves[sl] = MoveDef(normal, -0.5, -math.pi / 2, 4, upper=0.5)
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
        ox, oy = net_origin(fname, 2)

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
    for rot, fname in (("x", "R"), ("y", "U"), ("z", "F")):
        moves[rot] = MoveDef(np.array(CUBE_FACES[fname][0], dtype=float), -1e9, -math.pi / 2, 4)
    return GeoPuzzle("skewb", CUBE_FACE_ORDER, stickers, moves, planes,
                     face_polys3, face_polys2)


# ---------------------------------------------------------------------------------
# Megaminx
# ---------------------------------------------------------------------------------
# Facce e notazione di TNoodle: U sopra, F davanti; attorno a U in senso orario (visto da
# sopra) F, L, BL, BR, R; sotto le facce opposte. Pochmann (reg. 12d): "R++" gira di 2/5
# tutto tranne lo strato di L attorno all'asse di DBR, "D++" tutto tranne lo strato di U.
MINX_FACE_ORDER = ["U", "BL", "BR", "R", "F", "L", "D", "DR", "DBR", "B", "DBL", "DL"]
MINX_OPPOSITE = {"U": "D", "F": "B", "L": "DBR", "BL": "DR", "BR": "DL", "R": "DBL"}
MINX_UPPER_AZIMUTH = {"F": 0, "L": -72, "BL": -144, "BR": 144, "R": 72}    # gradi, da +z verso +x
MINX_GAP = 0.06          # spazio tra le facce nel net (in raggi di faccia)


def _minx_normals() -> dict[str, np.ndarray]:
    tilt = math.acos(1 / math.sqrt(5))          # angolo tra le normali di due facce vicine
    normals = {"U": np.array([0.0, 1.0, 0.0])}
    for f, az in MINX_UPPER_AZIMUTH.items():
        a = math.radians(az)
        normals[f] = np.array([math.sin(tilt) * math.sin(a), math.cos(tilt), math.sin(tilt) * math.cos(a)])
    for f, opp in MINX_OPPOSITE.items():
        normals[opp] = -normals[f]
    return normals


def _face_basis(n: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Due assi nel piano della faccia con e1 x e2 = n."""
    ref = np.array([0.0, 0.0, 1.0]) if abs(n[2]) < 0.9 else np.array([1.0, 0.0, 0.0])
    e1 = np.cross(ref, n)
    e1 /= np.linalg.norm(e1)
    return e1, np.cross(n, e1)


def _line_intersection(p1, p2, p3, p4) -> np.ndarray:
    """Intersezione delle rette p1-p2 e p3-p4 (punti 2D)."""
    def cross(a, b):
        return a[0] * b[1] - a[1] * b[0]

    d1, d2 = p2 - p1, p4 - p3
    return p1 + cross(p3 - p1, d2) / cross(d1, d2) * d1


def _minx_face_stickers(pent: list[np.ndarray]) -> list[list[np.ndarray]]:
    """Gli 11 adesivi di una faccia come nelle immagini di TNoodle: angoli (aquiloni) e
    spigoli (trapezi) alternati attorno al pentagono centrale."""
    xs = [0.6 * pent[i] + 0.4 * pent[(i + 1) % 5] for i in range(5)]
    xs += [0.4 * pent[i] + 0.6 * pent[(i + 1) % 5] for i in range(5)]
    inner = [_line_intersection(xs[i], xs[5 + (3 + i) % 5], xs[(i + 1) % 5], xs[5 + (4 + i) % 5]) for i in range(5)]
    out = []
    for i in range(5):
        out.append([pent[i], xs[i], inner[i], xs[5 + (4 + i) % 5]])
        out.append([xs[i], xs[i + 5], inner[(i + 1) % 5], inner[i]])
    out.append(inner)
    return out


def build_megaminx() -> GeoPuzzle:
    normals = _minx_normals()
    names = MINX_FACE_ORDER
    # vertici: ogni vertice è comune a tre facce vicine (piani a distanza 1 dal centro)
    near = {f: [g for g in names if g != f and abs(normals[f] @ normals[g] - 1 / math.sqrt(5)) < 1e-6]
            for f in names}
    face_vertices = {}
    for f in names:
        verts = []
        for g in near[f]:
            for h in near[f]:
                if g < h and h in near[g]:
                    v = np.linalg.solve(np.array([normals[f], normals[g], normals[h]]), np.ones(3))
                    verts.append(v)
        e1, e2 = _face_basis(normals[f])
        c = normals[f]
        # in senso antiorario visto da fuori
        verts.sort(key=lambda v: math.atan2((v - c) @ e2, (v - c) @ e1))
        face_vertices[f] = verts
    radius = float(np.linalg.norm(face_vertices["U"][0] - normals["U"]))

    # net: due "fiori", U visto da sopra e D visto da sotto, con il retro in alto
    def unfold(center: str, f: str) -> list[np.ndarray]:
        pts = face_vertices[f]
        if f == center:
            return pts
        shared = [v for v in face_vertices[f] if any(np.allclose(v, w) for w in face_vertices[center])]
        axis = np.cross(normals[f], normals[center])
        axis /= np.linalg.norm(axis)
        R = rotation_matrix(axis, math.acos(float(np.clip(normals[f] @ normals[center], -1, 1))))
        return [R @ (v - shared[0]) + shared[0] for v in pts]

    flowers = {"U": ["U", "F", "L", "BL", "BR", "R"], "D": ["D", "B", "DBR", "DBL", "DR", "DL"]}
    flip = {"U": 1.0, "D": -1.0}                   # D visto da sotto: destra e sinistra scambiate
    flat2d = {}
    for center, faces in flowers.items():
        for f in faces:
            pts = np.array([(flip[center] * v[0], v[2]) for v in unfold(center, f)])
            if f != center:                        # un po' di spazio attorno alla faccia centrale
                away = pts.mean(axis=0)
                pts += away / np.linalg.norm(away) * MINX_GAP * radius
            flat2d[f] = pts
    u_right = max(flat2d[f][:, 0].max() for f in flowers["U"])
    d_left = min(flat2d[f][:, 0].min() for f in flowers["D"])
    for f in flowers["D"]:
        flat2d[f][:, 0] += u_right - d_left + 3 * MINX_GAP * radius
    # trasformazione affine faccia -> net, ricavata dai vertici (esatta: i punti sono complanari)
    net_maps = {f: np.linalg.lstsq(np.array([np.append(v, 1.0) for v in face_vertices[f]]), flat2d[f],
                                   rcond=None)[0] for f in names}

    stickers: list[Sticker] = []
    face_polys3, face_polys2 = [], []
    for fi, f in enumerate(names):
        M = net_maps[f]

        def p2(v, M=M):
            x, y = np.append(v, 1.0) @ M
            return (float(x), float(y))

        pent = face_vertices[f]
        face_polys3.append(np.array(pent))
        face_polys2.append([p2(v) for v in pent])
        # adesivi costruiti nel piano della faccia, poi riportati nello spazio
        c = normals[f]
        e1, e2 = _face_basis(c)
        for poly in _minx_face_stickers([np.array([(v - c) @ e1, (v - c) @ e2]) for v in pent]):
            pts3 = np.array([c + x * e1 + y * e2 for x, y in poly])
            stickers.append(Sticker(fi, pts3, [p2(v) for v in pts3]))

    # soglia dello strato di una faccia: i 15 adesivi delle facce vicine che girano con lei
    probe = np.array([s.center for s in stickers])
    faces = np.array([s.face for s in stickers])
    d = np.sort(probe[faces != 0] @ normals["U"])[::-1]
    if d[14] - d[15] < 1e-6:
        raise ValueError(tr('megaminx: strati non separati'))
    layer = float((d[14] + d[15]) / 2)
    moves: dict[str, MoveDef] = {}
    for f in names:
        moves[f] = MoveDef(normals[f], layer, -2 * math.pi / 5, 5)
    # Pochmann: tutto tranne lo strato opposto, 2/5 di giro ("R++", "R--", "D++", "D--")
    for name, axis_face in (("R", "DBR"), ("D", "D")):
        for sign, steps in (("++", 2), ("--", -2)):
            moves[name + sign] = MoveDef(normals[axis_face], -layer, -2 * math.pi / 5, 5,
                                         suffixes=(("", steps),))
    planes = [(normals[f], layer) for f in names]
    return GeoPuzzle("megaminx", names, stickers, moves, planes, face_polys3, face_polys2)


_CACHE: dict[str, GeoPuzzle] = {}
_BUILDERS = {
    "cube2": lambda: build_cube(2),
    "cube3": lambda: build_cube(3),
    "cube4": lambda: build_cube(4),
    "pyraminx": build_pyraminx,
    "skewb": build_skewb,
    "megaminx": build_megaminx,
}


def get_puzzle(kind: str) -> GeoPuzzle:
    """Restituisce (e memorizza) il modello: 'cube2', 'cube3', 'cube4', 'pyraminx', 'skewb',
    'megaminx'."""
    if kind not in _CACHE:
        _CACHE[kind] = _BUILDERS[kind]()
    return _CACHE[kind]
