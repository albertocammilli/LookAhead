//! Il 3x3 descritto dai pezzi: posizione e orientamento di 8 angoli e 12 spigoli.
//!
//! Angoli: URF UFL ULB UBR DFR DLF DBL DRB; spigoli: UR UF UL UB DR DF DL DB FR FL BL BR.
//! Le mosse sono 18 (`U U2 U' R R2 R' F ... B'`), numerate faccia per faccia. È il modello
//! del risolutore a due fasi e dei casi dell'Algorithm trainer; coincide con quello
//! geometrico ([`crate::geometry`]): c'è un test apposito.

use std::sync::OnceLock;

use crate::rng::{Rng, shuffle};

pub const FACES: &str = "URFDLB";
pub const N_MOVES: usize = 18;

/// Facelet nell'ordine di Kociemba: U1..U9 R1..R9 F1..F9 D1..D9 L1..L9 B1..B9.
pub const CORNER_FACELET: [[usize; 3]; 8] =
    [[8, 9, 20], [6, 18, 38], [0, 36, 47], [2, 45, 11], [29, 26, 15], [27, 44, 24], [33, 53, 42], [35, 17, 51]];
pub const EDGE_FACELET: [[usize; 2]; 12] =
    [[5, 10], [7, 19], [3, 37], [1, 46], [32, 16], [28, 25], [30, 43], [34, 52], [23, 12], [21, 41], [50, 39], [48, 14]];
pub const CORNER_COLOR: [[u8; 3]; 8] =
    [[0, 1, 2], [0, 2, 4], [0, 4, 5], [0, 5, 1], [3, 2, 1], [3, 4, 2], [3, 5, 4], [3, 1, 5]];
pub const EDGE_COLOR: [[u8; 2]; 12] =
    [[0, 1], [0, 2], [0, 4], [0, 5], [3, 1], [3, 2], [3, 4], [3, 5], [2, 1], [2, 4], [5, 4], [5, 1]];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CubieCube {
    pub cp: [u8; 8],
    pub co: [u8; 8],
    pub ep: [u8; 12],
    pub eo: [u8; 12],
}

pub const SOLVED: CubieCube =
    CubieCube { cp: [0, 1, 2, 3, 4, 5, 6, 7], co: [0; 8], ep: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], eo: [0; 12] };

impl Default for CubieCube {
    fn default() -> Self {
        SOLVED
    }
}

const BASIC: [CubieCube; 6] = [
    CubieCube { cp: [3, 0, 1, 2, 4, 5, 6, 7], co: [0; 8], ep: [3, 0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11], eo: [0; 12] },
    CubieCube {
        cp: [4, 1, 2, 0, 7, 5, 6, 3],
        co: [2, 0, 0, 1, 1, 0, 0, 2],
        ep: [8, 1, 2, 3, 11, 5, 6, 7, 4, 9, 10, 0],
        eo: [0; 12],
    },
    CubieCube {
        cp: [1, 5, 2, 3, 0, 4, 6, 7],
        co: [1, 2, 0, 0, 2, 1, 0, 0],
        ep: [0, 9, 2, 3, 4, 8, 6, 7, 1, 5, 10, 11],
        eo: [0, 1, 0, 0, 0, 1, 0, 0, 1, 1, 0, 0],
    },
    CubieCube { cp: [0, 1, 2, 3, 5, 6, 7, 4], co: [0; 8], ep: [0, 1, 2, 3, 5, 6, 7, 4, 8, 9, 10, 11], eo: [0; 12] },
    CubieCube {
        cp: [0, 2, 6, 3, 4, 1, 5, 7],
        co: [0, 1, 2, 0, 0, 2, 1, 0],
        ep: [0, 1, 10, 3, 4, 5, 9, 7, 8, 2, 6, 11],
        eo: [0; 12],
    },
    CubieCube {
        cp: [0, 1, 3, 7, 4, 5, 2, 6],
        co: [0, 0, 1, 2, 0, 0, 2, 1],
        ep: [0, 1, 2, 11, 4, 5, 6, 10, 8, 9, 3, 7],
        eo: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 1],
    },
];

/// Le 18 mosse come cubi: `U U2 U' R R2 R' F F2 F' D D2 D' L L2 L' B B2 B'`.
pub fn move_cubes() -> &'static [CubieCube; N_MOVES] {
    static CUBES: OnceLock<[CubieCube; N_MOVES]> = OnceLock::new();
    CUBES.get_or_init(|| {
        let mut out = [SOLVED; N_MOVES];
        for (f, basic) in BASIC.iter().enumerate() {
            let double = basic.mul(basic);
            out[3 * f] = *basic;
            out[3 * f + 1] = double;
            out[3 * f + 2] = double.mul(basic);
        }
        out
    })
}

/// Nome di una mossa (0..18).
pub fn move_name(m: usize) -> String {
    let face = &FACES[m / 3..m / 3 + 1];
    format!("{face}{}", ["", "2", "'"][m % 3])
}

/// Numero di una mossa dal nome (`R2` → 4).
pub fn move_index(name: &str) -> Option<usize> {
    let mut chars = name.chars();
    let face = FACES.find(chars.next()?)?;
    let power = match chars.as_str() {
        "" => 0,
        "2" => 1,
        "'" => 2,
        _ => return None,
    };
    Some(face * 3 + power)
}

/// La sequenza al contrario con ogni mossa invertita.
pub fn invert_moves(moves: &[usize]) -> Vec<usize> {
    moves.iter().rev().map(|m| (m / 3) * 3 + (2 - m % 3)).collect()
}

pub fn moves_to_string(moves: &[usize]) -> String {
    moves.iter().map(|&m| move_name(m)).collect::<Vec<_>>().join(" ")
}

/// Parità di una permutazione (0 pari, 1 dispari).
pub fn parity(p: &[u8]) -> u8 {
    let mut s = 0;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            if p[j] < p[i] {
                s ^= 1;
            }
        }
    }
    s
}

impl CubieCube {
    /// `self * b` = prima `self`, poi `b`.
    pub fn mul(&self, b: &CubieCube) -> CubieCube {
        let mut out = SOLVED;
        for i in 0..8 {
            let from = usize::from(b.cp[i]);
            out.cp[i] = self.cp[from];
            out.co[i] = (self.co[from] + b.co[i]) % 3;
        }
        for i in 0..12 {
            let from = usize::from(b.ep[i]);
            out.ep[i] = self.ep[from];
            out.eo[i] = (self.eo[from] + b.eo[i]) % 2;
        }
        out
    }

    pub fn inverse(&self) -> CubieCube {
        let mut out = SOLVED;
        for i in 0..8 {
            out.cp[usize::from(self.cp[i])] = i as u8;
        }
        for i in 0..8 {
            out.co[i] = (3 - self.co[usize::from(out.cp[i])]) % 3;
        }
        for i in 0..12 {
            out.ep[usize::from(self.ep[i])] = i as u8;
        }
        for i in 0..12 {
            out.eo[i] = self.eo[usize::from(out.ep[i])];
        }
        out
    }

    pub fn is_solved(&self) -> bool {
        *self == SOLVED
    }

    pub fn apply_moves(&self, moves: &[usize]) -> CubieCube {
        let cubes = move_cubes();
        moves.iter().fold(*self, |c, &m| c.mul(&cubes[m]))
    }

    /// Il colore (faccia di partenza) di ognuno dei 54 facelet.
    pub fn to_facelets(&self) -> [u8; 54] {
        let mut f = [0u8; 54];
        for i in 0..6 {
            f[9 * i + 4] = i as u8;
        }
        for i in 0..8 {
            let (j, o) = (usize::from(self.cp[i]), usize::from(self.co[i]));
            for n in 0..3 {
                f[CORNER_FACELET[i][(n + o) % 3]] = CORNER_COLOR[j][n];
            }
        }
        for i in 0..12 {
            let (j, o) = (usize::from(self.ep[i]), usize::from(self.eo[i]));
            for n in 0..2 {
                f[EDGE_FACELET[i][(n + o) % 2]] = EDGE_COLOR[j][n];
            }
        }
        f
    }

    /// Il contrario di [`to_facelets`](Self::to_facelets), con i centri al loro posto;
    /// `None` se i colori non descrivono pezzi veri.
    pub fn from_facelets(f: &[u8]) -> Option<CubieCube> {
        if f.len() != 54 {
            return None;
        }
        let mut cc = SOLVED;
        for i in 0..8 {
            let o = (0..3).find(|&o| matches!(f[CORNER_FACELET[i][o]], 0 | 3))?;
            let c1 = f[CORNER_FACELET[i][(o + 1) % 3]];
            let c2 = f[CORNER_FACELET[i][(o + 2) % 3]];
            let j = (0..8).find(|&j| CORNER_COLOR[j][1] == c1 && CORNER_COLOR[j][2] == c2)?;
            cc.cp[i] = j as u8;
            cc.co[i] = o as u8;
        }
        for i in 0..12 {
            let (a, b) = (f[EDGE_FACELET[i][0]], f[EDGE_FACELET[i][1]]);
            let (j, o) = (0..12).find_map(|j| {
                if [a, b] == EDGE_COLOR[j] {
                    Some((j, 0))
                } else if [b, a] == EDGE_COLOR[j] {
                    Some((j, 1))
                } else {
                    None
                }
            })?;
            cc.ep[i] = j as u8;
            cc.eo[i] = o;
        }
        Some(cc)
    }

    /// Lo stato è raggiungibile: permutazioni vere con la stessa parità, orientamenti a
    /// somma zero.
    pub fn is_valid(&self) -> bool {
        let is_perm = |p: &[u8]| {
            let mut seen = [false; 12];
            p.iter().all(|&v| usize::from(v) < p.len() && !std::mem::replace(&mut seen[usize::from(v)], true))
        };
        is_perm(&self.cp)
            && is_perm(&self.ep)
            && self.co.iter().all(|&o| o < 3)
            && self.eo.iter().all(|&o| o < 2)
            && self.co.iter().map(|&o| u32::from(o)).sum::<u32>() % 3 == 0
            && self.eo.iter().map(|&o| u32::from(o)).sum::<u32>() % 2 == 0
            && parity(&self.cp) == parity(&self.ep)
    }

    /// Stato casuale uniforme tra quelli raggiungibili (come TNoodle).
    pub fn random<R: Rng + ?Sized>(rng: &mut R) -> CubieCube {
        let mut cc = SOLVED;
        shuffle(rng, &mut cc.cp);
        loop {
            shuffle(rng, &mut cc.ep);
            if parity(&cc.ep) == parity(&cc.cp) {
                break;
            }
        }
        let mut sum = 0;
        for i in 0..7 {
            cc.co[i] = rng.below(3) as u8;
            sum += u32::from(cc.co[i]);
        }
        cc.co[7] = ((3 - sum % 3) % 3) as u8;
        let mut sum = 0;
        for i in 0..11 {
            cc.eo[i] = rng.below(2) as u8;
            sum += u32::from(cc.eo[i]);
        }
        cc.eo[11] = (sum % 2) as u8;
        cc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Puzzle;
    use crate::geometry::get_puzzle;

    #[test]
    fn coincide_con_il_modello_geometrico() {
        // ogni mossa applicata ai pezzi dà gli stessi 54 colori del modello ad adesivi
        let puzzle = get_puzzle(Puzzle::Cube3).unwrap();
        let mut cc = SOLVED;
        let mut state = puzzle.solved_state();
        for step in 0..200usize {
            let m = (step * 7 + step / 3) % N_MOVES;
            cc = cc.mul(&move_cubes()[m]);
            state = puzzle.apply_move(&state, &move_name(m)).unwrap();
            assert_eq!(cc.to_facelets().as_slice(), state.as_slice(), "dopo {step} mosse");
            assert_eq!(CubieCube::from_facelets(&state), Some(cc));
            assert!(cc.is_valid());
        }
        assert_eq!(cc.mul(&cc.inverse()), SOLVED);
        assert_eq!(cc.inverse().mul(&cc), SOLVED);
    }

    #[test]
    fn nomi_e_inversi() {
        let names: Vec<String> = (0..N_MOVES).map(move_name).collect();
        assert_eq!(names.join(" "), "U U2 U' R R2 R' F F2 F' D D2 D' L L2 L' B B2 B'");
        for (m, name) in names.iter().enumerate() {
            assert_eq!(move_index(name), Some(m));
        }
        assert_eq!(move_index("R3"), None);
        assert_eq!(move_index("x"), None);
        let moves = [0, 4, 8, 17];
        assert_eq!(moves_to_string(&invert_moves(&moves)), "B F R2 U'");
        assert!(SOLVED.apply_moves(&moves).apply_moves(&invert_moves(&moves)).is_solved());
    }

    #[test]
    fn stati_non_validi() {
        let mut cc = SOLVED;
        cc.co[0] = 1;
        assert!(!cc.is_valid());
        let mut cc = SOLVED;
        cc.cp.swap(0, 1);
        assert!(!cc.is_valid());
        cc.ep.swap(0, 1);
        assert!(cc.is_valid());
        assert_eq!(CubieCube::from_facelets(&[0; 54]), None);
    }
}
