//! Genera i file dei casi nuovi dell'Algorithm trainer (assets/algsets): enumera gli stati di
//! ogni set, li riduce con le chiavi del progetto (`la_puzzles::cases`, `cases_geo`) e trova un
//! algoritmo per ogni caso. Uso: `genera <cartella algsets> <alg_list.js di Alg-Trainer> [set...]`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use la_puzzles::Puzzle;
use la_puzzles::cases::{self, CaseSet, alg_cube, case_key, valid_state};
use la_puzzles::cases_geo as geo;
use la_puzzles::cubie::{CubieCube, SOLVED, parity};
use la_scramble::piece_solver::PieceSolver;
use la_scramble::small;
use la_scramble::training::corners_to_2x2;

mod minx;

/// Una riga del file: id, gruppo, sottogruppo, nome, algoritmo.
pub type Row = [String; 5];

pub fn permutations(n: usize) -> Vec<Vec<u8>> {
    let mut out = vec![vec![]];
    for k in 0..n as u8 {
        out = out.into_iter().flat_map(|p: Vec<u8>| (0..=p.len()).map(move |at| { let mut q = p.clone(); q.insert(at, k); q })).collect();
    }
    out.sort();
    out
}

fn write(dir: &str, set: CaseSet, source: &str, rows: &[Row]) {
    let mut ids = BTreeSet::new();
    assert!(rows.iter().all(|r| ids.insert(r[0].clone())), "id doppi");
    let body: Vec<String> = rows.iter().map(|r| format!("  [{}]", r.iter().map(|t| serde_json::to_string(t).unwrap()).collect::<Vec<_>>().join(", "))).collect();
    let text = format!("{{\"set\": \"{}\", \"source\": {}, \"cases\": [\n{}\n]}}\n", set.as_str(), serde_json::to_string(source).unwrap(), body.join(",\n"));
    std::fs::write(format!("{dir}/{}.json", set.as_str()), text).unwrap();
    println!("{}: {} casi scritti", set.as_str(), rows.len());
}

// ---------------------------------------------------------------- ricerca con la tabella esatta

/// Costo di una sequenza: più basso = più comoda (stima semplice, non una misura).
type Cost = fn(&[&str]) -> f64;

/// Tutte le soluzioni di al massimo `limit` mosse che finiscono in uno degli `ends`, senza
/// mosse di `free` all'inizio e alla fine (gli AUF).
struct Search<'a> {
    solver: &'a PieceSolver,
    ends: Vec<usize>,
    free: Option<char>,
    slack: usize,
    cost: Cost,
    best: Option<(f64, Vec<usize>)>,
}

impl Search<'_> {
    fn run(&mut self, state: usize, rem: usize, sol: &mut Vec<usize>) {
        if rem == 0 {
            let last_free = sol.last().is_some_and(|&m| self.is_free(m));
            if self.ends.contains(&state) && !last_free {
                let names: Vec<&str> = sol.iter().map(|&m| self.solver.move_names[m].as_str()).collect();
                let c = (self.cost)(&names);
                if self.best.as_ref().is_none_or(|b| c < b.0) {
                    self.best = Some((c, sol.clone()));
                }
            }
            return;
        }
        if usize::from(self.solver.distance(state)) > rem + self.slack {
            return;
        }
        for m in 0..self.solver.n_moves() {
            if sol.last().is_some_and(|&l| self.solver.move_gen(l) == self.solver.move_gen(m)) || (sol.is_empty() && self.is_free(m)) {
                continue;
            }
            sol.push(m);
            self.run(self.solver.apply(state, m), rem - 1, sol);
            sol.pop();
        }
    }
    fn is_free(&self, m: usize) -> bool {
        self.free.is_some_and(|f| self.solver.move_names[m].starts_with(f))
    }
}

/// L'algoritmo più comodo tra tutti quelli lunghi al massimo `extra` mosse più del minimo.
/// `starts`: (rotazione da scrivere davanti, suo costo, stato).
fn best_alg(solver: &PieceSolver, starts: &[(String, f64, usize)], ends: Vec<usize>, free: Option<char>, cost: Cost, extra: usize) -> (String, usize) {
    let slack = usize::from(free.is_some());
    let mut best: Option<(f64, String, usize)> = None;
    let mut shortest = None;
    for len in 1.. {
        if shortest.is_some_and(|s| len > s + extra) {
            break;
        }
        assert!(len < 16, "nessuna soluzione");
        for (rotation, rc, start) in starts {
            let mut s = Search { solver, ends: ends.clone(), free, slack, cost, best: None };
            s.run(*start, len, &mut Vec::new());
            if let Some((c, sol)) = s.best {
                shortest.get_or_insert(len);
                if best.as_ref().is_none_or(|b| c + rc < b.0) {
                    let names: Vec<&str> = sol.iter().map(|&m| solver.move_names[m].as_str()).collect();
                    best = Some((c + rc, format!("{rotation}{}", names.join(" ")), len));
                }
            }
        }
    }
    let (_, text, len) = best.unwrap();
    (text, len)
}

/// Sconto per le quattro mosse di un commutatore (`A B A' B'`) o di un giro avanti e indietro.
fn triggers(m: &[&str], bonus: f64) -> f64 {
    let base = |t: &str| t.trim_end_matches(['\'', '2']).to_owned();
    let inv = |a: &str, b: &str| a != b && base(a) == base(b) && !a.ends_with('2') && !b.ends_with('2');
    m.windows(3).filter(|w| inv(w[0], w[2])).count() as f64 * bonus
}

fn cost_222(m: &[&str]) -> f64 {
    let one = |t: &&str| match *t { "R" | "R'" => 1.0, "U" | "U'" => 0.9, "U2" => 1.4, "R2" => 1.4, "F" | "F'" => 1.5, _ => 2.3 };
    m.iter().map(one).sum::<f64>() - triggers(m, 0.2)
}

fn cost_pyra(m: &[&str]) -> f64 {
    let one = |t: &&str| if t.starts_with('B') { 1.8 } else { 1.0 };
    m.iter().map(one).sum::<f64>() - triggers(m, 0.15)
}

/// Skewb: contano la lunghezza, pochi assi diversi e i commutatori.
fn cost_skewb(m: &[&str]) -> f64 {
    let axes: BTreeSet<char> = m.iter().map(|t| t.chars().next().unwrap()).collect();
    m.len() as f64 + 0.35 * axes.len() as f64 - triggers(m, 0.3)
}

// ---------------------------------------------------------------- 3x3: Winter Variation

fn wv(dir: &str, js: &str) {
    let set = CaseSet::Wv;
    // enumerazione: gli orientamenti possibili dei quattro angoli sopra con la coppia pronta
    let ready = SOLVED.apply_moves(&[3, 0, 5]);
    let mut keys = BTreeSet::new();
    for n in 0..81u32 {
        let top: [u8; 4] = std::array::from_fn(|i| (n / 3u32.pow(i as u32) % 3) as u8);
        if top.iter().sum::<u8>() % 3 == 0 {
            let mut co = [0u8; 8];
            co[..4].copy_from_slice(&top);
            let cc = CubieCube { co, ..SOLVED }.mul(&ready);
            assert!(valid_state(set, &cc));
            keys.insert(case_key(set, &cc));
        }
    }
    println!("wv: {} casi enumerati", keys.len());
    // Alg-Trainer, `WVLS`, slot FR: per ogni caso alcune alternative separate da " / "
    let line = js.lines().skip_while(|l| !l.starts_with("var WVLS")).find(|l| l.trim_start().starts_with("\"FR\"")).expect("WVLS");
    let list: Vec<String> = serde_json::from_str(line.trim().trim_start_matches("\"FR\":").trim_end_matches(',')).unwrap();
    let mut found: BTreeMap<Vec<u8>, String> = BTreeMap::new();
    let mut refused = Vec::new();
    for alts in &list {
        let mut good = None;
        for alt in alts.split(" / ").map(str::trim) {
            // l'AUF davanti si riscrive, così la coppia parte sempre dallo stesso posto
            let bare = ["U2 ", "U' ", "U "].iter().find_map(|u| alt.strip_prefix(u)).unwrap_or(alt);
            let fit = ["", "(U) ", "(U2) ", "(U') "].iter().map(|u| format!("{u}{bare}")).find_map(|a| {
                let cc = alg_cube(&a, false).ok().filter(|cc| valid_state(set, cc))?;
                let same = cc.cp.iter().position(|&p| p == 4) == ready.cp.iter().position(|&p| p == 4);
                same.then(|| (case_key(set, &cc), a))
            });
            match fit {
                Some(f) => { good.get_or_insert(f); }
                None => refused.push(alt.to_owned()),
            }
        }
        match good {
            Some((key, alg)) => { if let Some(old) = found.insert(key, alg.clone()) { println!("  wv doppio: {old} = {alg}"); } }
            None => println!("  wv: nessuna alternativa valida in {alts}"),
        }
    }
    println!("wv: {} coperti, scartate {:?}", found.len(), refused);
    assert_eq!(found.keys().cloned().collect::<BTreeSet<_>>(), keys);
    let mut rows = Vec::new();
    let mut n = 0;
    for (oriented, group) in [(3, "3 angoli orientati"), (2, "2 angoli orientati"), (1, "1 angolo orientato"), (0, "Nessun angolo orientato")] {
        for alg in found.values() {
            let cc = alg_cube(alg, false).unwrap();
            let dfr = cc.cp.iter().position(|&p| p == 4).unwrap();
            if (0..4).filter(|&i| i != dfr && cc.co[i] == 0).count() == oriented {
                n += 1;
                rows.push([format!("wv_{n}"), group.to_owned(), String::new(), format!("WV {n}"), alg.clone()]);
            }
        }
    }
    write(dir, set, "Alg-Trainer di Tao Yu (github.com/tao-yu/Alg-Trainer, commit cb95945, licenza MIT)", &rows);
}

// ---------------------------------------------------------------- 2x2: TCLL e LS

fn alg_222(cc: &CubieCube) -> String {
    let solver = small::solver_222();
    let puzzle = la_puzzles::geometry::get_puzzle(Puzzle::Cube2).unwrap();
    let turn = |names: &[&str]| -> Vec<usize> {
        let id: Vec<u8> = (0..24).collect();
        puzzle.apply(&id, names).unwrap().into_iter().map(usize::from).collect()
    };
    let mul = |a: &[usize], b: &[usize]| -> Vec<usize> { b.iter().map(|&i| a[i]).collect() };
    let mut rotations = Vec::new();
    for a in [vec![], vec!["x"], vec!["x2"], vec!["x'"], vec!["z"], vec!["z'"]] {
        for b in [vec![], vec!["y"], vec!["y2"], vec!["y'"]] {
            rotations.push(turn(&[a.clone(), b].concat()));
        }
    }
    let state = corners_to_2x2(cc).to_vec();
    // l'angolo DBL (posti 14, 18 e 23 nel modello del 2x2) sempre al suo posto
    let mut starts = Vec::new();
    // non y2: lo slot finirebbe in DBL, l'angolo che le mosse R, U, F tengono fermo
    for (name, extra) in [("", 0.0), ("y ", 0.8), ("y' ", 0.8)] {
        let held = if name.is_empty() { state.clone() } else { mul(&state, &turn(&[name.trim()])) };
        let index = rotations.iter().map(|r| mul(r, &held)).find_map(|s| {
            let home = (0..24).filter(|&i| ["U", "R", "F"].iter().all(|m| usize::from(puzzle.perm(m).unwrap()[i]) == i)).all(|i| s[i] == i);
            home.then(|| solver.index_from_sticker_perm(&s)).flatten()
        });
        starts.push((name.to_owned(), extra, index.expect("stato del 2x2")));
    }
    let ends = u_ends(solver, 4);
    best_alg(solver, &starts, ends, Some('U'), cost_222, 2).0
}

/// Lo stato risolto a meno di giri di U.
fn u_ends(solver: &PieceSolver, order: usize) -> Vec<usize> {
    let u = solver.move_names.iter().position(|m| m == "U").unwrap();
    let mut out = vec![0];
    for _ in 1..order {
        out.push(solver.apply(*out.last().unwrap(), u));
    }
    out
}

/// Nome del sottogruppo dall'orientamento degli angoli. I nomi sono quelli usati dai cuber
/// (gli stessi dei trainer pubblici); l'orientamento è girato in senso orario di 0, 1 o 2.
fn tcll_name(slot: u8, top: [u8; 4]) -> &'static str {
    // il − è lo specchio del +: orientamenti scambiati
    let t = if slot == 1 { top } else { top.map(|o| (3 - o) % 3) };
    let same = |w: [u8; 4]| (0..4).any(|k| (0..4).all(|i| t[(i + k) % 4] == w[i]));
    let table: [(&str, [u8; 4]); 8] = [("Hammer", [0, 2, 1, 2]), ("Spaceship", [0, 1, 2, 2]), ("Stollery", [0, 0, 0, 2]), ("Pinwheel", [2, 2, 2, 2]),
        ("Two-Face", [0, 1, 0, 1]), ("Turtle", [0, 2, 2, 1]), ("Pinwheel Poser", [1, 1, 1, 2]), ("Gun", [0, 0, 1, 1])];
    // Spaceship e Turtle sono uno lo specchio dell'altro: nel − si scambiano
    let name = table.iter().find(|(_, w)| same(*w)).expect("orientamento noto").0;
    match (slot, name) { (2, "Spaceship") => "Turtle", (2, "Turtle") => "Spaceship", _ => name }
}

/// (orientamento dell'angolo dello strato, sopra lo slot; dell'angolo nello slot; numero del
/// gruppo; orientamento degli altri tre angoli in senso orario da lì e nome).
const LS: [(u8, u8, usize, [([u8; 3], &str); 9]); 9] = [
    (0, 0, 1, [([0, 0, 0], "PBL"), ([2, 2, 2], "Sune"), ([1, 1, 1], "Anti-Sune"), ([0, 2, 1], "U-A"), ([2, 1, 0], "U-B"), ([2, 0, 1], "L-A"), ([1, 0, 2], "L-B"), ([0, 1, 2], "T-A"), ([1, 2, 0], "T-B")]),
    (0, 1, 2, [([2, 1, 2], "Hammer"), ([1, 2, 2], "Spaceship"), ([0, 0, 2], "Stollery-A"), ([0, 2, 0], "Stollery-B"), ([2, 0, 0], "Stollery-C"), ([1, 0, 1], "Two-Face"), ([2, 2, 1], "Turtle"), ([1, 1, 0], "Gun-A"), ([0, 1, 1], "Gun-B")]),
    (0, 2, 3, [([1, 2, 1], "Hammer"), ([1, 1, 2], "Spaceship"), ([0, 0, 1], "Stollery-A"), ([0, 1, 0], "Stollery-B"), ([1, 0, 0], "Stollery-C"), ([2, 0, 2], "Two-Face"), ([2, 1, 1], "Turtle"), ([2, 2, 0], "Gun-A"), ([0, 2, 2], "Gun-B")]),
    (2, 0, 4, [([2, 2, 0], "Sune-A"), ([2, 0, 2], "Sune-B"), ([0, 2, 2], "Sune-C"), ([1, 1, 2], "Pi-A"), ([2, 1, 1], "Pi-B"), ([1, 0, 0], "U"), ([0, 1, 0], "L"), ([0, 0, 1], "T"), ([1, 2, 1], "H")]),
    (2, 1, 5, [([1, 2, 0], "Hammer-A"), ([0, 2, 1], "Hammer-B"), ([2, 0, 1], "Spaceship-A"), ([0, 1, 2], "Spaceship-B"), ([0, 0, 0], "Stollery"), ([2, 2, 2], "Pinwheel"), ([2, 1, 0], "Turtle-A"), ([1, 0, 2], "Turtle-B"), ([1, 1, 1], "Pinwheel Poser")]),
    (2, 2, 6, [([1, 0, 1], "Hammer"), ([0, 1, 1], "Spaceship"), ([0, 2, 0], "Two-Face"), ([1, 1, 0], "Turtle"), ([2, 2, 1], "Pinwheel Poser-A"), ([2, 1, 2], "Pinwheel Poser-B"), ([1, 2, 2], "Pinwheel Poser-C"), ([0, 0, 2], "Gun-A"), ([2, 0, 0], "Gun-B")]),
    (1, 0, 7, [([1, 1, 0], "Anti-Sune-A"), ([1, 0, 1], "Anti-Sune-B"), ([0, 1, 1], "Anti-Sune-C"), ([1, 2, 2], "Pi-A"), ([2, 2, 1], "Pi-B"), ([0, 0, 2], "U"), ([0, 2, 0], "L"), ([2, 0, 0], "T"), ([2, 1, 2], "H")]),
    (1, 1, 8, [([2, 0, 2], "Hammer"), ([2, 2, 0], "Spaceship"), ([0, 1, 0], "Two-Face"), ([0, 2, 2], "Turtle"), ([2, 1, 1], "Pinwheel Poser-A"), ([1, 2, 1], "Pinwheel Poser-B"), ([1, 1, 2], "Pinwheel Poser-C"), ([1, 0, 0], "Gun-A"), ([0, 0, 1], "Gun-B")]),
    (1, 2, 9, [([0, 1, 2], "Hammer-A"), ([2, 1, 0], "Hammer-B"), ([1, 2, 0], "Spaceship-A"), ([2, 0, 1], "Spaceship-B"), ([0, 0, 0], "Stollery"), ([1, 1, 1], "Pinwheel"), ([0, 2, 1], "Turtle-A"), ([1, 0, 2], "Turtle-B"), ([2, 2, 2], "Pinwheel Poser")]),
];

/// Tutti gli stati di TCLL o LS con lo slot in DFR.
fn states_222(set: CaseSet) -> Vec<CubieCube> {
    let mut out = Vec::new();
    for p in permutations(5) {
        for n in 0..243u32 {
            let o: [u8; 5] = std::array::from_fn(|i| (n / 3u32.pow(i as u32) % 3) as u8);
            if o.iter().sum::<u8>() % 3 != 0 { continue; }
            let mut cc = SOLVED;
            cc.cp[..5].copy_from_slice(&p);
            cc.co[..5].copy_from_slice(&o);
            if valid_state(set, &cc) { out.push(cc); }
        }
    }
    out
}

fn two_by_two(dir: &str, set: CaseSet) {
    let states = states_222(set);
    let keys: BTreeMap<Vec<u8>, CubieCube> = states.iter().map(|cc| (case_key(set, cc), *cc)).collect();
    println!("{}: {} stati, {} casi", set.as_str(), states.len(), keys.len());
    let done = parallel(keys.values().copied().collect(), &|cc| (cc, alg_222(&cc)));
    // (gruppo, sottogruppo) → algoritmi
    let mut by: BTreeMap<(usize, usize), Vec<(Vec<u8>, String)>> = BTreeMap::new();
    let mut names: HashMap<(usize, usize), (String, String, String)> = HashMap::new();
    let order = ["Hammer", "Spaceship", "Stollery", "Pinwheel", "Two-Face", "Turtle", "Pinwheel Poser", "Gun"];
    for (cc, alg) in done {
        let got = alg_cube(&alg, true).unwrap();
        assert!(valid_state(set, &got) || alg.starts_with('y'), "{alg}");
        // l'algoritmo può partire con una rotazione: lo stato si legge comunque con lo slot in DFR
        assert_eq!(case_key(set, &got), case_key(set, &cc), "{alg}");
        let (at, name) = if set == CaseSet::Tcll {
            let n = tcll_name(cc.co[4], [cc.co[0], cc.co[1], cc.co[2], cc.co[3]]);
            let (g, sign) = if cc.co[4] == 1 { (0, "+") } else { (1, "\u{2212}") };
            ((g, order.iter().position(|o| *o == n).unwrap()), (format!("TCLL{sign}"), n.to_owned(), format!("tcll_{}_{}", ["p", "m"][g], n.replace([' ', '-'], ""))))
        } else {
            let c = cases::auf().iter().map(|u| cc.mul(u)).find(|c| c.cp[0] == 4).unwrap();
            let (_, _, g, subs) = LS.iter().find(|l| l.0 == c.co[0] && l.1 == c.co[4]).unwrap();
            let s = subs.iter().position(|(o, _)| *o == c.co[1..4]).unwrap();
            ((*g, s), (format!("LS-{g}"), subs[s].1.to_owned(), format!("ls_{g}_{}", subs[s].1.replace([' ', '-'], ""))))
        };
        names.insert(at, name);
        by.entry(at).or_default().push((case_key(set, &cc), alg));
    }
    let mut rows = Vec::new();
    for (at, mut list) in by {
        list.sort();
        let (group, sub, id) = &names[&at];
        for (i, (_, alg)) in list.into_iter().enumerate() {
            rows.push([format!("{id}_{}", i + 1), group.clone(), sub.clone(), format!("{group} {} {}", sub.replace("Pinwheel Poser", "Poser"), i + 1), alg]);
        }
    }
    write(dir, set, "ricerca al computer: la soluzione più comoda tra quelle di lunghezza minima o fino a due mosse in più (R, U, F)", &rows);
}

// ---------------------------------------------------------------- Pyraminx: L4E

fn l4e(dir: &str) {
    let set = CaseSet::L4e;
    let solver = small::solver_pyraminx();
    // enumerazione dalle mosse: tutti gli stati del Pyraminx sono troppi, bastano quelli del set.
    // Un pezzo di spigolo sono due adesivi: si mettono in ogni posto e verso
    let edges = [[2usize, 23], [5, 11], [14, 20], [7, 29]];
    let mut keys: BTreeMap<Vec<u8>, geo::Stickers> = BTreeMap::new();
    let mut states = 0;
    for p in permutations(4) {
        if parity(&p) != 0 { continue; }
        for flips in 0..16u32 {
            if flips.count_ones() % 2 != 0 { continue; }
            let mut s = geo::solved(Puzzle::Pyraminx);
            for (at, &piece) in p.iter().enumerate() {
                let f = (flips >> at & 1) as usize;
                for k in 0..2 { s[edges[at][k]] = edges[usize::from(piece)][k ^ f] as u8; }
            }
            // il verso degli adesivi tra due posti qualsiasi si controlla con il risolutore
            assert!(geo::valid_state(set, &s));
            let idx = solver.index_from_sticker_perm(&s.iter().map(|&x| usize::from(x)).collect::<Vec<_>>());
            if idx.is_none_or(|i| solver.distance(i) == 255) { continue; }
            states += 1;
            keys.entry(geo::variants(set, &s).into_iter().min().unwrap()).or_insert(s);
        }
    }
    println!("l4e: {states} stati con il centro a posto, {} casi con il risolto", keys.len());
    let solved = geo::variants(set, &geo::solved(Puzzle::Pyraminx)).into_iter().min().unwrap();
    keys.remove(&solved);
    let mut groups: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    for (key, s) in &keys {
        let index = |s: &[u8]| solver.index_from_sticker_perm(&s.iter().map(|&x| usize::from(x)).collect::<Vec<_>>()).unwrap();
        let u = solver.move_names.iter().position(|m| m == "U").unwrap();
        // gli AUF davanti: tre stati di partenza (l'algoritmo comincia dopo)
        let mut starts = vec![(String::new(), 0.0, index(s))];
        for _ in 0..2 { let last = starts.last().unwrap().2; starts.push((String::new(), 0.0, solver.apply(last, u))); }
        let (alg, _) = best_alg(solver, &starts, u_ends(solver, 3), Some('U'), cost_pyra, 2);
        let got = geo::alg_state(set, &alg).unwrap();
        assert_eq!(&geo::variants(set, &got).into_iter().min().unwrap(), key, "{alg}");
        // gruppi: dov'è lo spigolo FD e quanti spigoli sopra sono a posto
        let home = |i: usize| (usize::from(s[edges[i][0]]), usize::from(s[edges[i][1]]));
        let at = if home(3) == (7, 29) { (0, 0) } else if home(3) == (29, 7) { (1, 0) } else {
            let fixed = (0..3).find(|&i| edges[i].contains(&home(i).0));
            match fixed { Some(i) if home(i).0 == edges[i][0] => (2, 0), Some(_) => (2, 1), None => (2, 2) }
        };
        groups.entry(at).or_default().push(alg);
    }
    let names = ["Spigolo sotto risolto", "Spigolo sotto girato", "Spigolo sotto nello strato sopra"];
    let subs = ["Uno spigolo sopra risolto", "Uno spigolo sopra girato sul posto", "Nessuno spigolo sopra al suo posto"];
    let mut rows = Vec::new();
    for ((g, s), algs) in groups {
        for alg in algs {
            let n = rows.len() + 1;
            rows.push([format!("l4e_{n}"), names[g].to_owned(), if g == 2 { subs[s].to_owned() } else { String::new() }, format!("L4E {n}"), alg]);
        }
    }
    write(dir, set, "ricerca al computer: la soluzione più comoda tra quelle di lunghezza minima o fino a due mosse in più (U, L, R, B)", &rows);
}

// ---------------------------------------------------------------- Skewb: NS

fn ns(dir: &str) {
    let set = CaseSet::Ns;
    let solver = small::solver_skewb();
    // enumerazione: i centri U R F L B in ogni ordine pari, gli angoli sopra girati in ogni modo
    let centers = [0usize, 5, 10, 20, 25];
    let puzzle = la_puzzles::geometry::get_puzzle(Puzzle::Skewb).unwrap();
    // gli angoli sopra: i tre adesivi in senso orario, dal primo (quello sopra)
    let corners: Vec<[usize; 3]> = (1..5).map(|top| {
        let c = puzzle.stickers[top].center;
        let sides: Vec<usize> = (5..30).filter(|&i| i % 5 != 0 && { let d = puzzle.stickers[i].center; (d[0].signum(), d[1] > 0.0, d[2].signum()) == (c[0].signum(), true, c[2].signum()) }).collect();
        assert_eq!(sides.len(), 2);
        [top, sides[0], sides[1]]
    }).collect();
    let twist = |s: &mut geo::Stickers, c: usize, t: usize, clockwise: bool| {
        // il verso orario va deciso con la geometria: prodotto misto dei centri
        let [a, b, d] = corners[c].map(|i| puzzle.stickers[i].center);
        let det = a[0] * (b[1] * d[2] - b[2] * d[1]) - a[1] * (b[0] * d[2] - b[2] * d[0]) + a[2] * (b[0] * d[1] - b[1] * d[0]);
        let order = if det < 0.0 { corners[c] } else { [corners[c][0], corners[c][2], corners[c][1]] };
        let t = if clockwise { t } else { (3 - t) % 3 };
        for k in 0..3 { s[order[(k + t) % 3]] = order[k] as u8; }
    };
    let index = |s: &[u8]| solver.index_from_sticker_perm(&geo::hold_ufr(s).iter().map(|&x| usize::from(x)).collect::<Vec<_>>());
    // gli angoli opposti sulla faccia U (1-4 e 2-3) sono dello stesso gruppo di quattro
    let mut keys: BTreeMap<Vec<u8>, geo::Stickers> = BTreeMap::new();
    let mut states = 0;
    for p in permutations(5) {
        if parity(&p) != 0 { continue; }
        for n in 0..81usize {
            let mut s = geo::solved(Puzzle::Skewb);
            for (at, &from) in p.iter().enumerate() { s[centers[at]] = centers[usize::from(from)] as u8; }
            for c in 0..4 { twist(&mut s, c, n / 3usize.pow(c as u32) % 3, true); }
            if index(&s).is_none_or(|i| solver.distance(i) == 255) { continue; }
            assert!(geo::valid_state(set, &s));
            states += 1;
            keys.entry(geo::variants(set, &s).into_iter().min().unwrap()).or_insert(s);
        }
    }
    println!("ns: {states} stati, {} casi con il risolto", keys.len());
    keys.remove(&geo::variants(set, &geo::solved(Puzzle::Skewb)).into_iter().min().unwrap());
    let list: Vec<(Vec<u8>, geo::Stickers)> = keys.into_iter().collect();
    let done = parallel(list, &|(key, s)| {
        // tutti i modi di tenerlo con uno strato risolto sotto: nessuna rotazione da scrivere
        let mut holds = Vec::new();
        for i in 0..geo::same_case_len(set, &s) { holds.push(geo::same_case_at(set, &s, i)); }
        let starts: Vec<(String, f64, usize)> = holds.iter().map(|h| (String::new(), 0.0, solver.index_from_sticker_perm(&geo::hold_ufr(h).iter().map(|&x| usize::from(x)).collect::<Vec<_>>()).unwrap())).collect();
        let (alg, len) = best_alg(solver, &starts, vec![0], None, cost_skewb, 2);
        (key, alg, len)
    });
    let mut groups: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    for (key, alg, _) in done {
        let got = geo::alg_state(set, &alg).unwrap();
        assert_eq!(geo::variants(set, &got).into_iter().min().unwrap(), key, "{alg}");
        let twisted = (1..5).filter(|&i| got[i] != i as u8).count();
        let g = match twisted { 4 => 0, 2 => 1, _ => 2 };
        let s = if g == 2 { 0 } else { usize::from(got[0] != 0) };
        groups.entry((g, s)).or_default().push(alg);
    }
    let mut rows = Vec::new();
    let mut count = [0; 3];
    for ((g, s), algs) in groups {
        for alg in algs {
            count[g] += 1;
            let n = count[g];
            let (id, group, name) = [("pi", "Pi", "Pi"), ("peanut", "Peanut", "Peanut"), ("centri", "Solo centri", "L5C")][g];
            let sub = if g == 2 { "" } else { ["Centro sopra risolto", "Centro sopra fuori posto"][s] };
            rows.push([format!("ns_{id}_{n}"), group.to_owned(), sub.to_owned(), format!("{name} {n}"), alg]);
        }
    }
    write(dir, set, "ricerca al computer: la soluzione più comoda tra quelle di lunghezza minima o fino a due mosse in più, in notazione WCA (R, U, L, B)", &rows);
}

/// Lavora in parallelo (al massimo otto thread: il computer resta usabile).
pub fn parallel<T: Send + Clone, R: Send>(items: Vec<T>, f: &(dyn Fn(T) -> R + Sync)) -> Vec<R> {
    let n = items.len().div_ceil(8).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items.chunks(n).map(|c| c.to_vec()).map(|c| scope.spawn(move || c.into_iter().map(f).collect::<Vec<R>>())).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, js) = (&args[0], std::fs::read_to_string(&args[1]).unwrap());
    let want = |s: &str| args.len() == 2 || args[2..].iter().any(|a| a == s);
    if want("wv") { wv(dir, &js); }
    if want("tcll") { two_by_two(dir, CaseSet::Tcll); }
    if want("ls") { two_by_two(dir, CaseSet::Ls); }
    if want("l4e") { l4e(dir); }
    if want("ns") { ns(dir); }
    if want("minx") { minx::run(dir); }
}
