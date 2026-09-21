"""Scrambler random-state per 2x2, Pyraminx e Skewb, fedeli a TNoodle.

- 2x2 (TwoByTwoCubePuzzle): stato casuale, distanza minima 4 (reg. 4b3b),
  scramble di esattamente 11 mosse in <U, R, F>; tra tutte le soluzioni da 11
  mosse si sceglie quella con il costo ergonomico minore (stessa funzione di
  costo di TNoodle).
- Pyraminx (PyraminxPuzzle): stato casuale di pezzi + tip, distanza minima 6
  contando i tip (reg. 4b3f), esattamente 11 mosse U/L/R/B con ordine di
  ricerca casuale, poi i tip nell'ordine u l r b.
- Skewb (SkewbPuzzle): stato casuale, distanza minima 7 (reg. 4b3c),
  esattamente 11 mosse R/U/L/B con ordine di ricerca casuale.
"""

from __future__ import annotations

from ..puzzles.geometry import get_puzzle
from .common import PieceSolver

SCRAMBLE_LENGTH = 11

# costi ergonomici di TwoByTwoSolver (TNoodle)
_COST_U, _COST_U_LOW, _COST_U2, _COST_U3 = 8, 20, 10, 7
_COST_R, _COST_R2, _COST_R3 = 6, 10, 6
_COST_F, _COST_F2, _COST_F3 = 10, 30, 19
_COST_REGRIP = 20


def _cost(sol: list[int], index: int, cur: int, grip: int) -> int:
    """Porting di TwoByTwoSolver.computeCost: legge la soluzione al contrario,
    cioè valuta lo scramble (soluzione invertita). Mosse: 0..8 = U U2 U' R R2 R' F F2 F'."""
    while index >= 0:
        m = sol[index]
        if m == 0:        # U nella soluzione -> U' nello scramble
            cur += _COST_U3
        elif m == 1:
            cur += _COST_U2
        elif m == 2:      # U
            if grip == 0:
                cur += _COST_U
            elif grip == -1:
                return min(_cost(sol, index - 1, cur + _COST_REGRIP + _COST_U, 0),
                           _cost(sol, index - 1, cur + _COST_U_LOW, grip))
            else:
                cur += _COST_REGRIP + _COST_U
                grip = 0
        elif m == 3:      # R'
            if grip > -1:
                cur += _COST_R3
                grip -= 1
            else:
                cur += _COST_REGRIP + _COST_R3
                grip = -1
        elif m == 4:      # R2
            if grip != 0:
                cur += _COST_R2
                grip = -grip
            else:
                return min(_cost(sol, index - 1, cur + _COST_REGRIP + _COST_R2, -1),
                           _cost(sol, index - 1, cur + _COST_REGRIP + _COST_R2, 1))
        elif m == 5:      # R
            if grip < 1:
                cur += _COST_R
                grip += 1
            else:
                cur += _COST_REGRIP + _COST_R
                grip = 1
        elif m == 6:      # F'
            if grip != 0:
                cur += _COST_F3
            else:
                return min(_cost(sol, index - 1, cur + _COST_REGRIP + _COST_F3, -1),
                           _cost(sol, index - 1, cur + _COST_REGRIP + _COST_F3, 1))
        elif m == 7:      # F2
            if grip == -1:
                cur += _COST_F2
            else:
                cur += _COST_REGRIP + _COST_F2
                grip = -1
        elif m == 8:      # F
            if grip == -1:
                cur += _COST_F
            else:
                cur += _COST_REGRIP + _COST_F
                grip = -1
        index -= 1
    return cur


class TwoByTwoScrambler:
    MIN_DISTANCE = 4

    def __init__(self, cache_dir: str | None):
        self.puzzle = get_puzzle("cube2")
        self.solver = PieceSolver(self.puzzle, ["U", "R", "F"], 4, cache_dir=cache_dir, tag="222")

    def _best_exact(self, idx: int, length: int) -> list[int] | None:
        s = self.solver
        best = [None, 1 << 30]
        sol = [0] * length

        def rec(state: int, depth: int, rem: int, last_gen: int):
            if rem == 0:
                if state == 0:
                    c = _cost(sol, depth - 1, 0, 0)
                    if c < best[1]:
                        best[0] = list(sol)
                        best[1] = c
                return
            if s.dist_bytes[state] > rem:
                return
            for m in range(9):
                g = m // 3
                if g == last_gen:
                    continue
                nxt = s.move(state, m)
                if s.dist_bytes[nxt] > rem - 1:
                    continue
                sol[depth] = m
                rec(nxt, depth + 1, rem - 1, g)

        rec(idx, 0, length, -1)
        return best[0]

    def generate(self, rng) -> str:
        s = self.solver
        while True:
            idx = s.random_state(rng)
            if s.distance(idx) < self.MIN_DISTANCE:
                continue
            sol = self._best_exact(idx, SCRAMBLE_LENGTH)
            if sol is None:
                continue
            return " ".join(s.inverse_name(m) for m in reversed(sol))


class PyraminxScrambler:
    MIN_DISTANCE = 6

    def __init__(self, cache_dir: str | None):
        self.puzzle = get_puzzle("pyraminx")
        tip_stickers = self._tip_stickers()
        self.solver = PieceSolver(
            self.puzzle, ["U", "L", "R", "B"], 3,
            exclude_piece=lambda pz, st: st[0] in tip_stickers,
            cache_dir=cache_dir, tag="pyr")

    def _tip_stickers(self) -> set[int]:
        """Gli adesivi dei tip sono quelli mossi dalla mossa minuscola."""
        tips = set()
        for t in "ulrb":
            p = self.puzzle.perms[t]
            tips.update(i for i in range(self.puzzle.n) if p[i] != i)
        return tips

    def generate(self, rng) -> str:
        s = self.solver
        while True:
            idx = s.random_state(rng)
            tips = [rng.randrange(3) for _ in range(4)]          # u l r b
            unsolved = sum(1 for t in tips if t)
            if s.distance(idx) + unsolved < self.MIN_DISTANCE:
                continue
            sol = s.search_exact(idx, SCRAMBLE_LENGTH, rng, axis_mode=False)
            if sol is None:
                continue
            moves = [s.inverse_name(m) for m in reversed(sol)]
            for name, t in zip("ulrb", tips):
                if t == 1:
                    moves.append(name)
                elif t == 2:
                    moves.append(name + "'")
            return " ".join(moves)


class SkewbScrambler:
    MIN_DISTANCE = 7

    def __init__(self, cache_dir: str | None):
        self.puzzle = get_puzzle("skewb")
        self.solver = PieceSolver(self.puzzle, ["R", "U", "L", "B"], 3,
                                  cache_dir=cache_dir, tag="skb")

    def generate(self, rng) -> str:
        s = self.solver
        while True:
            idx = s.random_state(rng)
            if s.distance(idx) < self.MIN_DISTANCE:
                continue
            # TNoodle usa direttamente la soluzione dello stato casuale come
            # scramble (l'inverso di uno stato uniforme è ancora uniforme)
            sol = s.search_exact(idx, SCRAMBLE_LENGTH, rng, axis_mode=True)
            if sol is None:
                continue
            return " ".join(s.move_names[m] for m in sol)
