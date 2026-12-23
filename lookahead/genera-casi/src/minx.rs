//! Megaminx: OLL e PLL complete. Gli stati si enumerano dai pezzi; gli algoritmi si trovano a
//! due lati: si visitano tutte le sequenze fino a D mosse su poche facce, si ordinano per dove
//! mandano i pezzi fuori dall'ultimo strato e due sequenze uguali lì danno un algoritmo
//! `a · b⁻¹` che tocca solo l'ultimo strato. Di ogni caso resta l'algoritmo più comodo.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use la_puzzles::Puzzle;
use la_puzzles::cases::CaseSet;
use la_puzzles::cases_geo as geo;
use la_puzzles::cubie::parity;
use la_puzzles::geometry::get_puzzle;

use crate::{Row, parallel, permutations, write};

const TURNS: [&str; 4] = ["", "2", "2'", "'"];

/// Chiave compatta dell'ultimo strato: posto e verso dei dieci pezzi.
type Top = [u8; 10];

struct Moves {
    names: Vec<String>,
    faces: usize,
    /// Dove va ogni adesivo seguito: `perm[mossa][posto]`.
    perm: Vec<Vec<u8>>,
    /// Le facce che commutano (non vicine).
    commute: Vec<Vec<bool>>,
}

impl Moves {
    fn new(faces: &[&str]) -> Moves {
        let puzzle = get_puzzle(Puzzle::Megaminx).unwrap();
        let mut names = Vec::new();
        let mut perm = Vec::new();
        for f in faces {
            for t in TURNS {
                let name = format!("{f}{t}");
                perm.push(puzzle.perm(&name).unwrap().iter().map(|&p| p as u8).collect());
                names.push(name);
            }
        }
        let commute = (0..faces.len()).map(|a| (0..faces.len()).map(|b| {
            let (x, y): (&Vec<u8>, &Vec<u8>) = (&perm[4 * a], &perm[4 * b]);
            (0..x.len()).all(|i| y[usize::from(x[i])] == x[usize::from(y[i])])
        }).collect()).collect();
        Moves { names, faces: faces.len(), perm, commute }
    }
}

/// I pezzi: un adesivo per ognuno. (sopra: i dieci adesivi della faccia U; gli altri).
fn tracked(m: &Moves) -> Vec<u8> {
    let puzzle = get_puzzle(Puzzle::Megaminx).unwrap();
    // un pezzo = gli adesivi che stanno dalla stessa parte di ogni taglio
    let mut seen: BTreeMap<Vec<bool>, usize> = BTreeMap::new();
    for (i, s) in puzzle.stickers.iter().enumerate() {
        let key: Vec<bool> = puzzle.cut_planes.iter().map(|&(n, d)| n[0] * s.center[0] + n[1] * s.center[1] + n[2] * s.center[2] > d).collect();
        seen.entry(key).or_insert(i);
    }
    let mut out: Vec<u8> = seen.into_values().filter(|&i| i >= 11 && m.perm.iter().any(|p| usize::from(p[i]) != i)).map(|i| i as u8).collect();
    out.sort();
    out
}

fn hash(loc: &[u8]) -> u64 {
    loc.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23))
}

/// Una sequenza: firma, lunghezza (8 bit) e mosse (4 bit l'una, la prima in basso).
#[derive(Clone, Copy)]
struct Seq { sig: u64, packed: u64 }

impl Seq {
    fn new(sig: u64, code: u64, len: usize) -> Seq { Seq { sig, packed: code << 8 | len as u64 } }
    fn len(self) -> usize { (self.packed & 255) as usize }
}

fn enumerate(m: &Moves, depth: usize) -> Vec<Seq> {
    let still = tracked(m);
    let firsts: Vec<usize> = (4..m.faces * 4).collect(); // mai U per prima
    let mut all: Vec<Seq> = parallel(firsts, &|f| {
        fn go(m: &Moves, loc: &mut Vec<Vec<u8>>, last: usize, code: u64, len: usize, depth: usize, out: &mut Vec<Seq>) {
            out.push(Seq::new(hash(&loc[len]), code, len));
            if len == depth { return; }
            for mv in 0..m.faces * 4 {
                if mv / 4 == last || (m.commute[mv / 4][last] && mv / 4 < last) { continue; }
                let (a, b) = loc.split_at_mut(len + 1);
                for (t, &x) in b[0].iter_mut().zip(&a[len]) { *t = m.perm[mv][usize::from(x)]; }
                go(m, loc, mv / 4, code | (mv as u64) << (4 * len), len + 1, depth, out);
            }
        }
        let mut loc = vec![still.clone(); depth + 1];
        for (t, &x) in loc[1].iter_mut().zip(&still) { *t = m.perm[f][usize::from(x)]; }
        let mut out = Vec::new();
        go(m, &mut loc, f / 4, f as u64, 1, depth, &mut out);
        out
    }).into_iter().flatten().collect();
    all.push(Seq::new(hash(&still), 0, 0));
    all.sort_unstable_by_key(|s| (s.sig, s.len()));
    all
}

fn unpack(s: Seq) -> Vec<u8> { (0..s.len()).map(|i| (s.packed >> (8 + 4 * i) & 15) as u8).collect() }
fn invert(m: u8) -> u8 { m / 4 * 4 + 3 - m % 4 }

/// Costo di una sequenza: stima semplice della comodità, non una misura.
fn cost(m: &Moves, seq: &[u8]) -> f64 {
    let one = |&mv: &u8| {
        let double = mv % 4 == 1 || mv % 4 == 2;
        let n = &m.names[usize::from(mv)];
        let (single, twice) = if n.starts_with("BR") || n.starts_with("BL") { (2.2, 3.2) } else {
            match n.as_bytes()[0] { b'U' => (0.9, 1.5), b'R' => (1.0, 1.7), b'L' => (1.3, 2.1), _ => (1.4, 2.4) }
        };
        if double { twice } else { single }
    };
    let trigger = seq.windows(3).filter(|w| w[0] == invert(w[2])).count() as f64;
    seq.iter().map(one).sum::<f64>() - 0.2 * trigger
}

/// Lo stato dell'ultimo strato risolto da `seq`: `top[posto]` = adesivo che ci sta (dopo le
/// mosse inverse), solo sui dieci posti della faccia U.
fn solved_by(m: &Moves, seq: &[u8]) -> Top {
    // il pezzo che `seq` porta dal posto p al posto q: lo stato ha in p l'adesivo q
    std::array::from_fn(|p| seq.iter().fold(p as u8, |x, &mv| m.perm[usize::from(mv)][usize::from(x)]))
}

/// Orientamento: bit = l'adesivo U non è sopra; per gli angoli anche da che parte è girato.
struct Tables { twist: Vec<u8> }

impl Tables {
    fn new() -> Tables {
        // per ogni adesivo dell'ultimo strato: quanto è girato il pezzo che ha lì l'adesivo U
        let puzzle = get_puzzle(Puzzle::Megaminx).unwrap();
        let mut twist = vec![9u8; puzzle.len()];
        twist[..11].fill(0);
        let u = puzzle.perm("U").unwrap();
        // un angolo si gira tre volte intorno a sé: si usa R' D' R D non serve, basta la geometria
        for i in (0..10).step_by(2) {
            let c = puzzle.stickers[i].center;
            // i due adesivi dello stesso pezzo sono i più vicini tra quelli dei lati
            let mut near: Vec<usize> = (11..puzzle.len()).filter(|&j| usize::from(u[j]) != j).collect();
            near.sort_by(|&a, &b| dist(puzzle.stickers[a].center, c).total_cmp(&dist(puzzle.stickers[b].center, c)));
            let (a, b) = (puzzle.stickers[near[0]].center, puzzle.stickers[near[1]].center);
            let det = c[0] * (a[1] * b[2] - a[2] * b[1]) - c[1] * (a[0] * b[2] - a[2] * b[0]) + c[2] * (a[0] * b[1] - a[1] * b[0]);
            twist[near[0]] = if det > 0.0 { 1 } else { 2 };
            twist[near[1]] = if det > 0.0 { 2 } else { 1 };
        }
        for (j, t) in twist.iter_mut().enumerate().skip(11) { if usize::from(u[j]) != j && *t == 9 { *t = 1; } }
        Tables { twist }
    }

    /// Un numero per l'orientamento (a meno di giri di U dopo). In `top[p] = q` il posto p
    /// ha l'adesivo q: è lo stesso orientamento, visto dal posto di arrivo.
    fn oll(&self, top: &Top) -> u16 {
        let digits: [u16; 10] = std::array::from_fn(|p| u16::from(self.twist[usize::from(top[p])]));
        (0..5).map(|k| (0..10).fold(0u16, |n, i| n * if i % 2 == 0 { 3 } else { 2 } + digits[(i + 2 * k) % 10])).min().unwrap()
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 { (0..3).map(|k| (a[k] - b[k]).powi(2)).sum() }

fn pll(top: &Top) -> u64 {
    // il giro di U: sulla faccia sposta di due posti; prima e dopo
    (0..5).flat_map(|a| (0..5).map(move |b| (a, b)))
        .map(|(a, b)| (0..10).fold(0u64, |n, i| n * 10 + u64::from((top[(i + 2 * a) % 10] + 2 * b) % 10)))
        .min().unwrap()
}

#[derive(Default)]
struct Found { oll: HashMap<u16, (f64, String)>, pll: HashMap<u64, (f64, String)> }

fn keep<K: std::hash::Hash + Eq>(map: &mut HashMap<K, (f64, String)>, key: K, c: f64, text: impl FnOnce() -> String) {
    match map.get(&key) {
        Some(old) if old.0 <= c => {}
        _ => { map.insert(key, (c, text())); }
    }
}

fn search(found: &mut Found, faces: &[&str], depth: usize) {
    let m = Moves::new(faces);
    let t = Tables::new();
    let seqs = enumerate(&m, depth);
    // gruppi con la stessa firma, divisi in otto parti
    let mut bounds = vec![0];
    for k in 1..8 { let mut at = seqs.len() * k / 8; while at < seqs.len() && at > 0 && seqs[at].sig == seqs[at - 1].sig { at += 1; } bounds.push(at); }
    bounds.push(seqs.len());
    let parts: Vec<(usize, usize)> = bounds.windows(2).map(|w| (w[0], w[1])).collect();
    let results = parallel(parts, &|(from, to)| {
        let mut out = Found::default();
        let mut pairs = 0u64;
        let mut start = from;
        while start < to {
            let mut end = start + 1;
            while end < to && seqs[end].sig == seqs[start].sig { end += 1; }
            for i in start..end {
                for j in start..end {
                    let (a, b) = (seqs[i], seqs[j]);
                    // ogni algoritmo una volta sola: la prima metà lunga quanto la seconda, o una in più
                    if i == j || a.len() < b.len() || a.len() > b.len() + 1 { continue; }
                    let mut seq = unpack(a);
                    let back = unpack(b);
                    if back.last().is_some_and(|x| x / 4 == seq[seq.len() - 1] / 4) { continue; }
                    seq.extend(back.iter().rev().map(|&x| invert(x)));
                    pairs += 1;
                    let top = solved_by(&m, &seq);
                    let c = cost(&m, &seq);
                    let text = || seq.iter().map(|&x| m.names[usize::from(x)].as_str()).collect::<Vec<_>>().join(" ");
                    if top.iter().all(|&x| x < 10) { keep(&mut out.pll, pll(&top), c, text); }
                    else if top.iter().all(|&x| t.twist[usize::from(x)] != 9) { keep(&mut out.oll, t.oll(&top), c, text); }
                }
            }
            start = end;
        }
        (out, pairs)
    });
    let mut pairs = 0;
    for (r, n) in results {
        pairs += n;
        for (k, (c, s)) in r.oll { keep(&mut found.oll, k, c, || s); }
        for (k, (c, s)) in r.pll { keep(&mut found.pll, k, c, || s); }
    }
    println!("minx: {faces:?} fino a {depth}+{depth} mosse, {} sequenze, {pairs} algoritmi; OLL {} su 259, PLL {} su 151 (col risolto {})",
        seqs.len(), found.oll.len(), found.pll.len() - usize::from(found.pll.contains_key(&pll(&std::array::from_fn(|i| i as u8)))), found.pll.len());
}

/// Descrizione del progetto di ogni caso possibile.
fn all_keys(set: CaseSet) -> BTreeSet<Vec<u8>> {
    let mut keys = BTreeSet::new();
    if set == CaseSet::MinxPll {
        let even: Vec<Vec<u8>> = permutations(5).into_iter().filter(|p| parity(p) == 0).collect();
        for c in &even {
            for e in &even {
                let top: Top = std::array::from_fn(|i| if i % 2 == 0 { 2 * c[i / 2] } else { 2 * e[i / 2] + 1 });
                let key = (0..5).flat_map(|a| (0..5).map(move |b| (a, b))).map(|(a, b)| (0..10).map(|i| (top[(i + 2 * a) % 10] + 2 * b) % 10).collect::<Vec<u8>>()).min().unwrap();
                keys.insert(key);
            }
        }
    }
    keys
}

pub fn run(dir: &str) {
    let depth: usize = std::env::var("PROFONDITA").ok().and_then(|d| d.parse().ok()).unwrap_or(7);
    let mut found = Found::default();
    search(&mut found, &["U", "R", "F"], depth);
    search(&mut found, &["U", "R", "L"], depth + 1);
    search(&mut found, &["U", "R"], depth + 3);
    search(&mut found, &["U", "R", "F", "L"], depth - 1);
    // enumerazione degli orientamenti: 3^4 · 2^4 a meno di cinque giri
    let mut oll_keys = BTreeSet::new();
    for n in 0..7776u32 {
        let mut d = [0u16; 10];
        let mut k = n;
        for (i, x) in d.iter_mut().enumerate() { let b = if i % 2 == 0 { 3 } else { 2 }; *x = (k % b) as u16; k /= b; }
        if d.iter().step_by(2).sum::<u16>() % 3 == 0 && d.iter().skip(1).step_by(2).sum::<u16>() % 2 == 0 {
            oll_keys.insert((0..5).map(|k| (0..10).fold(0u16, |n, i| n * if i % 2 == 0 { 3 } else { 2 } + d[(i + 2 * k) % 10])).min().unwrap());
        }
    }
    let pll_keys = all_keys(CaseSet::MinxPll);
    println!("minx: {} OLL e {} PLL enumerate, compreso il risolto", oll_keys.len(), pll_keys.len());
    found.oll.remove(&0);
    found.pll.remove(&pll(&std::array::from_fn(|i| i as u8)));
    assert!(found.oll.keys().all(|k| oll_keys.contains(k)));
    println!("mancano {} OLL e {} PLL", oll_keys.len() - 1 - found.oll.len(), pll_keys.len() - 1 - found.pll.len());
    write_sets(dir, &found);
}

fn write_sets(dir: &str, found: &Found) {
    // OLL: spigoli girati (nessuno, due vicini, due lontani, quattro), poi angoli girati
    let source = "ricerca al computer a due lati: l'algoritmo più comodo tra quelli trovati sulle facce U, R, F e L";
    let mut groups: BTreeMap<(usize, usize), Vec<(Vec<u8>, String)>> = BTreeMap::new();
    let mut lengths = Vec::new();
    for (_, alg) in found.oll.values() {
        let s = geo::alg_state(CaseSet::MinxOll, alg).unwrap();
        assert!(geo::valid_state(CaseSet::MinxOll, &s), "{alg}");
        let up: Vec<bool> = s[..10].iter().map(|&x| x < 11).collect();
        let flipped: Vec<usize> = (0..5).filter(|&i| !up[2 * i + 1]).collect();
        let twisted = (0..5).filter(|&i| !up[2 * i]).count();
        let g = match flipped.len() { 0 => 0, 4 => 3, _ => if matches!(flipped[1] - flipped[0], 1 | 4) { 1 } else { 2 } };
        groups.entry((g, twisted)).or_default().push((geo::variants(CaseSet::MinxOll, &s).into_iter().min().unwrap(), alg.clone()));
        lengths.push(alg.split(' ').count());
    }
    let names = ["Spigoli orientati", "Due spigoli girati vicini", "Due spigoli girati lontani", "Quattro spigoli girati"];
    let subs = ["Angoli orientati", "", "2 angoli girati", "3 angoli girati", "4 angoli girati", "5 angoli girati"];
    let mut rows: Vec<Row> = Vec::new();
    for ((g, s), mut list) in groups {
        list.sort();
        for (_, alg) in list {
            let n = rows.len() + 1;
            rows.push([format!("moll_{n}"), names[g].into(), subs[s].into(), format!("OLL {n}"), alg]);
        }
    }
    write(dir, CaseSet::MinxOll, source, &rows);
    println!("  lunghezze OLL: {:?}", histogram(&lengths));

    let mut groups: BTreeMap<(usize, usize), Vec<(Vec<u8>, String)>> = BTreeMap::new();
    let mut lengths = Vec::new();
    for (_, alg) in found.pll.values() {
        let s = geo::alg_state(CaseSet::MinxPll, alg).unwrap();
        assert!(geo::valid_state(CaseSet::MinxPll, &s), "{alg}");
        // con l'AUF che mette a posto più pezzi (a parità, più angoli): che ciclo resta
        let kind = |b: usize, odd: usize| -> usize {
            let p: Vec<usize> = (0..5).map(|i| (usize::from(s[2 * i + odd]) / 2 + b) % 5).collect();
            match p.iter().enumerate().filter(|(i, x)| i != *x).count() { 0 => 0, 3 => 1, 4 => 2, _ => 3 }
        };
        let fixed = |k: usize| [5, 2, 1, 0][k];
        let (c, e) = (0..5).map(|b| (kind(b, 0), kind(b, 1))).max_by_key(|&(c, e)| (fixed(c) + fixed(e), fixed(c))).unwrap();
        // solo spigoli o solo angoli: anche se un altro giro di U ne mette a posto di più
        let (c, e) = (0..5).map(|b| (kind(b, 0), kind(b, 1))).find(|&(c, e)| c == 0 || e == 0).unwrap_or((c, e));
        let at = if c == 0 { (0, e) } else if e == 0 { (1, c) } else { (1 + c, e) };
        groups.entry(at).or_default().push((geo::variants(CaseSet::MinxPll, &s).into_iter().min().unwrap(), alg.clone()));
        lengths.push(alg.split(' ').count());
    }
    let corners = ["", "3 angoli", "2 coppie di angoli", "5 angoli"];
    let edges = ["", "3 spigoli", "2 coppie di spigoli", "5 spigoli"];
    let mut rows: Vec<Row> = Vec::new();
    for ((g, s), mut list) in groups {
        list.sort();
        let (group, sub) = match g { 0 => ("Solo spigoli", edges[s]), 1 => ("Solo angoli", corners[s]), _ => (corners[g - 1], edges[s]) };
        for (_, alg) in list {
            let n = rows.len() + 1;
            rows.push([format!("mpll_{n}"), group.into(), sub.into(), format!("PLL {n}"), alg]);
        }
    }
    write(dir, CaseSet::MinxPll, source, &rows);
    println!("  lunghezze PLL: {:?}", histogram(&lengths));
}

fn histogram(v: &[usize]) -> BTreeMap<usize, usize> {
    let mut h = BTreeMap::new();
    for &x in v { *h.entry(x).or_default() += 1; }
    h
}
