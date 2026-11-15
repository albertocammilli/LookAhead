//! Misura degli scrambler: `cargo run --release -p la-scramble --example velocita_scramble`.
//!
//! Tempo per costruire le tabelle, tempo medio e massimo di uno scramble per ogni tipo e,
//! per il 3x3, lunghezza media secondo il tempo dato alla ricerca.

use std::time::{Duration, Instant};

use la_puzzles::cubie::CubieCube;
use la_puzzles::rng::SeededRng;
use la_scramble::{cube3, generate, generate_within, small, square1};

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn main() {
    let t = Instant::now();
    cube3::tables();
    println!("tabelle 3x3: {:.0} ms", ms(t.elapsed()));
    for (name, build) in [
        ("2x2", (|| { let _ = small::solver_222(); }) as fn()),
        ("Pyraminx", || { let _ = small::solver_pyraminx(); }),
        ("Skewb", || { let _ = small::solver_skewb(); }),
        ("Square-1", || { let _ = square1::tables(); }),
    ] {
        let t = Instant::now();
        build();
        println!("tabelle {name}: {:.0} ms", ms(t.elapsed()));
    }

    println!("\n3x3: lunghezza e tempo secondo il tempo minimo di ricerca (300 stati)");
    for time_min in [0u64, 5, 10, 25, 50, 100] {
        let mut rng = SeededRng::new(1);
        let (mut total, mut worst, mut longest) = (0usize, Duration::ZERO, 0);
        let start = Instant::now();
        let n = 300;
        for _ in 0..n {
            let cc = CubieCube::random(&mut rng);
            let t = Instant::now();
            let sol = cube3::solve(&cc, cube3::MAX_LENGTH, Duration::from_millis(time_min), None).expect("soluzione");
            worst = worst.max(t.elapsed());
            total += sol.len();
            longest = longest.max(sol.len());
        }
        println!(
            "  {time_min:>3} ms: media {:.2} mosse (massimo {longest}), {:.1} ms a scramble, il più lento {:.1} ms",
            total as f64 / n as f64,
            ms(start.elapsed()) / n as f64,
            ms(worst)
        );
    }

    println!("\ntempo medio e massimo di uno scramble (100 per tipo)");
    let kinds = [
        "333", "333ni", "222", "444", "minx", "pyram", "skewb", "sq1", "clock", "333corners", "333edges", "333lsls", "222nobar",
        "case:pll_H@v2-yellow-green", "case:oll_27@v2-yellow-green", "case:zbll_T1_3@v2-yellow-green", "case:eg1_Pi_4@v2-yellow-green",
    ];
    for kind in kinds {
        let mut rng = SeededRng::new(2);
        let (mut worst, mut moves) = (Duration::ZERO, 0);
        let start = Instant::now();
        for _ in 0..100 {
            let t = Instant::now();
            let scr = if kind == "333" || kind == "333ni" {
                generate_within(kind, &mut rng, cube3::TIME_MIN)
            } else {
                generate(kind, &mut rng)
            }
            .expect("scramble");
            worst = worst.max(t.elapsed());
            moves += scr.split_whitespace().count();
        }
        println!("  {kind:<32} {:>7.2} ms in media, {:>7.2} ms il più lento, {:.1} mosse", ms(start.elapsed()) / 100.0, ms(worst), moves as f64 / 100.0);
    }
}
