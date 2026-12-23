//! Stati dei casi che non stanno su un cubo: L4E del Pyraminx, OLL e PLL del Megaminx, NS dello
//! Skewb. Lo stato è scritto con gli adesivi del modello geometrico: `s[posto]` = l'adesivo di
//! partenza che ora sta in quel posto (centri e punte compresi). Così vale per ogni puzzle e
//! coincide per costruzione con quello che si disegna.
//!
//! Il caso sta sempre sopra e la parte risolta sotto, come per i cubi:
//! - **L4E**: restano i tre spigoli dello strato U e quello davanti in basso (FD);
//! - **Megaminx**: resta l'ultimo strato, sulla faccia U;
//! - **NS**: è risolto lo strato D (centro e quattro angoli). Lo Skewb non ha mosse libere, ma
//!   si può tenere in quattro modi; se è risolto più di uno strato (gli angoli tutti a posto)
//!   conta anche ogni altro strato come partenza, perché il puzzle è proprio lo stesso.

use std::sync::OnceLock;

use crate::Puzzle;
use crate::cases::{AlgError, CaseSet};
use crate::geometry::{GeoPuzzle, V2, get_puzzle};
use crate::notation::{self, NotationError};

/// `s[posto]` = adesivo di partenza che sta in quel posto.
pub type Stickers = Vec<u8>;

fn model(set: CaseSet) -> &'static GeoPuzzle {
    get_puzzle(set.puzzle()).expect("modello ad adesivi")
}

/// Lo stato risolto.
pub fn solved(kind: Puzzle) -> Stickers {
    (0..get_puzzle(kind).expect("modello ad adesivi").len() as u8).collect()
}

/// Prima `a`, poi `b`.
pub fn mul(a: &[u8], b: &[u8]) -> Stickers {
    b.iter().map(|&from| a[usize::from(from)]).collect()
}

pub fn inverse(a: &[u8]) -> Stickers {
    let mut out = vec![0; a.len()];
    for (at, &from) in a.iter().enumerate() {
        out[usize::from(from)] = at as u8;
    }
    out
}

/// Lo stato dopo le mosse, dal risolto.
pub fn after<S: AsRef<str>>(kind: Puzzle, moves: &[S]) -> Result<Stickers, AlgError> {
    let puzzle = get_puzzle(kind).expect("modello ad adesivi");
    puzzle.apply(&solved(kind), moves).map_err(|m| AlgError::Notation(NotationError::new(&m)))
}

/// Le mosse libere dello strato sopra (Pyraminx e Megaminx): nessuna, U, U2...
pub fn auf(kind: Puzzle) -> &'static [Stickers] {
    static AUF: [OnceLock<Vec<Stickers>>; 2] = [const { OnceLock::new() }; 2];
    let (slot, order) = if kind == Puzzle::Megaminx { (0, 5) } else { (1, 3) };
    AUF[slot].get_or_init(|| (0..order).map(|n| after(kind, &vec!["U"; n]).expect("mossa nota")).collect())
}

/// I nomi delle mosse di [`auf`], nello stesso ordine.
pub fn auf_names(kind: Puzzle) -> &'static [&'static str] {
    if kind == Puzzle::Megaminx { &["", "U", "U2", "U2'", "U'"] } else { &["", "U", "U'"] }
}

/// Le 24 rotazioni dello Skewb, con la prima ferma.
fn rotations() -> &'static [Stickers] {
    static ROTATIONS: OnceLock<Vec<Stickers>> = OnceLock::new();
    ROTATIONS.get_or_init(|| {
        let turns = ["x", "y"].map(|r| after(Puzzle::Skewb, &[r]).expect("rotazione nota"));
        let mut found = vec![solved(Puzzle::Skewb)];
        let mut at = 0;
        while at < found.len() {
            for turn in &turns {
                let next = mul(&found[at], turn);
                if !found.contains(&next) {
                    found.push(next);
                }
            }
            at += 1;
        }
        found
    })
}

/// Un adesivo per ogni pezzo che resta nell'L4E: UR, UL, UB, FD e il centro del vertice U.
/// Pezzo e verso si leggono dall'adesivo che c'è.
const L4E_PIECES: [usize; 5] = [2, 5, 14, 7, 1];
/// Gli adesivi degli stessi pezzi e della punta U, che gira con il suo vertice.
const L4E_FREE: [usize; 14] = [2, 23, 5, 11, 14, 20, 7, 29, 1, 10, 19, 0, 9, 18];
/// Adesivi per faccia del Megaminx: dieci attorno (angoli e spigoli alternati) e il centro.
const MINX_FACE: usize = 11;

/// Gli adesivi dell'ultimo strato del Megaminx: la faccia U e i lati che girano con lei.
fn minx_top() -> &'static [usize] {
    static TOP: OnceLock<Vec<usize>> = OnceLock::new();
    TOP.get_or_init(|| {
        let turn = &auf(Puzzle::Megaminx)[1];
        (0..turn.len()).filter(|&i| i < MINX_FACE || usize::from(turn[i]) != i).collect()
    })
}

/// Gli adesivi dello strato D dello Skewb: il centro D e i quattro angoli sotto.
fn skewb_layer() -> &'static [usize] {
    static LAYER: OnceLock<Vec<usize>> = OnceLock::new();
    LAYER.get_or_init(|| {
        let puzzle = get_puzzle(Puzzle::Skewb).expect("modello dello Skewb");
        // sotto metà, a parte i centri dei lati (che sono proprio a metà altezza)
        (0..puzzle.len()).filter(|&i| puzzle.stickers[i].center[1] < -0.1).collect()
    })
}

fn layer_solved(s: &[u8]) -> bool {
    skewb_layer().iter().all(|&i| usize::from(s[i]) == i)
}

/// Lo stato risolto da `alg`, tenendo il puzzle con la parte risolta sotto.
pub fn alg_state(set: CaseSet, alg: &str) -> Result<Stickers, AlgError> {
    let kind = set.puzzle();
    let moves = notation::invert(&notation::parse(alg, kind)?.moves);
    let state = after(kind, &moves)?;
    if set != CaseSet::Ns {
        return Ok(state);
    }
    // le mosse dello Skewb spostano i centri: si gira prima quanto serve, come nel 2x2
    rotations().iter().map(|r| mul(r, &state)).find(|s| layer_solved(s)).ok_or(AlgError::Centers)
}

/// Lo stato è del tipo del set: quello che il passaggio precedente lascia risolto è risolto.
pub fn valid_state(set: CaseSet, s: &[u8]) -> bool {
    let face = |at: usize| usize::from(s[at]) / MINX_FACE;
    match set {
        CaseSet::L4e => {
            let still = (0..s.len()).filter(|i| !L4E_FREE.contains(i)).all(|i| usize::from(s[i]) == i);
            still && auf(Puzzle::Pyraminx).iter().any(|u| [0, 1, 9, 10, 18, 19].iter().all(|&i| s[i] == u[i]))
        }
        CaseSet::MinxOll | CaseSet::MinxPll => {
            let still = (0..s.len()).filter(|i| !minx_top().contains(i)).all(|i| usize::from(s[i]) == i);
            still && (set == CaseSet::MinxOll || (0..MINX_FACE).all(|i| face(i) == 0))
        }
        CaseSet::Ns => layer_solved(s),
        _ => false,
    }
}

/// Gli stati che sono lo stesso caso (vedi [`crate::cases::variants`]), interi.
fn same_case(set: CaseSet, s: &[u8]) -> Vec<Stickers> {
    match set {
        CaseSet::Ns => rotations().iter().map(|r| mul(&mul(&inverse(r), s), r)).filter(|v| layer_solved(v)).collect(),
        // AUF solo dopo: la permutazione non conta
        CaseSet::MinxOll => auf(Puzzle::Megaminx).iter().map(|b| mul(s, b)).collect(),
        _ => {
            let auf = auf(set.puzzle());
            auf.iter().flat_map(|a| auf.iter().map(|b| mul(&mul(a, s), b))).collect()
        }
    }
}

fn describe(set: CaseSet, s: &[u8]) -> Vec<u8> {
    match set {
        CaseSet::L4e => L4E_PIECES.iter().map(|&i| s[i]).collect(),
        CaseSet::MinxOll => minx_top().iter().map(|&i| u8::from(usize::from(s[i]) < MINX_FACE)).collect(),
        CaseSet::MinxPll => s[..MINX_FACE - 1].to_vec(),
        _ => s.to_vec(),
    }
}

/// Le descrizioni dello stato dopo ogni combinazione di mosse libere del set.
pub fn variants(set: CaseSet, s: &[u8]) -> Vec<Vec<u8>> {
    same_case(set, s).iter().map(|v| describe(set, v)).collect()
}

/// Uno stato del caso scelto con il numero `pick` (qualsiasi) tra quelli uguali.
pub fn same_case_at(set: CaseSet, s: &[u8], pick: usize) -> Stickers {
    let mut all = same_case(set, s);
    all.sort();
    all.dedup();
    let at = pick % all.len();
    all.swap_remove(at)
}

/// Quanti stati diversi (interi) si possono avere dello stesso caso.
pub fn same_case_len(set: CaseSet, s: &[u8]) -> usize {
    let mut all = same_case(set, s);
    all.sort();
    all.dedup();
    all.len()
}

/// I due stati del Megaminx hanno la faccia sopra uguale (l'orientamento dell'ultimo strato).
pub fn same_top(a: &[u8], b: &[u8]) -> bool {
    describe(CaseSet::MinxOll, a) == describe(CaseSet::MinxOll, b)
}

/// Le mosse libere (indici di [`auf_names`]) con cui `s` diventa `wanted`: `U^a · s · U^b`,
/// confrontati come descrizioni del set.
pub fn auf_between(set: CaseSet, s: &[u8], wanted: &[u8]) -> Option<(usize, usize)> {
    let auf = auf(set.puzzle());
    let target = describe(set, wanted);
    (0..auf.len()).flat_map(|a| (0..auf.len()).map(move |b| (a, b))).find(|&(a, b)| describe(set, &mul(&mul(&auf[a], s), &auf[b])) == target)
}

/// Lo Skewb girato con l'angolo UFR al suo posto, quello che le mosse R, U, L e B non toccano:
/// gli adesivi cambiano nome (colore), non posto.
pub fn hold_ufr(s: &[u8]) -> Stickers {
    let puzzle = get_puzzle(Puzzle::Skewb).expect("modello dello Skewb");
    let fixed: Vec<usize> = (0..s.len())
        .filter(|&i| ["R", "U", "L", "B"].iter().all(|m| usize::from(puzzle.perm(m).expect("mossa nota")[i]) == i))
        .collect();
    rotations().iter().map(|r| mul(r, s)).find(|v| fixed.iter().all(|&i| usize::from(v[i]) == i)).unwrap_or_else(|| s.to_vec())
}

// ============================================================================ disegno

/// Un adesivo visto dall'alto.
#[derive(Clone, Debug, PartialEq)]
pub struct TopSticker {
    /// Il posto nel modello.
    pub at: usize,
    /// Contorno in un quadrato di lato 100, con il davanti in basso.
    pub outline: Vec<V2>,
}

/// Il puzzle visto dall'alto: gli adesivi che si vedono, nell'ordine dei caratteri del disegno
/// di un caso. I lati si allargano verso il basso (come da vicino) e così restano leggibili.
/// Vuoto per i puzzle senza questa vista.
pub fn top_view(kind: Puzzle) -> &'static [TopSticker] {
    static VIEWS: [OnceLock<Vec<TopSticker>>; 3] = [const { OnceLock::new() }; 3];
    let (slot, spread) = match kind {
        Puzzle::Pyraminx => (0, 0.0),
        Puzzle::Megaminx => (1, 0.75),
        Puzzle::Skewb => (2, 0.8),
        _ => return &[],
    };
    VIEWS[slot].get_or_init(|| {
        let puzzle = get_puzzle(kind).expect("modello ad adesivi");
        let seen: Vec<usize> = match kind {
            // le tre facce attorno alla punta
            Puzzle::Pyraminx => (0..27).collect(),
            Puzzle::Megaminx => minx_top().to_vec(),
            // la faccia U e, dei lati, i due angoli sopra e la metà alta del centro
            _ => (0..puzzle.len()).filter(|&i| puzzle.stickers[i].center[1] > -0.1).collect(),
        };
        let top = puzzle.stickers.iter().flat_map(|s| &s.poly3).map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let flat = |p: &[f64; 3]| {
            let k = 1.0 + spread * (top - p[1]);
            [p[0] * k, p[2] * k]
        };
        // il centro di un lato dello Skewb è un quadrato su una punta: sotto metà non serve
        let shown = |p: &&[f64; 3]| kind != Puzzle::Skewb || p[1] > -0.1;
        let outlines: Vec<Vec<V2>> = seen.iter().map(|&i| puzzle.stickers[i].poly3.iter().filter(shown).map(flat).collect()).collect();
        let bound = |axis: usize, pick: fn(f64, f64) -> f64, start: f64| outlines.iter().flatten().map(|p| p[axis]).fold(start, pick);
        let low = [bound(0, f64::min, f64::INFINITY), bound(1, f64::min, f64::INFINITY)];
        let high = [bound(0, f64::max, f64::NEG_INFINITY), bound(1, f64::max, f64::NEG_INFINITY)];
        let margin = 2.0;
        let k = (100.0 - 2.0 * margin) / (high[0] - low[0]).max(high[1] - low[1]);
        let place = |p: &V2| [50.0 + (p[0] - (low[0] + high[0]) / 2.0) * k, 50.0 + (p[1] - (low[1] + high[1]) / 2.0) * k];
        seen.iter().zip(&outlines).map(|(&at, o)| TopSticker { at, outline: o.iter().map(place).collect() }).collect()
    })
}

/// Gli adesivi del disegno di un caso, nell'ordine di [`top_view`]: la cifra della faccia di
/// partenza, `g` dove il colore non conta per il set (OLL: tutto quello che non è sopra; L4E: le
/// punte e i due spigoli già risolti).
pub fn cells(set: CaseSet, s: &[u8]) -> String {
    let puzzle = model(set);
    top_view(set.puzzle())
        .iter()
        .map(|t| match puzzle.solved[usize::from(s[t.at])] {
            face if set == CaseSet::MinxOll && face != 0 => 'g',
            // per faccia: 0, 4 e 8 sono le punte, 7 lo spigolo in basso (davanti è quello che resta)
            _ if set == CaseSet::L4e && (matches!(t.at % 9, 0 | 4 | 8) || matches!(t.at, 16 | 25)) => 'g',
            face => char::from_digit(u32::from(face), 16).expect("meno di sedici facce"),
        })
        .collect()
}
