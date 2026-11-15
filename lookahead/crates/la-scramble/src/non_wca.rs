//! Stati casuali vincolati: LSLL, solo angoli o solo spigoli (blind) e 2x2 senza barre.

use std::time::Duration;

use la_puzzles::cubie::{CubieCube, SOLVED, invert_moves, moves_to_string, parity};
use la_puzzles::rng::{Rng, shuffle};

use crate::cube3::{MAX_LENGTH, solve};
use crate::small::{MIN_DISTANCE_222, SCRAMBLE_LENGTH, best_exact_222, inverse_string, solver_222};
use crate::training::corners_to_2x2;

/// Gli eventi non WCA che hanno uno scrambler proprio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NonWca {
    /// Solo gli angoli mescolati.
    Corners,
    /// Solo gli spigoli mescolati.
    Edges,
    /// Ultimo slot e ultimo strato.
    Lsll,
    /// 2x2 senza barre.
    NoBars,
}

impl NonWca {
    pub fn from_name(name: &str) -> Option<NonWca> {
        match name {
            "333corners" => Some(NonWca::Corners),
            "333edges" => Some(NonWca::Edges),
            "333lsls" => Some(NonWca::Lsll),
            "222nobar" => Some(NonWca::NoBars),
            _ => None,
        }
    }
}

/// Orientamenti a caso dei pezzi in `positions`, con l'ultimo che fa tornare la somma.
fn random_orientations<R: Rng + ?Sized>(rng: &mut R, values: &mut [u8], positions: &[usize], base: u8) {
    let (last, rest) = positions.split_last().expect("almeno un pezzo");
    for &p in rest {
        values[p] = rng.below(usize::from(base)) as u8;
    }
    // la somma conta tutti i pezzi, anche quelli fermi (che valgono zero)
    values[*last] = 0;
    let sum: u32 = values.iter().map(|&v| u32::from(v)).sum();
    values[*last] = ((u32::from(base) - sum % u32::from(base)) % u32::from(base)) as u8;
}

/// LSLL: croce D e tre slot risolti. Con giallo U e verde F, lo slot verde-rosso da fare è
/// DLF/FL (angolo 5, spigolo 9).
pub fn partial_cube<R: Rng + ?Sized>(rng: &mut R) -> CubieCube {
    const CORNERS: [usize; 5] = [0, 1, 2, 3, 5];
    const EDGES: [usize; 5] = [0, 1, 2, 3, 9];
    loop {
        let mut cc = SOLVED;
        let mut shuffled = CORNERS;
        shuffle(rng, &mut shuffled);
        for (&p, &v) in CORNERS.iter().zip(&shuffled) {
            cc.cp[p] = v as u8;
        }
        loop {
            let mut shuffled = EDGES;
            shuffle(rng, &mut shuffled);
            for (&p, &v) in EDGES.iter().zip(&shuffled) {
                cc.ep[p] = v as u8;
            }
            if parity(&cc.cp) == parity(&cc.ep) {
                break;
            }
        }
        random_orientations(rng, &mut cc.co, &CORNERS, 3);
        random_orientations(rng, &mut cc.eo, &EDGES, 2);
        if cc.cp[5] == 5 && cc.co[5] == 0 && cc.ep[9] == 9 && cc.eo[9] == 0 {
            continue;
        }
        return cc;
    }
}

/// Metà solve blind: solo gli angoli o solo gli spigoli mescolati, tutti gli stati con la
/// stessa probabilità. L'altra metà è risolta, quindi la permutazione è sempre pari.
pub fn half_cube<R: Rng + ?Sized>(corners: bool, rng: &mut R) -> CubieCube {
    fn fill<R: Rng + ?Sized>(rng: &mut R, perm: &mut [u8], ori: &mut [u8], base: u8) -> bool {
        let n = perm.len();
        let mut pieces: Vec<u8> = (0..n as u8).collect();
        shuffle(rng, &mut pieces);
        if parity(&pieces) == 1 {
            pieces.swap(0, 1); // dispari → pari, una a una
        }
        perm.copy_from_slice(&pieces);
        let mut sum = 0u32;
        for o in ori.iter_mut().take(n - 1) {
            *o = rng.below(usize::from(base)) as u8;
            sum += u32::from(*o);
        }
        ori[n - 1] = ((u32::from(base) - sum % u32::from(base)) % u32::from(base)) as u8;
        pieces.windows(2).any(|w| w[0] > w[1]) || ori.iter().any(|&o| o != 0)
    }
    loop {
        let mut cc = SOLVED;
        let mixed = if corners { fill(rng, &mut cc.cp, &mut cc.co, 3) } else { fill(rng, &mut cc.ep, &mut cc.eo, 2) };
        if mixed {
            return cc;
        }
    }
}

/// Una barra è una coppia orizzontale o verticale dello stesso colore su una faccia del 2x2.
pub fn has_bar(colors: &[usize; 24]) -> bool {
    (0..6).any(|f| [(0, 1), (2, 3), (0, 2), (1, 3)].iter().any(|&(a, b)| colors[4 * f + a] == colors[4 * f + b]))
}

pub fn no_bar_cube<R: Rng + ?Sized>(rng: &mut R) -> CubieCube {
    // U/R/F lasciano fermo DLB (6): una rappresentazione per ogni orientamento del cubo
    const MOVABLE: [usize; 7] = [0, 1, 2, 3, 4, 5, 7];
    loop {
        let mut cc = SOLVED;
        let mut pieces = MOVABLE;
        shuffle(rng, &mut pieces);
        for (&pos, &piece) in MOVABLE.iter().zip(&pieces) {
            cc.cp[pos] = piece as u8;
        }
        random_orientations(rng, &mut cc.co, &MOVABLE, 3);
        if !has_bar(&corners_to_2x2(&cc).map(|s| s / 4)) {
            return cc;
        }
    }
}

pub fn scramble<R: Rng + ?Sized>(kind: NonWca, rng: &mut R) -> String {
    if kind != NonWca::NoBars {
        loop {
            // la prima soluzione basta (non sono eventi WCA): sempre entro 21 mosse
            let state = if kind == NonWca::Lsll { partial_cube(rng) } else { half_cube(kind == NonWca::Corners, rng) };
            match solve(&state, MAX_LENGTH, Duration::ZERO, None) {
                Some(sol) if !sol.is_empty() => return moves_to_string(&invert_moves(&sol)),
                _ => {}
            }
        }
    }
    let solver = solver_222();
    loop {
        let cc = no_bar_cube(rng);
        let Some(idx) = solver.index_from_sticker_perm(&corners_to_2x2(&cc)) else { continue };
        if solver.distance(idx) < MIN_DISTANCE_222 {
            continue;
        }
        if let Some(sol) = best_exact_222(idx, SCRAMBLE_LENGTH) {
            return inverse_string(solver, &sol);
        }
    }
}
