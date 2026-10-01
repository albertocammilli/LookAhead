"""Scramble dell'Algorithm trainer: uno stato casuale del caso (vedi `cases.random_case_cube`)
risolto dal two-phase (3x3) o dalla tabella di distanza del 2x2 (soluzione ottima, scelta
con lo stesso criterio ergonomico degli scramble del 2x2). Lo scramble è la soluzione
invertita.

3x3: un caso dell'ultimo strato è già nel sottogruppo della fase 2 rispetto all'asse U/D, e
la soluzione più corta è l'algoritmo stesso (lo scramble sarebbe l'algoritmo al contrario).
Come min2phase (il risolutore di csTimer) lo stesso stato si risolve visto su un altro asse
(ultimo strato davanti o di lato): lì la fase 1 lavora davvero e lo scramble, riportato
all'asse di partenza, è una sequenza come quella di un cubo mescolato (circa 18-21 mosse).

Con il giallo sopra e il verde davanti il caso compare sopra. Con il bianco sopra e il verde
davanti (come gli scramble WCA) le mosse sono le stesse con U/D e R/L scambiati: il caso
compare sotto e dopo un z2 è identico."""

from __future__ import annotations

from ..cases import CASES, TWO_BY_TWO, random_case_cube
from .cube3 import CORNER_FACELET, FACES, SOLVED, invert_moves, moves_to_str

_Z2 = str.maketrans("UDRL", "DULR")
# rotazioni del cubo intero come facce rinominate (x, x', z, z'): la stessa sequenza con le
# facce rinominate produce lo stesso stato visto dopo la rotazione
AXIS_SWAPS = ({"U": "F", "F": "D", "D": "B", "B": "U", "R": "R", "L": "L"},
              {"U": "B", "B": "D", "D": "F", "F": "U", "R": "R", "L": "L"},
              {"U": "R", "R": "D", "D": "L", "L": "U", "F": "F", "B": "B"},
              {"U": "L", "L": "D", "D": "R", "R": "U", "F": "F", "B": "B"})
MIN_CASE_LENGTH = 16     # sotto, si prova un altro asse (lo scramble sembrerebbe un algoritmo)
OPENING_MOVES = 4        # apertura casuale per i casi che restano corti su ogni asse


def _relabel(moves: list[int], swap: dict) -> list[int]:
    return [FACES.index(swap[FACES[m // 3]]) * 3 + m % 3 for m in moves]


def scramble_like_moves(cc, solver, rng, time_min: float) -> list[int]:
    """Mosse che portano dal cubo risolto a `cc`, con l'aspetto di uno scramble normale."""
    plain = invert_moves(solver.solve(cc, 21, time_min))
    best = plain
    for swap in rng.sample(AXIS_SWAPS, len(AXIS_SWAPS)):
        back = {v: k for k, v in swap.items()}
        seen = SOLVED.apply_moves(_relabel(plain, swap))        # lo stato su un altro asse
        # la prima soluzione trovata, come min2phase: ottimizzarla la riporterebbe all'algoritmo
        sol = solver.solve(seen, 21, 0.0)
        if sol is None:
            continue
        moves = _relabel(invert_moves(sol), back)
        if len(moves) > len(best):
            best = moves
        if len(best) >= MIN_CASE_LENGTH:
            return best
    # casi che restano vicini al sottogruppo su ogni asse (PLL H, COLL...): un'apertura di
    # mosse a caso e poi la prima soluzione per arrivare al caso da lì
    for _ in range(8):
        opening = _random_opening(rng, OPENING_MOVES)
        rest_state = SOLVED.apply_moves(opening).inverse().mul(cc)
        sol = solver.solve(rest_state, 21, 0.0)
        if sol is None:
            continue
        moves = _merge(opening + invert_moves(sol))
        if len(moves) > len(best):
            best = moves
        if len(best) >= MIN_CASE_LENGTH:
            break
    return best


def _random_opening(rng, n: int) -> list[int]:
    """`n` mosse a caso, mai due sullo stesso asse di fila (come negli scramble random-move)."""
    out = []
    while len(out) < n:
        m = rng.randrange(18)
        if out and (out[-1] // 3) % 3 == (m // 3) % 3:
            continue
        out.append(m)
    return out


def _merge(moves: list[int]) -> list[int]:
    """Unisce le mosse consecutive sulla stessa faccia (R + R' si annullano, R + R = R2)."""
    out: list[int] = []
    for m in moves:
        if out and out[-1] // 3 == m // 3:
            turns = (out[-1] % 3 + 1 + m % 3 + 1) % 4
            out.pop()
            if turns:
                out.append((m // 3) * 3 + turns - 1)
        else:
            out.append(m)
    return out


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
        # non l'algoritmo al contrario: lo stesso stato risolto su un altro asse (vedi sopra)
        scramble = moves_to_str(scramble_like_moves(cc, three.solver, rng, three.TIME_MIN))
    # The solved layer is always on D. Top/front select the colour scheme in the UI,
    # never rename turns (which used to introduce D/L turns in 2x2 scrambles).
    return scramble
