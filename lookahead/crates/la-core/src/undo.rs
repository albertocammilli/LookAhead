//! Annulla e ripeti dell'eliminazione delle solve.

use crate::model::{SessionId, Solve};

/// Quante eliminazioni si ricordano.
pub const UNDO_LIMIT: usize = 50;

/// Una solve eliminata: da quale sessione, in che posizione, e la solve stessa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedSolve {
    pub session_id: SessionId,
    pub index: usize,
    pub solve: Solve,
}

/// Le ultime eliminazioni (fino a [`UNDO_LIMIT`]): `undo` dà quella da rimettere, `redo`
/// quella da rifare.
#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    done: Vec<DeletedSolve>,
    undone: Vec<DeletedSolve>,
}

impl UndoStack {
    pub fn new() -> UndoStack {
        UndoStack::default()
    }

    /// Registra un'eliminazione; da qui non c'è più niente da rifare.
    pub fn push(&mut self, action: DeletedSolve) {
        self.done.push(action);
        let extra = self.done.len().saturating_sub(UNDO_LIMIT);
        self.done.drain(..extra);
        self.undone.clear();
    }

    /// L'eliminazione da annullare. `exists` dice se la sua sessione c'è ancora: se non c'è,
    /// l'azione si restituisce lo stesso (per avvisare) ma non finisce tra quelle da rifare.
    pub fn undo(&mut self, exists: impl FnOnce(SessionId) -> bool) -> Option<DeletedSolve> {
        let action = self.done.pop()?;
        if exists(action.session_id) {
            self.undone.push(action.clone());
        }
        Some(action)
    }

    /// L'eliminazione da rifare.
    pub fn redo(&mut self) -> Option<DeletedSolve> {
        let action = self.undone.pop()?;
        self.done.push(action.clone());
        Some(action)
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::value::Penalty;

    fn deleted(session_id: SessionId, index: usize) -> DeletedSolve {
        DeletedSolve { session_id, index, solve: Solve::new(12000 + index as i64, Penalty::Ok, "", 0) }
    }

    #[test]
    fn annulla_e_ripeti_in_ordine() {
        let session = Uuid::now_v7();
        let mut stack = UndoStack::new();
        assert_eq!(stack.undo(|_| true), None);
        assert_eq!(stack.redo(), None);
        stack.push(deleted(session, 1));
        stack.push(deleted(session, 2));
        assert_eq!(stack.undo(|_| true).unwrap().index, 2);
        assert_eq!(stack.undo(|_| true).unwrap().index, 1);
        assert!(!stack.can_undo());
        assert_eq!(stack.redo().unwrap().index, 1);
        assert_eq!(stack.redo().unwrap().index, 2);
        assert_eq!(stack.redo(), None);
        assert_eq!(stack.undo(|_| true).unwrap().index, 2);
    }

    #[test]
    fn un_eliminazione_nuova_azzera_quelle_da_rifare() {
        let session = Uuid::now_v7();
        let mut stack = UndoStack::new();
        stack.push(deleted(session, 1));
        stack.undo(|_| true);
        assert!(stack.can_redo());
        stack.push(deleted(session, 2));
        assert!(!stack.can_redo());
    }

    #[test]
    fn la_solve_di_una_sessione_sparita_non_si_rifa() {
        let mut stack = UndoStack::new();
        stack.push(deleted(Uuid::now_v7(), 1));
        assert_eq!(stack.undo(|_| false).unwrap().index, 1);
        assert!(!stack.can_redo() && !stack.can_undo());
    }

    #[test]
    fn restano_solo_le_ultime_cinquanta() {
        let session = Uuid::now_v7();
        let mut stack = UndoStack::new();
        for i in 0..UNDO_LIMIT + 7 {
            stack.push(deleted(session, i));
        }
        let mut count = 0;
        let mut last = None;
        while let Some(action) = stack.undo(|_| true) {
            count += 1;
            last = Some(action.index);
        }
        assert_eq!(count, UNDO_LIMIT);
        assert_eq!(last, Some(7));
    }
}
