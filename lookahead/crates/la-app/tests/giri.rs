//! I giri animati della riproduzione: il giro che il guscio manda all'interfaccia, fatto fino in
//! fondo, deve portare esattamente allo stato successivo. Vale per ogni mossa di ogni modello ad
//! adesivi, per lo Square-1 e per le ricostruzioni dei dati d'oro (`golden/notation.json`).
//!
//! Il test scrive anche `<cartella di build>/tmp/giri.json` (modello, stati e giri di una
//! ricostruzione per puzzle): lo legge `lookahead/app/tests/prova_giri.mjs`, che prova il calcolo
//! dei fotogrammi fatto dall'interfaccia.

use la_puzzles::Puzzle;
use la_puzzles::geometry::{M3, V3, get_puzzle, rotate, rotation_matrix};
use la_puzzles::models::{self, State};
use la_puzzles::notation;
use la_app::preview::{self, Piece3, Preview, Turn};
use serde::Deserialize;

const GEOMETRIC: [Puzzle; 10] = [
    Puzzle::Cube2,
    Puzzle::Cube3,
    Puzzle::Cube4,
    Puzzle::Cube5,
    Puzzle::Cube6,
    Puzzle::Cube7,
    Puzzle::Pyraminx,
    Puzzle::Skewb,
    Puzzle::Megaminx,
    Puzzle::Fto,
];

fn close(a: V3, b: V3, eps: f64) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= eps)
}

/// Gli stessi punti, in qualsiasi ordine.
fn same_points(a: &[V3], b: &[V3], eps: f64) -> bool {
    a.len() == b.len() && a.iter().all(|&p| b.iter().any(|&q| close(p, q, eps)))
}

/// Lo stato che si ottiene girando davvero gli adesivi: ogni adesivo che gira, ruotato
/// dell'angolo finale, deve cadere esattamente sopra un altro adesivo e portarci il suo colore.
#[track_caller]
fn turned_stickers(kind: Puzzle, mv: &str, state: &[u8]) -> Vec<u8> {
    let puzzle = get_puzzle(kind).unwrap();
    let Some(Turn::Layer { axis, angle, lower, upper, sides }) = preview::turn(kind, mv) else {
        panic!("{kind:?} {mv}: nessun giro di strato")
    };
    assert_eq!(sides.len(), puzzle.len(), "{kind:?} {mv}");
    assert!((axis.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-12, "{kind:?} {mv}: asse non unitario");
    let rotation = rotation_matrix(axis, angle.to_radians());
    let mut next = state.to_vec();
    let mut moved = 0;
    for (i, (side, sticker)) in sides.chars().zip(&puzzle.stickers).enumerate() {
        // i piani del taglio separano davvero i tre pezzi: nessun adesivo sta a cavallo
        let d: f64 = sticker.center.iter().zip(&axis).map(|(a, b)| a * b).sum();
        let span: Vec<f64> = sticker.poly3.iter().map(|p| p.iter().zip(&axis).map(|(a, b)| a * b).sum()).collect();
        match side {
            '0' => assert!(span.iter().all(|&v| v <= lower.unwrap() + 1e-5), "{kind:?} {mv}: adesivo {i} oltre il piano sotto"),
            '2' => assert!(span.iter().all(|&v| v >= upper.unwrap() - 1e-5), "{kind:?} {mv}: adesivo {i} oltre il piano sopra"),
            '1' => {
                assert!(lower.is_none_or(|t| span.iter().all(|&v| v >= t - 1e-5)), "{kind:?} {mv}: adesivo {i} tagliato sotto");
                assert!(upper.is_none_or(|t| span.iter().all(|&v| v <= t + 1e-5)), "{kind:?} {mv}: adesivo {i} tagliato sopra");
                assert!(lower.is_none_or(|t| d > t) && upper.is_none_or(|t| d < t), "{kind:?} {mv}: adesivo {i}");
            }
            other => panic!("{kind:?} {mv}: lato {other}"),
        }
        if side != '1' {
            continue;
        }
        moved += 1;
        let center = rotate(&rotation, sticker.center);
        let points: Vec<V3> = sticker.poly3.iter().map(|&p| rotate(&rotation, p)).collect();
        let landing: Vec<usize> = (0..puzzle.len()).filter(|&j| close(puzzle.stickers[j].center, center, 1e-6)).collect();
        assert_eq!(landing.len(), 1, "{kind:?} {mv}: l'adesivo {i} non cade su un adesivo");
        assert!(same_points(&points, &puzzle.stickers[landing[0]].poly3, 1e-6), "{kind:?} {mv}: l'adesivo {i} non combacia");
        next[landing[0]] = state[i];
    }
    assert!(moved > 0, "{kind:?} {mv}: non gira niente");
    // senza piano sotto gira tutto il puzzle
    assert_eq!(lower.is_none(), moved == puzzle.len(), "{kind:?} {mv}");
    next
}

fn rotated_piece(piece: &Piece3, m: &M3) -> Piece3 {
    let mut piece = piece.clone();
    for face in &mut piece.faces {
        for p in &mut face.points {
            *p = rotate(m, *p);
        }
    }
    piece
}

/// Lo stesso pezzo nello spazio: le stesse facce (colore e punti), in qualsiasi ordine.
fn same_piece(a: &Piece3, b: &Piece3) -> bool {
    a.faces.len() == b.faces.len() && a.faces.iter().all(|f| b.faces.iter().any(|g| f.fill == g.fill && same_points(&f.points, &g.points, 2e-3)))
}

/// I pezzi dello Square-1 dopo aver fatto il giro fino in fondo, come fa l'interfaccia.
#[track_caller]
fn turned_pieces(mv: &str, pieces: &[Piece3]) -> Vec<Piece3> {
    let Some(Turn::Sq1 { top, bottom, slash }) = preview::turn(Puzzle::Sq1, mv) else { panic!("sq1 {mv}: nessun giro") };
    let azimuth = la_puzzles::square1::TWIST_AXIS_AZIMUTH.to_radians();
    let flip = rotation_matrix([azimuth.sin(), 0.0, azimuth.cos()], std::f64::consts::PI);
    pieces
        .iter()
        .map(|piece| {
            let shift = match piece.layer {
                0 => top,
                2 => bottom,
                _ => 0.0,
            };
            let mut piece = rotated_piece(piece, &rotation_matrix([0.0, 1.0, 0.0], shift.to_radians()));
            if slash && piece.right {
                piece = rotated_piece(&piece, &flip);
            }
            piece
        })
        .collect()
}

/// Controlla che il giro di `mv`, fatto fino in fondo da `state`, dia `next`.
#[track_caller]
fn check_turn(kind: Puzzle, mv: &str, state: &State, next: &State) {
    match (state, next) {
        (State::Stickers(before), State::Stickers(after)) => {
            assert_eq!(&turned_stickers(kind, mv, before), after, "{kind:?} {mv}: il giro non porta allo stato successivo");
        }
        (State::Sq1(_), State::Sq1(_)) => {
            let (Preview::Shapes { pieces: before, .. }, Preview::Shapes { pieces: after, .. }) = (preview::of_state(state.clone()), preview::of_state(next.clone())) else {
                panic!("figure")
            };
            let turned = turned_pieces(mv, &before);
            let mut free: Vec<&Piece3> = after.iter().collect();
            for piece in &turned {
                let found = free.iter().position(|other| same_piece(piece, other));
                assert!(found.is_some(), "sq1 {mv}: un pezzo girato non combacia con lo stato successivo");
                free.swap_remove(found.unwrap());
            }
            assert!(free.is_empty(), "sq1 {mv}");
        }
        _ => panic!("{kind:?} {mv}: stati di tipo diverso"),
    }
}

/// Fa le mosse una alla volta controllando ogni giro; restituisce gli stati (uno in più delle
/// mosse fatte) e quante mosse ha controllato. Si ferma alla prima mossa impossibile.
fn play(kind: Puzzle, scramble: &str, moves: &[String]) -> Vec<State> {
    let mut states = vec![models::apply_scramble(kind, scramble)];
    for mv in moves {
        let Ok(next) = models::apply_moves(kind, states.last().unwrap(), std::slice::from_ref(mv)) else { break };
        check_turn(kind, mv, states.last().unwrap(), &next);
        states.push(next);
    }
    states
}

#[test]
fn ogni_mossa_dei_modelli_ad_adesivi() {
    for kind in GEOMETRIC {
        let puzzle = get_puzzle(kind).unwrap();
        // uno stato in cui ogni adesivo ha un colore suo: un errore non si può nascondere
        let state: Vec<u8> = (0..puzzle.len()).map(|i| i as u8).collect();
        let mut names: Vec<&str> = puzzle.move_names().collect();
        names.sort_unstable();
        assert!(names.len() >= 9, "{kind:?}");
        for mv in names {
            assert_eq!(turned_stickers(kind, mv, &state), puzzle.apply_move(&state, mv).unwrap(), "{kind:?} {mv}");
        }
    }
}

#[test]
fn giri_dello_square1() {
    assert_eq!(preview::sq1_turn_amounts("/"), Some((0.0, 0.0, true)));
    assert_eq!(preview::sq1_turn_amounts("(3,-2)"), Some((-90.0, -60.0, false)));
    assert_eq!(preview::sq1_turn_amounts("(1,0"), Some((-30.0, 0.0, false)));
    assert_eq!(preview::sq1_turn_amounts("boh"), None);
    assert_eq!(preview::turn(Puzzle::Clock, "UR3+"), None);
    assert_eq!(preview::turn(Puzzle::Cube3, "boh"), None);
    // uno scramble vero, mossa per mossa, dal risolto
    let text = "(-5,2) / (6,6) / (3,0) / (3,3) / (5,2) / (2,2) / (0,-4) / (4,4) / (5,6) / (6,-4) / (-2,-3) / (6,-2) / (4,-2) /";
    let moves = notation::parse(text, Puzzle::Sq1).unwrap().moves;
    assert_eq!(play(Puzzle::Sq1, "", &moves).len(), moves.len() + 1);
    assert!(moves.len() >= 26);
}

#[derive(Deserialize)]
struct Golden {
    recon: Vec<Recon>,
}

#[derive(Deserialize)]
struct Recon {
    kind: String,
    scramble: String,
    text: String,
}

/// Ricostruzioni scritte come le scrive chi usa l'app: fasi su più righe, rotazioni, mosse
/// larghe, fette, punte del Pyraminx, `++` e `--` del Megaminx, 5x5-7x7 e FTO.
const WRITTEN: [(Puzzle, &str, &str); 11] = [
    (
        Puzzle::Cube3,
        "D2 F2 U' B2 U' R2 F2 U2 L2 U' R' B' D' L U B2 L' F' D2 R",
        "x2 y' // ispezione\nR' D' F D2 L' // croce\nU R U' R' y L' U' L // primo slot\nRw U Rw' U2 M' U M // spigoli\nF R U R' U' F' // OLL\nR2 u R' U R' U' R u' R2 y' R' U R // PLL\nE S M2 x' z2",
    ),
    (Puzzle::Cube2, "R U2 F' R2 U' F R' U F2", "x y2 // faccia\nR U R' U' R U R' // primo strato\nF R U R' U' F' U2 // CLL\nR2 U' R2 U2 F2 U' R2"),
    (
        Puzzle::Cube4,
        "R U2 Fw2 D' Rw' B2 Uw L2 Fw' R2 U Rw2 B' Dw2 F",
        "z2 // centri\nRw U Rw' Uw2 3Rw U2 3Rw' // coppie\nUw' R U R' Uw x y' // 3x3\nRw2 B2 U2 Lw U2 Rw' U2 Rw U2 F2 Rw F2 Lw' B2 Rw2 // parità\nLw' Dw2 Fw Bw' 3Uw",
    ),
    (
        Puzzle::Cube5,
        "Rw U2 Fw' D Bw2 Lw' Uw2 R2 F' Dw B2 Rw' U' L2 Fw2 D2 Bw' R U2 Lw",
        "x y' // centri\nRw U Rw' U' 3Rw U2 3Rw' // centri\nUw R U' R' Uw' Dw' L' U L Dw // spigoli\nRw2 B2 U2 Lw U2 Rw' U2 Rw U2 F2 Rw F2 Lw' B2 Rw2 // parità\nR U R' U' F' U F",
    ),
    (
        Puzzle::Cube6,
        "3Rw U2 3Fw' D' Bw2 3Uw L2 Rw' F2 Dw' B2 Lw U' R2 Fw2 D2 Bw' 3Rw' U2 Lw",
        "z2 // centri\n3Rw U 3Rw' 3Uw2 Rw U2 Rw' // centri\nUw R U' R' Uw' 3Fw U' 3Fw' // spigoli\nR U R' U' F' U F R U2 R' U' R U' R'",
    ),
    (
        Puzzle::Cube7,
        "3Rw U2 3Fw' 3Dw' Bw2 3Uw L2 3Lw' F2 Dw' 3Bw2 Rw U' R2 Fw2 D2 Bw' 3Rw' U2 3Lw",
        "x2 y // centri\n3Rw U 3Rw' 3Lw' U' 3Lw 3Uw2 3Dw // centri\n3Fw R U' R' 3Fw' 3Bw' L' U L 3Bw // spigoli\nRw U Rw' U' R U R' U' F R U R' U' F'",
    ),
    (Puzzle::Pyraminx, "U L' R B' U' L B R' u l' r b'", "u' l r' b // punte\nR' L U' B // primo strato\nR U R' U R U R' // ultimo strato\nL' U' L U' L' U' L"),
    (Puzzle::Skewb, "U L' R B' U R' L B U'", "x2 y // faccia\nR' L R B' // primo strato\nR U' R' U z // centri\nL' B L B' U R U'\nR' B R B' // fine"),
    (
        Puzzle::Megaminx,
        "R++ D-- R-- D++ R++ D-- R++ D++ R-- D-- U' R-- D++ R++ D-- R++ D++ R-- D-- R++ D++ U",
        "U' R U R' // stella\nF' L' F L BL BR' // primo strato\nR2 U2' R' U2 DR DBR' B DBL' DL // secondo strato\nR++ D-- R-- D++ U2 F2' L2",
    ),
    (Puzzle::Sq1, "(0,-1) / (4,1) / (-3,0) / (5,-4) / (-3,0) / (1,-3) /", "/ (3,0) / (-3,-3) / (0,3) / // forma\n(1,0) / (-1,-1) / (0,1) // angoli\n(6,6) / (0,-1) / (1,1) /"),
    (
        Puzzle::Fto,
        "U R' F L' D B' BR BL' U' R F' L D' B BR' BL",
        "U R' U' R // centri\nF L' F' L BR BL' BR' BL // triangoli\nUw Rw' Fw Lw' Dw Bw' BRw BLw' // mosse larghe\nD B' D' B",
    ),
];

#[derive(serde::Serialize)]
struct Sample {
    puzzle: &'static str,
    moves: Vec<String>,
    model: Option<preview::Model>,
    frames: Vec<Preview>,
    turns: Vec<Option<Turn>>,
}

#[test]
fn ricostruzioni() {
    // quelle dei dati d'oro, scritte con tutte le varianti della notazione (i 7 puzzle dell'app Python)
    let path = format!("{}/../../golden/notation.json", env!("CARGO_MANIFEST_DIR"));
    let golden: Golden = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut checked = std::collections::BTreeMap::new();
    for recon in &golden.recon {
        let kind = Puzzle::from_name(&recon.kind).unwrap();
        if !kind.has_recon() {
            continue;
        }
        let Ok(alg) = notation::parse(&recon.text, kind) else { continue };
        *checked.entry(kind.as_str()).or_insert(0) += play(kind, &recon.scramble, &alg.moves).len() - 1;
    }
    for kind in [Puzzle::Cube2, Puzzle::Cube3, Puzzle::Cube4, Puzzle::Pyraminx, Puzzle::Skewb, Puzzle::Megaminx, Puzzle::Sq1] {
        assert!(checked.get(kind.as_str()).is_some_and(|&n| n > 0), "{kind:?}: nessuna mossa controllata nei dati d'oro: {checked:?}");
    }

    // quelle scritte qui: coprono tutti i puzzle con ricostruzione (inclusi 5x5-7x7 e FTO)
    let mut samples = Vec::new();
    let mut written_kinds = std::collections::BTreeSet::new();
    for (kind, scramble, text) in WRITTEN {
        written_kinds.insert(kind.as_str());
        let moves = notation::parse(text, kind).unwrap_or_else(|e| panic!("{kind:?}: {e}")).moves;
        let states = play(kind, scramble, &moves);
        assert_eq!(states.len(), moves.len() + 1, "{kind:?}: una mossa non si può fare");
        assert!(moves.len() >= 18, "{kind:?}");
        samples.push(Sample {
            puzzle: kind.as_str(),
            turns: moves.iter().map(|mv| preview::turn(kind, mv)).collect(),
            moves,
            model: preview::model(kind),
            frames: states.into_iter().map(preview::of_state).collect(),
        });
    }
    for kind in Puzzle::ALL.into_iter().filter(|k| k.has_recon()) {
        assert!(written_kinds.contains(kind.as_str()), "{kind:?}: manca da WRITTEN");
    }
    // gli stessi dati per la prova dell'interfaccia (Node)
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("giri.json");
    std::fs::write(&out, serde_json::to_string(&samples).unwrap()).unwrap();
}
