"""Stati casuali vincolati per F2L, LSLS e 2x2 senza barre."""

from .cube3 import CubieCube, invert_moves, moves_to_str, parity
from .training import corners_to_2x2


def partial_cube(kind, rng):
    """Croce D risolta. Con giallo U e verde F, lo slot verde-rosso è DLF/FL."""
    corners = list(range(8)) if kind == "333f2l" else [0, 1, 2, 3, 5]
    edges = [0, 1, 2, 3, 8, 9, 10, 11] if kind == "333f2l" else [0, 1, 2, 3, 9]
    while True:
        cc = CubieCube()
        shuffled = list(corners)
        rng.shuffle(shuffled)
        for p, v in zip(corners, shuffled):
            cc.cp[p] = v
        while True:
            shuffled = list(edges)
            rng.shuffle(shuffled)
            for p, v in zip(edges, shuffled):
                cc.ep[p] = v
            if parity(cc.cp) == parity(cc.ep):
                break
        for positions, values, base in ((corners, cc.co, 3), (edges, cc.eo, 2)):
            for p in positions[:-1]:
                values[p] = rng.randrange(base)
            values[positions[-1]] = -sum(values) % base
        if kind == "333lsls" and cc.cp[5] == 5 and cc.co[5] == 0 and cc.ep[9] == 9 and cc.eo[9] == 0:
            continue
        return cc


def has_bar(colors):
    """Una barra è una coppia orizzontale o verticale dello stesso colore."""
    return any(colors[4 * f + a] == colors[4 * f + b]
               for f in range(6) for a, b in ((0, 1), (2, 3), (0, 2), (1, 3)))


def no_bar_cube(rng):
    # U/R/F lasciano fisso DLB (6): una rappresentazione per ogni orientamento del cubo.
    movable = [0, 1, 2, 3, 4, 5, 7]
    while True:
        cc = CubieCube()
        pieces = list(movable)
        rng.shuffle(pieces)
        for pos, piece in zip(movable, pieces):
            cc.cp[pos] = piece
        for pos in movable[:-1]:
            cc.co[pos] = rng.randrange(3)
        cc.co[movable[-1]] = -sum(cc.co) % 3
        if not has_bar([s // 4 for s in corners_to_2x2(cc)]):
            return cc


def generate(kind, rng, generator):
    if kind != "222nobar":
        while True:
            # la prima soluzione basta (non sono eventi WCA): sempre entro 21 mosse
            sol = generator.solver.solve(partial_cube(kind, rng), 21, 0.0)
            if sol:
                return moves_to_str(invert_moves(sol))
    while True:
        cc = no_bar_cube(rng)
        solver = generator.solver
        idx = solver.index_from_sticker_perm(corners_to_2x2(cc))
        if solver.distance(idx) < generator.MIN_DISTANCE:
            continue
        sol = generator.best_exact(idx, 11)
        if sol is not None:
            return " ".join(solver.inverse_name(m) for m in reversed(sol))
