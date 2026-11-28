//! Scrambler random-state del 3x3 (algoritmo a due fasi di Kociemba).
//!
//! Come TNoodle (ThreeByThreeCubePuzzle + min2phase):
//! - stato casuale uniforme (permutazioni con la stessa parità, orientamenti a somma zero);
//! - scartati gli stati risolvibili in meno di 2 mosse (regolamento 4b3);
//! - scramble = soluzione invertita, al massimo 21 mosse; trovata una soluzione valida la
//!   ricerca prosegue per un tempo minimo cercandone di più corte.
//!
//! Per il 3BLD si aggiunge una delle 24 orientazioni con mosse wide, impedendo che l'ultima
//! mossa dello scramble sia sullo stesso asse della prima mossa di orientazione.
//!
//! Coordinate e tabelle sono quelle dell'app Python (stessi indici: lo verificano i dati
//! d'oro); la ricerca invece è una visita in profondità un nodo alla volta, che in Rust è
//! più veloce dei blocchi di numpy. Le tabelle si costruiscono in memoria al primo uso
//! (qualche decimo di secondo): non serve più salvarle su disco.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use la_puzzles::cubie::{CubieCube, N_MOVES, SOLVED, invert_moves, move_cubes, moves_to_string};
use la_puzzles::rng::{Rng, choice};

/// U U2 U' R2 F2 D D2 D' L2 B2: le mosse che restano nel sottogruppo della fase 2.
pub const PHASE2_MOVES: [usize; 10] = [0, 1, 2, 4, 7, 9, 10, 11, 13, 16];
/// Ultima mossa ammessa in fase 1: un quarto di giro di R, L, F o B.
const QUARTER_RLFB: [usize; 8] = [3, 5, 6, 8, 12, 14, 15, 17];

pub const N_TWIST: usize = 2187;
pub const N_FLIP: usize = 2048;
pub const N_SLICE: usize = 495;
pub const N_COMBO: usize = 11880;
pub const N_PERM8: usize = 40320;
const UNREACHED: u8 = 255;
const NO_PERM: u16 = u16::MAX;

/// Lunghezza massima di uno scramble, come TNoodle.
pub const MAX_LENGTH: usize = 21;
/// Per quanto si cerca una soluzione più corta dopo la prima. Misurato su 300 stati
/// (`cargo run --release -p la-scramble --example velocita_scramble`): prima soluzione 20,8 mosse in
/// 7 ms; 25 ms: 20,2 mosse; 100 ms: 20,0; 200 ms: 19,9. L'app Python, con 200 ms, dà 19,8
/// mosse in 305 ms a scramble. Limitare la profondità della fase 2 non aiuta (provato).
pub const TIME_MIN: Duration = Duration::from_millis(25);

// -- coordinate --------------------------------------------------------------------------------

fn binom(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    (0..k).fold(1, |acc, i| acc * (n - i) / (i + 1))
}

/// Numero d'ordine di una permutazione (codice di Lehmer).
pub fn perm_rank(p: &[u8]) -> usize {
    let n = p.len();
    let mut r = 0;
    for i in 0..n {
        let smaller = p[i + 1..].iter().filter(|&&v| v < p[i]).count();
        r = r * (n - i) + smaller;
    }
    r
}

/// La permutazione con il numero d'ordine `r` (il contrario di [`perm_rank`]).
pub fn perm_unrank(n: usize, mut r: usize) -> Vec<u8> {
    let mut digits = vec![0usize; n];
    for i in (0..n).rev() {
        digits[i] = r % (n - i);
        r /= n - i;
    }
    let mut left: Vec<u8> = (0..n as u8).collect();
    digits.into_iter().map(|d| left.remove(d)).collect()
}

pub fn twist_of(co: &[u8; 8]) -> usize {
    co[..7].iter().fold(0, |r, &o| 3 * r + usize::from(o))
}

pub fn flip_of(eo: &[u8; 12]) -> usize {
    eo[..11].iter().fold(0, |r, &o| 2 * r + usize::from(o))
}

/// Posizione e ordine dei 4 spigoli `first..first+4` (0..11880).
pub fn combo_coord(ep: &[u8; 12], first: u8) -> usize {
    let mut comb = 0;
    let mut order = [0u8; 4];
    let mut found = 0;
    // le posizioni dalla più alta: q = 11 - posizione cresce, e il k-esimo q pesa C(q, k + 1)
    for j in (0..12).rev() {
        if ep[j] >= first && ep[j] < first + 4 {
            comb += binom(11 - j, found + 1);
            found += 1;
        }
    }
    let mut at = 0;
    for &e in ep {
        if e >= first && e < first + 4 {
            order[at] = e - first;
            at += 1;
        }
    }
    comb * 24 + perm_rank(&order)
}

/// Le coordinate di un cubo usate dalla ricerca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coords {
    pub tw: usize,
    pub fl: usize,
    /// Spigoli dello strato centrale: posizione × 24 + ordine.
    pub ss: usize,
    pub ue: usize,
    pub de: usize,
    pub cp: usize,
}

impl Coords {
    pub fn of(cc: &CubieCube) -> Coords {
        Coords {
            tw: twist_of(&cc.co),
            fl: flip_of(&cc.eo),
            ss: combo_coord(&cc.ep, 8),
            ue: combo_coord(&cc.ep, 0),
            de: combo_coord(&cc.ep, 4),
            cp: perm_rank(&cc.cp),
        }
    }
}

// -- tabelle -----------------------------------------------------------------------------------

/// Tabelle delle mosse e delle distanze minime (pruning).
pub struct Tables {
    tw_mv: Vec<u16>,
    fl_mv: Vec<u16>,
    ss_mv: Vec<u16>,
    ue_mv: Vec<u16>,
    de_mv: Vec<u16>,
    cp_mv: Vec<u16>,
    /// Permutazione degli 8 spigoli U/D con le sole mosse di fase 2.
    ud_mv2: Vec<u16>,
    /// (spigoli U, ordine degli spigoli D) → permutazione U/D.
    ud_merge: Vec<u16>,
    sl_mv: Vec<u16>,
    sp_mv2: [[u8; 10]; 24],
    cp_mv2: Vec<u16>,
    p_ts: Vec<u8>,
    p_fs: Vec<u8>,
    p_tf: Vec<u8>,
    p_cs: Vec<u8>,
    p_es: Vec<u8>,
}

/// Distanza esatta sul prodotto di due coordinate, in ampiezza dallo stato risolto.
fn bfs(n_a: usize, n_b: usize, n_moves: usize, step: impl Fn(usize, usize, usize) -> (usize, usize)) -> Vec<u8> {
    let mut dist = vec![UNREACHED; n_a * n_b];
    dist[0] = 0;
    let mut frontier = vec![0u32];
    let mut depth = 0u8;
    while !frontier.is_empty() {
        let mut next = Vec::new();
        for &idx in &frontier {
            let (a, b) = (idx as usize / n_b, idx as usize % n_b);
            for k in 0..n_moves {
                let (na, nb) = step(a, b, k);
                let to = na * n_b + nb;
                if dist[to] == UNREACHED {
                    dist[to] = depth + 1;
                    next.push(to as u32);
                }
            }
        }
        depth += 1;
        frontier = next;
    }
    dist
}

impl Tables {
    fn build() -> Tables {
        let moves = move_cubes();
        // twist
        let mut tw_mv = vec![0u16; N_TWIST * N_MOVES];
        for t in 0..N_TWIST {
            let mut co = [0u8; 8];
            let mut rest = t;
            for i in (0..7).rev() {
                co[i] = (rest % 3) as u8;
                rest /= 3;
            }
            co[7] = ((3 - co[..7].iter().map(|&o| usize::from(o)).sum::<usize>() % 3) % 3) as u8;
            for (m, mv) in moves.iter().enumerate() {
                let mut new = [0u8; 8];
                for i in 0..8 {
                    new[i] = (co[usize::from(mv.cp[i])] + mv.co[i]) % 3;
                }
                tw_mv[t * N_MOVES + m] = twist_of(&new) as u16;
            }
        }
        // flip
        let mut fl_mv = vec![0u16; N_FLIP * N_MOVES];
        for f in 0..N_FLIP {
            let mut eo = [0u8; 12];
            for i in 0..11 {
                eo[i] = ((f >> (10 - i)) & 1) as u8;
            }
            eo[11] = (eo[..11].iter().map(|&o| usize::from(o)).sum::<usize>() % 2) as u8;
            for (m, mv) in moves.iter().enumerate() {
                let mut new = [0u8; 12];
                for i in 0..12 {
                    new[i] = (eo[usize::from(mv.ep[i])] + mv.eo[i]) % 2;
                }
                fl_mv[f * N_MOVES + m] = flip_of(&new) as u16;
            }
        }
        // posizione + ordine di 4 spigoli (strato centrale, U, D)
        let combo_table = |first: u8| {
            let mut table = vec![0u16; N_COMBO * N_MOVES];
            let mut seen = 0;
            for a in 0..12 {
                for b in a + 1..12 {
                    for c in b + 1..12 {
                        for d in c + 1..12 {
                            for order in 0..24 {
                                let perm = perm_unrank(4, order);
                                let mut s = [255u8; 12];
                                for (&p, &o) in [a, b, c, d].iter().zip(&perm) {
                                    s[p] = first + o;
                                }
                                let coord = combo_coord(&s, first);
                                for (m, mv) in moves.iter().enumerate() {
                                    let mut new = [255u8; 12];
                                    for i in 0..12 {
                                        new[i] = s[usize::from(mv.ep[i])];
                                    }
                                    table[coord * N_MOVES + m] = combo_coord(&new, first) as u16;
                                }
                                seen += 1;
                            }
                        }
                    }
                }
            }
            assert_eq!(seen, N_COMBO);
            table
        };
        let ss_mv = combo_table(8);
        let ue_mv = combo_table(0);
        let de_mv = combo_table(4);
        // permutazione degli angoli, e degli 8 spigoli U/D con le mosse di fase 2
        let mut cp_mv = vec![0u16; N_PERM8 * N_MOVES];
        let mut ud_mv2 = vec![0u16; N_PERM8 * PHASE2_MOVES.len()];
        let mut ud_merge = vec![NO_PERM; N_COMBO * 24];
        for r in 0..N_PERM8 {
            let p = perm_unrank(8, r);
            let mut new = [0u8; 8];
            for (m, mv) in moves.iter().enumerate() {
                for i in 0..8 {
                    new[i] = p[usize::from(mv.cp[i])];
                }
                cp_mv[r * N_MOVES + m] = perm_rank(&new) as u16;
            }
            for (k, &m) in PHASE2_MOVES.iter().enumerate() {
                for i in 0..8 {
                    new[i] = p[usize::from(moves[m].ep[i])];
                }
                ud_mv2[r * PHASE2_MOVES.len() + k] = perm_rank(&new) as u16;
            }
            let mut full = SOLVED.ep;
            full[..8].copy_from_slice(&p);
            ud_merge[combo_coord(&full, 0) * 24 + combo_coord(&full, 4) % 24] = r as u16;
        }
        let sl_mv: Vec<u16> = (0..N_SLICE * N_MOVES).map(|i| ss_mv[(i / N_MOVES) * 24 * N_MOVES + i % N_MOVES] / 24).collect();
        let mut sp_mv2 = [[0u8; 10]; 24];
        for (sp, row) in sp_mv2.iter_mut().enumerate() {
            for (k, &m) in PHASE2_MOVES.iter().enumerate() {
                row[k] = ss_mv[sp * N_MOVES + m] as u8;
            }
        }
        let cp_mv2: Vec<u16> =
            (0..N_PERM8 * PHASE2_MOVES.len()).map(|i| cp_mv[(i / 10) * N_MOVES + PHASE2_MOVES[i % 10]]).collect();
        // distanze
        let at = |table: &[u16], row: usize, m: usize, width: usize| usize::from(table[row * width + m]);
        let p_ts = bfs(N_TWIST, N_SLICE, N_MOVES, |a, b, m| (at(&tw_mv, a, m, N_MOVES), at(&sl_mv, b, m, N_MOVES)));
        let p_fs = bfs(N_FLIP, N_SLICE, N_MOVES, |a, b, m| (at(&fl_mv, a, m, N_MOVES), at(&sl_mv, b, m, N_MOVES)));
        let p_tf = bfs(N_TWIST, N_FLIP, N_MOVES, |a, b, m| (at(&tw_mv, a, m, N_MOVES), at(&fl_mv, b, m, N_MOVES)));
        let p_cs = bfs(N_PERM8, 24, 10, |a, b, k| (at(&cp_mv2, a, k, 10), usize::from(sp_mv2[b][k])));
        let p_es = bfs(N_PERM8, 24, 10, |a, b, k| (at(&ud_mv2, a, k, 10), usize::from(sp_mv2[b][k])));
        Tables { tw_mv, fl_mv, ss_mv, ue_mv, de_mv, cp_mv, ud_mv2, ud_merge, sl_mv, sp_mv2, cp_mv2, p_ts, p_fs, p_tf, p_cs, p_es }
    }

    /// Le coordinate dopo una mossa (0..18).
    pub fn apply(&self, c: &Coords, m: usize) -> Coords {
        Coords {
            tw: usize::from(self.tw_mv[c.tw * N_MOVES + m]),
            fl: usize::from(self.fl_mv[c.fl * N_MOVES + m]),
            ss: usize::from(self.ss_mv[c.ss * N_MOVES + m]),
            ue: usize::from(self.ue_mv[c.ue * N_MOVES + m]),
            de: usize::from(self.de_mv[c.de * N_MOVES + m]),
            cp: usize::from(self.cp_mv[c.cp * N_MOVES + m]),
        }
    }

    /// Le tre distanze minime della fase 1: (twist, strato), (flip, strato), (twist, flip).
    pub fn prune1(&self, c: &Coords) -> [u8; 3] {
        let sl = c.ss / 24;
        [self.p_ts[c.tw * N_SLICE + sl], self.p_fs[c.fl * N_SLICE + sl], self.p_tf[c.tw * N_FLIP + c.fl]]
    }

    fn h1(&self, tw: usize, fl: usize, sl: usize) -> u8 {
        self.p_ts[tw * N_SLICE + sl].max(self.p_fs[fl * N_SLICE + sl]).max(self.p_tf[tw * N_FLIP + fl])
    }

    /// Permutazione degli spigoli U/D di uno stato già nel sottogruppo della fase 2.
    pub fn ud_perm(&self, c: &Coords) -> Option<usize> {
        Some(usize::from(self.ud_merge[c.ue * 24 + c.de % 24])).filter(|&v| v != usize::from(NO_PERM))
    }

    /// Le due distanze minime della fase 2: (angoli, strato) e (spigoli U/D, strato).
    pub fn prune2(&self, cp: usize, ud: usize, sp: usize) -> [u8; 2] {
        [self.p_cs[cp * 24 + sp], self.p_es[ud * 24 + sp]]
    }

    fn h2(&self, cp: usize, ud: usize, sp: usize) -> u8 {
        self.p_cs[cp * 24 + sp].max(self.p_es[ud * 24 + sp])
    }

    /// Quanti stati ci sono a ogni distanza in ognuna delle cinque tabelle (per i test).
    pub fn histograms(&self) -> [Vec<usize>; 5] {
        [&self.p_ts, &self.p_fs, &self.p_tf, &self.p_cs, &self.p_es].map(|table| {
            let mut counts = vec![0usize; usize::from(*table.iter().max().unwrap_or(&0)) + 1];
            for &d in table.iter() {
                counts[usize::from(d)] += 1;
            }
            counts
        })
    }
}

/// Le tabelle, costruite la prima volta che servono.
pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(Tables::build)
}

// -- vincoli di sequenza -----------------------------------------------------------------------

/// La mossa `m` può seguire `last`: niente due mosse sulla stessa faccia; per facce opposte
/// si ammette solo l'ordine U-D, R-L, F-B (evita doppioni come D U = U D).
fn allowed(last: Option<usize>, m: usize) -> bool {
    let Some(last) = last else { return true };
    let (f, lf) = (m / 3, last / 3);
    !(f == lf || (f < 3 && lf == f + 3))
}

// -- ricerca -----------------------------------------------------------------------------------

/// Per ogni ultima mossa (18 = nessuna) le mosse che possono seguirla, un bit per mossa.
const fn allowed_masks() -> [u32; N_MOVES + 1] {
    let mut masks = [0u32; N_MOVES + 1];
    let mut last = 0;
    while last <= N_MOVES {
        let mut m = 0;
        while m < N_MOVES {
            let (f, lf) = (m / 3, last / 3);
            if last == N_MOVES || !(f == lf || (f < 3 && lf == f + 3)) {
                masks[last] |= 1 << m;
            }
            m += 1;
        }
        last += 1;
    }
    masks
}

const ALLOWED: [u32; N_MOVES + 1] = allowed_masks();
/// Le mosse ammesse come ultima della fase 1.
const LAST_MASK: u32 = {
    let mut mask = 0;
    let mut i = 0;
    while i < QUARTER_RLFB.len() {
        mask |= 1 << QUARTER_RLFB[i];
        i += 1;
    }
    mask
};

struct Search<'a> {
    t: &'a Tables,
    /// Le mosse ammesse come prima della soluzione.
    first_mask: u32,
    /// Le mosse ammesse come ultima della soluzione.
    last_mask: u32,
    path: [usize; 40],
    target: usize,
    best: Option<Vec<usize>>,
    started: Instant,
    time_min: Duration,
    /// Finali di fase 1 visti dall'ultimo controllo dell'orologio.
    ends: u32,
    /// Tempo scaduto con una soluzione in mano.
    stop: bool,
    /// Questa lunghezza di fase 1 non può più migliorare la soluzione.
    stop_depth: bool,
}

impl Search<'_> {
    /// Tutte le sequenze di fase 1 lunghe esattamente `d1` a partire dallo stato `c`.
    fn phase1(&mut self, c: Coords, level: usize, d1: usize, last: usize) {
        if level == d1 {
            self.end_of_phase1(&c, d1);
            return;
        }
        let rem = (d1 - level) as u8;
        let mut mask = ALLOWED[last];
        if level == 0 {
            mask &= self.first_mask;
        }
        if rem == 1 {
            mask &= LAST_MASK;
        }
        let sl = c.ss / 24;
        while mask != 0 {
            let m = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let tw = usize::from(self.t.tw_mv[c.tw * N_MOVES + m]);
            let fl = usize::from(self.t.fl_mv[c.fl * N_MOVES + m]);
            let nsl = usize::from(self.t.sl_mv[sl * N_MOVES + m]);
            if self.t.h1(tw, fl, nsl) > rem - 1 {
                continue;
            }
            // le coordinate che servono solo alla fase 2 si aggiornano per i nodi che restano
            let next = Coords {
                tw,
                fl,
                ss: usize::from(self.t.ss_mv[c.ss * N_MOVES + m]),
                ue: usize::from(self.t.ue_mv[c.ue * N_MOVES + m]),
                de: usize::from(self.t.de_mv[c.de * N_MOVES + m]),
                cp: usize::from(self.t.cp_mv[c.cp * N_MOVES + m]),
            };
            self.path[level] = m;
            self.phase1(next, level + 1, d1, m);
            if self.stop || self.stop_depth {
                return;
            }
        }
    }

    fn end_of_phase1(&mut self, c: &Coords, d1: usize) {
        if self.target >= d1 {
            let ud = usize::from(self.t.ud_merge[c.ue * 24 + c.de % 24]);
            let sp = c.ss % 24;
            let budget = self.target - d1;
            let last = d1.checked_sub(1).map(|i| self.path[i]);
            for d2 in usize::from(self.t.h2(c.cp, ud, sp))..=budget {
                if d2 == 0 && d1 > 0 && self.last_mask & (1 << self.path[d1 - 1]) == 0 {
                    continue;
                }
                if self.phase2(c.cp, ud, sp, d2, last, d1, d1) {
                    self.best = Some(self.path[..d1 + d2].to_vec());
                    self.target = (d1 + d2).saturating_sub(1);
                    if d1 + d2 == 0 {
                        self.stop = true;
                    }
                    break;
                }
            }
        }
        // l'orologio si guarda ogni tanto: leggerlo a ogni finale costerebbe più della ricerca
        self.ends += 1;
        if self.best.is_some() && (self.ends >= 256 || self.time_min.is_zero()) {
            self.ends = 0;
            if self.started.elapsed() >= self.time_min {
                self.stop = true;
            }
        }
        if d1 > self.target {
            self.stop_depth = true;
        }
    }

    /// Fase 2 in esattamente `rem` mosse; le mosse finiscono in `path` da `level` in poi.
    fn phase2(&mut self, cp: usize, ud: usize, sp: usize, rem: usize, last: Option<usize>, level: usize, d1: usize) -> bool {
        if rem == 0 {
            return cp == 0 && ud == 0 && sp == 0;
        }
        for (k, &m) in PHASE2_MOVES.iter().enumerate() {
            if !allowed(last, m)
                || (level == 0 && d1 == 0 && self.first_mask & (1 << m) == 0)
                || (rem == 1 && self.last_mask & (1 << m) == 0)
            {
                continue;
            }
            let ncp = usize::from(self.t.cp_mv2[cp * 10 + k]);
            let nud = usize::from(self.t.ud_mv2[ud * 10 + k]);
            let nsp = usize::from(self.t.sp_mv2[sp][k]);
            if usize::from(self.t.h2(ncp, nud, nsp)) > rem - 1 {
                continue;
            }
            self.path[level] = m;
            if self.phase2(ncp, nud, nsp, rem - 1, Some(m), level + 1, d1) {
                return true;
            }
        }
        false
    }
}

fn axis_mask(forbidden: Option<usize>) -> u32 {
    let mut mask = (1u32 << N_MOVES) - 1;
    if let Some(axis) = forbidden {
        for m in (0..N_MOVES).filter(|m| (m / 3) % 3 == axis) {
            mask &= !(1 << m);
        }
    }
    mask
}

/// Soluzione di al massimo `max_len` mosse (0..18), o `None`. Dopo la prima soluzione la
/// ricerca continua finché non è passato `time_min`, cercandone di più corte: con zero si
/// ottiene sempre la prima trovata (lo stesso stato dà la stessa soluzione).
/// `first_axis_forbidden`: asse (0 = U/D, 1 = R/L, 2 = F/B) vietato alla prima mossa.
pub fn solve(cc: &CubieCube, max_len: usize, time_min: Duration, first_axis_forbidden: Option<usize>) -> Option<Vec<usize>> {
    solve_constrained(cc, max_len, time_min, first_axis_forbidden, None)
}

/// Come [`solve`], ma permette di vietare un asse anche all'ultima mossa (usato dall'FMC per
/// evitare cancellazioni sia con il prefisso sia con il suffisso `R' U' F`).
pub fn solve_constrained(
    cc: &CubieCube,
    max_len: usize,
    time_min: Duration,
    first_axis_forbidden: Option<usize>,
    last_axis_forbidden: Option<usize>,
) -> Option<Vec<usize>> {
    let t = tables();
    let root = Coords::of(cc);
    let mut search = Search {
        t,
        first_mask: axis_mask(first_axis_forbidden),
        last_mask: axis_mask(last_axis_forbidden),
        path: [0; 40],
        target: max_len.min(30),
        best: None,
        started: Instant::now(),
        time_min,
        ends: 0,
        stop: false,
        stop_depth: false,
    };
    let mut d1 = usize::from(t.h1(root.tw, root.fl, root.ss / 24));
    while d1 <= search.target && !search.stop {
        search.stop_depth = false;
        search.phase1(root, 0, d1, N_MOVES);
        d1 += 1;
    }
    search.best
}

/// Risolto o a una mossa dal risolto.
pub fn within_one_move(cc: &CubieCube) -> bool {
    cc.is_solved() || move_cubes().iter().any(|m| m == cc)
}

// orientazioni casuali per il 3BLD (CubePuzzle.getRandomOrientationMoves di TNoodle)
const ORI_FIRST: [&str; 6] = ["", "Rw", "Rw2", "Rw'", "Fw", "Fw'"];
const ORI_SECOND: [&str; 4] = ["", "Uw", "Uw2", "Uw'"];

fn random_state_scramble<R: Rng + ?Sized>(rng: &mut R, time_min: Duration, first_axis_forbidden: Option<usize>) -> String {
    loop {
        let cc = CubieCube::random(rng);
        if within_one_move(&cc) {
            continue;
        }
        if let Some(sol) = solve(&cc, MAX_LENGTH, time_min, first_axis_forbidden) {
            return moves_to_string(&invert_moves(&sol));
        }
    }
}

/// Scramble del 3x3 (anche a una mano).
pub fn scramble<R: Rng + ?Sized>(rng: &mut R, time_min: Duration) -> String {
    random_state_scramble(rng, time_min, None)
}

/// Scramble del 3x3 blindfolded: come quello del 3x3, più un'orientazione casuale.
pub fn scramble_bld<R: Rng + ?Sized>(rng: &mut R, time_min: Duration) -> String {
    let first = *choice(rng, &ORI_FIRST);
    let second = *choice(rng, &ORI_SECOND);
    let orient: Vec<&str> = [first, second].into_iter().filter(|m| !m.is_empty()).collect();
    let forbidden = orient.first().map(|m| match m.as_bytes()[0] {
        b'U' => 0,
        b'R' => 1,
        _ => 2,
    });
    let scr = random_state_scramble(rng, time_min, forbidden);
    std::iter::once(scr.as_str()).chain(orient).collect::<Vec<_>>().join(" ")
}

/// Scramble WCA per il 3x3 Fewest Moves (regolamento 4b3e / TNoodle):
/// `R' U' F <parte centrale> R' U' F`, con stato casuale uniforme e senza cancellazioni
/// con il prefisso (niente F/B all'inizio) né con il suffisso (niente R/L alla fine).
pub fn scramble_fmc<R: Rng + ?Sized>(rng: &mut R, time_min: Duration) -> String {
    // R' U' F = [5, 2, 6]; il suo inverso F' U R = [8, 0, 3]
    let pad_inv = SOLVED.apply_moves(&[8, 0, 3]);
    loop {
        let cc = CubieCube::random(rng);
        if within_one_move(&cc) {
            continue;
        }
        let inner = pad_inv.mul(&cc).mul(&pad_inv);
        if within_one_move(&inner) {
            continue;
        }
        // `core = invert(sol)`: `sol[0]` non R/L (asse 1) ⇒ `core.last()` non R/L;
        // `sol.last()` non F/B (asse 2) ⇒ `core[0]` non F/B.
        if let Some(sol) = solve_constrained(&inner, MAX_LENGTH, time_min, Some(1), Some(2)) {
            let core = moves_to_string(&invert_moves(&sol));
            return format!("R' U' F {core} R' U' F");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use la_puzzles::rng::ReplayRng;

    /// Le estrazioni con cui `shuffle` porta la lista ordinata a `target`.
    fn shuffle_draws(target: &[u8]) -> Vec<(usize, f64)> {
        let mut x: Vec<u8> = (0..target.len() as u8).collect();
        let mut draws = Vec::new();
        for i in (1..x.len()).rev() {
            let j = x.iter().position(|&v| v == target[i]).expect("permutazione");
            draws.push((i + 1, j as f64));
            x.swap(i, j);
        }
        draws
    }

    /// Le estrazioni con cui `CubieCube::random` dà proprio `cc`.
    fn cube_draws(cc: &CubieCube) -> Vec<(usize, f64)> {
        let mut draws = shuffle_draws(&cc.cp);
        draws.extend(shuffle_draws(&cc.ep));
        draws.extend(cc.co[..7].iter().map(|&o| (3, f64::from(o))));
        draws.extend(cc.eo[..11].iter().map(|&o| (2, f64::from(o))));
        draws
    }

    #[test]
    fn stati_a_meno_di_due_mosse_scartati() {
        // regolamento 4b3: estratto il cubo risolto, poi uno a una mossa, vale solo il terzo
        let third = SOLVED.apply_moves(&[3, 0, 8, 13, 16, 5, 10]);
        let mut draws = cube_draws(&SOLVED);
        draws.extend(cube_draws(&move_cubes()[4]));
        draws.extend(cube_draws(&third));
        let mut rng = ReplayRng::new(draws);
        assert_eq!(CubieCube::random(&mut ReplayRng::new(cube_draws(&third))), third);
        let scr = scramble(&mut rng, Duration::ZERO);
        assert!(rng.finished(), "i primi due stati non sono stati scartati");
        let moves: Vec<usize> = scr.split(' ').map(|m| la_puzzles::cubie::move_index(m).unwrap()).collect();
        assert_eq!(SOLVED.apply_moves(&moves), third);
    }

    #[test]
    fn permutazioni_e_coordinate() {
        for r in [0, 1, 5, 23, 40319, 12345] {
            assert_eq!(perm_rank(&perm_unrank(8, r)), r);
        }
        assert_eq!(perm_unrank(4, 0), [0, 1, 2, 3]);
        assert_eq!(perm_unrank(4, 23), [3, 2, 1, 0]);
        let c = Coords::of(&SOLVED);
        assert_eq!((c.tw, c.fl, c.ss, c.cp), (0, 0, 0, 0));
        assert_eq!(tables().ud_perm(&c), Some(0));
        assert_eq!(tables().prune1(&c), [0, 0, 0]);
    }

    #[test]
    fn le_tabelle_seguono_il_cubo() {
        let t = tables();
        let mut cc = SOLVED;
        let mut c = Coords::of(&cc);
        for step in 0..300usize {
            let m = (step * 11 + step / 5) % N_MOVES;
            cc = cc.mul(&move_cubes()[m]);
            c = t.apply(&c, m);
            assert_eq!(c, Coords::of(&cc), "dopo {step} mosse");
        }
    }

    #[test]
    fn soluzioni() {
        assert_eq!(solve(&SOLVED, 21, Duration::ZERO, None), Some(Vec::new()));
        let moves = [3, 0, 5, 2, 6, 9, 14, 17, 1, 4, 7, 10, 13, 16, 8, 11, 12, 15];
        let cc = SOLVED.apply_moves(&moves);
        let sol = solve(&cc, 21, Duration::ZERO, None).unwrap();
        assert!(sol.len() <= 21);
        assert!(cc.apply_moves(&sol).is_solved());
        // stessa richiesta, stessa soluzione
        assert_eq!(solve(&cc, 21, Duration::ZERO, None), Some(sol.clone()));
        // cercando più a lungo non peggiora
        let better = solve(&cc, 21, Duration::from_millis(30), None).unwrap();
        assert!(better.len() <= sol.len() && cc.apply_moves(&better).is_solved());
        for axis in 0..3 {
            let sol = solve(&cc, 21, Duration::ZERO, Some(axis)).unwrap();
            assert!(cc.apply_moves(&sol).is_solved());
            assert_ne!((sol[0] / 3) % 3, axis);
        }
        // una mossa sola: la prima soluzione trovata può essere più lunga (R è anche l'inizio
        // di R2), cercando ancora si arriva a quella da una mossa
        assert!(move_cubes()[3].apply_moves(&solve(&move_cubes()[3], 21, Duration::ZERO, None).unwrap()).is_solved());
        assert_eq!(solve(&move_cubes()[3], 21, Duration::from_secs(5), None), Some(vec![5]));
        // l'asse vietato obbliga a girarci attorno
        let around = solve(&move_cubes()[3], 21, Duration::ZERO, Some(1)).unwrap();
        assert!(around.len() > 1 && move_cubes()[3].apply_moves(&around).is_solved());
        // mai due mosse di fila sulla stessa faccia
        assert!(sol.windows(2).all(|w| w[0] / 3 != w[1] / 3));
        assert_eq!(solve(&cc, 5, Duration::ZERO, None), None);
        assert!(within_one_move(&SOLVED) && within_one_move(&move_cubes()[7]) && !within_one_move(&cc));
    }
}
