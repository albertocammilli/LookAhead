"""Scramble dell'allenamento casi: uno stato casuale del caso (vedi `cases.random_case_cube`)
risolto dal two-phase (3x3) o dalla tabella di distanza del 2x2 (soluzione ottima, scelta
con lo stesso criterio ergonomico degli scramble del 2x2). Lo scramble è la soluzione
invertita e si applica con il giallo sopra e il verde davanti."""

from __future__ import annotations

from ..cases import CASES, random_case_cube
from .cube3 import CORNER_FACELET, invert_moves, moves_to_str


def _sticker_2x2(facelet: int) -> int:
    """Adesivo del 2x2 che corrisponde a un facelet d'angolo del 3x3 (stesse facce e verso)."""
    face, pos = divmod(facelet, 9)
    r, c = divmod(pos, 3)
    return face * 4 + (r // 2) * 2 + c // 2


def corners_to_2x2(cc) -> list[int]:
    """Permutazione degli adesivi del 2x2 (posizione -> adesivo originale) dagli angoli."""
    pstate = list(range(24))
    for i in range(8):
        j, o = cc.cp[i], cc.co[i]
        for n in range(3):
            pstate[_sticker_2x2(CORNER_FACELET[i][(n + o) % 3])] = _sticker_2x2(CORNER_FACELET[j][n])
    return pstate


def case_scramble(case_id: str, rng, three, two) -> str:
    """`three`: ThreeByThreeScrambler, `two`: TwoByTwoScrambler (creati dal generatore)."""
    cc = random_case_cube(case_id, rng)
    if CASES[case_id].set != "cll":
        return moves_to_str(invert_moves(three.solver.solve(cc, 21, three.TIME_MIN)))
    solver = two.solver
    idx = solver.index_from_sticker_perm(corners_to_2x2(cc))
    sol = two.best_exact(idx, solver.distance(idx))
    return " ".join(solver.inverse_name(m) for m in reversed(sol))
