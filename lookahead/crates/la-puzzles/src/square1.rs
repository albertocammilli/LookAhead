//! Square-1: stato e mosse come `SquareOneState` di TNoodle.
//!
//! 24 posizioni: 0-11 lo strato sopra, 12-23 quello sotto; ogni angolo ne occupa due. Pezzi
//! 0-7 sopra (pari = angoli), 8-15 sotto (dispari = angoli). `(a,b)` gira lo strato sopra di
//! `a` dodicesimi di giro in senso orario e quello sotto di `b`; `/` scambia le posizioni 6-11
//! con le 12-17 (la metà destra, girata di mezzo giro) e ribalta lo strato centrale.
//!
//! Geometria (per l'anteprima): visto da sopra, con il davanti in basso, le posizioni dello
//! strato sopra girano in senso orario partendo dall'angolo davanti-sinistra; quelle sotto in
//! senso orario viste da sotto partendo dallo spigolo davanti. Gli azimut sono in gradi, 0 =
//! davanti, 90 = destra.

use crate::notation::{self, Puzzle};

/// I pezzi nelle 24 posizioni del puzzle risolto.
pub const SOLVED: [u8; 24] = [0, 0, 1, 2, 2, 3, 4, 4, 5, 6, 6, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 15, 15];
/// Facce laterali nell'ordine di TNoodle.
pub const SIDES: [char; 4] = ['L', 'B', 'R', 'F'];
/// La linea del taglio passa per -15° e 165°.
pub const CUT_AZIMUTH: f64 = -15.0;
/// `/` è mezzo giro attorno a questo asse orizzontale.
pub const TWIST_AXIS_AZIMUTH: f64 = 75.0;

/// Lo stato di uno Square-1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Square1State {
    pub pieces: [u8; 24],
    /// Lo strato centrale è dritto.
    pub slice_solved: bool,
}

impl Default for Square1State {
    fn default() -> Self {
        Square1State { pieces: SOLVED, slice_solved: true }
    }
}

/// Il pezzo è un angolo (occupa due posizioni).
pub fn is_corner(piece: u8) -> bool {
    (piece + u8::from(piece > 7)).is_multiple_of(2)
}

/// Colori (facce) del pezzo: quello di sopra o sotto, poi i laterali. Per gli angoli il primo
/// laterale sta all'inizio del pezzo nell'ordine delle posizioni del suo strato.
pub fn piece_colors(piece: u8) -> Vec<char> {
    let up = piece <= 7;
    let top = if up { 'U' } else { 'D' };
    if is_corner(piece) {
        let p = usize::from(if up { piece } else { 15 - piece });
        let (a, b) = (SIDES[(p / 2 + 3) % 4], SIDES[p / 2]);
        if up { vec![top, a, b] } else { vec![top, b, a] }
    } else {
        let p = usize::from(if up { piece } else { 14 - piece });
        vec![top, SIDES[p / 2]]
    }
}

/// Giro di uno strato in dodicesimi, da -5 a 6 come negli scramble WCA.
pub fn norm_turn(v: i64) -> i64 {
    let v = v.rem_euclid(12);
    if v > 6 { v - 12 } else { v }
}

/// Gira lo strato sopra di `top` dodicesimi e quello sotto di `bottom`.
pub fn rotate(state: &Square1State, top: i64, bottom: i64) -> Square1State {
    let (t, b) = ((-top).rem_euclid(12) as usize, (-bottom).rem_euclid(12) as usize);
    let mut pieces = [0; 24];
    for i in 0..12 {
        pieces[i] = state.pieces[(t + i) % 12];
        pieces[12 + i] = state.pieces[12 + (b + i) % 12];
    }
    Square1State { pieces, slice_solved: state.slice_solved }
}

/// Il taglio non passa in mezzo a un angolo: `/` si può fare.
pub fn can_slash(state: &Square1State) -> bool {
    let p = &state.pieces;
    p[0] != p[11] && p[6] != p[5] && p[12] != p[23] && p[18] != p[17]
}

/// `/`, senza controllare che si possa fare.
pub fn slash(state: &Square1State) -> Square1State {
    let mut pieces = state.pieces;
    for i in 6..12 {
        pieces.swap(i, i + 6);
    }
    Square1State { pieces, slice_solved: !state.slice_solved }
}

/// Mossa che non si può fare: `/` con il taglio in mezzo a un angolo, o un testo che non è
/// una mossa dello Square-1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IllegalMove(pub String);

/// Applica una mossa già letta: `/` oppure `(a,b)`.
pub fn apply_move(state: &Square1State, mv: &str) -> Result<Square1State, IllegalMove> {
    let illegal = || IllegalMove(mv.to_owned());
    if mv == "/" {
        return if can_slash(state) { Ok(slash(state)) } else { Err(illegal()) };
    }
    let (top, bottom) = mv.trim_matches(['(', ')']).split_once(',').ok_or_else(illegal)?;
    let number = |text: &str| text.trim().parse::<i64>().map_err(|_| illegal());
    Ok(rotate(state, number(top)?, number(bottom)?))
}

/// Applica una lista di mosse già lette.
pub fn apply(state: &Square1State, moves: &[String]) -> Result<Square1State, IllegalMove> {
    moves.iter().try_fold(*state, |s, mv| apply_move(&s, mv))
}

/// Applica uno scramble scritto: prima lo legge, poi lo applica.
pub fn apply_text(state: &Square1State, scramble: &str) -> Result<Square1State, IllegalMove> {
    let alg = notation::parse(scramble, Puzzle::Sq1).map_err(|e| IllegalMove(e.token))?;
    apply(state, &alg.moves)
}

/// Risolto a meno di un giro degli strati (la forma e l'ordine dei pezzi contano).
pub fn is_solved(state: &Square1State) -> bool {
    state.slice_solved && (0..12).any(|t| (0..12).any(|b| rotate(state, t, b).pieces == SOLVED))
}

/// Azimut (da, a) della posizione, in gradi crescenti.
pub fn slot_azimuth(slot: usize) -> (f64, f64) {
    if slot < 12 {
        let hi = CUT_AZIMUTH - 30.0 * slot as f64;
        (hi - 30.0, hi)
    } else {
        let lo = CUT_AZIMUTH + 30.0 * (slot - 12) as f64;
        (lo, lo + 30.0)
    }
}

/// I pezzi di uno strato (0 = sopra, 1 = sotto) con la loro prima posizione, in ordine.
pub fn layer_pieces(state: &Square1State, layer: usize) -> Vec<(u8, usize)> {
    let base = 12 * layer;
    let p = &state.pieces;
    // un angolo può stare a cavallo tra l'ultima e la prima posizione: si parte da un bordo
    let start = (0..12).find(|&k| p[base + k] != p[base + (k + 11) % 12]).unwrap_or(0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < 12 {
        let slot = (start + i) % 12;
        let piece = p[base + slot];
        out.push((piece, base + slot));
        i += if is_corner(piece) { 2 } else { 1 };
    }
    out
}
