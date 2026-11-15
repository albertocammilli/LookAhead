//! Clock: posizione dei 18 quadranti come `ClockState` di TNoodle.
//!
//! Quadranti 0-8 della faccia davanti (righe dall'alto, colonne da sinistra), 9-17 di quella
//! dietro. Ogni mossa (`UR3+`, `ALL2-`) gira con i pin alzati indicati: i quadranti toccati si
//! muovono di +1 (e quelli d'angolo dietro di -1, visti dall'altra parte) per ogni ora; `y2`
//! gira il puzzle (le due facce si scambiano). Dopo lo scramble WCA davanti c'è la faccia che
//! era dietro.

/// I giri possibili: i quattro angoli, i quattro lati, tutto.
pub const TURNS: [&str; 9] = ["UR", "DR", "DL", "UL", "U", "R", "D", "L", "ALL"];

const MOVES: [[i8; 18]; 9] = [
    [0, 1, 1, 0, 1, 1, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, -1, 0, 0],
    [0, 0, 0, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1],
    [1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 0, 0, 0, -1, 0, -1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 1, 1, 0, 1, 1, -1, 0, 0, 0, 0, 0, -1, 0, 0],
    [0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, -1, 0, -1],
    [1, 1, 0, 1, 1, 0, 1, 1, 0, 0, 0, -1, 0, 0, 0, 0, 0, -1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, -1, 0, -1, 0, 0, 0, -1, 0, -1],
];

/// Lo stato di un Clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClockState {
    /// L'ora di ogni quadrante, da 0 a 11.
    pub dials: [u8; 18],
    /// Falso dopo un numero dispari di `y2`.
    pub front_is_front: bool,
}

impl Default for ClockState {
    fn default() -> Self {
        ClockState { dials: [0; 18], front_is_front: true }
    }
}

/// Mossa del Clock che non si legge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadMove(pub String);

/// Applica una mossa: `UR3+`, `ALL2-`, `y2`.
pub fn apply_move(state: &ClockState, mv: &str) -> Result<ClockState, BadMove> {
    if mv == "y2" {
        let mut dials = [0; 18];
        dials[..9].copy_from_slice(&state.dials[9..]);
        dials[9..].copy_from_slice(&state.dials[..9]);
        return Ok(ClockState { dials, front_is_front: !state.front_is_front });
    }
    let bad = || BadMove(mv.to_owned());
    // il nome più lungo prima: "UR" prima di "U"
    let (turn, rest) = TURNS.iter().enumerate().find_map(|(i, name)| Some((i, mv.strip_prefix(name)?))).ok_or_else(bad)?;
    let (digits, sign) = rest.split_at(rest.len().saturating_sub(1));
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || !(sign == "+" || sign == "-") {
        return Err(bad());
    }
    // conta solo il resto di dodici ore
    let hours = digits.bytes().fold(0i64, |acc, b| (acc * 10 + i64::from(b - b'0')) % 12);
    let amount = if sign == "+" { hours } else { -hours };
    let mut dials = state.dials;
    for (dial, &direction) in dials.iter_mut().zip(&MOVES[turn]) {
        *dial = (i64::from(*dial) + amount * i64::from(direction)).rem_euclid(12) as u8;
    }
    Ok(ClockState { dials, front_is_front: state.front_is_front })
}

/// Applica uno scramble; le posizioni finali dei pin (per esempio `UR DL`), se ci sono, non
/// cambiano i quadranti.
pub fn apply(state: &ClockState, scramble: &str) -> Result<ClockState, BadMove> {
    scramble.split_whitespace().filter(|tok| !TURNS.contains(tok)).try_fold(*state, |s, tok| apply_move(&s, tok))
}
