//! Stato e mosse di ogni tipo di puzzle con la stessa interfaccia: modelli ad adesivi
//! ([`geometry`](crate::geometry)), Square-1 e Clock. Servono ad anteprima, riproduzione e
//! controllo delle ricostruzioni.

use crate::clock::{self, ClockState};
use crate::geometry::get_puzzle;
use crate::notation::Puzzle;
use crate::square1::{self, Square1State};

/// Lo stato di un puzzle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Modelli ad adesivi: per ogni adesivo il colore (la faccia di partenza) che lo occupa.
    Stickers(Vec<u8>),
    Sq1(Square1State),
    Clock(ClockState),
}

/// Lo stato risolto.
pub fn solved_state(kind: Puzzle) -> State {
    match (kind, get_puzzle(kind)) {
        (_, Some(puzzle)) => State::Stickers(puzzle.solved_state()),
        (Puzzle::Clock, None) => State::Clock(ClockState::default()),
        (_, None) => State::Sq1(Square1State::default()),
    }
}

/// Lo stato dopo le mosse (già lette con [`notation::parse`](crate::notation::parse)). In
/// errore la mossa che non si può fare: per esempio `/` con lo Square-1 non allineato.
pub fn apply_moves(kind: Puzzle, state: &State, moves: &[String]) -> Result<State, String> {
    match (state, get_puzzle(kind)) {
        (State::Stickers(stickers), Some(puzzle)) => puzzle.apply(stickers, moves).map(State::Stickers),
        (State::Sq1(sq1), _) => square1::apply(sq1, moves).map(State::Sq1).map_err(|e| e.0),
        (State::Clock(clock), _) => {
            moves.iter().try_fold(*clock, |s, mv| clock::apply_move(&s, mv)).map(State::Clock).map_err(|e| e.0)
        }
        (State::Stickers(_), None) => Err(kind.as_str().to_owned()),
    }
}

/// Lo stato dopo uno scramble, dal risolto; il risolto se lo scramble non si legge.
pub fn apply_scramble(kind: Puzzle, scramble: &str) -> State {
    let scrambled = match (kind, get_puzzle(kind)) {
        (_, Some(puzzle)) => {
            let moves: Vec<&str> = scramble.split_whitespace().collect();
            puzzle.apply(&puzzle.solved_state(), &moves).ok().map(State::Stickers)
        }
        (Puzzle::Clock, None) => clock::apply(&ClockState::default(), scramble).ok().map(State::Clock),
        (_, None) => square1::apply_text(&Square1State::default(), scramble).ok().map(State::Sq1),
    };
    scrambled.unwrap_or_else(|| solved_state(kind))
}

/// Risolto in qualsiasi orientamento: ogni faccia di un solo colore.
pub fn is_solved(kind: Puzzle, state: &State) -> bool {
    match state {
        State::Sq1(sq1) => square1::is_solved(sq1),
        State::Clock(clock) => clock.dials.iter().all(|&d| d == 0),
        State::Stickers(stickers) => {
            let Some(puzzle) = get_puzzle(kind) else { return false };
            let mut color_of_face: Vec<Option<u8>> = vec![None; puzzle.face_names.len()];
            puzzle.stickers.iter().zip(stickers).all(|(sticker, &color)| *color_of_face[sticker.face].get_or_insert(color) == color)
        }
    }
}
