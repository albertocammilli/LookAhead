//! Scramble random-move: cubi grandi (4x4, 5x5, 6x6, 7x7, 4BLD, 5BLD), Megaminx, FTO e Clock.
//!
//! - 4x4 (40), 5x5 (60), 6x6 (80), 7x7 (100): lunghezze e notazione WCA/TNoodle (`CubePuzzle`);
//!   su uno stesso asse, finché non si cambia asse, ogni strato si gira una volta sola (niente
//!   "R L R" o "R R'").
//! - 4BLD / 5BLD: scramble del cubo più una delle 24 orientazioni casuali (regolamento 4b3a,
//!   come TNoodle: `x/y/z` sul 4x4, `3Rw/3Fw/3Uw` sul 5x5 senza ripetere l'asse dell'ultima mossa).
//! - FTO: 30 mosse in notazione di Gottlieb (`U D F B R L BR BL`, giri da 120°), senza ripetere
//!   la stessa faccia sullo stesso asse finché non si cambia asse.
//! - Megaminx (regolamento 12d, come TNoodle): 7 righe di 10 mosse R e D alternate ("++" o
//!   "--"), seguite da U dopo un D++ e da U' dopo un D--.
//! - Clock (come TNoodle): le 14 mosse fisse (UR DR DL UL U R D L ALL, y2, U R D L ALL) con
//!   una quantità casuale da -5 a +6 ciascuna. Le mosse sono indipendenti: lo stato che ne
//!   risulta è casuale e uniforme (è già un random-state).

use la_puzzles::rng::{Rng, choice};

/// Mossa e asse.
const MOVES_444: [(&str, u8); 9] = [("U", 0), ("Uw", 0), ("D", 0), ("R", 1), ("Rw", 1), ("L", 1), ("F", 2), ("Fw", 2), ("B", 2)];
const MOVES_555: [(&str, u8); 12] = [
    ("U", 0), ("Uw", 0), ("D", 0), ("Dw", 0),
    ("R", 1), ("Rw", 1), ("L", 1), ("Lw", 1),
    ("F", 2), ("Fw", 2), ("B", 2), ("Bw", 2),
];
const MOVES_666: [(&str, u8); 15] = [
    ("U", 0), ("Uw", 0), ("3Uw", 0), ("D", 0), ("Dw", 0),
    ("R", 1), ("Rw", 1), ("3Rw", 1), ("L", 1), ("Lw", 1),
    ("F", 2), ("Fw", 2), ("3Fw", 2), ("B", 2), ("Bw", 2),
];
const MOVES_777: [(&str, u8); 18] = [
    ("U", 0), ("Uw", 0), ("3Uw", 0), ("D", 0), ("Dw", 0), ("3Dw", 0),
    ("R", 1), ("Rw", 1), ("3Rw", 1), ("L", 1), ("Lw", 1), ("3Lw", 1),
    ("F", 2), ("Fw", 2), ("3Fw", 2), ("B", 2), ("Bw", 2), ("3Bw", 2),
];
/// Facce dell'FTO e asse delle coppie opposte (U-D, F-B, R-BL, L-BR).
const MOVES_FTO: [(&str, u8); 8] = [("U", 0), ("D", 0), ("F", 1), ("B", 1), ("R", 2), ("BL", 2), ("L", 3), ("BR", 3)];

pub const LENGTH_444: usize = 40;
pub const LENGTH_555: usize = 60;
pub const LENGTH_666: usize = 80;
pub const LENGTH_777: usize = 100;
pub const LENGTH_FTO: usize = 30;

// orientazioni casuali uniformi (24): come TNoodle per 4BLD (rotazioni intere) e 5BLD (3 strati)
const ORI_4BLD_FIRST: [&str; 6] = ["", "x", "x2", "x'", "z", "z'"];
const ORI_4BLD_SECOND: [&str; 4] = ["", "y", "y2", "y'"];
const ORI_5BLD_FIRST: [&str; 6] = ["", "3Rw", "3Rw2", "3Rw'", "3Fw", "3Fw'"];
const ORI_5BLD_SECOND: [&str; 4] = ["", "3Uw", "3Uw2", "3Uw'"];

pub const CLOCK_FRONT: [&str; 9] = ["UR", "DR", "DL", "UL", "U", "R", "D", "L", "ALL"];
pub const CLOCK_BACK: [&str; 5] = ["U", "R", "D", "L", "ALL"];

fn scramble_axis<R: Rng + ?Sized>(rng: &mut R, moves: &[(&str, u8)], suffixes: &[&str], length: usize, forbidden_last_axis: Option<u8>) -> String {
    let mut out: Vec<String> = Vec::with_capacity(length);
    let mut axis = None;
    let mut used: Vec<&str> = Vec::new();
    while out.len() < length {
        let &(name, move_axis) = choice(rng, moves);
        if out.len() + 1 == length && forbidden_last_axis == Some(move_axis) {
            continue;
        }
        if Some(move_axis) == axis && used.contains(&name) {
            continue;
        }
        if Some(move_axis) != axis {
            axis = Some(move_axis);
            used.clear();
        }
        used.push(name);
        out.push(format!("{name}{}", choice(rng, suffixes)));
    }
    out.join(" ")
}

pub fn scramble_444<R: Rng + ?Sized>(rng: &mut R, length: usize) -> String {
    scramble_axis(rng, &MOVES_444, &["", "2", "'"], length, None)
}

pub fn scramble_555<R: Rng + ?Sized>(rng: &mut R, length: usize) -> String {
    scramble_axis(rng, &MOVES_555, &["", "2", "'"], length, None)
}

pub fn scramble_666<R: Rng + ?Sized>(rng: &mut R, length: usize) -> String {
    scramble_axis(rng, &MOVES_666, &["", "2", "'"], length, None)
}

pub fn scramble_777<R: Rng + ?Sized>(rng: &mut R, length: usize) -> String {
    scramble_axis(rng, &MOVES_777, &["", "2", "'"], length, None)
}

pub fn scramble_444_bld<R: Rng + ?Sized>(rng: &mut R) -> String {
    let scr = scramble_444(rng, LENGTH_444);
    let first = *choice(rng, &ORI_4BLD_FIRST);
    let second = *choice(rng, &ORI_4BLD_SECOND);
    let orient = [first, second].into_iter().filter(|m| !m.is_empty());
    std::iter::once(scr.as_str()).chain(orient).collect::<Vec<_>>().join(" ")
}

pub fn scramble_555_bld<R: Rng + ?Sized>(rng: &mut R) -> String {
    let first = *choice(rng, &ORI_5BLD_FIRST);
    let second = *choice(rng, &ORI_5BLD_SECOND);
    let orient: Vec<&str> = [first, second].into_iter().filter(|m| !m.is_empty()).collect();
    let forbidden = orient.first().map(|m| match m.as_bytes()[1] {
        b'U' => 0,
        b'R' => 1,
        _ => 2,
    });
    let scr = scramble_axis(rng, &MOVES_555, &["", "2", "'"], LENGTH_555, forbidden);
    std::iter::once(scr.as_str()).chain(orient).collect::<Vec<_>>().join(" ")
}

pub fn scramble_fto<R: Rng + ?Sized>(rng: &mut R) -> String {
    scramble_axis(rng, &MOVES_FTO, &["", "'"], LENGTH_FTO, None)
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
