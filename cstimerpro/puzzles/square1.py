"""Square-1: stato e mosse come SquareOneState di TNoodle (senza Qt).

24 posizioni: 0-11 lo strato sopra, 12-23 quello sotto; ogni angolo ne occupa due. Pezzi
0-7 sopra (pari = angoli), 8-15 sotto (dispari = angoli). "(a,b)" gira lo strato sopra di
a dodicesimi di giro in senso orario e quello sotto di b; "/" scambia le posizioni 6-11
con le 12-17 (la metà destra, girata di mezzo giro) e ribalta lo strato centrale.

Geometria (per l'anteprima): visto da sopra, con il davanti in basso, le posizioni dello
strato sopra girano in senso orario partendo dall'angolo davanti-sinistra; quelle sotto in
senso orario viste da sotto partendo dallo spigolo davanti. Gli azimut sono in gradi, 0 =
davanti, 90 = destra.
"""

from __future__ import annotations

from dataclasses import dataclass

SOLVED = (0, 0, 1, 2, 2, 3, 4, 4, 5, 6, 6, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 15, 15)
SIDES = "LBRF"               # facce laterali nell'ordine di TNoodle
CUT_AZIMUTH = -15.0          # la linea del taglio passa per -15° e 165°
TWIST_AXIS_AZIMUTH = 75.0    # "/" è mezzo giro attorno a questo asse orizzontale


@dataclass(frozen=True)
class Square1State:
    pieces: tuple[int, ...] = SOLVED
    slice_solved: bool = True


def is_corner(piece: int) -> bool:
    return (piece + (0 if piece <= 7 else 1)) % 2 == 0


def piece_colors(piece: int) -> tuple[str, ...]:
    """Colori (facce) del pezzo: quello di sopra/sotto, poi i laterali. Per gli angoli il primo
    laterale sta all'inizio del pezzo nell'ordine delle posizioni del suo strato."""
    up = piece <= 7
    top = "U" if up else "D"
    if is_corner(piece):
        p = piece if up else 15 - piece
        a, b = SIDES[(p // 2 + 3) % 4], SIDES[p // 2]
        return (top, a, b) if up else (top, b, a)
    p = piece if up else 14 - piece
    return top, SIDES[p // 2]


def norm_turn(v: int) -> int:
    """Giro di uno strato in dodicesimi, da -5 a 6 come negli scramble WCA."""
    v %= 12
    return v - 12 if v > 6 else v


def rotate(state: Square1State, top: int, bottom: int) -> Square1State:
    pieces = list(state.pieces)
    t = (-top) % 12
    new_top = [pieces[(t + i) % 12] for i in range(12)]
    b = (-bottom) % 12
    new_bottom = [pieces[12 + (b + i) % 12] for i in range(12)]
    return Square1State(tuple(new_top + new_bottom), state.slice_solved)


def can_slash(state: Square1State) -> bool:
    p = state.pieces
    return p[0] != p[11] and p[6] != p[5] and p[12] != p[23] and p[18] != p[17]


def slash(state: Square1State) -> Square1State:
    p = list(state.pieces)
    p[6:12], p[12:18] = p[12:18], p[6:12]
    return Square1State(tuple(p), not state.slice_solved)


class IllegalMove(ValueError):
    pass


def apply_move(state: Square1State, move: str) -> Square1State:
    if move == "/":
        if not can_slash(state):
            raise IllegalMove(move)
        return slash(state)
    top, bottom = (int(x) for x in move.strip("()").split(","))
    return rotate(state, top, bottom)


def apply(state: Square1State, moves) -> Square1State:
    if isinstance(moves, str):
        from .notation import parse
        moves = parse(moves, "sq1").moves
    for m in moves:
        state = apply_move(state, m)
    return state


def is_solved(state: Square1State) -> bool:
    """Risolto a meno di un giro degli strati (la forma e l'ordine dei pezzi contano)."""
    if not state.slice_solved:
        return False
    for t in range(12):
        for b in range(12):
            if rotate(state, t, b).pieces == SOLVED:
                return True
    return False


def slot_azimuth(slot: int) -> tuple[float, float]:
    """Azimut (da, a) della posizione, in gradi crescenti."""
    if slot < 12:
        hi = CUT_AZIMUTH - 30 * slot
        return hi - 30, hi
    lo = CUT_AZIMUTH + 30 * (slot - 12)
    return lo, lo + 30


def layer_pieces(state: Square1State, layer: int) -> list[tuple[int, int]]:
    """(pezzo, prima posizione) dello strato (0 = sopra, 1 = sotto), in ordine di posizione."""
    base = 12 * layer
    out = []
    p = state.pieces
    i = 0
    # un angolo può stare a cavallo tra l'ultima e la prima posizione: si parte da un bordo
    start = next((k for k in range(12) if p[base + k] != p[base + (k - 1) % 12]), 0)
    while i < 12:
        slot = (start + i) % 12
        piece = p[base + slot]
        out.append((piece, base + slot))
        i += 2 if is_corner(piece) else 1
    return out
