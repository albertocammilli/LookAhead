"""Annulla e ripeti dell'eliminazione delle solve (Ctrl+Z / Ctrl+Y), senza Qt."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable

from .model import Solve

UNDO_LIMIT = 50


@dataclass
class DeletedSolve:
    session_id: str
    index: int
    solve: Solve


class UndoStack:
    """Le ultime eliminazioni (fino a UNDO_LIMIT per avvio): `undo` restituisce quella da
    rimettere, `redo` quella da rifare."""

    def __init__(self):
        self._done: list[DeletedSolve] = []
        self._undone: list[DeletedSolve] = []

    def push(self, action: DeletedSolve):
        self._done.append(action)
        del self._done[:-UNDO_LIMIT]
        self._undone.clear()

    def undo(self, exists: Callable[[str], bool] | None = None) -> DeletedSolve | None:
        """L'eliminazione da annullare. `exists(id)` dice se la sua sessione c'è ancora:
        se non c'è, l'azione si restituisce (per avvisare) ma non finisce tra quelle da rifare."""
        if not self._done:
            return None
        action = self._done.pop()
        if exists is None or exists(action.session_id):
            self._undone.append(action)
        return action

    def redo(self) -> DeletedSolve | None:
        if not self._undone:
            return None
        action = self._undone.pop()
        self._done.append(action)
        return action
