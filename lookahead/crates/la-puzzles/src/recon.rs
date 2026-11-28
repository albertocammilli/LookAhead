//! Ricostruzione di una solve: mosse in STM, TPS, mosse di ogni riga (fase) e controllo che
//! le mosse risolvano davvero lo scramble.

use crate::models::{State, apply_moves, apply_scramble, is_solved};
use crate::notation::{Alg, NotationError, Puzzle, obtm, parse, stm};

/// Limite WCA di mosse per una soluzione FMC valida (regolamento E2e).
pub const FMC_MAX_MOVES: usize = 80;

/// Perché una ricostruzione non va.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconError {
    /// Un pezzo di testo non è una mossa.
    Unknown(NotationError),
    /// Una mossa che in quel momento non si può fare.
    Impossible(String),
}

impl ReconError {
    /// Il messaggio in italiano (`italian`) o in inglese.
    pub fn message(&self, italian: bool) -> String {
        match self {
            ReconError::Unknown(e) => e.message(italian),
            ReconError::Impossible(mv) if italian => format!("Mossa impossibile: {mv}"),
            ReconError::Impossible(mv) => format!("Impossible move: {mv}"),
        }
    }
}

/// Quello che si ricava da una ricostruzione.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReconInfo {
    pub alg: Alg,
    /// Mosse in STM.
    pub stm: usize,
    /// Mosse al secondo.
    pub tps: f64,
    /// Per ogni riga con delle mosse: il commento e le sue mosse in STM.
    pub lines: Vec<(String, usize)>,
    /// Le mosse risolvono lo scramble.
    pub solved: bool,
    pub error: Option<ReconError>,
}

/// Analizza la ricostruzione `text` della solve dello `scramble`. `raw_ms`: tempo del timer,
/// per il TPS. Senza testo, o per un puzzle senza ricostruzione, non c'è niente da dire.
pub fn analyze(kind: Puzzle, scramble: &str, text: &str, raw_ms: i64) -> ReconInfo {
    let mut info = ReconInfo::default();
    if !kind.has_recon() || text.trim().is_empty() {
        return info;
    }
    match parse(text, kind) {
        Ok(alg) => info.alg = alg,
        Err(e) => {
            info.error = Some(ReconError::Unknown(e));
            return info;
        }
    }
    info.stm = stm(&info.alg.moves);
    info.tps = if raw_ms > 0 { info.stm as f64 / (raw_ms as f64 / 1000.0) } else { 0.0 };
    info.lines = info.alg.lines.iter().filter(|(_, a, b)| b > a).map(|(comment, a, b)| (comment.clone(), stm(&info.alg.moves[*a..*b]))).collect();
    match apply_moves(kind, &apply_scramble(kind, scramble), &info.alg.moves) {
        Ok(state) => info.solved = is_solved(kind, &state),
        Err(mv) => info.error = Some(ReconError::Impossible(mv)),
    }
    info
}

/// Esito del controllo di una soluzione FMC (3x3, metrica OBTM, limite WCA di 80 mosse).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FmcCheck {
    pub moves: usize,
    pub solved: bool,
    pub over_limit: bool,
    pub empty: bool,
    pub error: Option<ReconError>,
    /// Stato del cubo dopo lo scramble e le mosse scritte finora (per l'anteprima in diretta).
    pub state: Option<State>,
}

/// Verifica una soluzione FMC scritta contro `scramble`: conta le mosse in OBTM, controlla se
/// risolve il cubo e restituisce lo stato risultante per l'anteprima in diretta.
pub fn fmc_check(scramble: &str, text: &str) -> FmcCheck {
    let base = apply_scramble(Puzzle::Cube3, scramble);
    if text.trim().is_empty() {
        return FmcCheck { empty: true, state: Some(base), ..FmcCheck::default() };
    }
    let alg = match parse(text, Puzzle::Cube3) {
        Ok(alg) => alg,
        Err(e) => return FmcCheck { error: Some(ReconError::Unknown(e)), state: Some(base), ..FmcCheck::default() },
    };
    let moves = obtm(&alg.moves);
    let over_limit = moves > FMC_MAX_MOVES;
    match apply_moves(Puzzle::Cube3, &base, &alg.moves) {
        Ok(state) => {
            let solved = is_solved(Puzzle::Cube3, &state);
            FmcCheck { moves, solved, over_limit, empty: alg.moves.is_empty(), error: None, state: Some(state) }
        }
        Err(mv) => FmcCheck { moves, over_limit, error: Some(ReconError::Impossible(mv)), state: Some(base), ..FmcCheck::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controllo_fmc() {
        let scr = "R' U' F R U2 F' D2 R' U' F";
        let empty = fmc_check(scr, "   ");
        assert!(empty.empty && !empty.solved && empty.moves == 0 && empty.error.is_none());

        let ok = fmc_check(scr, "F' U R // annulla il suffisso\nD2 F U2 R' F' U R x2");
        assert!(ok.solved && !ok.over_limit && !ok.empty && ok.error.is_none());
        assert_eq!(ok.moves, 10);

        let partial = fmc_check(scr, "F' U R");
        assert!(!partial.solved && partial.moves == 3 && partial.error.is_none() && partial.state.is_some());

        let bad = fmc_check(scr, "F' Q2 R");
        assert!(!bad.solved && bad.error.is_some());

        // fetta centrale = 2 mosse OBTM
        let with_slice = fmc_check("M2", "M2");
        assert!(with_slice.solved && with_slice.moves == 2);

        // oltre 80 mosse OBTM
        let long = "R R' ".repeat(41);
        let over = fmc_check("", &long);
        assert!(over.solved && over.moves == 82 && over.over_limit);
    }
}
