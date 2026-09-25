"""Notazione delle mosse: lettura di algoritmi e ricostruzioni (senza Qt).

Gli algoritmi diventano liste di mosse con i nomi dei modelli (`geometry.GeoPuzzle.perms`,
`square1`): "R2'", "Rw", "3Rw", "M", "x", "R++", "BL2'", "(3,-1)", "/". Si accettano le
varianti comuni: minuscole per le mosse larghe (r = Rw), "R3" = R', "R'2" = R2',
gruppi tra parentesi ripetuti ("(R U R' U')3") o invertiti ("(R U)'"), commenti con "//".
Ogni riga della ricostruzione è una fase: il commento ne è il nome.
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import re
from dataclasses import dataclass, field

from .square1 import norm_turn

# modelli con la notazione dei cubi
CUBES = {"cube2": 2, "cube3": 3, "cube4": 4}
ROTATIONS = {"x", "y", "z"}

_SUFFIX = re.compile(r"(\d*)(')?(\d*)")
_CUBE_MOVE = re.compile(r"(\d)?([URFDLB])w|([URFDLB])|([urfdlb])|([MES])|([xyz])")
_PYRA_MOVE = re.compile(r"([ULRBulrb])")
_SKEWB_MOVE = re.compile(r"([RULB])|([xyz])")
_MINX_MOVE = re.compile(r"([RD])(\+\+|--)|(DBR|DBL|DR|DL|BR|BL|[UFRLDB])")
_SQ1_MOVE = re.compile(r"\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)|/")


class NotationError(ValueError):
    """Mossa non valida: `token` è il pezzo di testo non riconosciuto."""

    def __init__(self, token: str):
        super().__init__(tr('Mossa non riconosciuta: “{0}”', f'{token}'))
        self.token = token


@dataclass
class Alg:
    moves: list[str] = field(default_factory=list)
    # una voce per riga non vuota: (commento, prima mossa, mossa dopo l'ultima)
    lines: list[tuple[str, int, int]] = field(default_factory=list)


def _steps_name(base: str, steps: int, order: int) -> str | None:
    """Nome della mossa per `steps` passi con il segno (None se non fa nulla)."""
    steps %= order
    if steps == 0:
        return None
    if order == 4:
        return base + {1: "", 2: "2", 3: "'"}[steps]
    if order == 3:
        return base + ("" if steps == 1 else "'")
    return base + {1: "", 2: "2", 3: "2'", 4: "'"}[steps]


def _amount(text: str, pos: int) -> tuple[int, int]:
    """Numero di passi con il segno scritto dopo una mossa ("2", "'", "2'", "'2", "3"), e la
    posizione dopo il suffisso."""
    m = _SUFFIX.match(text, pos)
    n = int(m.group(1) or m.group(3) or 1)
    return (-n if m.group(2) else n), m.end()


def _cube_move(m: re.Match, n: int) -> str:
    layers, wide, face, lower, slice_, rot = m.groups()
    if wide:
        if layers and int(layers) > 2:
            if int(layers) != 3 or n < 4:
                raise NotationError(m.group(0))
            return "3" + wide + "w"
        return wide + "w"
    if lower:
        return lower.upper() + "w"
    if slice_:
        if n != 3:
            raise NotationError(m.group(0))
        return slice_
    return face or rot


def _read_move(text: str, pos: int, kind: str) -> tuple[list[str], int] | None:
    """Mossa che comincia in `pos` (già normalizzata; lista vuota se non fa nulla)."""
    if kind in CUBES:
        m = _CUBE_MOVE.match(text, pos)
        if not m:
            return None
        steps, end = _amount(text, m.end())
        name = _steps_name(_cube_move(m, CUBES[kind]), steps, 4)
        return ([name] if name else []), end
    if kind == "pyraminx":
        m = _PYRA_MOVE.match(text, pos)
        if not m:
            return None
        steps, end = _amount(text, m.end())
        name = _steps_name(m.group(1), steps, 3)
        return ([name] if name else []), end
    if kind == "skewb":
        m = _SKEWB_MOVE.match(text, pos)
        if not m:
            return None
        steps, end = _amount(text, m.end())
        name = _steps_name(m.group(1), steps, 3) if m.group(1) else _steps_name(m.group(2), steps, 4)
        return ([name] if name else []), end
    if kind == "megaminx":
        m = _MINX_MOVE.match(text, pos)
        if not m:
            return None
        if m.group(2):
            return [m.group(1) + m.group(2)], m.end()
        steps, end = _amount(text, m.end())
        name = _steps_name(m.group(3), steps, 5)
        return ([name] if name else []), end
    if kind == "sq1":
        m = _SQ1_MOVE.match(text, pos)
        if not m:
            return None
        if m.group(0) == "/":
            return ["/"], m.end()
        top, bottom = (int(x) for x in m.groups())
        top, bottom = norm_turn(top), norm_turn(bottom)
        return ([f"({top},{bottom})"] if top or bottom else []), m.end()
    raise NotationError(kind)


def invert(moves: list[str]) -> list[str]:
    """Algoritmo inverso (mosse in ordine opposto, ognuna al contrario)."""
    return [invert_move(m) for m in reversed(moves)]


def invert_move(move: str) -> str:
    if move == "/":
        return move
    if move.startswith("("):
        top, bottom = (int(x) for x in move[1:-1].split(","))
        return f"({norm_turn(-top)},{norm_turn(-bottom)})"
    if move.endswith("++"):
        return move[:-2] + "--"
    if move.endswith("--"):
        return move[:-2] + "++"
    if move.endswith("'"):
        return move[:-1]
    return move + "'"


def parse(text: str, kind: str) -> Alg:
    """Legge un algoritmo o una ricostruzione per il modello `kind`. NotationError se un
    pezzo di testo non è una mossa."""
    alg = Alg()
    for raw_line in text.splitlines():
        body, _, comment = raw_line.partition("//")
        start = len(alg.moves)
        alg.moves.extend(_parse_line(body, kind))
        if body.strip() or comment.strip():
            alg.lines.append((comment.strip(), start, len(alg.moves)))
    return alg


def _parse_line(text: str, kind: str) -> list[str]:
    stack: list[list[str]] = [[]]
    pos = 0
    n = len(text)
    while pos < n:
        ch = text[pos]
        if ch.isspace() or ch in ",;":
            pos += 1
            continue
        read = _read_move(text, pos, kind)
        if read is not None:
            moves, pos = read
            stack[-1].extend(moves)
            continue
        if ch in "([":
            stack.append([])
            pos += 1
            continue
        if ch in ")]" and len(stack) > 1:
            group = stack.pop()
            steps, pos = _amount(text, pos + 1)
            if steps < 0:
                group = invert(group)
            stack[-1].extend(group * abs(steps))
            continue
        end = pos
        while end < n and not text[end].isspace():
            end += 1
        raise NotationError(text[pos:end])
    if len(stack) > 1:
        raise NotationError("(")
    return stack[0]


def is_rotation(move: str) -> bool:
    return move[0] in ROTATIONS


def stm(moves: list[str]) -> int:
    """Mosse in STM: facce, strati larghi e slice contano 1, le rotazioni 0; nello Square-1
    ogni "/" e ogni (x,y) contano 1."""
    return sum(1 for m in moves if not is_rotation(m))
