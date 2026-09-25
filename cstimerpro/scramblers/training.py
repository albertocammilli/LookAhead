"""Scramble dell'Algorithm trainer: uno stato casuale del caso (vedi `cases.random_case_cube`)
risolto dal two-phase (3x3) o dalla tabella di distanza del 2x2 (soluzione ottima, scelta
con lo stesso criterio ergonomico degli scramble del 2x2). Lo scramble è la soluzione
invertita.

Con il giallo sopra e il verde davanti il caso compare sopra. Con il bianco sopra e il verde
davanti (come gli scramble WCA) le mosse sono le stesse con U/D e R/L scambiati: il caso
compare sotto e dopo un z2 è identico."""

from __future__ import annotations

from ..cases import CASES, TWO_BY_TWO, random_case_cube
from .cube3 import CORNER_FACELET, invert_moves, moves_to_str

_Z2 = str.maketrans("UDRL", "DULR")


def flip_z2(scramble: str) -> str:
    """Lo scramble visto dopo un z2 (U e D, R e L scambiati): vale anche al contrario."""
    return scramble.translate(_Z2)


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


def case_scramble(case_id: str, rng, three, two, top: str = "yellow") -> str:
    """`three`: ThreeByThreeScrambler, `two`: TwoByTwoScrambler (serve solo quello del puzzle
    del caso); `top`: "yellow" o "white", il colore sopra quando si applica lo scramble."""
    cc = random_case_cube(case_id, rng)
    if CASES[case_id].set in TWO_BY_TWO:
        solver = two.solver
        idx = solver.index_from_sticker_perm(corners_to_2x2(cc))
        # A random path to the sampled case, independent of the stored solving alg.
        length = max(solver.distance(idx), rng.randrange(9, 12))
        sol = solver.search_exact(idx, length, rng, axis_mode=False)
        if sol is None:
            sol = two.best_exact(idx, solver.distance(idx))
        scramble = " ".join(solver.inverse_name(m) for m in reversed(sol))
    else:
        scramble = moves_to_str(invert_moves(three.solver.solve(cc, 21, three.TIME_MIN)))
    # The solved layer is always on D. Top/front select the colour scheme in the UI,
    # never rename turns (which used to introduce D/L turns in 2x2 scrambles).
    return scramble
