//! Scrambler random-state di 2x2, Pyraminx e Skewb, fedeli a TNoodle.
//!
//! - 2x2: stato casuale, distanza minima 4 (regolamento 4b3b), scramble di esattamente 11
//!   mosse in U, R, F; tra tutte le soluzioni da 11 mosse si sceglie quella con il costo
//!   ergonomico minore (la stessa funzione di costo di TNoodle).
//! - Pyraminx: stato casuale di pezzi e punte, distanza minima 6 contando le punte (4b3f),
//!   esattamente 11 mosse U/L/R/B con ordine di ricerca casuale, poi le punte nell'ordine
//!   u l r b.
//! - Skewb: stato casuale, distanza minima 7 (4b3c), esattamente 11 mosse R/U/L/B con ordine
//!   di ricerca casuale.

use std::sync::OnceLock;

use la_puzzles::Puzzle;
use la_puzzles::geometry::get_puzzle;
use la_puzzles::rng::Rng;

use crate::piece_solver::PieceSolver;

pub const SCRAMBLE_LENGTH: usize = 11;
pub const MIN_DISTANCE_222: u8 = 4;
pub const MIN_DISTANCE_PYRAMINX: usize = 6;
pub const MIN_DISTANCE_SKEWB: u8 = 7;

// costi ergonomici di TwoByTwoSolver (TNoodle)
const COST_U: i32 = 8;
const COST_U_LOW: i32 = 20;
const COST_U2: i32 = 10;
const COST_U3: i32 = 7;
const COST_R: i32 = 6;
const COST_R2: i32 = 10;
const COST_R3: i32 = 6;
const COST_F: i32 = 10;
const COST_F2: i32 = 30;
const COST_F3: i32 = 19;
const COST_REGRIP: i32 = 20;

/// Porting di `TwoByTwoSolver.computeCost`: legge la soluzione al contrario, cioè valuta lo
/// scramble (la soluzione invertita). Mosse: 0..9 = U U2 U' R R2 R' F F2 F'.
fn cost(sol: &[usize], mut cur: i32, mut grip: i32) -> i32 {
    for index in (0..sol.len()).rev() {
        let before = &sol[..index];
        match sol[index] {
            0 => cur += COST_U3, // U nella soluzione: U' nello scramble
            1 => cur += COST_U2,
            2 => match grip {
                0 => cur += COST_U,
                -1 => return cost(before, cur + COST_REGRIP + COST_U, 0).min(cost(before, cur + COST_U_LOW, grip)),
                _ => {
                    cur += COST_REGRIP + COST_U;
                    grip = 0;
                }
            },
            3 => {
                // R'
                if grip > -1 {
                    cur += COST_R3;
                    grip -= 1;
                } else {
                    cur += COST_REGRIP + COST_R3;
                    grip = -1;
                }
            }
            4 => {
                if grip != 0 {
                    cur += COST_R2;
                    grip = -grip;
                } else {
                    return cost(before, cur + COST_REGRIP + COST_R2, -1).min(cost(before, cur + COST_REGRIP + COST_R2, 1));
                }
            }
            5 => {
                // R
                if grip < 1 {
                    cur += COST_R;
                    grip += 1;
                } else {
                    cur += COST_REGRIP + COST_R;
                    grip = 1;
                }
            }
            6 => {
                // F'
                if grip != 0 {
                    cur += COST_F3;
                } else {
                    return cost(before, cur + COST_REGRIP + COST_F3, -1).min(cost(before, cur + COST_REGRIP + COST_F3, 1));
                }
            }
            7 => {
                if grip == -1 {
                    cur += COST_F2;
                } else {
                    cur += COST_REGRIP + COST_F2;
                    grip = -1;
                }
            }
            _ => {
                if grip == -1 {
                    cur += COST_F;
                } else {
                    cur += COST_REGRIP + COST_F;
                    grip = -1;
                }
            }
        }
    }
    cur
}

/// Il risolutore del 2x2 (mosse U, R, F: l'angolo DBL resta fermo).
pub fn solver_222() -> &'static PieceSolver {
    static SOLVER: OnceLock<PieceSolver> = OnceLock::new();
    SOLVER.get_or_init(|| PieceSolver::new(get_puzzle(Puzzle::Cube2).expect("modello del 2x2"), &["U", "R", "F"], 4, &|_| false))
}

/// Il risolutore del Pyraminx senza le punte.
pub fn solver_pyraminx() -> &'static PieceSolver {
    static SOLVER: OnceLock<PieceSolver> = OnceLock::new();
    SOLVER.get_or_init(|| {
        let puzzle = get_puzzle(Puzzle::Pyraminx).expect("modello del Pyraminx");
        // gli adesivi delle punte sono quelli mossi dalle mosse minuscole
        let mut tip = vec![false; puzzle.len()];
        for name in ["u", "l", "r", "b"] {
            for (i, &to) in puzzle.perm(name).expect("mossa della punta").iter().enumerate() {
                tip[i] |= usize::from(to) != i;
            }
        }
        PieceSolver::new(puzzle, &["U", "L", "R", "B"], 3, &|stickers| tip[stickers[0]])
    })
}

pub fn solver_skewb() -> &'static PieceSolver {
    static SOLVER: OnceLock<PieceSolver> = OnceLock::new();
    SOLVER.get_or_init(|| PieceSolver::new(get_puzzle(Puzzle::Skewb).expect("modello dello Skewb"), &["R", "U", "L", "B"], 3, &|_| false))
}

/// Tra le soluzioni di esattamente `length` mosse, quella che dà lo scramble più comodo.
pub fn best_exact_222(idx: usize, length: usize) -> Option<Vec<usize>> {
    fn rec(s: &PieceSolver, state: usize, depth: usize, last_gen: Option<usize>, sol: &mut [usize], best: &mut (Option<Vec<usize>>, i32)) {
        let rem = sol.len() - depth;
        if rem == 0 {
            if state == 0 {
                let c = cost(sol, 0, 0);
                if c < best.1 {
                    *best = (Some(sol.to_vec()), c);
                }
            }
            return;
        }
        if usize::from(s.distance(state)) > rem {
            return;
        }
        for m in 0..9 {
            if Some(m / 3) == last_gen {
                continue;
            }
            let next = s.apply(state, m);
            if usize::from(s.distance(next)) > rem - 1 {
                continue;
            }
            sol[depth] = m;
            rec(s, next, depth + 1, Some(m / 3), sol, best);
        }
    }
    let mut best = (None, 1 << 30);
    rec(solver_222(), idx, 0, None, &mut vec![0; length], &mut best);
    best.0
}

/// Lo scramble che porta allo stato risolto da `sol`: la soluzione al contrario.
pub fn inverse_string(s: &PieceSolver, sol: &[usize]) -> String {
    sol.iter().rev().map(|&m| s.inverse_name(m)).collect::<Vec<_>>().join(" ")
}

pub fn scramble_222<R: Rng + ?Sized>(rng: &mut R) -> String {
    let s = solver_222();
    loop {
        let idx = s.random_state(rng);
        if s.distance(idx) < MIN_DISTANCE_222 {
            continue;
        }
        if let Some(sol) = best_exact_222(idx, SCRAMBLE_LENGTH) {
            return inverse_string(s, &sol);
        }
    }
}

pub fn scramble_pyraminx<R: Rng + ?Sized>(rng: &mut R) -> String {
    let s = solver_pyraminx();
    loop {
        let idx = s.random_state(rng);
        let tips: [usize; 4] = std::array::from_fn(|_| rng.below(3)); // u l r b
        let unsolved = tips.iter().filter(|&&t| t != 0).count();
        if usize::from(s.distance(idx)) + unsolved < MIN_DISTANCE_PYRAMINX {
            continue;
        }
        let Some(sol) = s.search_exact(idx, SCRAMBLE_LENGTH, rng, false) else { continue };
        let mut moves: Vec<String> = sol.iter().rev().map(|&m| s.inverse_name(m).to_owned()).collect();
        for (name, t) in ["u", "l", "r", "b"].iter().zip(tips) {
            match t {
                1 => moves.push((*name).to_owned()),
                2 => moves.push(format!("{name}'")),
                _ => {}
            }
        }
        return moves.join(" ");
    }
}

pub fn scramble_skewb<R: Rng + ?Sized>(rng: &mut R) -> String {
    let s = solver_skewb();
    loop {
        let idx = s.random_state(rng);
        if s.distance(idx) < MIN_DISTANCE_SKEWB {
            continue;
        }
        // TNoodle usa direttamente la soluzione dello stato casuale come scramble
        // (l'inverso di uno stato uniforme è ancora uniforme)
        if let Some(sol) = s.search_exact(idx, SCRAMBLE_LENGTH, rng, true) {
            return sol.iter().map(|&m| s.move_names[m].as_str()).collect::<Vec<_>>().join(" ");
        }
    }
}
