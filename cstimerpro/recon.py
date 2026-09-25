"""Ricostruzione di una solve (senza Qt): mosse in STM, TPS, TPS di ogni riga (fase) e
controllo che le mosse risolvano davvero lo scramble."""

from __future__ import annotations

from cstimerpro.i18n import tr

from dataclasses import dataclass, field

from .puzzles.models import RECON_KINDS, apply_moves, apply_scramble, is_solved
from .puzzles.notation import Alg, NotationError, parse, stm


@dataclass
class ReconInfo:
    alg: Alg = field(default_factory=Alg)
    stm: int = 0
    tps: float = 0.0
    # per riga: (commento, mosse STM, TPS se si conosce il tempo della fase, altrimenti 0)
    lines: list[tuple[str, int, float]] = field(default_factory=list)
    solved: bool = False
    error: str = ""                # mossa non riconosciuta o impossibile


def analyze(kind: str, scramble: str, text: str, raw_ms: int, splits: list[int] | None = None) -> ReconInfo:
    """`kind`: modello del puzzle (`events.Event.puzzle`). Con i tempi divisi, se le righe
    non vuote sono tante quante le fasi, ogni riga prende il tempo della sua fase."""
    info = ReconInfo()
    if kind not in RECON_KINDS or not text.strip():
        return info
    try:
        info.alg = parse(text, kind)
    except NotationError as e:
        info.error = str(e)
        return info
    info.stm = stm(info.alg.moves)
    info.tps = info.stm / (raw_ms / 1000) if raw_ms > 0 else 0.0
    rows = [(c, a, b) for c, a, b in info.alg.lines if b > a]
    timed = splits if splits and len(splits) == len(rows) else None
    for k, (comment, a, b) in enumerate(rows):
        n = stm(info.alg.moves[a:b])
        info.lines.append((comment, n, n / (timed[k] / 1000) if timed and timed[k] > 0 else 0.0))
    try:
        info.solved = is_solved(kind, apply_moves(kind, apply_scramble(kind, scramble), info.alg.moves))
    except ValueError as e:
        info.error = tr('Mossa impossibile: {0}', f'{e}')
    return info
