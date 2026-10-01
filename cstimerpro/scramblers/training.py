"""Scramble dell'Algorithm trainer: uno stato casuale del caso (vedi `cases.random_case_cube`)
risolto dal two-phase (3x3) o dalla tabella di distanza del 2x2 (soluzione ottima, scelta
con lo stesso criterio ergonomico degli scramble del 2x2). Lo scramble è la soluzione
invertita.

3x3: un caso dell'ultimo strato è già nel sottogruppo della fase 2 rispetto all'asse U/D, e
la soluzione più corta è l'algoritmo stesso (lo scramble sarebbe l'algoritmo al contrario).
Come min2phase (il risolutore di csTimer) lo stesso stato si risolve visto su un altro asse
(ultimo strato davanti o di lato): lì la fase 1 lavora davvero e lo scramble, riportato
all'asse di partenza, è una sequenza come quella di un cubo mescolato (16-21 mosse).

Lo strato risolto è sempre sotto (D) e il caso compare sopra; nel 2x2 le mosse sono solo
U/R/F. I colori scelti per l'allenamento (sopra e davanti) cambiano soltanto l'anteprima e
il canale degli scramble, mai le mosse."""

from __future__ import annotations

from ..cases import CASES, TWO_BY_TWO, random_case_cube
from .cube3 import CORNER_FACELET, FACES, SOLVED, invert_moves, moves_to_str

# rotazioni del cubo intero come facce rinominate (x, x', z, z'): la stessa sequenza con le
# facce rinominate produce lo stesso stato visto dopo la rotazione
AXIS_SWAPS = ({"U": "F", "F": "D", "D": "B", "B": "U", "R": "R", "L": "L"},
              {"U": "B", "B": "D", "D": "F", "F": "U", "R": "R", "L": "L"},
              {"U": "R", "R": "D", "D": "L", "L": "U", "F": "F", "B": "B"},
              {"U": "L", "L": "D", "D": "R", "R": "U", "F": "F", "B": "B"})
MIN_CASE_LENGTH = 16     # sotto, si prova un altro asse (lo scramble sembrerebbe un algoritmo)
MAX_LENGTH = 21          # come gli scramble WCA del 3x3
OPENING_MOVES = 4        # apertura casuale per i casi che restano corti su ogni asse
OPENING_TRIES = 8


def _relabel(moves: list[int], swap: dict) -> list[int]:
    return [FACES.index(swap[FACES[m // 3]]) * 3 + m % 3 for m in moves]


def scramble_like_moves(cc, solver, rng) -> list[int]:
    """Mosse (al massimo MAX_LENGTH) che portano dal cubo risolto a `cc`, con l'aspetto di
    uno scramble normale: almeno MIN_CASE_LENGTH mosse quando ci si riesce."""
    # basta la prima soluzione: serve solo come stato da guardare da un altro asse
    plain = invert_moves(solver.solve(cc, MAX_LENGTH, 0.0))
    best = plain
    for swap in rng.sample(AXIS_SWAPS, len(AXIS_SWAPS)):
        back = {v: k for k, v in swap.items()}
        seen = SOLVED.apply_moves(_relabel(plain, swap))        # lo stato su un altro asse
        # la prima soluzione trovata, come min2phase: ottimizzarla la riporterebbe all'algoritmo
        sol = solver.solve(seen, MAX_LENGTH, 0.0)
        if sol is None:
            continue
        moves = _relabel(invert_moves(sol), back)
        if len(moves) > len(best):
            best = moves
        if len(best) >= MIN_CASE_LENGTH:
            return best
    # casi che restano vicini al sottogruppo su ogni asse (PLL H, COLL...): un'apertura di
    # mosse a caso e poi la prima soluzione per arrivare al caso da lì; oltre MAX_LENGTH
    # mosse il candidato si scarta
    for _ in range(OPENING_TRIES):
        opening = _random_opening(rng, OPENING_MOVES)
        rest_state = SOLVED.apply_moves(opening).inverse().mul(cc)
        sol = solver.solve(rest_state, MAX_LENGTH, 0.0)
        if sol is None:
            continue
        moves = _merge(opening + invert_moves(sol))
        if len(best) < len(moves) <= MAX_LENGTH:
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
    """`three`: ThreeByThreeScrambler, `two`: TwoByTwoScrambler (serve solo quello del puzzle
    del caso). Lo strato risolto finisce sempre sotto, qualunque siano i colori scelti."""
    cc = random_case_cube(case_id, rng)
    if CASES[case_id].set in TWO_BY_TWO:
        solver = two.solver
        idx = solver.index_from_sticker_perm(corners_to_2x2(cc))
        # un percorso casuale fino allo stato estratto, indipendente dall'algoritmo del caso
        length = max(solver.distance(idx), rng.randrange(9, 12))
        sol = solver.search_exact(idx, length, rng, axis_mode=False)
        if sol is None:
            sol = two.best_exact(idx, solver.distance(idx))
        scramble = " ".join(solver.inverse_name(m) for m in reversed(sol))
    else:
        # non l'algoritmo al contrario: lo stesso stato risolto su un altro asse (vedi sopra)
        scramble = moves_to_str(scramble_like_moves(cc, three.solver, rng))
    return scramble
