//! Gli scrambler contro l'app Python (`golden/scramble.json`): tabelle dei risolutori, stati
//! casuali e scramble ottenuti ripetendo le stesse estrazioni. Dove la ricerca dipende dal
//! tempo (3x3) si confronta lo stato a cui porta lo scramble, altrove lo scramble stesso.

use std::collections::BTreeMap;
use std::time::Duration;

use la_puzzles::cubie::{CubieCube, SOLVED, move_index};
use la_puzzles::rng::ReplayRng;
use la_scramble::cube3::{self, Coords};
use la_scramble::non_wca::{self, NonWca};
use la_scramble::piece_solver::PieceSolver;
use la_scramble::{generate, generate_within, random_move, small, square1, training};
use serde::Deserialize;

type CubeRow = (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>);
type Draws = Vec<(usize, f64)>;

#[derive(Deserialize)]
struct Golden {
    cube3: Cube3,
    small: BTreeMap<String, serde_json::Value>,
    sq1: Sq1,
    random_move: BTreeMap<String, serde_json::Value>,
    non_wca: NonWcaData,
    training: Training,
}

#[derive(Deserialize)]
struct Cube3 {
    histograms: Vec<Vec<usize>>,
    coords: Vec<CoordRow>,
    phase2: Vec<Phase2Row>,
    scrambles: Vec<Cube3Scramble>,
}

#[derive(Deserialize)]
struct CoordRow {
    cube: CubeRow,
    coords: [usize; 6],
    prune: [u8; 3],
}

#[derive(Deserialize)]
struct Phase2Row {
    cube: CubeRow,
    state: [usize; 3],
    prune: [u8; 2],
}

#[derive(Deserialize)]
struct Cube3Scramble {
    bld: bool,
    draws: Draws,
    cube: CubeRow,
    suffix: Vec<String>,
}

#[derive(Deserialize)]
struct SmallSolver {
    size: usize,
    moves: Vec<String>,
    inverse: Vec<String>,
    histogram: Vec<usize>,
    walks: Vec<Walk>,
    scrambles: Vec<Recorded>,
}

#[derive(Deserialize)]
struct Walk {
    moves: Vec<usize>,
    index: usize,
    distance: u8,
}

#[derive(Deserialize)]
struct Recorded {
    draws: Draws,
    scramble: String,
}

#[derive(Deserialize)]
struct CornerRow {
    cube: CubeRow,
    pstate: Vec<usize>,
    index: usize,
    distance: u8,
    best: Option<Vec<usize>>,
}

#[derive(Deserialize)]
struct Sq1 {
    histograms: Vec<Vec<usize>>,
    states: Vec<Sq1State>,
    scrambles: Vec<Recorded>,
    strings: Vec<(Vec<i32>, String, Vec<i32>)>,
}

#[derive(Deserialize)]
struct Sq1State {
    draws: Draws,
    cube: [u32; 5],
    solution: Vec<i32>,
}

#[derive(Deserialize)]
struct ShortRow {
    length: usize,
    draws: Draws,
    scramble: String,
}

#[derive(Deserialize)]
struct NonWcaData {
    states: Vec<NonWcaState>,
    scrambles: Vec<NonWcaScramble>,
    bars: Vec<(Vec<usize>, bool)>,
}

#[derive(Deserialize)]
struct NonWcaState {
    kind: String,
    draws: Draws,
    cube: CubeRow,
}

#[derive(Deserialize)]
struct NonWcaScramble {
    kind: String,
    draws: Draws,
    scramble: Option<String>,
    cube: Option<CubeRow>,
}

#[derive(Deserialize)]
struct Training {
    two: Vec<CaseScramble>,
    merges: Vec<(Vec<usize>, Vec<usize>)>,
    openings: Vec<Opening>,
    relabels: Vec<(usize, Vec<usize>)>,
    limits: [usize; 4],
}

#[derive(Deserialize)]
struct CaseScramble {
    case: String,
    draws: Draws,
    scramble: String,
}

#[derive(Deserialize)]
struct Opening {
    n: usize,
    draws: Draws,
    moves: Vec<usize>,
}

fn golden() -> Golden {
    let path = format!("{}/../../golden/scramble.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cube(row: &CubeRow) -> CubieCube {
    CubieCube {
        cp: row.0.as_slice().try_into().unwrap(),
        co: row.1.as_slice().try_into().unwrap(),
        ep: row.2.as_slice().try_into().unwrap(),
        eo: row.3.as_slice().try_into().unwrap(),
    }
}

/// Lo stato a cui porta uno scramble del 3x3 e le mosse wide in fondo (3BLD).
fn reached(scramble: &str) -> (CubieCube, Vec<String>) {
    let names: Vec<&str> = scramble.split_whitespace().collect();
    let plain: Vec<usize> = names.iter().map_while(|n| move_index(n)).collect();
    assert!(plain.len() <= 21, "{scramble}");
    (SOLVED.apply_moves(&plain), names[plain.len()..].iter().map(|s| (*s).to_owned()).collect())
}

#[test]
fn tabelle_del_3x3() {
    let g = golden().cube3;
    let t = cube3::tables();
    assert_eq!(t.histograms().to_vec(), g.histograms);
    for (i, row) in g.coords.iter().enumerate() {
        let c = Coords::of(&cube(&row.cube));
        assert_eq!([c.tw, c.fl, c.ss, c.ue, c.de, c.cp], row.coords, "coordinate dello stato {i}");
        assert_eq!(t.prune1(&c), row.prune, "distanze dello stato {i}");
    }
    for (i, row) in g.phase2.iter().enumerate() {
        let c = Coords::of(&cube(&row.cube));
        let ud = t.ud_perm(&c).unwrap();
        assert_eq!([c.cp, ud, c.ss % 24], row.state, "fase 2, stato {i}");
        assert_eq!(t.prune2(c.cp, ud, c.ss % 24), row.prune, "fase 2, distanze dello stato {i}");
        assert_eq!(t.prune1(&c), [0, 0, 0]);
    }
    assert!(g.coords.len() >= 50 && g.phase2.len() >= 50);
}

#[test]
fn scramble_del_3x3_con_le_stesse_estrazioni() {
    let g = golden().cube3;
    let (mut seen_suffix, mut total) = (0, 0);
    for (i, row) in g.scrambles.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let scr = generate(if row.bld { "333ni" } else { "333" }, &mut rng).unwrap();
        assert!(rng.finished(), "scramble {i}: estrazioni avanzate");
        let (state, suffix) = reached(&scr);
        assert_eq!(state, cube(&row.cube), "scramble {i}: {scr}");
        assert_eq!(suffix, row.suffix, "scramble {i}: {scr}");
        assert!(!cube3::within_one_move(&state));
        let moves = scr.split_whitespace().count() - suffix.len();
        assert!(moves <= 21, "{scr}");
        total += moves;
        if let Some(first) = suffix.first() {
            // l'ultima mossa non è sull'asse della prima mossa di orientazione
            let last = scr.split_whitespace().nth(moves - 1).unwrap();
            let axis = |face: u8| "URFDLB".find(face as char).unwrap() % 3;
            assert_ne!(axis(last.as_bytes()[0]), axis(first.as_bytes()[0]), "{scr}");
            seen_suffix += 1;
        }
    }
    assert!(seen_suffix >= 10 && g.scrambles.len() >= 50);
    // cercando per 25 ms la media sta poco sopra le 20 mosse (la prima soluzione ne ha quasi 21)
    assert!(total * 10 <= g.scrambles.len() * 207, "media di {} mosse", total as f64 / g.scrambles.len() as f64);
}

fn check_small(name: &str, s: &PieceSolver, want: &SmallSolver) {
    assert_eq!(s.size, want.size, "{name}");
    assert_eq!(s.move_names, want.moves, "{name}");
    assert_eq!((0..s.n_moves()).map(|m| s.inverse_name(m)).collect::<Vec<_>>(), want.inverse, "{name}");
    assert_eq!(s.histogram(), want.histogram, "{name}");
    for (i, walk) in want.walks.iter().enumerate() {
        let idx = walk.moves.iter().fold(0, |idx, &m| s.apply(idx, m));
        assert_eq!((idx, s.distance(idx)), (walk.index, walk.distance), "{name}, percorso {i}");
    }
    for (i, row) in want.scrambles.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        assert_eq!(generate(name, &mut rng).unwrap(), row.scramble, "{name}, scramble {i}");
        assert!(rng.finished(), "{name}, scramble {i}: estrazioni avanzate");
    }
    assert!(want.walks.len() >= 40 && want.scrambles.len() >= 40);
}

#[test]
fn puzzle_piccoli() {
    let g = golden().small;
    let get = |name: &str| -> SmallSolver { serde_json::from_value(g[name].clone()).unwrap() };
    check_small("222", small::solver_222(), &get("222"));
    check_small("pyram", small::solver_pyraminx(), &get("pyram"));
    check_small("skewb", small::solver_skewb(), &get("skewb"));
    let corners: Vec<CornerRow> = serde_json::from_value(g["corners"].clone()).unwrap();
    let s = small::solver_222();
    let mut with_best = 0;
    for (i, row) in corners.iter().enumerate() {
        let pstate = training::corners_to_2x2(&cube(&row.cube));
        assert_eq!(pstate.as_slice(), row.pstate.as_slice(), "angoli {i}");
        let idx = s.index_from_sticker_perm(&pstate).unwrap();
        assert_eq!((idx, s.distance(idx)), (row.index, row.distance), "angoli {i}");
        if let Some(best) = &row.best {
            assert_eq!(small::best_exact_222(idx, usize::from(row.distance).max(9)).as_ref(), Some(best), "angoli {i}");
            with_best += 1;
        }
    }
    assert!(with_best >= 10);
    // uno stato che non è del 2x2: due adesivi dello stesso pezzo scambiati
    let mut broken = training::corners_to_2x2(&SOLVED);
    broken.swap(0, 16);
    assert_eq!(s.index_from_sticker_perm(&broken), None);
    assert_eq!(s.index_from_sticker_perm(&[0, 1]), None);
}

#[test]
fn square_uno() {
    let g = golden().sq1;
    assert_eq!(square1::tables().histograms().to_vec(), g.histograms);
    for (i, row) in g.states.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let c = square1::random_cube(&mut rng);
        assert!(rng.finished());
        assert_eq!([c.ul, c.ur, c.dl, c.dr, c.ml], row.cube, "stato {i}");
        assert_eq!(square1::solve(&c), row.solution, "soluzione dello stato {i}");
    }
    for (i, row) in g.scrambles.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        assert_eq!(generate("sq1", &mut rng).unwrap(), row.scramble, "scramble {i}");
        assert!(rng.finished());
    }
    for (moves, text, inverse) in &g.strings {
        assert_eq!(&square1::moves_to_string(moves), text, "{moves:?}");
        assert_eq!(&square1::invert_moves(moves), inverse, "{moves:?}");
    }
    assert!(g.states.len() >= 30 && g.scrambles.len() >= 40);
}

#[test]
fn random_move() {
    let g = golden().random_move;
    for name in ["444", "minx", "clock"] {
        let rows: Vec<Recorded> = serde_json::from_value(g[name].clone()).unwrap();
        for (i, row) in rows.iter().enumerate() {
            let mut rng = ReplayRng::new(row.draws.clone());
            assert_eq!(generate(name, &mut rng).unwrap(), row.scramble, "{name}, scramble {i}");
            assert!(rng.finished());
        }
        assert!(rows.len() >= 25);
    }
    let short: Vec<ShortRow> = serde_json::from_value(g["444_short"].clone()).unwrap();
    for row in &short {
        let mut rng = ReplayRng::new(row.draws.clone());
        assert_eq!(random_move::scramble_444(&mut rng, row.length), row.scramble);
        assert!(rng.finished());
    }
    assert_eq!(short.len(), 3);
}

#[test]
fn eventi_non_wca() {
    let g = golden().non_wca;
    for (i, row) in g.states.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let got = match NonWca::from_name(&row.kind).unwrap() {
            NonWca::Lsll => non_wca::partial_cube(&mut rng),
            NonWca::NoBars => non_wca::no_bar_cube(&mut rng),
            kind => non_wca::half_cube(kind == NonWca::Corners, &mut rng),
        };
        assert_eq!(got, cube(&row.cube), "{} numero {i}", row.kind);
        assert!(rng.finished(), "{} numero {i}: estrazioni avanzate", row.kind);
    }
    for (i, row) in g.scrambles.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let scr = generate(&row.kind, &mut rng).unwrap();
        assert!(rng.finished(), "{} numero {i}: estrazioni avanzate", row.kind);
        match (&row.scramble, &row.cube) {
            (Some(want), _) => assert_eq!(&scr, want, "{} numero {i}", row.kind),
            (None, Some(want)) => {
                let (state, suffix) = reached(&scr);
                assert_eq!(state, cube(want), "{} numero {i}: {scr}", row.kind);
                assert!(suffix.is_empty() && !scr.is_empty());
            }
            _ => panic!("riga senza risultato"),
        }
    }
    for (colors, want) in &g.bars {
        assert_eq!(non_wca::has_bar(colors.as_slice().try_into().unwrap()), *want, "{colors:?}");
    }
    assert!(g.states.len() >= 100 && g.scrambles.len() >= 80 && g.bars.len() >= 40);
    assert_eq!(NonWca::from_name("333"), None);
}

#[test]
fn algorithm_trainer_del_2x2_e_mattoni() {
    let g = golden().training;
    for (i, row) in g.two.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let scr = generate(&format!("case:{}@v2-yellow-green", row.case), &mut rng).unwrap();
        assert_eq!(scr, row.scramble, "{} (numero {i})", row.case);
        assert!(rng.finished(), "{}: estrazioni avanzate", row.case);
    }
    for (moves, want) in &g.merges {
        assert_eq!(&training::merge(moves), want, "{moves:?}");
    }
    for row in &g.openings {
        let mut rng = ReplayRng::new(row.draws.clone());
        assert_eq!(training::random_opening(&mut rng, row.n), row.moves);
        assert!(rng.finished());
    }
    let all: Vec<usize> = (0..18).collect();
    for (i, want) in &g.relabels {
        assert_eq!(&training::relabel(&all, &training::AXIS_SWAPS[*i]), want, "asse {i}");
    }
    assert_eq!(g.relabels.len(), training::AXIS_SWAPS.len());
    assert_eq!(g.limits, [training::MIN_CASE_LENGTH, training::MAX_LENGTH, training::OPENING_MOVES, training::OPENING_TRIES]);
    assert!(g.two.len() >= 70 && g.merges.len() >= 40);
}

#[test]
fn senza_tempo_minimo_lo_scramble_e_sempre_lo_stesso() {
    // con zero millisecondi il 3x3 dà la prima soluzione trovata: stesse estrazioni, stesso scramble
    let g = golden().cube3;
    let row = &g.scrambles[0];
    let first = generate_within("333", &mut ReplayRng::new(row.draws.clone()), Duration::ZERO).unwrap();
    let again = generate_within("333", &mut ReplayRng::new(row.draws.clone()), Duration::ZERO).unwrap();
    assert_eq!(first, again);
    assert_eq!(reached(&first).0, cube(&row.cube));
}
