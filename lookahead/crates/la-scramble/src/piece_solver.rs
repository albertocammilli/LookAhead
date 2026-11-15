//! Risolutore generico a tabella di distanza completa per i puzzle piccoli.
//!
//! Le coordinate dei pezzi si ricavano dal modello geometrico (`la_puzzles::geometry`): così
//! le mosse del risolutore sono per costruzione le stesse che si disegnano a schermo.
//!
//! Lo spazio degli stati è il prodotto di "proiezioni" (permutazione e orientamento per ogni
//! classe di pezzi). Una visita in ampiezza calcola la distanza esatta di ogni stato dal
//! risolto (2x2: 3.674.160 stati, Pyraminx senza punte: 933.120, Skewb: 3.149.280). Gli stati
//! sono numerati nell'ordine in cui li scopre la visita, lo stesso dell'app Python: lo stesso
//! numero è lo stesso stato.

use std::collections::{HashMap, VecDeque};

use la_puzzles::geometry::GeoPuzzle;
use la_puzzles::rng::Rng;

pub const UNREACHED: u8 = 255;

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn scaled(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn minus(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(a: V3) -> V3 {
    scaled(a, 1.0 / dot(a, a).sqrt())
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Gli adesivi di ogni pezzo: stanno dalla stessa parte di tutti i piani di taglio.
fn group_pieces(puzzle: &GeoPuzzle) -> Vec<Vec<usize>> {
    let mut keys: Vec<Vec<bool>> = Vec::new();
    let mut pieces: Vec<Vec<usize>> = Vec::new();
    for (i, sticker) in puzzle.stickers.iter().enumerate() {
        let key: Vec<bool> = puzzle.cut_planes.iter().map(|&(n, d)| dot(n, sticker.center) - d > 0.0).collect();
        match keys.iter().position(|k| *k == key) {
            Some(at) => pieces[at].push(i),
            None => {
                keys.push(key);
                pieces.push(vec![i]);
            }
        }
    }
    for piece in &mut pieces {
        if piece.len() == 3 {
            *piece = cyclic_order(puzzle, piece);
        }
    }
    pieces
}

/// Gli adesivi di un pezzo in senso orario visto dall'esterno, a partire dal primo.
fn cyclic_order(puzzle: &GeoPuzzle, stickers: &[usize]) -> Vec<usize> {
    let centers: Vec<V3> = stickers.iter().map(|&i| puzzle.stickers[i].center).collect();
    let sum = centers.iter().fold([0.0; 3], |acc, c| [acc[0] + c[0], acc[1] + c[1], acc[2] + c[2]]);
    let axis = unit(sum);
    let flat = |c: V3| minus(c, scaled(axis, dot(c, axis)));
    let reference = unit(flat(centers[0]));
    let other = cross(axis, reference);
    let angle = |c: V3| {
        let v = flat(c);
        (-dot(v, other).atan2(dot(v, reference))).rem_euclid(std::f64::consts::TAU)
    };
    // il primo adesivo è il riferimento (angolo zero): si ordinano solo gli altri due
    let mut rest: Vec<usize> = (1..stickers.len()).collect();
    rest.sort_by(|&a, &b| angle(centers[a]).total_cmp(&angle(centers[b])));
    std::iter::once(0).chain(rest).map(|k| stickers[k]).collect()
}

/// Una coordinata dello stato: permutazione o orientamento dei pezzi di una grandezza.
struct Projection {
    perm: bool,
    /// Adesivi per pezzo.
    size: usize,
    /// I pezzi (indici in `pieces`) che ne fanno parte.
    slots: Vec<usize>,
    /// Stato (un valore per pezzo) → numero.
    index: HashMap<Vec<u8>, u32>,
    /// `table[mossa][stato]`.
    tables: Vec<Vec<u32>>,
    count: usize,
    mult: usize,
}

/// Tabella di distanza esatta sullo spazio di stati raggiungibile con i generatori dati
/// (per esempio U, R, F per il 2x2).
pub struct PieceSolver {
    pub move_names: Vec<String>,
    move_gen: Vec<usize>,
    move_pow: Vec<usize>,
    n_gen: usize,
    order: usize,
    pieces: Vec<Vec<usize>>,
    /// Adesivo → (pezzo, posto nel pezzo).
    sticker_piece: Vec<(usize, usize)>,
    projections: Vec<Projection>,
    pub size: usize,
    dist: Vec<u8>,
}

impl PieceSolver {
    /// `order`: quante volte va ripetuto un generatore per tornare all'inizio (4 per i cubi,
    /// 3 per Pyraminx e Skewb). `exclude`: i pezzi (per i loro adesivi) da lasciare fuori.
    pub fn new(puzzle: &GeoPuzzle, generators: &[&str], order: usize, exclude: &dyn Fn(&[usize]) -> bool) -> PieceSolver {
        // elenco delle mosse: per ogni generatore le potenze 1..order-1
        let mut move_names = Vec::new();
        let mut move_gen = Vec::new();
        let mut move_pow = Vec::new();
        for (gi, g) in generators.iter().enumerate() {
            for p in 1..order {
                let suffix = match (order, p) {
                    (4, 2) => "2",
                    (4, 3) | (3, 2) => "'",
                    _ => "",
                };
                move_names.push(format!("{g}{suffix}"));
                move_gen.push(gi);
                move_pow.push(p);
            }
        }
        let pieces = group_pieces(puzzle);
        let mut sticker_piece = vec![(0, 0); puzzle.len()];
        for (pi, stickers) in pieces.iter().enumerate() {
            for (k, &s) in stickers.iter().enumerate() {
                sticker_piece[s] = (pi, k);
            }
        }
        // azione di ogni generatore sui pezzi: il pezzo s va al posto t girato di r
        let gen_maps: Vec<Vec<(usize, usize)>> = generators
            .iter()
            .map(|g| {
                let perm = puzzle.perm(g).unwrap_or_else(|| panic!("mossa sconosciuta: {g}"));
                pieces
                    .iter()
                    .map(|stickers| {
                        let (t, r) = sticker_piece[usize::from(perm[stickers[0]])];
                        let k = stickers.len();
                        for (i, &s) in stickers.iter().enumerate() {
                            assert_eq!(sticker_piece[usize::from(perm[s])], (t, (i + r) % k), "pezzo non rigido");
                        }
                        (t, r)
                    })
                    .collect()
            })
            .collect();
        let active: Vec<usize> = (0..pieces.len())
            .filter(|&pi| gen_maps.iter().any(|m| m[pi] != (pi, 0)) && !exclude(&pieces[pi]))
            .collect();
        let mut sizes: Vec<usize> = active.iter().map(|&pi| pieces[pi].len()).collect();
        sizes.sort_unstable();
        sizes.dedup();
        let mut projections = Vec::new();
        for size in sizes {
            let slots: Vec<usize> = active.iter().copied().filter(|&pi| pieces[pi].len() == size).collect();
            projections.push(Self::projection(true, size, slots.clone(), &gen_maps, &move_gen, &move_pow));
            if size > 1 {
                projections.push(Self::projection(false, size, slots, &gen_maps, &move_gen, &move_pow));
            }
        }
        // moltiplicatori della numerazione a basi miste
        let mut acc = 1;
        for p in projections.iter_mut().rev() {
            p.mult = acc;
            acc *= p.count;
        }
        let mut solver = PieceSolver {
            move_names,
            move_gen,
            move_pow,
            n_gen: generators.len(),
            order,
            pieces,
            sticker_piece,
            projections,
            size: acc,
            dist: Vec::new(),
        };
        solver.dist = solver.bfs();
        solver
    }

    fn projection(
        perm: bool,
        size: usize,
        slots: Vec<usize>,
        gen_maps: &[Vec<(usize, usize)>],
        move_gen: &[usize],
        move_pow: &[usize],
    ) -> Projection {
        let pos: HashMap<usize, usize> = slots.iter().enumerate().map(|(i, &pi)| (pi, i)).collect();
        let act = |state: &[u8], gm: &[(usize, usize)]| {
            let mut new = vec![0u8; slots.len()];
            for (i, &pi) in slots.iter().enumerate() {
                let (t, r) = gm[pi];
                new[pos[&t]] = if perm { state[i] } else { ((usize::from(state[i]) + r) % size) as u8 };
            }
            new
        };
        let start: Vec<u8> = if perm { (0..slots.len() as u8).collect() } else { vec![0; slots.len()] };
        let mut index: HashMap<Vec<u8>, u32> = HashMap::from([(start.clone(), 0)]);
        let mut states = vec![start.clone()];
        let mut queue = VecDeque::from([start]);
        while let Some(s) = queue.pop_front() {
            for gm in gen_maps {
                let ns = act(&s, gm);
                if !index.contains_key(&ns) {
                    index.insert(ns.clone(), states.len() as u32);
                    states.push(ns.clone());
                    queue.push_back(ns);
                }
            }
        }
        let gen_tables: Vec<Vec<u32>> = gen_maps.iter().map(|gm| states.iter().map(|s| index[&act(s, gm)]).collect()).collect();
        let tables = move_gen
            .iter()
            .zip(move_pow)
            .map(|(&g, &p)| {
                let mut t: Vec<u32> = (0..states.len() as u32).collect();
                for _ in 0..p {
                    t = t.iter().map(|&x| gen_tables[g][x as usize]).collect();
                }
                t
            })
            .collect();
        Projection { perm, size, slots, index, tables, count: states.len(), mult: 1 }
    }

    fn bfs(&self) -> Vec<u8> {
        let mut dist = vec![UNREACHED; self.size];
        dist[0] = 0;
        let mut frontier = vec![0usize];
        let mut depth = 0u8;
        let mut comps = vec![0usize; self.projections.len()];
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for &idx in &frontier {
                let mut rest = idx;
                for (c, p) in comps.iter_mut().zip(&self.projections) {
                    *c = rest / p.mult;
                    rest %= p.mult;
                }
                for m in 0..self.move_names.len() {
                    let to: usize = self.projections.iter().zip(&comps).map(|(p, &c)| p.tables[m][c] as usize * p.mult).sum();
                    if dist[to] == UNREACHED {
                        dist[to] = depth + 1;
                        next.push(to);
                    }
                }
            }
            depth += 1;
            frontier = next;
        }
        dist
    }

    pub fn n_moves(&self) -> usize {
        self.move_names.len()
    }

    /// Il generatore (faccia o asse) di una mossa.
    pub fn move_gen(&self, m: usize) -> usize {
        self.move_gen[m]
    }

    /// Lo stato dopo la mossa `m`.
    pub fn apply(&self, mut idx: usize, m: usize) -> usize {
        let mut out = 0;
        for p in &self.projections {
            out += p.tables[m][idx / p.mult] as usize * p.mult;
            idx %= p.mult;
        }
        out
    }

    /// Mosse che servono per risolvere lo stato ([`UNREACHED`] se non si può raggiungere).
    pub fn distance(&self, idx: usize) -> u8 {
        self.dist[idx]
    }

    /// Quanti stati ci sono a ogni distanza.
    pub fn histogram(&self) -> Vec<usize> {
        let deepest = self.dist.iter().copied().filter(|&d| d != UNREACHED).max().unwrap_or(0);
        let mut counts = vec![0; usize::from(deepest) + 1];
        for &d in &self.dist {
            if d != UNREACHED {
                counts[usize::from(d)] += 1;
            }
        }
        counts
    }

    /// Uno stato raggiungibile a caso, tutti con la stessa probabilità.
    pub fn random_state<R: Rng + ?Sized>(&self, rng: &mut R) -> usize {
        loop {
            let idx = rng.below(self.size);
            if self.dist[idx] != UNREACHED {
                return idx;
            }
        }
    }

    /// Numero dello stato a partire da una permutazione di adesivi:
    /// `pstate[posizione]` = adesivo originale che ora si trova lì. `None` se non è uno stato
    /// del puzzle.
    pub fn index_from_sticker_perm(&self, pstate: &[usize]) -> Option<usize> {
        let mut out = 0;
        for p in &self.projections {
            let mut vals = Vec::with_capacity(p.slots.len());
            for &pi in &p.slots {
                let first = self.pieces[pi][0];
                let (orig_piece, k) = self.sticker_piece[*pstate.get(first)?];
                vals.push(if p.perm {
                    p.slots.iter().position(|&s| s == orig_piece)? as u8
                } else {
                    // il pezzo ha l'adesivo 0 nel posto (-k) dello slot
                    ((p.size - k % p.size) % p.size) as u8
                });
            }
            out += *p.index.get(&vals)? as usize * p.mult;
        }
        Some(out)
    }

    /// Il nome della mossa che annulla `m`.
    pub fn inverse_name(&self, m: usize) -> &str {
        let (g, inv) = (self.move_gen[m], self.order - self.move_pow[m]);
        let k = (0..self.n_moves()).find(|&k| self.move_gen[k] == g && self.move_pow[k] == inv).expect("mossa inversa");
        &self.move_names[k]
    }

    /// Soluzione di esattamente `length` mosse, con l'ordine delle mosse casuale come in
    /// TNoodle (Pyraminx: si parte da una mossa a caso; Skewb, `axis_mode`: da un asse a
    /// caso, poi X prima di X').
    pub fn search_exact<R: Rng + ?Sized>(&self, idx: usize, length: usize, rng: &mut R, axis_mode: bool) -> Option<Vec<usize>> {
        let mut sol = Vec::with_capacity(length);
        self.search(idx, length, None, rng, axis_mode, &mut sol).then_some(sol)
    }

    fn search<R: Rng + ?Sized>(
        &self,
        state: usize,
        rem: usize,
        last_gen: Option<usize>,
        rng: &mut R,
        axis_mode: bool,
        sol: &mut Vec<usize>,
    ) -> bool {
        if rem == 0 {
            return state == 0;
        }
        if usize::from(self.dist[state]) > rem {
            return false;
        }
        let n = self.n_moves();
        let per_gen = self.order - 1;
        let off = rng.below(if axis_mode { self.n_gen } else { n });
        for k in 0..n {
            let m = if axis_mode { ((k / per_gen + off) % self.n_gen) * per_gen + k % per_gen } else { (k + off) % n };
            if Some(self.move_gen[m]) == last_gen {
                continue;
            }
            let next = self.apply(state, m);
            if usize::from(self.dist[next]) > rem - 1 {
                continue;
            }
            sol.push(m);
            if self.search(next, rem - 1, Some(self.move_gen[m]), rng, axis_mode, sol) {
                return true;
            }
            sol.pop();
        }
        false
    }
}
