//! Scrambler di tutti gli eventi e dei casi dell'Algorithm trainer.
//!
//! Gli scramble seguono TNoodle/WCA: random-state per 3x3, 2x2, Pyraminx, Skewb, Square-1 e
//! Clock; random-move dove lo decide la WCA o dove il random-state è troppo pesante (4x4,
//! Megaminx). La libreria non ha thread né code: [`generate`] produce uno scramble per un
//! "tipo" (lo scrambler di un evento, oppure il canale di un caso, "case:pll_Ua@v2-...") e
//! l'app la chiama da un thread suo. Le tabelle dei risolutori si costruiscono in memoria la
//! prima volta che servono ([`prepare`] le prepara in anticipo).

pub mod cube3;
pub mod non_wca;
pub mod piece_solver;
pub mod random_move;
pub mod small;
pub mod square1;
pub mod training;

use std::fmt;
use std::time::Duration;

use la_puzzles::Puzzle;
use la_puzzles::cases::{find_case, parse_case_channel};
use la_puzzles::rng::Rng;

use non_wca::NonWca;

/// Perché uno scramble non si può generare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScrambleError {
    /// Nessuno scrambler con questo nome.
    UnknownKind(String),
    /// Il canale indica un caso che non esiste.
    UnknownCase(String),
}

impl fmt::Display for ScrambleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScrambleError::UnknownKind(kind) => write!(f, "scrambler sconosciuto: {kind}"),
            ScrambleError::UnknownCase(case) => write!(f, "caso sconosciuto: {case}"),
        }
    }
}

impl std::error::Error for ScrambleError {}

/// I nomi degli scrambler degli eventi (il campo `scrambler` di un evento).
pub const KINDS: [&str; 20] = [
    "333", "333ni", "333fm", "222", "444", "555", "666", "777", "444ni", "555ni", "minx", "pyram", "skewb", "sq1",
    "clock", "fto", "333corners", "333edges", "333lsls", "222nobar",
];

/// Uno scramble per `kind`: lo scrambler di un evento oppure il canale di un caso
/// dell'allenamento ("case:pll_Ua@v2-yellow-green": i colori scelgono solo l'anteprima).
pub fn generate<R: Rng + ?Sized>(kind: &str, rng: &mut R) -> Result<String, ScrambleError> {
    generate_within(kind, rng, cube3::TIME_MIN)
}

/// Come [`generate`], con il tempo per cui il 3x3 cerca una soluzione più corta dopo la prima.
pub fn generate_within<R: Rng + ?Sized>(kind: &str, rng: &mut R, time_min: Duration) -> Result<String, ScrambleError> {
    if kind.starts_with("case:") {
        let (case_id, _top) = parse_case_channel(kind); // i colori non cambiano le mosse
        return training::case_scramble(&case_id, rng).ok_or(ScrambleError::UnknownCase(case_id));
    }
    if let Some(event) = NonWca::from_name(kind) {
        return Ok(non_wca::scramble(event, rng));
    }
    Ok(match kind {
        "333" => cube3::scramble(rng, time_min),
        "333ni" => cube3::scramble_bld(rng, time_min),
        "333fm" => cube3::scramble_fmc(rng, time_min),
        "222" => small::scramble_222(rng),
        "pyram" => small::scramble_pyraminx(rng),
        "skewb" => small::scramble_skewb(rng),
        "sq1" => square1::scramble(rng),
        "444" => random_move::scramble_444(rng, random_move::LENGTH_444),
        "555" => random_move::scramble_555(rng, random_move::LENGTH_555),
        "666" => random_move::scramble_666(rng, random_move::LENGTH_666),
        "777" => random_move::scramble_777(rng, random_move::LENGTH_777),
        "444ni" => random_move::scramble_444_bld(rng),
        "555ni" => random_move::scramble_555_bld(rng),
        "fto" => random_move::scramble_fto(rng),
        "minx" => random_move::scramble_minx(rng),
        "clock" => random_move::scramble_clock(rng),
        _ => return Err(ScrambleError::UnknownKind(kind.to_owned())),
    })
}

/// Costruisce le tabelle che servono a `kind`, così il primo scramble non le aspetta.
pub fn prepare(kind: &str) {
    let puzzle = |case_id: &str| find_case(case_id).map(|c| c.set.puzzle());
    match kind {
        "333" | "333ni" | "333fm" | "333corners" | "333edges" | "333lsls" => {
            cube3::tables();
        }
        "222" | "222nobar" => {
            small::solver_222();
        }
        "pyram" => {
            small::solver_pyraminx();
        }
        "skewb" => {
            small::solver_skewb();
        }
        "sq1" => {
            square1::tables();
        }
        _ if kind.starts_with("case:") => {
            // le stesse tabelle degli eventi; il Megaminx non ne ha
            match puzzle(&parse_case_channel(kind).0) {
                Some(Puzzle::Cube2) => prepare("222"),
                Some(Puzzle::Pyraminx) => prepare("pyram"),
                Some(Puzzle::Skewb) => prepare("skewb"),
                Some(Puzzle::Megaminx) => {}
                _ => prepare("333"),
            }
        }
        _ => {}
    }
}

/// Numeri casuali presi dal sistema operativo a ogni estrazione, come `SystemRandom`
/// dell'app Python (e `SecureRandom` di TNoodle): nessun seme da indovinare.
#[derive(Default)]
pub struct SystemRng {
    buffer: Vec<u8>,
}

impl SystemRng {
    pub fn new() -> SystemRng {
        SystemRng::default()
    }

    fn next_u64(&mut self) -> u64 {
        if self.buffer.len() < 8 {
            // un po' di byte alla volta: una ricerca ne chiede migliaia
            self.buffer = vec![0; 512];
            getrandom::fill(&mut self.buffer).expect("il sistema non dà numeri casuali");
        }
        let at = self.buffer.len() - 8;
        let bytes: [u8; 8] = self.buffer[at..].try_into().expect("otto byte");
        self.buffer.truncate(at);
        u64::from_le_bytes(bytes)
    }
}

impl Rng for SystemRng {
    fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "intervallo vuoto");
        let n = n as u64;
        // si scartano i valori dell'ultimo pezzo incompleto: nessun numero è favorito
        let limit = u64::MAX - u64::MAX % n;
        loop {
            let v = self.next_u64();
            if v < limit {
                return (v % n) as usize;
            }
        }
    }

    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generatore_del_sistema() {
        let mut rng = SystemRng::new();
        let mut counts = [0usize; 5];
        for _ in 0..5000 {
            counts[rng.below(5)] += 1;
            assert!((0.0..1.0).contains(&rng.unit()));
        }
        assert!(counts.iter().all(|&c| (800..1200).contains(&c)), "{counts:?}");
        assert_eq!(rng.below(1), 0);
    }

    #[test]
    fn tipi_sconosciuti() {
        let mut rng = SystemRng::new();
        assert_eq!(generate("boh", &mut rng), Err(ScrambleError::UnknownKind("boh".to_owned())));
        assert_eq!(generate("case:boh@v2-yellow-green", &mut rng), Err(ScrambleError::UnknownCase("boh".to_owned())));
        prepare("boh");
        prepare("case:boh");
    }
}
