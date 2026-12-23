//! Scramble dell'Algorithm trainer: uno stato casuale del caso
//! (`la_puzzles::cases::random_case_cube`) risolto dal risolutore a due fasi (3x3) o dalla
//! tabella di distanza del 2x2. Lo scramble è la soluzione invertita.
//!
//! 3x3: un caso dell'ultimo strato è già nel sottogruppo della fase 2 rispetto all'asse U/D,
//! e la soluzione più corta è l'algoritmo stesso (lo scramble sarebbe l'algoritmo al
//! contrario). Come min2phase (il risolutore di csTimer) lo stesso stato si risolve visto su
//! un altro asse (ultimo strato davanti o di lato): lì la fase 1 lavora davvero e lo scramble,
//! riportato all'asse di partenza, è una sequenza come quella di un cubo mescolato.
//!
//! Lo strato risolto è sempre sotto (D) e il caso compare sopra; nel 2x2 le mosse sono solo
//! U/R/F, nel Pyraminx e nello Skewb quelle dei loro scramble (senza punte). Lo Skewb gira
//! attorno all'angolo UFR: se il caso lo ha girato, lo strato risolto finisce sotto con un altro
//! colore. I colori scelti per l'allenamento (sopra e davanti) cambiano soltanto l'anteprima
//! e il canale degli scramble, mai le mosse.
//!
//! Il Megaminx non ha un risolutore: lo stato del caso si ottiene con gli algoritmi di altri
//! due casi del set, uno dopo l'altro ([`minx_scramble`]), mai con quello del caso.

use std::time::Duration;

use la_puzzles::Puzzle;
use la_puzzles::cases::{Case, CaseSet, case_stickers, cases_of, find_case, random_case_cube, random_case_stickers};
use la_puzzles::cases_geo;
use la_puzzles::cubie::{CORNER_FACELET, CubieCube, SOLVED, invert_moves, moves_to_string};
use la_puzzles::notation;
use la_puzzles::rng::{Rng, choice, sample};

use crate::cube3::solve;
use crate::piece_solver::PieceSolver;
use crate::small::{SCRAMBLE_LENGTH, best_exact_222, inverse_string, solver_222, solver_pyraminx, solver_skewb};

/// Rotazioni del cubo intero come facce rinominate (x, x', z, z'): la stessa sequenza con le
/// facce rinominate produce lo stesso stato visto dopo la rotazione. Indici delle facce
/// U R F D L B: `swap[faccia]` = la faccia che ne prende il posto.
pub const AXIS_SWAPS: [[usize; 6]; 4] = [
    [2, 1, 3, 5, 4, 0], // U→F, F→D, D→B, B→U
    [5, 1, 0, 2, 4, 3], // U→B, B→D, D→F, F→U
    [1, 3, 2, 4, 0, 5], // U→R, R→D, D→L, L→U
    [4, 0, 2, 1, 3, 5], // U→L, L→D, D→R, R→U
];
/// Sotto, si prova un altro asse (lo scramble sembrerebbe un algoritmo).
pub const MIN_CASE_LENGTH: usize = 16;
/// Come gli scramble WCA del 3x3.
pub const MAX_LENGTH: usize = 21;
/// Apertura casuale per i casi che restano corti su ogni asse.
pub const OPENING_MOVES: usize = 4;
pub const OPENING_TRIES: usize = 8;

pub fn relabel(moves: &[usize], swap: &[usize; 6]) -> Vec<usize> {
    moves.iter().map(|&m| swap[m / 3] * 3 + m % 3).collect()
}

fn inverse_swap(swap: &[usize; 6]) -> [usize; 6] {
    let mut back = [0; 6];
    for (from, &to) in swap.iter().enumerate() {
        back[to] = from;
    }
    back
}

/// Una sequenza che sembra uno scramble: abbastanza lunga e su almeno quattro facce. Un caso
/// con tutti i pezzi orientati (PLL H, Z, U) resta nel sottogruppo della fase 2 su ogni asse:
/// la sua soluzione è una fila di mezzi giri su tre facce, lunga ma riconoscibile.
fn looks_scrambled(moves: &[usize]) -> bool {
    let mut faces = [false; 6];
    for &m in moves {
        faces[m / 3] = true;
    }
    moves.len() >= MIN_CASE_LENGTH && faces.iter().filter(|&&f| f).count() >= 4
}

/// `candidate` è meglio di `best`: prima chi sembra uno scramble, poi il più lungo.
fn better(candidate: &[usize], best: &[usize]) -> bool {
    (looks_scrambled(candidate), candidate.len()) > (looks_scrambled(best), best.len())
}

/// Mosse (al massimo [`MAX_LENGTH`]) che portano dal cubo risolto a `cc`, con l'aspetto di
/// uno scramble normale: almeno [`MIN_CASE_LENGTH`] mosse su almeno quattro facce quando ci
/// si riesce.
pub fn scramble_like_moves<R: Rng + ?Sized>(cc: &CubieCube, rng: &mut R) -> Vec<usize> {
    // basta la prima soluzione: serve solo come stato da guardare da un altro asse
    let plain = invert_moves(&solve(cc, MAX_LENGTH, Duration::ZERO, None).unwrap_or_default());
    let mut best = plain.clone();
    for swap in sample(rng, &AXIS_SWAPS, AXIS_SWAPS.len()) {
        let seen = SOLVED.apply_moves(&relabel(&plain, &swap)); // lo stato su un altro asse
        // la prima soluzione trovata, come min2phase: ottimizzarla la riporterebbe all'algoritmo
        let Some(sol) = solve(&seen, MAX_LENGTH, Duration::ZERO, None) else { continue };
        let moves = relabel(&invert_moves(&sol), &inverse_swap(&swap));
        if better(&moves, &best) {
            best = moves;
        }
        if looks_scrambled(&best) {
            return best;
        }
    }
    // casi che restano vicini al sottogruppo su ogni asse (PLL H, COLL...): un'apertura di
    // mosse a caso e poi la prima soluzione per arrivare al caso da lì; oltre MAX_LENGTH mosse
    // il candidato si scarta
    for _ in 0..OPENING_TRIES {
        let opening = random_opening(rng, OPENING_MOVES);
        let rest_state = SOLVED.apply_moves(&opening).inverse().mul(cc);
        let Some(sol) = solve(&rest_state, MAX_LENGTH, Duration::ZERO, None) else { continue };
        let mut all = opening;
        all.extend(invert_moves(&sol));
        let moves = merge(&all);
        if moves.len() <= MAX_LENGTH && better(&moves, &best) {
            best = moves;
        }
        if looks_scrambled(&best) {
            break;
        }
    }
    best
}

/// `n` mosse a caso, mai due sullo stesso asse di fila (come negli scramble random-move).
pub fn random_opening<R: Rng + ?Sized>(rng: &mut R, n: usize) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(n);
    while out.len() < n {
        let m = rng.below(18);
        if out.last().is_some_and(|&last| (last / 3) % 3 == (m / 3) % 3) {
            continue;
        }
        out.push(m);
    }
    out
}

/// Unisce le mosse consecutive sulla stessa faccia (R + R' si annullano, R + R = R2).
pub fn merge(moves: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(moves.len());
    for &m in moves {
        match out.last() {
            Some(&last) if last / 3 == m / 3 => {
                let turns = (last % 3 + 1 + m % 3 + 1) % 4;
                out.pop();
                if turns != 0 {
                    out.push((m / 3) * 3 + turns - 1);
                }
            }
            _ => out.push(m),
        }
    }
    out
}

/// Adesivo del 2x2 che corrisponde a un facelet d'angolo del 3x3 (stesse facce e verso).
fn sticker_2x2(facelet: usize) -> usize {
    let (face, pos) = (facelet / 9, facelet % 9);
    let (r, c) = (pos / 3, pos % 3);
    face * 4 + (r / 2) * 2 + c / 2
}

/// Permutazione degli adesivi del 2x2 (posizione → adesivo originale) dagli angoli.
pub fn corners_to_2x2(cc: &CubieCube) -> [usize; 24] {
    let mut pstate: [usize; 24] = std::array::from_fn(|i| i);
    for i in 0..8 {
        let (j, o) = (usize::from(cc.cp[i]), usize::from(cc.co[i]));
        for n in 0..3 {
            pstate[sticker_2x2(CORNER_FACELET[i][(n + o) % 3])] = sticker_2x2(CORNER_FACELET[j][n]);
        }
    }
    pstate
}

/// Scramble di un caso; `None` se il caso non esiste. Lo strato risolto finisce sempre
/// sotto, qualunque siano i colori scelti.
pub fn case_scramble<R: Rng + ?Sized>(case_id: &str, rng: &mut R) -> Option<String> {
    let case = find_case(case_id)?;
    match case.set.puzzle() {
        Puzzle::Megaminx => return minx_scramble(case, rng),
        Puzzle::Pyraminx => return small_scramble(solver_pyraminx(), case, rng),
        Puzzle::Skewb => return small_scramble(solver_skewb(), case, rng),
        _ => {}
    }
    let cc = random_case_cube(case_id, rng)?;
    if !case.set.is_2x2() {
        // non l'algoritmo al contrario: lo stesso stato risolto su un altro asse (vedi sopra)
        return Some(moves_to_string(&scramble_like_moves(&cc, rng)));
    }
    let solver = solver_222();
    let idx = solver.index_from_sticker_perm(&corners_to_2x2(&cc))?;
    // un percorso casuale fino allo stato estratto, indipendente dall'algoritmo del caso
    let distance = usize::from(solver.distance(idx));
    let length = distance.max(9 + rng.below(3));
    let sol = match solver.search_exact(idx, length, rng, false) {
        Some(sol) => sol,
        None => best_exact_222(idx, distance)?,
    };
    Some(inverse_string(solver, &sol))
}

/// Scramble di un caso di Pyraminx o Skewb: un percorso a caso di 9-11 mosse fino allo stato
/// (o di più, se è più lontano). Gli algoritmi sono lunghi quasi uguale: un percorso che
/// contiene quello del caso al contrario si scarta e se ne cerca un altro.
fn small_scramble<R: Rng + ?Sized>(solver: &PieceSolver, case: &Case, rng: &mut R) -> Option<String> {
    let undo = notation::invert(&notation::parse(&case.alg, case.set.puzzle()).ok()?.moves).join(" ");
    let mut last = None;
    for _ in 0..50 {
        let state = random_case_stickers(&case.id, rng)?;
        let state = if case.set == CaseSet::Ns { cases_geo::hold_ufr(&state) } else { state };
        let perm: Vec<usize> = state.iter().map(|&s| usize::from(s)).collect();
        let idx = solver.index_from_sticker_perm(&perm)?;
        let distance = usize::from(solver.distance(idx));
        let wanted = distance.max(9 + rng.below(3));
        // se non c'è un percorso lungo proprio così se ne prova uno più lungo, poi uno più corto
        let lengths = (wanted..=SCRAMBLE_LENGTH + 1).chain((distance..wanted).rev());
        let Some(sol) = lengths.into_iter().find_map(|length| solver.search_exact(idx, length, rng, false)) else { continue };
        let scramble = inverse_string(solver, &sol);
        // con gli spazi attorno: `R` non è l'inizio di `R'`
        if !format!(" {scramble} ").contains(&format!(" {undo} ")) {
            return Some(scramble);
        }
        last = Some(scramble);
    }
    last
}

/// Scramble di un caso del Megaminx: gli algoritmi di altri due casi dello stesso set, al
/// contrario e con giri di U a caso in mezzo, che insieme danno lo stato voluto. Il primo caso è
/// a caso, il secondo è quello che manca. Nella OLL la permutazione viene come capita.
fn minx_scramble<R: Rng + ?Sized>(case: &Case, rng: &mut R) -> Option<String> {
    let kind = Puzzle::Megaminx;
    let set = case.set;
    let auf = cases_geo::auf_names(kind);
    let turns = cases_geo::auf(kind);
    let others: Vec<&'static Case> = cases_of(set).into_iter().filter(|c| c.id != case.id).collect();
    let mut target = random_case_stickers(&case.id, rng)?;
    for _ in 0..200 {
        let first = *choice(rng, &others);
        let (before, between) = (rng.below(auf.len()), rng.below(auf.len()));
        let start = cases_geo::mul(&cases_geo::mul(&turns[before], case_stickers(&first.id)?), &turns[between]);
        let found = if set == CaseSet::MinxPll {
            let rest = cases_geo::mul(&cases_geo::inverse(&start), &target);
            others.iter().find_map(|c| cases_geo::auf_between(set, case_stickers(&c.id)?, &rest).map(|(a, b)| (*c, a, b)))
        } else {
            sample(rng, &others, others.len()).into_iter().find_map(|c| {
                let state = cases_geo::mul(&start, case_stickers(&c.id)?);
                (0..auf.len()).find(|&b| cases_geo::same_top(&cases_geo::mul(&state, &turns[b]), &target)).map(|b| (c, 0, b))
            })
        };
        let Some((second, a, b)) = found else {
            target = random_case_stickers(&case.id, rng)?;
            continue;
        };
        let undo = |c: &Case| notation::parse(&c.alg, kind).map(|alg| notation::invert(&alg.moves)).ok();
        let mut moves: Vec<String> = Vec::new();
        for part in [vec![auf[before].to_owned()], undo(first)?, vec![auf[between].to_owned()], vec![auf[a].to_owned()], undo(second)?, vec![auf[b].to_owned()]] {
            for mv in part.into_iter().filter(|m| !m.is_empty()) {
                push_minx(&mut moves, mv);
            }
        }
        return Some(moves.join(" "));
    }
    None
}

/// Aggiunge una mossa del Megaminx, unita alla precedente se è della stessa faccia.
fn push_minx(moves: &mut Vec<String>, mv: String) {
    let face = |m: &str| m.trim_end_matches(['\'', '2']).to_owned();
    if moves.last().is_none_or(|last| face(last) != face(&mv)) {
        moves.push(mv);
        return;
    }
    let steps = |m: &str| match &m[face(m).len()..] {
        "" => 1,
        "2" => 2,
        "2'" => 3,
        _ => 4,
    };
    let last = moves.pop().expect("c'è una mossa");
    let suffix = match (steps(&last) + steps(&mv)) % 5 {
        0 => return,
        1 => "",
        2 => "2",
        3 => "2'",
        _ => "'",
    };
    moves.push(format!("{}{suffix}", face(&mv)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mosse_del_megaminx_unite() {
        let joined = |list: &[&str]| {
            let mut out = Vec::new();
            for m in list {
                push_minx(&mut out, (*m).to_owned());
            }
            out.join(" ")
        };
        assert_eq!(joined(&["R", "R'"]), "");
        assert_eq!(joined(&["U2", "U2", "R", "BR"]), "U' R BR");
        assert_eq!(joined(&["L", "R2'", "R2'", "L"]), "L R L");
        assert_eq!(joined(&["L", "R2'", "R2", "L"]), "L2");
    }

    #[test]
    fn mosse_unite_e_facce_rinominate() {
        // R R' si annullano, R R = R2, R2 R = R', e la mossa prima torna vicina
        assert_eq!(merge(&[3, 5]), Vec::<usize>::new());
        assert_eq!(merge(&[3, 3]), [4]);
        assert_eq!(merge(&[4, 3]), [5]);
        assert_eq!(merge(&[0, 3, 5, 0]), [1]);
        assert_eq!(merge(&[0, 3, 6]), [0, 3, 6]);
        for swap in AXIS_SWAPS {
            let back = inverse_swap(&swap);
            let moves = [0, 4, 8, 9, 13, 17];
            assert_eq!(relabel(&relabel(&moves, &swap), &back), moves);
            // una rotazione del cubo intero: una faccia e la sua opposta restano opposte
            for f in 0..3 {
                assert_eq!((swap[f] + 3) % 6, swap[f + 3]);
            }
        }
    }
}
