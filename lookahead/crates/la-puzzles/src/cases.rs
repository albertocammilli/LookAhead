//! Casi dell'Algorithm trainer: OLL, PLL, COLL, ZBLS e ZBLL del 3x3, CLL ed EG del 2x2.
//!
//! Ogni caso è definito dall'algoritmo che lo risolve: lo stato si ottiene applicando al cubo
//! risolto l'algoritmo inverso e riportando i centri al loro posto (2x2: l'angolo DBL). OLL,
//! PLL e CLL vengono dalla wiki di speedsolving.com ([`crate::cases_data`]); COLL, ZBLS, ZBLL,
//! EG-1, EG-2 e PBL da Alg-Trainer di Tao Yu (licenza MIT), in `assets/algsets`.
//!
//! Due stati sono lo stesso caso se differiscono per le mosse libere: gli AUF prima e dopo
//! (ZBLS: solo prima; OLL: la permutazione non conta) e, nell'EG, anche gli strati D. Il
//! numero di stati di un caso dà la sua probabilità in una solve vera.
//!
//! Gli stati sono visti con il caso sopra e lo strato risolto sotto: i colori scelti per
//! l'allenamento cambiano solo l'anteprima e il canale degli scramble, non le mosse.
//!
//! Gruppi, sottogruppi e nomi sono tenuti in italiano e tradotti quando si chiedono.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::Puzzle;
use crate::cases_data::{CLL, OLL, OLL_GROUPS, PLL};
use crate::cubie::{CubieCube, SOLVED, move_cubes, parity};
use crate::geometry::get_puzzle;
use crate::notation::{self, NotationError};
use crate::rng::{Rng, choice, shuffle, weighted_index};

/// Un insieme di casi.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CaseSet {
    Oll,
    Pll,
    Coll,
    Zbls,
    Zbll,
    Cll,
    Eg,
}

impl CaseSet {
    pub const ALL: [CaseSet; 7] =
        [CaseSet::Oll, CaseSet::Pll, CaseSet::Coll, CaseSet::Zbls, CaseSet::Zbll, CaseSet::Cll, CaseSet::Eg];

    /// La chiave usata nei dati salvati: "oll", "pll"...
    pub fn as_str(self) -> &'static str {
        match self {
            CaseSet::Oll => "oll",
            CaseSet::Pll => "pll",
            CaseSet::Coll => "coll",
            CaseSet::Zbls => "zbls",
            CaseSet::Zbll => "zbll",
            CaseSet::Cll => "cll",
            CaseSet::Eg => "eg",
        }
    }

    pub fn from_name(name: &str) -> Option<CaseSet> {
        CaseSet::ALL.into_iter().find(|s| s.as_str() == name)
    }

    /// Il nome mostrato: "OLL", "PLL"...
    pub fn name(self) -> &'static str {
        match self {
            CaseSet::Oll => "OLL",
            CaseSet::Pll => "PLL",
            CaseSet::Coll => "COLL",
            CaseSet::Zbls => "ZBLS",
            CaseSet::Zbll => "ZBLL",
            CaseSet::Cll => "CLL",
            CaseSet::Eg => "EG",
        }
    }

    /// Casi del 2x2 (contano solo gli angoli).
    pub fn is_2x2(self) -> bool {
        matches!(self, CaseSet::Cll | CaseSet::Eg)
    }

    fn index(self) -> usize {
        CaseSet::ALL.iter().position(|&s| s == self).expect("insieme noto")
    }
}

/// Testi italiani dei casi che hanno una traduzione.
const TRANSLATIONS: [(&str, &str); 10] = [
    ("Con headlights", "With headlights"),
    ("Senza headlights", "Without headlights"),
    ("Solo spigoli", "Edges only"),
    ("Angoli orientati", "Oriented corners"),
    ("Scambio adiacente", "Adjacent swap"),
    ("Scambio diagonale", "Diagonal swap"),
    ("Angolo e spigolo sopra", "Corner and edge on top"),
    ("Angolo sopra, spigolo nello slot", "Corner on top, edge in slot"),
    ("Angolo nello slot, spigolo sopra", "Corner in slot, edge on top"),
    ("Angolo e spigolo nello slot", "Corner and edge in slot"),
];

/// Il testo di un gruppo, sottogruppo o nome nella lingua chiesta.
pub fn translate(text: &str, italian: bool) -> &str {
    if italian {
        return text;
    }
    TRANSLATIONS.iter().find(|(it, _)| *it == text).map_or(text, |(_, en)| en)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// "oll_27", "pll_Ua", "cll_S_B", "zbll_T1_3".
    pub id: String,
    pub set: CaseSet,
    /// Gruppo di riconoscimento, in italiano ("Knight move", "Con headlights", "EG-1"...).
    pub group: String,
    /// Nome mostrato, in italiano ("OLL 27 · Sune", "Ua", "Sune B · Niklas", "T1-3").
    pub name: String,
    pub alg: String,
    /// Sottogruppo nei set grandi, in italiano ("T1", "Sune", "F2L 3"); vuoto se non c'è.
    pub sub: String,
}

impl Case {
    fn new(id: String, set: CaseSet, group: &str, name: String, alg: &str, sub: &str) -> Case {
        Case { id, set, group: group.to_owned(), name, alg: alg.to_owned(), sub: sub.to_owned() }
    }

    pub fn group_text(&self, italian: bool) -> &str {
        translate(&self.group, italian)
    }

    pub fn sub_text(&self, italian: bool) -> &str {
        translate(&self.sub, italian)
    }

    pub fn name_text(&self, italian: bool) -> &str {
        translate(&self.name, italian)
    }

    /// Nome corto per le tabelle: senza il soprannome dopo " · ".
    pub fn label(&self, italian: bool) -> &str {
        let name = self.name_text(italian);
        name.split(" · ").next().unwrap_or(name)
    }
}

#[derive(Deserialize)]
struct AlgSetFile {
    /// Righe [id, gruppo, sottogruppo, nome, algoritmo].
    cases: Vec<(String, String, String, String, String)>,
}

fn load(set: CaseSet, json: &str) -> Vec<Case> {
    let file: AlgSetFile = serde_json::from_str(json).expect("file dei casi valido");
    file.cases.into_iter().map(|(id, group, sub, name, alg)| Case { id, set, group, name, alg, sub }).collect()
}

struct Catalog {
    cases: Vec<Case>,
    index: HashMap<String, usize>,
}

fn build() -> Catalog {
    let mut cases: Vec<Case> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut add = |case: Case| match index.get(&case.id) {
        Some(&at) => cases[at] = case,
        None => {
            index.insert(case.id.clone(), cases.len());
            cases.push(case);
        }
    };
    for (group, numbers) in OLL_GROUPS {
        for n in numbers {
            let (_, nick, alg) = OLL.iter().find(|row| row.0 == *n).expect("OLL nota");
            add(Case::new(format!("oll_{n}"), CaseSet::Oll, group, format!("OLL {n} · {nick}"), alg, ""));
        }
    }
    for (group, items) in PLL {
        for (name, alg) in items {
            add(Case::new(format!("pll_{name}"), CaseSet::Pll, group, (*name).to_owned(), alg, ""));
        }
    }
    let mut cll: Vec<(&str, &str, &str, String, &str)> = Vec::new();
    for (group, short, items) in CLL {
        for (letter, nick, alg) in items {
            let name = if short == "PBL" {
                (*nick).to_owned()
            } else if !nick.is_empty() && *nick != group {
                format!("{group} {letter} · {nick}")
            } else {
                format!("{group} {letter}")
            };
            cll.push((group, short, letter, name.clone(), alg));
            add(Case::new(format!("cll_{short}_{letter}"), CaseSet::Cll, group, name, alg, ""));
        }
    }
    // COLL con gli angoli orientati: basta una PLL qualsiasi dello stesso scambio di angoli
    let pll_alg = |wanted: &str| PLL.iter().flat_map(|(_, items)| items.iter()).find(|(name, _)| *name == wanted).expect("PLL nota").1;
    for case in load(CaseSet::Coll, include_str!("../assets/algsets/coll.json")) {
        add(case);
    }
    add(Case::new("coll_PBL_Adj".to_owned(), CaseSet::Coll, "Angoli orientati", "Scambio adiacente".to_owned(), pll_alg("T"), ""));
    add(Case::new("coll_PBL_Diag".to_owned(), CaseSet::Coll, "Angoli orientati", "Scambio diagonale".to_owned(), pll_alg("Y"), ""));
    for case in load(CaseSet::Zbls, include_str!("../assets/algsets/zbls.json")) {
        add(case);
    }
    for case in load(CaseSet::Zbll, include_str!("../assets/algsets/zbll.json")) {
        add(case);
    }
    for (group, items) in PLL {
        for (name, alg) in items {
            add(Case::new(format!("zbll_PLL_{name}"), CaseSet::Zbll, "PLL", format!("PLL {name}"), alg, group));
        }
    }
    // EG-0 è il CLL; EG-1, EG-2 e gli altri PBL sono importati
    for (group, short, letter, name, alg) in cll {
        let label = match (short, letter) {
            ("PBL", "Adj") => "PBL Adj/-".to_owned(),
            ("PBL", _) => "PBL Diag/-".to_owned(),
            _ => format!("EG-0 {name}"),
        };
        add(Case::new(format!("eg0_{short}_{letter}"), CaseSet::Eg, "EG-0", label, alg, group));
    }
    for case in load(CaseSet::Eg, include_str!("../assets/algsets/eg.json")) {
        add(case);
    }
    Catalog { cases, index }
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(build)
}

/// Tutti i casi, nell'ordine in cui si mostrano.
pub fn all_cases() -> &'static [Case] {
    &catalog().cases
}

pub fn find_case(id: &str) -> Option<&'static Case> {
    let c = catalog();
    c.index.get(id).map(|&at| &c.cases[at])
}

pub fn cases_of(set: CaseSet) -> Vec<&'static Case> {
    all_cases().iter().filter(|c| c.set == set).collect()
}

fn grouped<'a>(cases: &[&'a Case], key: fn(&Case) -> &str) -> Vec<(&'a str, Vec<&'a Case>)> {
    let mut out: Vec<(&'a str, Vec<&'a Case>)> = Vec::new();
    for &case in cases {
        let k = key(case);
        match out.iter_mut().find(|(name, _)| *name == k) {
            Some((_, list)) => list.push(case),
            None => out.push((k, vec![case])),
        }
    }
    out
}

/// Gruppi di un insieme nell'ordine in cui compaiono (nome in italiano), con i loro casi.
pub fn groups_of(set: CaseSet) -> Vec<(&'static str, Vec<&'static Case>)> {
    grouped(&cases_of(set), |c| &c.group)
}

/// Sottogruppi dei casi di un gruppo, nell'ordine; "" se il set non ne ha.
pub fn subgroups_of<'a>(cases: &[&'a Case]) -> Vec<(&'a str, Vec<&'a Case>)> {
    grouped(cases, |c| &c.sub)
}

// ============================================================================ stato dei casi

/// Solo gli angoli di un cubo: posizione e orientamento.
type Corners = ([u8; 8], [u8; 8]);

fn corners(cc: &CubieCube) -> Corners {
    (cc.cp, cc.co)
}

/// Prima `a`, poi `b`, solo gli angoli (come [`CubieCube::mul`]).
fn cmul(a: &Corners, b: &Corners) -> Corners {
    let mut out = ([0u8; 8], [0u8; 8]);
    for i in 0..8 {
        let from = usize::from(b.0[i]);
        out.0[i] = a.0[from];
        out.1[i] = (a.1[from] + b.1[i]) % 3;
    }
    out
}

fn from_corners(c: &Corners) -> CubieCube {
    CubieCube { cp: c.0, co: c.1, ..SOLVED }
}

/// Nessuna mossa, U, U2, U'.
pub fn auf() -> &'static [CubieCube; 4] {
    static AUF: OnceLock<[CubieCube; 4]> = OnceLock::new();
    AUF.get_or_init(|| {
        let m = move_cubes();
        [SOLVED, m[0], m[1], m[2]]
    })
}

/// U e D insieme: le 16 mosse libere dell'EG.
pub fn layers() -> &'static [CubieCube; 16] {
    static LAYERS: OnceLock<[CubieCube; 16]> = OnceLock::new();
    LAYERS.get_or_init(|| {
        let m = move_cubes();
        let d = [SOLVED, m[9], m[10], m[11]];
        let mut out = [SOLVED; 16];
        for (i, u) in auf().iter().enumerate() {
            for (j, d) in d.iter().enumerate() {
                out[4 * i + j] = u.mul(d);
            }
        }
        out
    })
}

/// Le 24 rotazioni del cubo viste dagli angoli: x = R L', y = U D'.
fn rotations() -> &'static [Corners] {
    static ROTATIONS: OnceLock<Vec<Corners>> = OnceLock::new();
    ROTATIONS.get_or_init(|| {
        let m = move_cubes();
        let x = corners(&m[3].mul(&m[14]));
        let y = corners(&m[0].mul(&m[11]));
        let mut found = vec![corners(&SOLVED)];
        let mut at = 0;
        while at < found.len() {
            for g in [&x, &y] {
                let n = cmul(&found[at], g);
                if !found.contains(&n) {
                    found.push(n);
                }
            }
            at += 1;
        }
        found
    })
}

/// Perché un algoritmo non dà uno stato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlgError {
    /// L'algoritmo non si legge.
    Notation(NotationError),
    /// Nessuna rotazione riporta l'angolo DBL al suo posto.
    Invalid2x2,
    /// Nessuna rotazione riporta i centri al loro posto.
    Centers,
}

impl AlgError {
    pub fn message(&self, italian: bool) -> String {
        match (self, italian) {
            (AlgError::Notation(e), _) => e.message(italian),
            (AlgError::Invalid2x2, true) => "stato del 2x2 non valido".to_owned(),
            (AlgError::Invalid2x2, false) => "Invalid 2x2 state".to_owned(),
            (AlgError::Centers, true) => "centri non riconosciuti".to_owned(),
            (AlgError::Centers, false) => "Unrecognised centres".to_owned(),
        }
    }
}

impl fmt::Display for AlgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(true))
    }
}

impl std::error::Error for AlgError {}

impl From<NotationError> for AlgError {
    fn from(e: NotationError) -> Self {
        AlgError::Notation(e)
    }
}

/// Il 2x2 girato con l'angolo DBL al suo posto (quello che lo scramble in U, R, F tiene
/// fermo). Restano solo gli angoli.
pub fn normalize_2x2(cc: &CubieCube) -> Result<CubieCube, AlgError> {
    let s = corners(cc);
    rotations().iter().map(|r| cmul(&s, r)).find(|c| c.0[6] == 6 && c.1[6] == 0).map(|c| from_corners(&c)).ok_or(AlgError::Invalid2x2)
}

const UP_ROTATIONS: [&[&str]; 6] = [&[], &["x"], &["x2"], &["x'"], &["z"], &["z'"]];
const Y_ROTATIONS: [&[&str]; 4] = [&[], &["y"], &["y2"], &["y'"]];

/// Rotazione che riporta i centri del 3x3 (adesivi) al loro posto.
fn home_rotation(state: &[u8]) -> Result<Vec<&'static str>, AlgError> {
    let puzzle = get_puzzle(Puzzle::Cube3).expect("modello del 3x3");
    for up in UP_ROTATIONS {
        for y in Y_ROTATIONS {
            let rotation: Vec<&'static str> = up.iter().chain(y).copied().collect();
            let st = puzzle.apply(state, &rotation).expect("rotazioni note");
            if (0..6).all(|f| usize::from(st[9 * f + 4]) == f) {
                return Ok(rotation);
            }
        }
    }
    Err(AlgError::Centers)
}

/// Stato risolto da `alg` tenendo il cubo con i centri al loro posto (2x2: con l'angolo DBL
/// al suo posto): l'inverso applicato al cubo risolto, girato prima quanto serve perché alla
/// fine sia dritto. Così anche le rotazioni all'inizio (`y R U R'`) valgono come scritte.
pub fn alg_cube(alg: &str, two_by_two: bool) -> Result<CubieCube, AlgError> {
    let puzzle = get_puzzle(Puzzle::Cube3).expect("modello del 3x3");
    let moves = notation::invert(&notation::parse(alg, Puzzle::Cube3)?.moves);
    let apply = |moves: &[String]| puzzle.apply(&puzzle.solved_state(), moves).map_err(|m| AlgError::Notation(NotationError::new(&m)));
    let state = apply(&moves)?;
    if two_by_two {
        let s = corners(&CubieCube::from_facelets(&state).ok_or(AlgError::Invalid2x2)?);
        return rotations()
            .iter()
            .map(|r| cmul(r, &s))
            .find(|c| c.0[6] == 6 && c.1[6] == 0)
            .map(|c| from_corners(&c))
            .ok_or(AlgError::Invalid2x2);
    }
    let rotation = home_rotation(&state)?;
    let state = if rotation.is_empty() {
        state
    } else {
        let all: Vec<String> = rotation.iter().map(|r| (*r).to_owned()).chain(moves).collect();
        apply(&all)?
    };
    CubieCube::from_facelets(&state).ok_or(AlgError::Centers)
}

/// Stato del caso sul 3x3 (per il 2x2 contano solo gli angoli); `None` se il caso non esiste.
pub fn case_cube(case_id: &str) -> Option<CubieCube> {
    static CUBES: OnceLock<Vec<CubieCube>> = OnceLock::new();
    let c = catalog();
    let at = *c.index.get(case_id)?;
    let cubes = CUBES.get_or_init(|| {
        c.cases.iter().map(|case| alg_cube(&case.alg, case.set.is_2x2()).unwrap_or_else(|e| panic!("{}: {e}", case.id))).collect()
    });
    Some(cubes[at])
}

/// Lo stato è del tipo del set: quello che il passaggio precedente lascia risolto è risolto.
pub fn valid_state(set: CaseSet, cc: &CubieCube) -> bool {
    let d_corners = cc.cp[4..] == [4, 5, 6, 7] && cc.co[4..] == [0; 4];
    match set {
        CaseSet::Cll => return d_corners,
        CaseSet::Eg => {
            let mut down = [cc.cp[4], cc.cp[5], cc.cp[6], cc.cp[7]];
            down.sort_unstable();
            return down == [4, 5, 6, 7] && cc.co[4..] == [0; 4] && cc.cp[6] == 6;
        }
        // tutto tranne la coppia DFR/FR e l'ultimo strato
        CaseSet::Zbls => {
            return cc.cp[5..] == [5, 6, 7]
                && cc.co[5..] == [0; 3]
                && cc.ep[4..8] == [4, 5, 6, 7]
                && cc.ep[9..] == [9, 10, 11]
                && cc.eo[4..8] == [0; 4]
                && cc.eo[9..] == [0; 3];
        }
        _ => {}
    }
    let f2l = d_corners && cc.ep[4..] == [4, 5, 6, 7, 8, 9, 10, 11] && cc.eo[4..] == [0; 8];
    match set {
        CaseSet::Oll => f2l,
        CaseSet::Pll => f2l && cc.co[..4] == [0; 4] && cc.eo[..4] == [0; 4],
        _ => f2l && cc.eo[..4] == [0; 4], // coll, zbll: spigoli orientati
    }
}

/// Coppia DFR/FR (posizione e orientamento) e orientamento degli spigoli sopra e in FR.
fn zbls_raw(c: &CubieCube) -> Vec<u8> {
    let corner = c.cp.iter().position(|&p| p == 4).expect("angolo DFR");
    let edge = c.ep.iter().position(|&p| p == 8).expect("spigolo FR");
    let mut out = vec![corner as u8, c.co[corner], edge as u8, c.eo[edge]];
    out.extend([0, 1, 2, 3, 8].map(|p| c.eo[p]));
    out
}

/// Lo stato descritto dopo ogni combinazione di mosse libere del set: la chiave del caso è
/// la minima, il numero di descrizioni diverse è quello degli stati del caso.
pub fn variants(set: CaseSet, cc: &CubieCube) -> Vec<Vec<u8>> {
    let auf = auf();
    match set {
        // orientamento, a meno di un U
        CaseSet::Oll => auf.iter().map(|u| cc.mul(u)).map(|c| [&c.co[..4], &c.eo[..4]].concat()).collect(),
        // AUF solo prima: dopo resta l'ultimo strato
        CaseSet::Zbls => auf.iter().map(|u| zbls_raw(&cc.mul(u))).collect(),
        // angoli, a meno di U e D prima e dopo
        CaseSet::Eg => {
            let s = corners(cc);
            let layer_corners: Vec<Corners> = layers().iter().map(corners).collect();
            let mut out = Vec::with_capacity(256);
            for a in &layer_corners {
                let left = cmul(a, &s);
                for b in &layer_corners {
                    let c = cmul(&left, b);
                    out.push([&c.0[..], &c.1[..]].concat());
                }
            }
            out
        }
        _ => {
            let mut out = Vec::with_capacity(16);
            for a in auf {
                for b in auf {
                    let c = a.mul(cc).mul(b);
                    out.push(match set {
                        CaseSet::Pll => [&c.cp[..4], &c.ep[..4]].concat(),
                        CaseSet::Zbll => [&c.cp[..4], &c.co[..4], &c.ep[..4]].concat(),
                        _ => [&c.cp[..4], &c.co[..4]].concat(), // cll, coll: angoli
                    });
                }
            }
            out
        }
    }
}

/// Chiave che non cambia con le mosse libere: uguale per tutti gli stati dello stesso caso.
pub fn case_key(set: CaseSet, cc: &CubieCube) -> Vec<u8> {
    variants(set, cc).into_iter().min().expect("almeno una variante")
}

/// Quanti stati diversi ha il caso.
pub fn state_count(set: CaseSet, cc: &CubieCube) -> usize {
    variants(set, cc).into_iter().collect::<BTreeSet<_>>().len()
}

/// Probabilità di ogni caso in una solve vera (il salto del passaggio escluso): è
/// proporzionale al numero di stati del caso.
pub fn probabilities(set: CaseSet) -> &'static HashMap<&'static str, f64> {
    static PROBS: [OnceLock<HashMap<&'static str, f64>>; 7] = [const { OnceLock::new() }; 7];
    PROBS[set.index()].get_or_init(|| {
        let sizes: Vec<(&'static str, usize)> = cases_of(set)
            .into_iter()
            .map(|c| (c.id.as_str(), state_count(set, &case_cube(&c.id).expect("caso noto"))))
            .collect();
        let total: usize = sizes.iter().map(|s| s.1).sum();
        sizes.into_iter().map(|(id, n)| (id, n as f64 / total as f64)).collect()
    })
}

/// Spigoli dell'ultimo strato in un ordine casuale con la parità degli angoli `cp`.
fn random_edges<R: Rng + ?Sized>(rng: &mut R, cp: &[u8; 8]) -> [u8; 12] {
    loop {
        let mut top = [0u8, 1, 2, 3];
        shuffle(rng, &mut top);
        if parity(&top) == parity(cp) {
            let mut ep = SOLVED.ep;
            ep[..4].copy_from_slice(&top);
            return ep;
        }
    }
}

fn random_top_corners<R: Rng + ?Sized>(rng: &mut R) -> [u8; 8] {
    let mut top = [0u8, 1, 2, 3];
    shuffle(rng, &mut top);
    let mut cp = SOLVED.cp;
    cp[..4].copy_from_slice(&top);
    cp
}

/// Ultimo strato casuale con gli spigoli orientati, F2L risolto.
fn random_ll<R: Rng + ?Sized>(rng: &mut R) -> CubieCube {
    let cp = random_top_corners(rng);
    let mut co = [0u8; 8];
    let mut sum = 0;
    for o in co.iter_mut().take(3) {
        *o = rng.below(3) as u8;
        sum += *o;
    }
    co[3] = (3 - sum % 3) % 3;
    CubieCube { cp, co, ep: random_edges(rng, &cp), eo: [0; 12] }
}

/// Stato casuale del caso: mosse libere a caso e, dove non contano, i pezzi dell'ultimo
/// strato a caso (OLL: permutazione; COLL: spigoli; ZBLS: tutto l'ultimo strato). `None` se
/// il caso non esiste.
pub fn random_case_cube<R: Rng + ?Sized>(case_id: &str, rng: &mut R) -> Option<CubieCube> {
    let case = find_case(case_id)?;
    let mut cc = case_cube(case_id)?;
    match case.set {
        CaseSet::Zbls => {
            let ll = random_ll(rng);
            return Some(ll.mul(&cc).mul(choice(rng, auf())));
        }
        CaseSet::Eg => {
            let first = *choice(rng, layers());
            let last = choice(rng, layers());
            return normalize_2x2(&first.mul(&cc).mul(last)).ok();
        }
        CaseSet::Oll | CaseSet::Coll => {
            let cp = if case.set == CaseSet::Oll { random_top_corners(rng) } else { cc.cp };
            cc = CubieCube { cp, co: cc.co, ep: random_edges(rng, &cp), eo: cc.eo };
        }
        _ => {}
    }
    let first = *choice(rng, auf());
    let last = choice(rng, auf());
    Some(first.mul(&cc).mul(last))
}

/// Canale degli scramble di un caso: "case:<caso>@v2-<sopra>-<davanti>", per esempio
/// "case:pll_Ua@v2-yellow-green". I colori scelgono solo l'anteprima: le mosse sono le stesse.
pub fn case_channel(case_id: &str, top: &str, front: &str) -> String {
    format!("case:{case_id}@v2-{top}-{front}")
}

/// Caso e colore sopra di un canale "case:..." (i vecchi canali senza colori: "white").
pub fn parse_case_channel(channel: &str) -> (String, String) {
    let rest = channel.char_indices().nth(5).map_or("", |(at, _)| &channel[at..]);
    let (case_id, top) = rest.split_once('@').unwrap_or((rest, ""));
    let top = if top.starts_with("v2-") { top.split('-').nth(1).unwrap_or("") } else { top };
    (case_id.to_owned(), if top.is_empty() { "white".to_owned() } else { top.to_owned() })
}

// ============================================================================ estrazione

/// Come si sceglie il prossimo caso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extraction {
    /// Tutti prima di ripetere.
    Deck,
    /// A caso, tutti con la stessa probabilità.
    Random,
    /// Con la probabilità che hanno in una solve vera.
    Real,
    /// Più spesso i casi lenti e quelli mai fatti.
    Adaptive,
}

impl Extraction {
    /// Dal valore delle impostazioni; uno sconosciuto vale "adattiva", come nell'app Python.
    pub fn from_name(name: &str) -> Extraction {
        match name {
            "deck" => Extraction::Deck,
            "random" => Extraction::Random,
            "real" => Extraction::Real,
            _ => Extraction::Adaptive,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Extraction::Deck => "deck",
            Extraction::Random => "random",
            Extraction::Real => "real",
            Extraction::Adaptive => "adaptive",
        }
    }
}

/// Prossimo caso tra `case_ids` (`None` se la lista è vuota). `deck` (modificata qui) sono i
/// casi rimasti del giro; `mean` dà la media di un caso in millisecondi (`None` se non è mai
/// stato fatto o ha solo DNF), per l'estrazione adattiva.
pub fn next_case<R: Rng + ?Sized>(
    case_ids: &[String],
    mode: Extraction,
    rng: &mut R,
    deck: &mut Vec<String>,
    mean: &dyn Fn(&str) -> Option<f64>,
) -> Option<String> {
    if case_ids.is_empty() {
        return None;
    }
    let weights: Vec<f64> = match mode {
        Extraction::Deck => {
            deck.retain(|c| case_ids.contains(c));
            if deck.is_empty() {
                deck.extend(case_ids.iter().cloned());
                shuffle(rng, deck);
            }
            return deck.pop();
        }
        Extraction::Random => return Some(choice(rng, case_ids).clone()),
        Extraction::Real => {
            let probs = find_case(&case_ids[0]).map(|c| probabilities(c.set));
            case_ids
                .iter()
                .map(|c| probs.and_then(|p| p.get(c.as_str())).copied().filter(|&p| p != 0.0).unwrap_or(1e-9))
                .collect()
        }
        Extraction::Adaptive => {
            let means: Vec<Option<f64>> = case_ids.iter().map(|c| mean(c).filter(|m| m.is_finite())).collect();
            let known: Vec<f64> = means.iter().flatten().copied().collect();
            let avg = if known.is_empty() { 1.0 } else { known.iter().sum::<f64>() / known.len() as f64 };
            // più lento della media = più probabile; i casi mai fatti un po' più dei più lenti
            let never = known.iter().copied().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))).unwrap_or(1.0) * 1.2;
            means.iter().map(|m| (m.unwrap_or(never) / avg).powi(2)).collect()
        }
    };
    Some(case_ids[weighted_index(rng, &weights)].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_set_e_completo() {
        // (casi, stati): 57 OLL, 21 PLL, 42 COLL, 302 ZBLS, 493 ZBLL, 42 CLL, 128 EG
        let sizes = [
            (CaseSet::Oll, 57),
            (CaseSet::Pll, 21),
            (CaseSet::Coll, 42),
            (CaseSet::Zbls, 302),
            (CaseSet::Zbll, 493),
            (CaseSet::Cll, 42),
            (CaseSet::Eg, 128),
        ];
        assert_eq!(all_cases().len(), 1085);
        for (set, total) in sizes {
            let cases = cases_of(set);
            assert_eq!(cases.len(), total, "{set:?}");
            let keys: BTreeSet<Vec<u8>> = cases.iter().map(|c| case_key(set, &case_cube(&c.id).unwrap())).collect();
            assert_eq!(keys.len(), total, "{set:?}: casi doppi");
            assert_eq!(groups_of(set).iter().map(|g| g.1.len()).sum::<usize>(), total);
            for c in cases {
                assert!(valid_state(set, &case_cube(&c.id).unwrap()), "{}", c.id);
            }
            assert!((probabilities(set).values().sum::<f64>() - 1.0).abs() < 1e-9);
            assert_eq!(CaseSet::from_name(set.as_str()), Some(set));
        }
        assert_eq!(CaseSet::from_name("boh"), None);
        assert_eq!(find_case("boh"), None);
        assert_eq!(case_cube("boh"), None);
    }

    #[test]
    fn rotazioni_all_inizio_di_un_algoritmo() {
        // con "y U' L' U L" si inserisce da davanti a destra: la rotazione vale prima delle mosse
        assert!(valid_state(CaseSet::Zbls, &alg_cube("y U' L' U L", false).unwrap()));
        assert_eq!(alg_cube("y U' L' U L", false).unwrap().cp, alg_cube("U' F' U F", false).unwrap().cp);
        assert_eq!(alg_cube("R U R' x'", false).unwrap().cp, alg_cube("R U R'", false).unwrap().cp);
        let two = alg_cube("y' R U R' U R U2 R'", true).unwrap();
        assert_eq!((two.cp[6], two.co[6]), (6, 0));
        assert!(matches!(alg_cube("R Q", false), Err(AlgError::Notation(_))));
    }

    #[test]
    fn canali() {
        assert_eq!(case_channel("pll_Ua", "yellow", "green"), "case:pll_Ua@v2-yellow-green");
        assert_eq!(parse_case_channel("case:eg1_S_1@v2-white-red"), ("eg1_S_1".to_owned(), "white".to_owned()));
        assert_eq!(parse_case_channel("case:pll_Ua"), ("pll_Ua".to_owned(), "white".to_owned()));
        assert_eq!(parse_case_channel("case:pll_Ua@yellow"), ("pll_Ua".to_owned(), "yellow".to_owned()));
        assert_eq!(parse_case_channel("case"), (String::new(), "white".to_owned()));
    }

    #[test]
    fn un_caso_sconosciuto_non_esce_quasi_mai() {
        // probabilità reale: un caso che non esiste pesa un miliardesimo
        use crate::rng::ReplayRng;
        let ids = ["pll_Ua".to_owned(), "boh".to_owned()];
        let p = probabilities(CaseSet::Pll)["pll_Ua"];
        let unit = p / (p + 5e-4);
        let mut rng = ReplayRng::new(vec![(0, unit)]);
        assert_eq!(next_case(&ids, Extraction::Real, &mut rng, &mut Vec::new(), &|_| None).as_deref(), Some("pll_Ua"));
        let mut rng = ReplayRng::new(vec![(0, 1.0 - 1e-12)]);
        assert_eq!(next_case(&ids, Extraction::Real, &mut rng, &mut Vec::new(), &|_| None).as_deref(), Some("boh"));
    }

    #[test]
    fn nomi_e_traduzioni() {
        let c = find_case("zbll_T1_3").unwrap();
        assert_eq!(c.label(true), "T1-3");
        assert_eq!(find_case("cll_S_B").unwrap().label(true), "Sune B");
        assert_eq!(find_case("coll_S_B").unwrap().name, find_case("cll_S_B").unwrap().name);
        let pbl = find_case("coll_PBL_Adj").unwrap();
        assert_eq!((pbl.group_text(true), pbl.group_text(false)), ("Angoli orientati", "Oriented corners"));
        assert_eq!((pbl.name_text(true), pbl.name_text(false)), ("Scambio adiacente", "Adjacent swap"));
        let groups: Vec<&str> = groups_of(CaseSet::Eg).iter().map(|g| g.0).collect();
        assert_eq!(groups, ["EG-0", "EG-1", "EG-2"]);
        // ogni gruppo scritto in italiano ha la sua traduzione
        for c in all_cases() {
            for text in [&c.group, &c.sub] {
                let lower = text.to_lowercase();
                if ["angol", "spigol", "orientat", "sopra", "nello", "senza", "solo"].iter().any(|w| lower.contains(w)) {
                    assert_ne!(translate(text, false), text, "{}: {text}", c.id);
                }
            }
        }
    }
}
