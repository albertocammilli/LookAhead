//! Scrambler random-state dello Square-1: porting di sq12phase (Chen Shuang), il risolutore
//! di TNoodle.
//!
//! Uno Square-1 ha centinaia di miliardi di stati: una tabella di distanza completa non si
//! può fare. Come TNoodle si risolve in due fasi:
//! 1. forma e parità: si arriva a uno dei quadrati (tabella di distanza sulle 3678 forme × 2);
//! 2. permutazione a forma di cubo: angoli e spigoli (8! ciascuno) con lo strato centrale,
//!    tabella di distanza comune e ricerca in profondità a lunghezza crescente.
//!
//! Lo stato casuale è quello di TNoodle: forma uniforme tra le 3678 (quelle in cui si può
//! fare "/"), pezzi e strato centrale a caso. Lo scramble è la soluzione invertita, nel
//! formato WCA "(1,0) / (-3,3) / ...".
//!
//! I pezzi di [`FullCube`] stanno in quattro interi da 24 bit (6 posizioni da 4 bit per metà
//! strato), come nell'originale. La ricerca visita i nodi nello stesso ordine dell'app
//! Python: lo stesso stato dà lo stesso scramble.

use std::collections::HashMap;
use std::sync::OnceLock;

use la_puzzles::rng::Rng;
use la_puzzles::square1::norm_turn;

const HALF_LAYERS: [u32; 13] = [0x00, 0x03, 0x06, 0x0c, 0x0f, 0x18, 0x1b, 0x1e, 0x30, 0x33, 0x36, 0x3c, 0x3f];
pub const N_SHAPE: usize = 3678;
const FACT: [usize; 8] = [1, 1, 2, 6, 24, 120, 720, 5040];
const MASK: u64 = 0xff_ffff;
const UNSET: i8 = -1;

// ============================================================================ cubo completo

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullCube {
    pub ul: u32,
    pub ur: u32,
    pub dl: u32,
    pub dr: u32,
    pub ml: u32,
}

impl Default for FullCube {
    fn default() -> Self {
        FullCube { ul: 0x011233, ur: 0x455677, dl: 0x998bba, dr: 0xddcffe, ml: 0 }
    }
}

/// Fa scorrere due metà strato di `shift` bit verso sinistra, come un anello di 48 bit.
fn roll_left(a: &mut u32, b: &mut u32, shift: u32) {
    let (x, y) = (u64::from(*a), u64::from(*b));
    *a = ((x << shift | y >> (24 - shift)) & MASK) as u32;
    *b = ((y << shift | x >> (24 - shift)) & MASK) as u32;
}

fn roll_right(a: &mut u32, b: &mut u32, shift: u32) {
    let (x, y) = (u64::from(*a), u64::from(*b));
    *a = ((x >> shift | y << (24 - shift)) & MASK) as u32;
    *b = ((y >> shift | x << (24 - shift)) & MASK) as u32;
}

impl FullCube {
    /// 0 = "/", 1..=11 = strato sopra, -1..=-11 = strato sotto (in dodicesimi di giro).
    pub fn do_move(&mut self, mv: i32) {
        let shift = mv * 4;
        if shift > 24 {
            roll_right(&mut self.ul, &mut self.ur, (48 - shift) as u32);
        } else if shift > 0 {
            roll_left(&mut self.ul, &mut self.ur, shift as u32);
        } else if shift == 0 {
            std::mem::swap(&mut self.ur, &mut self.dl);
            self.ml = 1 - self.ml;
        } else if shift >= -24 {
            roll_left(&mut self.dl, &mut self.dr, (-shift) as u32);
        } else {
            roll_right(&mut self.dl, &mut self.dr, (48 + shift) as u32);
        }
    }

    pub fn piece_at(&self, idx: usize) -> u32 {
        match idx {
            0..6 => (self.ul >> ((5 - idx) << 2)) & 0xf,
            6..12 => (self.ur >> ((11 - idx) << 2)) & 0xf,
            12..18 => (self.dl >> ((17 - idx) << 2)) & 0xf,
            _ => (self.dr >> ((23 - idx) << 2)) & 0xf,
        }
    }

    pub fn set_piece(&mut self, idx: usize, value: u32) {
        let (half, shift) = match idx {
            0..6 => (&mut self.ul, (5 - idx) << 2),
            6..12 => (&mut self.ur, (11 - idx) << 2),
            12..18 => (&mut self.dl, (17 - idx) << 2),
            18..24 => (&mut self.dr, (23 - idx) << 2),
            _ => {
                self.ml = value;
                return;
            }
        };
        *half = (*half & !(0xf << shift)) | value << shift;
    }

    /// I 16 pezzi nell'ordine in cui si incontrano (un angolo occupa due posizioni).
    pub fn pieces(&self) -> Vec<u32> {
        let mut seq = vec![self.piece_at(0)];
        for i in 1..24 {
            let p = self.piece_at(i);
            if Some(&p) != seq.last() {
                seq.push(p);
            }
        }
        seq
    }

    fn parity(&self) -> u32 {
        let seq = self.pieces();
        let mut p = 0;
        for a in 0..16 {
            for b in a + 1..16 {
                if seq[a] > seq[b] {
                    p ^= 1;
                }
            }
        }
        p
    }

    fn shape_idx(&self, tables: &Tables) -> usize {
        fn half(v: u32) -> u32 {
            let mut x = v & 0x111111;
            x |= x >> 3;
            x |= x >> 6;
            (x & 0xf) | ((x >> 12) & 0x30)
        }
        let shape = half(self.ul) << 18 | half(self.ur) << 12 | half(self.dl) << 6 | half(self.dr);
        (tables.shape_index[&shape] as usize) << 1 | self.parity() as usize
    }

    /// (permutazione degli spigoli, degli angoli, strato sopra che comincia con uno spigolo,
    /// strato sotto che comincia con uno spigolo, strato centrale): lo stato della fase 2.
    fn square(&self) -> (usize, usize, bool, bool, usize) {
        let corners: Vec<u32> = (0..8).map(|a| self.piece_at(a * 3 + 1) >> 1).collect();
        let top_edge_first = self.piece_at(0) == self.piece_at(1);
        let bot_edge_first = self.piece_at(12) == self.piece_at(13);
        let mut edges = Vec::with_capacity(8);
        for start in [if top_edge_first { 2 } else { 0 }, if bot_edge_first { 14 } else { 12 }] {
            for k in 0..4 {
                edges.push(self.piece_at(start + 3 * k) >> 1);
            }
        }
        (get8perm(&edges), get8perm(&corners), top_edge_first, bot_edge_first, self.ml as usize)
    }
}

/// Stato casuale come `FullCube.randomCube` di TNoodle.
pub fn random_cube<R: Rng + ?Sized>(rng: &mut R) -> FullCube {
    let shape = tables().shapes[rng.below(N_SHAPE)];
    let mut f = FullCube::default();
    let mut corner: Vec<u32> = vec![1, 3, 5, 7, 9, 11, 13, 15];
    let mut edge: Vec<u32> = vec![0, 2, 4, 6, 8, 10, 12, 14];
    let mut i = 0;
    while i < 24 {
        if (shape >> i) & 1 == 0 {
            let piece = edge.remove(rng.below(edge.len()));
            f.set_piece(23 - i, piece);
        } else {
            let piece = corner.remove(rng.below(corner.len()));
            f.set_piece(23 - i, piece);
            f.set_piece(22 - i, piece);
            i += 1;
        }
        i += 1;
    }
    f.ml = rng.below(2) as u32;
    f
}

// ============================================================================ permutazioni di 8

fn set8perm(mut idx: usize) -> [u8; 8] {
    let mut val: Vec<u8> = (0..8).collect();
    let mut out = [0u8; 8];
    for (i, slot) in out.iter_mut().enumerate().take(7) {
        let p = FACT[7 - i];
        *slot = val.remove(idx / p);
        idx %= p;
    }
    out[7] = val[0];
    out
}

fn get8perm<T: Copy + Into<u32>>(arr: &[T]) -> usize {
    let mut val: Vec<u32> = (0..8).collect();
    let mut idx = 0;
    for (i, &a) in arr.iter().enumerate().take(7) {
        let v = val.iter().position(|&x| x == a.into()).expect("permutazione di 8 pezzi");
        idx = (8 - i) * idx + v;
        val.remove(v);
    }
    idx
}

// ============================================================================ tabelle

/// Forma di sopra e di sotto (12 bit ciascuna, 1 = mezzo angolo) e parità.
struct Shape {
    top: u32,
    bottom: u32,
    parity: u32,
}

/// Gira uno strato fino alla prossima posizione in cui si può tagliare; restituisce i
/// dodicesimi di giro e se la parità cambia.
fn layer_move(layer: &mut u32) -> (u32, u32) {
    let (mut mv, mut move_parity) = (0, 0);
    loop {
        if *layer & 0x800 == 0 {
            mv += 1;
            *layer <<= 1;
        } else {
            mv += 2;
            *layer = (*layer << 2) ^ 0x3003;
        }
        move_parity = 1 - move_parity;
        if (*layer & 0x3f).count_ones() & 1 == 0 {
            break;
        }
    }
    (mv, if layer.count_ones() & 2 == 0 { move_parity } else { 0 })
}

impl Shape {
    fn from_idx(idx: usize, shapes: &[u32]) -> Shape {
        let v = shapes[idx >> 1];
        Shape { top: v >> 12, bottom: v & 0xfff, parity: (idx & 1) as u32 }
    }

    fn top_move(&mut self) -> u32 {
        let (mv, flip) = layer_move(&mut self.top);
        self.parity ^= flip;
        mv
    }

    fn bottom_move(&mut self) -> u32 {
        let (mv, flip) = layer_move(&mut self.bottom);
        self.parity ^= flip;
        mv
    }

    fn twist(&mut self) {
        let temp = self.top & 0x3f;
        let p1 = temp.count_ones();
        let p3 = (self.bottom & 0xfc0).count_ones();
        self.parity ^= 1 & ((p1 & p3) >> 1);
        self.top = (self.top & 0xfc0) | ((self.bottom >> 6) & 0x3f);
        self.bottom = (self.bottom & 0x3f) | temp << 6;
    }
}

/// Tabelle delle due fasi, costruite in memoria al primo uso.
pub struct Tables {
    shapes: Vec<u32>,
    shape_index: HashMap<u32, u32>,
    /// Dodicesimi di giro nei 4 bit bassi, forma di arrivo nel resto.
    top_move: Vec<u32>,
    bottom_move: Vec<u32>,
    twist_move: Vec<u32>,
    shape_prun: Vec<i8>,
    sq_twist: Vec<u16>,
    sq_top: Vec<u16>,
    sq_bottom: Vec<u16>,
    sq_prun: Vec<i8>,
}

impl Tables {
    fn build() -> Tables {
        let mut shapes = Vec::with_capacity(N_SHAPE);
        for i in 0..13usize.pow(4) {
            let value = HALF_LAYERS[i / 2197] << 18 | HALF_LAYERS[i / 169 % 13] << 12 | HALF_LAYERS[i / 13 % 13] << 6 | HALF_LAYERS[i % 13];
            if value.count_ones() == 16 {
                shapes.push(value);
            }
        }
        assert_eq!(shapes.len(), N_SHAPE);
        let shape_index: HashMap<u32, u32> = shapes.iter().enumerate().map(|(i, &v)| (v, i as u32)).collect();
        let n = N_SHAPE * 2;
        let idx_of = |s: &Shape| shape_index[&(s.top << 12 | s.bottom)] << 1 | s.parity;
        let (mut top_move, mut bottom_move, mut twist_move) = (vec![0u32; n], vec![0u32; n], vec![0u32; n]);
        for i in 0..n {
            let mut s = Shape::from_idx(i, &shapes);
            let m = s.top_move();
            top_move[i] = m | idx_of(&s) << 4;
            let mut s = Shape::from_idx(i, &shapes);
            let m = s.bottom_move();
            bottom_move[i] = m | idx_of(&s) << 4;
            let mut s = Shape::from_idx(i, &shapes);
            s.twist();
            twist_move[i] = idx_of(&s);
        }
        let mut shape_prun = vec![UNSET; n];
        for target in [0x0db66dbu32, 0x1db6db6, 0x16db6db, 0x06dbdb6] {
            shape_prun[(shape_index[&(target & 0xffffff)] << 1 | target >> 24) as usize] = 0;
        }
        let mut depth = 0i8;
        loop {
            let frontier: Vec<usize> = (0..n).filter(|&i| shape_prun[i] == depth).collect();
            if frontier.is_empty() {
                break;
            }
            for i in frontier {
                let mut next = vec![twist_move[i] as usize];
                for table in [&top_move, &bottom_move] {
                    let (mut m, mut idx) = (0, i);
                    while m != 12 {
                        let v = table[idx];
                        m += v & 0xf;
                        idx = (v >> 4) as usize;
                        next.push(idx);
                    }
                }
                for j in next {
                    if shape_prun[j] == UNSET {
                        shape_prun[j] = depth + 1;
                    }
                }
            }
            depth += 1;
        }
        // fase 2: permutazioni di 8 pezzi (angoli o spigoli) con lo strato centrale
        let moved = |order: [usize; 8]| -> Vec<u16> {
            (0..40320)
                .map(|i| {
                    let p = set8perm(i);
                    get8perm(&order.map(|k| p[k])) as u16
                })
                .collect()
        };
        let sq_twist = moved([0, 1, 4, 5, 2, 3, 6, 7]);
        let sq_top = moved([1, 2, 3, 0, 4, 5, 6, 7]);
        let sq_bottom = moved([0, 1, 2, 3, 5, 6, 7, 4]);
        let mut sq_prun = vec![UNSET; 40320 * 2];
        sq_prun[0] = 0;
        let mut frontier = vec![0usize];
        let mut depth = 0i8;
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for &f in &frontier {
                let (perm, ml) = (f >> 1, f & 1);
                let mut reach = vec![usize::from(sq_twist[perm]) << 1 | (1 - ml)];
                for table in [&sq_top, &sq_bottom] {
                    let mut p = perm;
                    for _ in 0..3 {
                        p = usize::from(table[p]);
                        reach.push(p << 1 | ml);
                    }
                }
                for to in reach {
                    if sq_prun[to] == UNSET {
                        sq_prun[to] = depth + 1;
                        next.push(to);
                    }
                }
            }
            depth += 1;
            frontier = next;
        }
        Tables { shapes, shape_index, top_move, bottom_move, twist_move, shape_prun, sq_twist, sq_top, sq_bottom, sq_prun }
    }

    /// Quante forme e quante permutazioni ci sono a ogni distanza (per i test).
    pub fn histograms(&self) -> [Vec<usize>; 2] {
        [&self.shape_prun, &self.sq_prun].map(|table| {
            let mut counts = vec![0usize; *table.iter().max().unwrap_or(&0) as usize + 1];
            for &d in table.iter() {
                counts[d as usize] += 1;
            }
            counts
        })
    }
}

pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(Tables::build)
}

// ============================================================================ ricerca

struct Solver<'a> {
    t: &'a Tables,
    cube: FullCube,
    moves: [i32; 100],
    maxlen2: usize,
    solution: Option<Vec<i32>>,
}

impl Solver<'_> {
    fn phase1(&mut self, shape: usize, prunvalue: i8, maxl: i32, depth: usize, lm: i32) -> bool {
        if prunvalue == 0 && maxl < 4 {
            return maxl == 0 && self.init_phase2(depth);
        }
        if lm != 0 {
            let shapex = self.t.twist_move[shape] as usize;
            let prun = self.t.shape_prun[shapex];
            if i32::from(prun) < maxl {
                self.moves[depth] = 0;
                if self.phase1(shapex, prun, maxl - 1, depth + 1, 0) {
                    return true;
                }
            }
        }
        for (top, limit, sign, last) in [(true, 12, 1, 1), (false, 6, -1, 2)] {
            if lm > last - 1 {
                continue;
            }
            let (mut m, mut shapex) = (0u32, shape);
            loop {
                m += if top { self.t.top_move[shapex] } else { self.t.bottom_move[shapex] };
                shapex = (m >> 4) as usize;
                m &= 0xf;
                if m >= limit {
                    break;
                }
                let prun = self.t.shape_prun[shapex];
                if i32::from(prun) > maxl {
                    break;
                }
                if i32::from(prun) < maxl {
                    self.moves[depth] = sign * m as i32;
                    if self.phase1(shapex, prun, maxl - 1, depth + 1, last) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn init_phase2(&mut self, movelen1: usize) -> bool {
        let mut d = self.cube;
        for &m in &self.moves[..movelen1] {
            d.do_move(m);
        }
        let (edge, corner, top_first, bot_first, ml) = d.square();
        let prun = self.t.sq_prun[edge << 1 | ml].max(self.t.sq_prun[corner << 1 | ml]) as usize;
        for i in prun..self.maxlen2 {
            if self.phase2(edge, corner, top_first, bot_first, ml, i as i32, movelen1, 0) {
                self.solution = Some(self.moves[..movelen1 + i].to_vec());
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn phase2(&mut self, edge: usize, corner: usize, top_first: bool, bot_first: bool, ml: usize, maxl: i32, depth: usize, lm: i32) -> bool {
        let t = self.t;
        let prun = |perm: usize, ml: usize| i32::from(t.sq_prun[perm << 1 | ml]);
        if maxl == 0 && !top_first && bot_first {
            return true;
        }
        if lm != 0 && top_first == bot_first {
            let (edgex, cornerx) = (usize::from(t.sq_twist[edge]), usize::from(t.sq_twist[corner]));
            if prun(edgex, 1 - ml) < maxl && prun(cornerx, 1 - ml) < maxl {
                self.moves[depth] = 0;
                if self.phase2(edgex, cornerx, top_first, bot_first, 1 - ml, maxl - 1, depth + 1, 0) {
                    return true;
                }
            }
        }
        for (table, sign, last) in [(&t.sq_top, 1, 1), (&t.sq_bottom, -1, 2)] {
            if lm > last - 1 {
                continue;
            }
            let first = if sign < 0 { bot_first } else { top_first };
            let mut firstx = !first;
            let mut edgex = if firstx { usize::from(table[edge]) } else { edge };
            let mut cornerx = if firstx { corner } else { usize::from(table[corner]) };
            let mut m = if firstx { 1 } else { 2 };
            let mut prun1 = prun(edgex, ml);
            let mut prun2 = prun(cornerx, ml);
            let limit = if sign > 0 || maxl <= 6 { 12 } else { 6 };
            while m < limit && prun1 <= maxl {
                if prun1 < maxl && prun2 < maxl {
                    self.moves[depth] = sign * m;
                    let found = if sign > 0 {
                        self.phase2(edgex, cornerx, firstx, bot_first, ml, maxl - 1, depth + 1, 1)
                    } else {
                        self.phase2(edgex, cornerx, top_first, firstx, ml, maxl - 1, depth + 1, 2)
                    };
                    if found {
                        return true;
                    }
                }
                firstx = !firstx;
                if firstx {
                    edgex = usize::from(table[edgex]);
                    prun1 = prun(edgex, ml);
                    m += 1;
                } else {
                    cornerx = usize::from(table[cornerx]);
                    prun2 = prun(cornerx, ml);
                    m += 2;
                }
            }
        }
        false
    }
}

/// Soluzione di uno stato (mosse come in [`FullCube::do_move`]).
pub fn solve(cube: &FullCube) -> Vec<i32> {
    let t = tables();
    let mut solver = Solver { t, cube: *cube, moves: [0; 100], maxlen2: 0, solution: None };
    let shape = cube.shape_idx(t);
    let prun = t.shape_prun[shape];
    let mut length1 = i32::from(prun);
    while length1 < 100 {
        solver.maxlen2 = (31 - length1).clamp(0, 17) as usize;
        if solver.phase1(shape, prun, length1, 0, -1) {
            break;
        }
        length1 += 1;
    }
    solver.solution.unwrap_or_default()
}

/// Mosse di [`FullCube::do_move`] nel formato WCA: "(1,0) / (-3,3) / ...".
pub fn moves_to_string(moves: &[i32]) -> String {
    let pair = |top: i32, bottom: i32| format!("({},{})", norm_turn(top.into()), norm_turn(bottom.into()));
    let mut parts = Vec::new();
    let (mut top, mut bottom) = (0, 0);
    for &m in moves {
        if m > 0 {
            top += m;
        } else if m < 0 {
            bottom -= m;
        } else {
            parts.push(if top % 12 != 0 || bottom % 12 != 0 { format!("{} /", pair(top, bottom)) } else { "/".to_owned() });
            (top, bottom) = (0, 0);
        }
    }
    if top % 12 != 0 || bottom % 12 != 0 {
        parts.push(pair(top, bottom));
    }
    parts.join(" ")
}

pub fn invert_moves(moves: &[i32]) -> Vec<i32> {
    moves.iter().rev().map(|&m| if m > 0 { 12 - m } else if m < 0 { -12 - m } else { 0 }).collect()
}

pub fn scramble<R: Rng + ?Sized>(rng: &mut R) -> String {
    moves_to_string(&invert_moves(&solve(&random_cube(rng))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mosse_e_formato() {
        let mut c = FullCube::default();
        for m in [1, 0, -3, 0, 5, -2, 0] {
            c.do_move(m);
        }
        let back = invert_moves(&[1, 0, -3, 0, 5, -2, 0]);
        for m in back {
            c.do_move(m);
        }
        assert_eq!(c, FullCube::default());
        assert_eq!(moves_to_string(&[1, 0, -3, 0, 5, -2, 0]), "(1,0) / (0,3) / (5,2) /");
        assert_eq!(moves_to_string(&[0, 0, 7, -9]), "/ / (-5,-3)");
        assert_eq!(moves_to_string(&[]), "");
        assert_eq!(get8perm(&set8perm(12345)), 12345);
    }

    #[test]
    fn la_soluzione_risolve() {
        use la_puzzles::rng::SeededRng;
        let mut rng = SeededRng::new(11);
        for _ in 0..40 {
            let start = random_cube(&mut rng);
            assert_eq!(start.pieces().len(), 16);
            let sol = solve(&start);
            let mut c = start;
            for &m in &sol {
                c.do_move(m);
            }
            // risolto: forma quadrata, pezzi in ordine, strato centrale dritto
            assert_eq!(c.square(), (0, 0, false, true, 0));
            assert!(sol.len() <= 31);
            // lo scramble (la soluzione al contrario) porta dal risolto allo stato estratto
            let mut back = FullCube::default();
            for m in invert_moves(&sol) {
                back.do_move(m);
            }
            assert_eq!(back, start);
        }
        assert_eq!(solve(&FullCube::default()), Vec::<i32>::new());
    }
}
