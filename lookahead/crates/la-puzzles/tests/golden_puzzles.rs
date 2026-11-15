//! I puzzle contro i risultati dell'app Python (`golden/puzzles.json`, `golden/notation.json`).
//! Le permutazioni e gli stati devono coincidere; le coordinate si confrontano con una piccola
//! tolleranza.

use std::collections::BTreeMap;

use la_puzzles::clock::{self, ClockState};
use la_puzzles::geometry::get_puzzle;
use la_puzzles::models::{self, State};
use la_puzzles::notation::{self, NotationError};
use la_puzzles::recon;
use la_puzzles::square1::{self, Square1State};
use la_puzzles::Puzzle;
use serde::Deserialize;
use serde::de::DeserializeOwned;

fn golden<T: DeserializeOwned>(name: &str) -> T {
    let path = format!("{}/../../golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn puzzle(name: &str) -> Puzzle {
    Puzzle::from_name(name).unwrap()
}

#[track_caller]
fn same(got: &[f64], want: &[f64], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (a, b) in got.iter().zip(want) {
        assert!((a - b).abs() <= 1e-9, "{what}: {got:?} invece di {want:?}");
    }
}

#[track_caller]
fn same_points<const N: usize>(got: &[[f64; N]], want: &[Vec<f64>], what: &str) {
    assert_eq!(got.len(), want.len(), "numero di punti, {what}");
    for (a, b) in got.iter().zip(want) {
        same(a, b, what);
    }
}

#[derive(Deserialize)]
struct PuzzlesGolden {
    geometry: BTreeMap<String, Geometry>,
    rotations: Vec<RotationCase>,
}

#[derive(Deserialize)]
struct Geometry {
    faces: Vec<String>,
    stickers: Vec<StickerRow>,
    face_polys3: Vec<Vec<Vec<f64>>>,
    face_polys2: Vec<Vec<Vec<f64>>>,
    cut_planes: Vec<(Vec<f64>, f64)>,
    solved: Vec<u8>,
    perms: BTreeMap<String, Vec<u16>>,
    turns: BTreeMap<String, TurnRow>,
}

#[derive(Deserialize)]
struct StickerRow {
    face: usize,
    poly3: Vec<Vec<f64>>,
    poly2: Vec<Vec<f64>>,
    center: Vec<f64>,
}

#[derive(Deserialize)]
struct TurnRow {
    axis: Vec<f64>,
    threshold: Option<f64>,
    angle: f64,
    order: usize,
    upper: Option<f64>,
    steps: i64,
    moving: usize,
}

#[derive(Deserialize)]
struct RotationCase {
    kind: String,
    r#move: String,
    fraction: f64,
    mask: Vec<bool>,
    matrix: Vec<Vec<f64>>,
}

#[test]
fn geometria_e_permutazioni() {
    let g: PuzzlesGolden = golden("puzzles.json");
    assert_eq!(g.geometry.len(), 6);
    let mut perms = 0;
    for (name, want) in &g.geometry {
        let p = get_puzzle(puzzle(name)).unwrap();
        assert_eq!(p.face_names, want.faces, "facce di {name}");
        assert_eq!(p.len(), want.stickers.len(), "adesivi di {name}");
        for (i, (s, w)) in p.stickers.iter().zip(&want.stickers).enumerate() {
            let label = format!("adesivo {i} di {name}");
            assert_eq!(s.face, w.face, "faccia, {label}");
            same_points(&s.poly3, &w.poly3, &label);
            same_points(&s.poly2, &w.poly2, &label);
            same(&s.center, &w.center, &label);
        }
        for (i, (a, b)) in p.face_polys3.iter().zip(&want.face_polys3).enumerate() {
            same_points(a, b, &format!("faccia {i} di {name} nello spazio"));
        }
        for (i, (a, b)) in p.face_polys2.iter().zip(&want.face_polys2).enumerate() {
            same_points(a, b, &format!("faccia {i} di {name} nel net"));
        }
        assert_eq!(p.cut_planes.len(), want.cut_planes.len(), "piani di taglio di {name}");
        for ((axis, distance), (want_axis, want_distance)) in p.cut_planes.iter().zip(&want.cut_planes) {
            same(axis, want_axis, &format!("piano di taglio di {name}"));
            same(&[*distance], &[*want_distance], &format!("piano di taglio di {name}"));
        }
        assert_eq!(p.solved, want.solved, "stato risolto di {name}");

        let mut names: Vec<&str> = p.move_names().collect();
        names.sort_unstable();
        assert_eq!(names, want.perms.keys().map(String::as_str).collect::<Vec<_>>(), "mosse di {name}");
        for (mv, perm) in &want.perms {
            assert_eq!(p.perm(mv).unwrap(), perm, "{mv} di {name}");
            perms += 1;
        }
        for (mv, w) in &want.turns {
            let (md, steps) = p.turn(mv).unwrap();
            let label = format!("{mv} di {name}");
            same(&md.axis, &w.axis, &label);
            assert_eq!((md.order, steps), (w.order, w.steps), "{label}");
            same(&[md.angle], &[w.angle], &label);
            match w.threshold {
                Some(t) => same(&[md.threshold], &[t], &label),
                None => assert!(md.threshold < -1e8, "{label}"),
            }
            match w.upper {
                Some(u) => same(&[md.upper], &[u], &label),
                None => assert!(md.upper.is_infinite(), "{label}"),
            }
            assert_eq!(p.moving_mask(md).iter().filter(|m| **m).count(), w.moving, "adesivi mossi da {label}");
        }
    }
    assert!(perms > 250, "confrontate solo {perms} permutazioni");

    for c in &g.rotations {
        let (mask, matrix) = get_puzzle(puzzle(&c.kind)).unwrap().turn_rotation(&c.r#move, c.fraction).unwrap();
        assert_eq!(mask, c.mask, "{} di {}", c.r#move, c.kind);
        same_points(&matrix, &c.matrix, &format!("rotazione {} di {}", c.r#move, c.kind));
    }
}

#[derive(Deserialize)]
struct NotationGolden {
    notation: Vec<NotationCase>,
    sq1: Sq1Golden,
    clock: Vec<ClockCase>,
    models: Vec<ModelCase>,
    recon: Vec<ReconCase>,
}

#[derive(Deserialize)]
struct NotationCase {
    kind: String,
    text: String,
    moves: Option<Vec<String>>,
    lines: Option<Vec<(String, usize, usize)>>,
    stm: Option<usize>,
    inverse: Option<Vec<String>>,
    token: Option<String>,
    message: Option<String>,
    message_en: Option<String>,
}

#[test]
fn notazione() {
    let g: NotationGolden = golden("notation.json");
    assert!(g.notation.len() > 85);
    let (mut read, mut refused) = (0, 0);
    for c in &g.notation {
        let label = format!("{:?} per {}", c.text, c.kind);
        match (notation::parse(&c.text, puzzle(&c.kind)), &c.moves) {
            (Ok(alg), Some(moves)) => {
                assert_eq!(&alg.moves, moves, "mosse, {label}");
                assert_eq!(Some(&alg.lines), c.lines.as_ref(), "righe, {label}");
                assert_eq!(Some(notation::stm(&alg.moves)), c.stm, "STM, {label}");
                assert_eq!(Some(notation::invert(&alg.moves)), c.inverse, "inverso, {label}");
                read += 1;
            }
            (Err(e), None) => {
                assert_eq!(Some(&e.token), c.token.as_ref(), "pezzo non riconosciuto, {label}");
                assert_eq!(Some(e.message(true)), c.message, "{label}");
                assert_eq!(Some(e.message(false)), c.message_en, "{label}");
                refused += 1;
            }
            (got, _) => panic!("{label}: {got:?}, ma l'app Python dà {:?} / {:?}", c.moves, c.token),
        }
    }
    assert!(read > 40 && refused > 25, "{read} letti, {refused} rifiutati");
}

#[derive(Deserialize)]
struct Sq1Golden {
    cases: Vec<Sq1Case>,
    pieces: Vec<PieceRow>,
    turns: Vec<(i64, i64)>,
    azimuths: Vec<(usize, (f64, f64))>,
}

#[derive(Deserialize)]
struct Sq1Case {
    scramble: String,
    state: Option<Sq1Row>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Sq1Row {
    pieces: Vec<u8>,
    slice_solved: bool,
    can_slash: bool,
    solved: bool,
    layers: Vec<Vec<(u8, usize)>>,
}

#[derive(Deserialize)]
struct PieceRow {
    piece: u8,
    corner: bool,
    colors: Vec<char>,
}

#[test]
fn square_uno() {
    let g: NotationGolden = golden("notation.json");
    assert!(g.sq1.cases.len() > 50);
    let (mut solved, mut refused) = (0, 0);
    for c in &g.sq1.cases {
        match (square1::apply_text(&Square1State::default(), &c.scramble), &c.state) {
            (Ok(state), Some(w)) => {
                assert_eq!(state.pieces.to_vec(), w.pieces, "pezzi dopo {:?}", c.scramble);
                assert_eq!(state.slice_solved, w.slice_solved, "strato centrale dopo {:?}", c.scramble);
                assert_eq!(square1::can_slash(&state), w.can_slash, "taglio dopo {:?}", c.scramble);
                assert_eq!(square1::is_solved(&state), w.solved, "risolto dopo {:?}", c.scramble);
                for (layer, want) in w.layers.iter().enumerate() {
                    assert_eq!(&square1::layer_pieces(&state, layer), want, "strato {layer} dopo {:?}", c.scramble);
                }
                solved += usize::from(w.solved);
            }
            (Err(e), None) => {
                let want = c.error.as_deref().unwrap();
                let unknown = NotationError { token: e.0.clone() }.message(true);
                assert!(want == e.0 || want == unknown, "errore dopo {:?}: {e:?} invece di {want:?}", c.scramble);
                refused += 1;
            }
            (got, _) => panic!("{:?}: {got:?}, ma l'app Python dà {:?}", c.scramble, c.error),
        }
    }
    assert!(solved >= 4 && refused >= 4, "{solved} risolti, {refused} rifiutati");
    for p in &g.sq1.pieces {
        assert_eq!(square1::is_corner(p.piece), p.corner, "pezzo {}", p.piece);
        assert_eq!(square1::piece_colors(p.piece), p.colors, "colori del pezzo {}", p.piece);
    }
    for &(v, want) in &g.sq1.turns {
        assert_eq!(square1::norm_turn(v), want, "giro di {v}");
    }
    for &(slot, want) in &g.sq1.azimuths {
        assert_eq!(square1::slot_azimuth(slot), want, "azimut della posizione {slot}");
    }
}

#[derive(Deserialize)]
struct ClockCase {
    scramble: String,
    dials: Option<Vec<u8>>,
    front: Option<bool>,
    error: Option<String>,
}

#[test]
fn clock_scramble() {
    let g: NotationGolden = golden("notation.json");
    assert!(g.clock.len() > 50);
    let mut refused = 0;
    for c in &g.clock {
        match (clock::apply(&ClockState::default(), &c.scramble), &c.dials) {
            (Ok(state), Some(dials)) => {
                assert_eq!(&state.dials.to_vec(), dials, "quadranti dopo {:?}", c.scramble);
                assert_eq!(Some(state.front_is_front), c.front, "faccia davanti dopo {:?}", c.scramble);
            }
            (Err(e), None) => {
                assert_eq!(Some(&e.0), c.error.as_ref(), "errore dopo {:?}", c.scramble);
                refused += 1;
            }
            (got, _) => panic!("{:?}: {got:?}, ma l'app Python dà {:?}", c.scramble, c.error),
        }
    }
    assert!(refused >= 5, "solo {refused} scramble rifiutati");
}

#[derive(Deserialize)]
struct ModelCase {
    kind: String,
    scramble: String,
    state: StateRow,
    solved: bool,
}

#[derive(Deserialize)]
struct StateRow {
    stickers: Option<Vec<u8>>,
    pieces: Option<Vec<u8>>,
    slice_solved: Option<bool>,
    dials: Option<Vec<u8>>,
    front: Option<bool>,
}

#[test]
fn stato_di_ogni_puzzle() {
    let g: NotationGolden = golden("notation.json");
    assert!(g.models.len() > 45);
    let mut solved = 0;
    for c in &g.models {
        let kind = puzzle(&c.kind);
        let state = models::apply_scramble(kind, &c.scramble);
        let label = format!("{} dopo {:?}", c.kind, c.scramble);
        match &state {
            State::Stickers(stickers) => assert_eq!(Some(stickers), c.state.stickers.as_ref(), "{label}"),
            State::Sq1(s) => assert_eq!((Some(s.pieces.to_vec()), Some(s.slice_solved)), (c.state.pieces.clone(), c.state.slice_solved), "{label}"),
            State::Clock(s) => assert_eq!((Some(s.dials.to_vec()), Some(s.front_is_front)), (c.state.dials.clone(), c.state.front), "{label}"),
        }
        assert_eq!(models::is_solved(kind, &state), c.solved, "risolto, {label}");
        solved += usize::from(c.solved);
    }
    assert!(solved > 15 && solved < g.models.len() - 15, "{solved} risolti su {}", g.models.len());
    for kind in Puzzle::ALL {
        assert!(models::is_solved(kind, &models::solved_state(kind)), "{}", kind.as_str());
    }
}

#[derive(Deserialize)]
struct ReconCase {
    kind: String,
    scramble: String,
    text: String,
    raw: i64,
    moves: Vec<String>,
    stm: usize,
    tps: f64,
    lines: Vec<(String, usize)>,
    solved: bool,
    error: String,
    error_en: String,
}

#[test]
fn ricostruzioni() {
    let g: NotationGolden = golden("notation.json");
    assert_eq!(g.recon.len(), 80);
    let (mut solved, mut errors) = (0, 0);
    for c in &g.recon {
        let info = recon::analyze(puzzle(&c.kind), &c.scramble, &c.text, c.raw);
        let label = format!("{:?} sullo scramble {:?} di {}", c.text, c.scramble, c.kind);
        assert_eq!(info.alg.moves, c.moves, "mosse, {label}");
        assert_eq!((info.stm, info.solved), (c.stm, c.solved), "STM e risolto, {label}");
        assert!((info.tps - c.tps).abs() <= 1e-12 * c.tps.abs().max(1.0), "TPS, {label}");
        assert_eq!(info.lines, c.lines, "righe, {label}");
        let message = |italian: bool| info.error.as_ref().map(|e| e.message(italian)).unwrap_or_default();
        assert_eq!((message(true), message(false)), (c.error.clone(), c.error_en.clone()), "errore, {label}");
        solved += usize::from(info.solved);
        errors += usize::from(info.error.is_some());
    }
    assert!(solved > 30 && errors > 15, "{solved} risolte, {errors} con errori");
}
