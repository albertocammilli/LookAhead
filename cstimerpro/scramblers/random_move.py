"""Scramble random-move: 4x4 (40 mosse) e Megaminx (formato WCA/TNoodle), e Clock.

- 4x4: niente random-state (servirebbe un risolutore a tre fasi troppo pesante in
  Python). 40 mosse in notazione WCA (R U F L D B e Rw Uw Fw), come l'opzione random-move
  di csTimer: su uno stesso asse, finché non si cambia asse, ogni strato si gira una volta
  sola (niente "R L R" o "R R'").
- Megaminx (reg. 12d, come TNoodle): 7 righe di 10 mosse R e D alternate ("++" o "--"),
  seguite da U dopo un D++ e da U' dopo un D--.
- Clock (come TNoodle): le 14 mosse fisse (UR DR DL UL U R D L ALL, y2, U R D L ALL)
  con una quantità casuale da -5 a +6 ciascuna. Le mosse sono indipendenti: lo stato
  che ne risulta è casuale e uniforme (è già un random-state).
"""

from __future__ import annotations

# mossa -> asse
_444_AXIS = {"U": 0, "Uw": 0, "D": 0, "R": 1, "Rw": 1, "L": 1, "F": 2, "Fw": 2, "B": 2}
LENGTH_444 = 40

CLOCK_FRONT = ("UR", "DR", "DL", "UL", "U", "R", "D", "L", "ALL")
CLOCK_BACK = ("U", "R", "D", "L", "ALL")


def scramble_444(rng, length: int = LENGTH_444) -> str:
    names = list(_444_AXIS)
    out: list[str] = []
    axis, used = None, set()
    while len(out) < length:
        move = rng.choice(names)
        if _444_AXIS[move] == axis and move in used:
            continue
        if _444_AXIS[move] != axis:
            axis, used = _444_AXIS[move], set()
        used.add(move)
        out.append(move + rng.choice(("", "2", "'")))
    return " ".join(out)


def scramble_minx(rng) -> str:
    lines = []
    for _ in range(7):
        moves = []
        plus = True
        for j in range(10):
            plus = rng.randrange(2) == 0
            moves.append(("R" if j % 2 == 0 else "D") + ("++" if plus else "--"))
        moves.append("U" if plus else "U'")
        lines.append(" ".join(moves))
    return "\n".join(lines)


def _clock_turn(name: str, amount: int) -> str:
    return f"{name}{abs(amount)}{'+' if amount >= 0 else '-'}"


def scramble_clock(rng) -> str:
    moves = [_clock_turn(n, rng.randrange(12) - 5) for n in CLOCK_FRONT]
    moves.append("y2")
    moves += [_clock_turn(n, rng.randrange(12) - 5) for n in CLOCK_BACK]
    return " ".join(moves)
