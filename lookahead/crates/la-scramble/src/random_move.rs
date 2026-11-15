//! Scramble random-move: 4x4 (40 mosse) e Megaminx (formato WCA/TNoodle), e Clock.
//!
//! - 4x4: niente random-state (servirebbe un risolutore a tre fasi). 40 mosse in notazione
//!   WCA (R U F L D B e Rw Uw Fw), come l'opzione random-move di csTimer: su uno stesso asse,
//!   finché non si cambia asse, ogni strato si gira una volta sola (niente "R L R" o "R R'").
//! - Megaminx (regolamento 12d, come TNoodle): 7 righe di 10 mosse R e D alternate ("++" o
//!   "--"), seguite da U dopo un D++ e da U' dopo un D--.
//! - Clock (come TNoodle): le 14 mosse fisse (UR DR DL UL U R D L ALL, y2, U R D L ALL) con
//!   una quantità casuale da -5 a +6 ciascuna. Le mosse sono indipendenti: lo stato che ne
//!   risulta è casuale e uniforme (è già un random-state).

use la_puzzles::rng::{Rng, choice};

/// Mossa e asse.
const MOVES_444: [(&str, u8); 9] = [("U", 0), ("Uw", 0), ("D", 0), ("R", 1), ("Rw", 1), ("L", 1), ("F", 2), ("Fw", 2), ("B", 2)];
pub const LENGTH_444: usize = 40;

pub const CLOCK_FRONT: [&str; 9] = ["UR", "DR", "DL", "UL", "U", "R", "D", "L", "ALL"];
pub const CLOCK_BACK: [&str; 5] = ["U", "R", "D", "L", "ALL"];

pub fn scramble_444<R: Rng + ?Sized>(rng: &mut R, length: usize) -> String {
    let mut out: Vec<String> = Vec::with_capacity(length);
    let mut axis = None;
    let mut used: Vec<&str> = Vec::new();
    while out.len() < length {
        let &(name, move_axis) = choice(rng, &MOVES_444);
        if Some(move_axis) == axis && used.contains(&name) {
            continue;
        }
        if Some(move_axis) != axis {
            axis = Some(move_axis);
            used.clear();
        }
        used.push(name);
        out.push(format!("{name}{}", choice(rng, &["", "2", "'"])));
    }
    out.join(" ")
}

pub fn scramble_minx<R: Rng + ?Sized>(rng: &mut R) -> String {
    let mut lines = Vec::with_capacity(7);
    for _ in 0..7 {
        let mut moves = Vec::with_capacity(11);
        let mut plus = true;
        for j in 0..10 {
            plus = rng.below(2) == 0;
            moves.push(format!("{}{}", if j % 2 == 0 { "R" } else { "D" }, if plus { "++" } else { "--" }));
        }
        moves.push(if plus { "U" } else { "U'" }.to_owned());
        lines.push(moves.join(" "));
    }
    lines.join("\n")
}

fn clock_turn(name: &str, amount: i32) -> String {
    format!("{name}{}{}", amount.abs(), if amount >= 0 { '+' } else { '-' })
}

pub fn scramble_clock<R: Rng + ?Sized>(rng: &mut R) -> String {
    let mut moves: Vec<String> = CLOCK_FRONT.iter().map(|n| clock_turn(n, rng.below(12) as i32 - 5)).collect();
    moves.push("y2".to_owned());
    moves.extend(CLOCK_BACK.iter().map(|n| clock_turn(n, rng.below(12) as i32 - 5)));
    moves.join(" ")
}
