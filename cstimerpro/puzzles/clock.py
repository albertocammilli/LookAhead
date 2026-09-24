"""Clock: posizione dei 18 quadranti come ClockState di TNoodle (senza Qt).

Quadranti 0-8 della faccia davanti (righe dall'alto, colonne da sinistra), 9-17 di quella
dietro. Ogni mossa ("UR3+", "ALL2-") gira con i pin alzati indicati: i quadranti toccati
si muovono di +1 (e quelli d'angolo dietro di -1, visti dall'altra parte) per ogni ora;
"y2" gira il puzzle (le due facce si scambiano). Dopo lo scramble WCA davanti c'è la
faccia che era dietro.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

TURNS = ("UR", "DR", "DL", "UL", "U", "R", "D", "L", "ALL")
_MOVES = {
    "UR": (0, 1, 1, 0, 1, 1, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0, 0, 0),
    "DR": (0, 0, 0, 0, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, -1, 0, 0),
    "DL": (0, 0, 0, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1),
    "UL": (1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0),
    "U": (1, 1, 1, 1, 1, 1, 0, 0, 0, -1, 0, -1, 0, 0, 0, 0, 0, 0),
    "R": (0, 1, 1, 0, 1, 1, 0, 1, 1, -1, 0, 0, 0, 0, 0, -1, 0, 0),
    "D": (0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, -1, 0, -1),
    "L": (1, 1, 0, 1, 1, 0, 1, 1, 0, 0, 0, -1, 0, 0, 0, 0, 0, -1),
    "ALL": (1, 1, 1, 1, 1, 1, 1, 1, 1, -1, 0, -1, 0, 0, 0, -1, 0, -1),
}
_MOVE_RE = re.compile(r"^(UR|DR|DL|UL|U|R|D|L|ALL)(\d+)([+-])$")


@dataclass(frozen=True)
class ClockState:
    dials: tuple[int, ...] = (0,) * 18
    front_is_front: bool = True        # False dopo un numero dispari di y2


def apply_move(state: ClockState, move: str) -> ClockState:
    if move == "y2":
        d = state.dials
        return ClockState(d[9:] + d[:9], not state.front_is_front)
    m = _MOVE_RE.match(move)
    if not m:
        raise ValueError(move)
    amount = int(m.group(2)) * (1 if m.group(3) == "+" else -1)
    vec = _MOVES[m.group(1)]
    return ClockState(tuple((d + amount * v) % 12 for d, v in zip(state.dials, vec)), state.front_is_front)


def apply(state: ClockState, scramble: str) -> ClockState:
    """Applica uno scramble; le posizioni finali dei pin (es. "UR DL"), se ci sono, non
    cambiano i quadranti."""
    for tok in scramble.split():
        if tok in TURNS:
            continue
        state = apply_move(state, tok)
    return state
