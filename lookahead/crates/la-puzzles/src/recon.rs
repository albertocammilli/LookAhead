//! Ricostruzione di una solve: mosse in STM, TPS, mosse di ogni riga (fase) e controllo che
//! le mosse risolvano davvero lo scramble.

use crate::models::{apply_moves, apply_scramble, is_solved};
use crate::notation::{Alg, NotationError, Puzzle, parse, stm};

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
