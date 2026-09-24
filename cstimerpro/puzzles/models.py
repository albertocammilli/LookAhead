"""Stato e mosse di ogni tipo di puzzle con la stessa interfaccia (senza Qt): modelli ad
adesivi (`geometry`), Square-1 e Clock. Servono ad anteprima, riproduzione e controllo
delle ricostruzioni."""

from __future__ import annotations

import numpy as np

from . import clock, square1
from .geometry import get_puzzle

GEO_KINDS = {"cube2", "cube3", "cube4", "pyraminx", "skewb", "megaminx"}
# puzzle con ricostruzione (notazione e riproduzione)
RECON_KINDS = GEO_KINDS | {"sq1"}


def solved_state(kind: str):
    if kind == "sq1":
        return square1.Square1State()
    if kind == "clock":
        return clock.ClockState()
    return get_puzzle(kind).solved_state()


def apply_moves(kind: str, state, moves: list[str]):
    """Stato dopo le mosse (già lette con `notation.parse`). ValueError se una mossa non si
    può fare (per esempio "/" con lo Square-1 non allineato)."""
    if kind == "sq1":
        return square1.apply(state, moves)
    try:
        return get_puzzle(kind).apply(state, moves)
    except KeyError as e:
        raise ValueError(str(e)) from e


def apply_scramble(kind: str, scramble: str):
    """Stato dopo uno scramble (dal risolto); il risolto se lo scramble non si legge."""
    try:
        if kind == "clock":
            return clock.apply(clock.ClockState(), scramble)
        if kind == "sq1":
            return square1.apply(square1.Square1State(), scramble)
        return get_puzzle(kind).apply(get_puzzle(kind).solved_state(), scramble.split())
    except (KeyError, ValueError):
        return solved_state(kind)


def is_solved(kind: str, state) -> bool:
    """Risolto in qualsiasi orientamento: ogni faccia di un solo colore."""
    if kind == "sq1":
        return square1.is_solved(state)
    if kind == "clock":
        return not any(state.dials)
    puzzle = get_puzzle(kind)
    faces = np.array([s.face for s in puzzle.stickers])
    return all(len(set(state[faces == f].tolist())) == 1 for f in range(len(puzzle.face_names)))
