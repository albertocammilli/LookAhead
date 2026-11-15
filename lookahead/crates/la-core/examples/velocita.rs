//! Velocità delle statistiche con una sessione grande.
//!
//!     cargo run --release -p la-core --example velocita

use std::hint::black_box;
use std::time::Instant;

use la_core::Penalty;
use la_core::stats::{Kind, SessionStats};

const SOLVES: usize = 100_000;
const KINDS: [Kind; 8] = [
    Kind::Mo(3),
    Kind::Ao(5),
    Kind::Ao(12),
    Kind::Ao(25),
    Kind::Ao(50),
    Kind::Ao(100),
    Kind::Ao(1000),
    Kind::Ao(10000),
];

fn main() {
    // tempi tra 8 e 28 secondi, 3% di DNF, 4% di +2, senza dipendere da altre librerie
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut raws = Vec::with_capacity(SOLVES);
    let mut pens = Vec::with_capacity(SOLVES);
    for _ in 0..SOLVES {
        raws.push(8000 + (next() % 20_000) as i64);
        pens.push(match next() % 100 {
            0..3 => Penalty::Dnf,
            3..7 => Penalty::Plus2,
            _ => Penalty::Ok,
        });
    }
    let dates: Vec<i64> = (0..SOLVES as i64).map(|i| 1_700_000_000_000 + i * 30_000).collect();

    let t = Instant::now();
    let mut stats = SessionStats::from_columns(raws, pens, dates, false);
    println!("caricamento con ao5 e ao12: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);

    let t = Instant::now();
    for kind in KINDS {
        black_box(stats.series(kind).len());
    }
    println!("tutte le {} medie da capo: {:.1} ms", KINDS.len(), t.elapsed().as_secs_f64() * 1e3);

    const ROUNDS: usize = 200;
    let t = Instant::now();
    for i in 0..ROUNDS {
        stats.append(12_000 + i as i64 * 7, Penalty::Ok, 1_800_000_000_000 + i as i64);
        for kind in KINDS {
            black_box(stats.current(kind));
            black_box(stats.best(kind));
        }
    }
    println!("solve nuova, valori attuali e migliori: {:.3} ms", t.elapsed().as_secs_f64() * 1e3 / ROUNDS as f64);

    let last = stats.len() - 1;
    let t = Instant::now();
    for i in 0..ROUNDS {
        let penalty = if i % 2 == 0 { Penalty::Plus2 } else { Penalty::Ok };
        stats.update(last - 3, 12_000, penalty);
    }
    println!("+2 su una solve recente: {:.3} ms", t.elapsed().as_secs_f64() * 1e3 / ROUNDS as f64);

    let t = Instant::now();
    for _ in 0..20 {
        stats.remove(last - 3);
        stats.insert(last - 3, 12_000, Penalty::Ok, 0);
    }
    println!("elimina e annulla una solve recente: {:.3} ms", t.elapsed().as_secs_f64() * 1e3 / 40.0);

    let middle = stats.len() / 2;
    let t = Instant::now();
    stats.remove(middle);
    println!("elimina una solve a metà sessione: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
}
