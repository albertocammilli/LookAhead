//! Le regole degli scramble, controllate sui modelli dei puzzle: forma WCA/TNoodle, stati
//! vincolati degli eventi non WCA, casi dell'Algorithm trainer. Sono i controlli dei test
//! dell'app Python (`test_puzzles.py`, `test_reorganized_events.py`), con un generatore
//! ripetibile.

use std::collections::BTreeSet;

use la_puzzles::cases::{self, CaseSet};
use la_puzzles::cubie::{CubieCube, SOLVED, move_index, parity};
use la_puzzles::geometry::get_puzzle;
use la_puzzles::rng::{SeededRng, sample};
use la_puzzles::{Puzzle, cases_geo, clock, models, notation, square1};
use la_scramble::non_wca::{self, NonWca};
use la_scramble::{KINDS, cube3, generate, small, training};

fn puzzle_of(kind: &str) -> Puzzle {
    match kind {
        "222" | "222nobar" => Puzzle::Cube2,
        "444" | "444ni" => Puzzle::Cube4,
        "555" | "555ni" => Puzzle::Cube5,
        "666" => Puzzle::Cube6,
        "777" => Puzzle::Cube7,
        "fto" => Puzzle::Fto,
        "minx" => Puzzle::Megaminx,
        "pyram" => Puzzle::Pyraminx,
        "skewb" => Puzzle::Skewb,
        "sq1" => Puzzle::Sq1,
        "clock" => Puzzle::Clock,
        _ => Puzzle::Cube3,
    }
}

fn cube_of(scramble: &str) -> CubieCube {
    let moves: Vec<usize> = scramble.split_whitespace().map(|m| move_index(m).unwrap_or_else(|| panic!("mossa {m}"))).collect();
    SOLVED.apply_moves(&moves)
}

#[test]
fn ogni_tipo_da_uno_scramble_che_il_suo_puzzle_capisce() {
    let mut rng = SeededRng::new(1);
    for kind in KINDS {
        let puzzle = puzzle_of(kind);
        let mut seen = BTreeSet::new();
        for _ in 0..12 {
            let scr = generate(kind, &mut rng).unwrap();
            if puzzle != Puzzle::Clock {
                let alg = notation::parse(&scr, puzzle).unwrap_or_else(|e| panic!("{kind}: {scr}: {e}"));
                assert!(!alg.moves.is_empty(), "{kind}");
            }
            let state = models::apply_scramble(puzzle, &scr);
            assert!(!models::is_solved(puzzle, &state), "{kind}: {scr}");
            seen.insert(scr);
        }
        assert_eq!(seen.len(), 12, "{kind}: scramble ripetuti");
    }
}

#[test]
fn quattro_per_quattro() {
    let mut rng = SeededRng::new(2);
    let axis = |layer: &str| "UDRLFB".find(&layer[..1]).unwrap() / 2;
    for _ in 0..30 {
        let scr = generate("444", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert_eq!(moves.len(), 40);
        assert_eq!(notation::parse(&scr, Puzzle::Cube4).unwrap().moves, moves);
        // sullo stesso asse ogni strato una volta sola, finché non si cambia asse
        let mut run: Vec<&str> = Vec::new();
        for m in &moves {
            let layer = m.trim_end_matches(['2', '\'']);
            assert!(["U", "D", "R", "L", "F", "B", "Uw", "Rw", "Fw"].contains(&layer), "{m}");
            if run.last().is_some_and(|last| axis(last) != axis(layer)) {
                run.clear();
            }
            assert!(!run.contains(&layer), "{scr}");
            run.push(layer);
        }
    }
}

#[test]
fn cubi_grandi_bld_e_fto() {
    let mut rng = SeededRng::new(20);
    // 5x5 (60), 6x6 (80), 7x7 (100): lunghezze WCA/TNoodle e strati validi
    for (kind, puzzle, len, max_wide) in [
        ("555", Puzzle::Cube5, 60, 2usize),
        ("666", Puzzle::Cube6, 80, 3),
        ("777", Puzzle::Cube7, 100, 3),
    ] {
        for _ in 0..10 {
            let scr = generate(kind, &mut rng).unwrap();
            let moves: Vec<&str> = scr.split(' ').collect();
            assert_eq!(moves.len(), len, "{kind}");
            assert_eq!(notation::parse(&scr, puzzle).unwrap().moves, moves, "{kind}");
            if max_wide < 3 {
                assert!(moves.iter().all(|m| !m.starts_with('3')), "{kind}: {scr}");
            }
            if kind == "666" {
                assert!(moves.iter().all(|m| !matches!(m.trim_end_matches(['2', '\'']), "3Dw" | "3Lw" | "3Bw")), "{scr}");
            }
        }
    }
    // 4BLD: 40 mosse + orientazione x/y/z (al più due mosse)
    let mut orient4 = BTreeSet::new();
    for _ in 0..80 {
        let scr = generate("444ni", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert!((40..=42).contains(&moves.len()), "{scr}");
        assert_eq!(notation::parse(&scr, Puzzle::Cube4).unwrap().moves, moves);
        orient4.insert(moves[40..].join(" "));
    }
    assert!(orient4.len() >= 18, "orientazioni 4BLD: {}", orient4.len());
    // 5BLD: 60 mosse + orientazione 3Rw/3Fw/3Uw senza ripetere l'asse dell'ultima mossa
    let mut orient5 = BTreeSet::new();
    for _ in 0..80 {
        let scr = generate("555ni", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert!((60..=62).contains(&moves.len()), "{scr}");
        assert_eq!(notation::parse(&scr, Puzzle::Cube5).unwrap().moves, moves);
        if let Some(first_ori) = moves.get(60) {
            let axis = |m: &str| {
                let b = m.trim_start_matches('3').as_bytes()[0];
                match b {
                    b'U' | b'D' => 0,
                    b'R' | b'L' => 1,
                    _ => 2,
                }
            };
            assert_ne!(axis(moves[59]), axis(first_ori), "stesso asse: {scr}");
        }
        orient5.insert(moves[60..].join(" "));
    }
    assert!(orient5.len() >= 18, "orientazioni 5BLD: {}", orient5.len());
    // FMC: R' U' F <parte centrale> R' U' F senza cancellazioni ai giunti
    for _ in 0..20 {
        let scr = generate("333fm", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert!(moves.len() >= 8, "{scr}");
        assert_eq!(&moves[..3], ["R'", "U'", "F"], "{scr}");
        assert_eq!(&moves[moves.len() - 3..], ["R'", "U'", "F"], "{scr}");
        let core = &moves[3..moves.len() - 3];
        assert!(!core[0].starts_with(['F', 'B']), "cancellazione all'inizio: {scr}");
        assert!(!core[core.len() - 1].starts_with(['R', 'L']), "cancellazione alla fine: {scr}");
        assert!(!cube_of(&scr).is_solved(), "{scr}");
    }
    // FTO: 30 mosse in notazione di Gottlieb, ordine 3, stato mescolato
    for _ in 0..20 {
        let scr = generate("fto", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert_eq!(moves.len(), 30);
        assert_eq!(notation::parse(&scr, Puzzle::Fto).unwrap().moves, moves);
    }
}

#[test]
fn megaminx_e_clock() {
    let mut rng = SeededRng::new(3);
    for _ in 0..20 {
        let scr = generate("minx", &mut rng).unwrap();
        let lines: Vec<&str> = scr.split('\n').collect();
        assert_eq!(lines.len(), 7);
        for line in &lines {
            let moves: Vec<&str> = line.split(' ').collect();
            assert_eq!(moves.len(), 11);
            for (j, m) in moves[..10].iter().enumerate() {
                assert!(m.starts_with(if j % 2 == 0 { 'R' } else { 'D' }) && (m.ends_with("++") || m.ends_with("--")), "{line}");
            }
            assert_eq!(moves[10], if moves[9] == "D++" { "U" } else { "U'" });
        }
        assert_eq!(notation::parse(&scr, Puzzle::Megaminx).unwrap().moves.len(), 77);
    }
    let mut amounts = BTreeSet::new();
    for _ in 0..40 {
        let scr = generate("clock", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        let names: Vec<&str> = moves.iter().map(|m| m.trim_end_matches(|c: char| c.is_ascii_digit() || c == '+' || c == '-')).collect();
        assert_eq!(names, ["UR", "DR", "DL", "UL", "U", "R", "D", "L", "ALL", "y", "U", "R", "D", "L", "ALL"], "{scr}");
        assert_eq!(moves[9], "y2");
        for m in moves.iter().filter(|m| **m != "y2") {
            let digits: String = m.chars().filter(char::is_ascii_digit).collect();
            let amount: i32 = digits.parse().unwrap();
            assert!(amount <= 6 && (m.ends_with('+') || amount <= 5), "{m}");
            amounts.insert((amount, m.ends_with('+')));
        }
        assert!(clock::apply(&clock::ClockState::default(), &scr).is_ok());
    }
    assert_eq!(amounts.len(), 12, "da -5 a +6: {amounts:?}");
}

#[test]
fn due_per_due_pyraminx_skewb() {
    let mut rng = SeededRng::new(4);
    let two = small::solver_222();
    for _ in 0..30 {
        let scr = generate("222", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert_eq!(moves.len(), 11, "{scr}");
        assert!(moves.iter().all(|m| "URF".contains(&m[..1])));
        assert!(moves.windows(2).all(|w| w[0][..1] != w[1][..1]), "{scr}");
        // lo stato raggiunto dista almeno 4 mosse dal risolto
        let idx = moves.iter().fold(0, |idx, m| two.apply(idx, two.move_names.iter().position(|n| n == m).unwrap()));
        assert!(two.distance(idx) >= small::MIN_DISTANCE_222, "{scr}");
    }
    let skewb = small::solver_skewb();
    for _ in 0..30 {
        let scr = generate("skewb", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert_eq!(moves.len(), 11, "{scr}");
        let idx = moves.iter().fold(0, |idx, m| skewb.apply(idx, skewb.move_names.iter().position(|n| n == m).unwrap()));
        assert!(skewb.distance(idx) >= small::MIN_DISTANCE_SKEWB, "{scr}");
    }
    let pyraminx = small::solver_pyraminx();
    let mut tip_counts = BTreeSet::new();
    for _ in 0..60 {
        let scr = generate("pyram", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        let (big, tips): (Vec<&str>, Vec<&str>) = moves.iter().partition(|m| m.starts_with(char::is_uppercase));
        assert_eq!(big.len(), 11, "{scr}");
        assert_eq!(moves[..11], big[..], "le punte vanno in fondo: {scr}");
        let letters: String = tips.iter().map(|t| &t[..1]).collect();
        assert!("ulrb".contains(&letters) || letters.chars().all(|c| "ulrb".contains(c)), "{scr}");
        assert!(letters.chars().zip(letters.chars().skip(1)).all(|(a, b)| "ulrb".find(a) < "ulrb".find(b)), "{scr}");
        let idx = big.iter().fold(0, |idx, m| pyraminx.apply(idx, pyraminx.move_names.iter().position(|n| n == m).unwrap()));
        assert!(usize::from(pyraminx.distance(idx)) + tips.len() >= small::MIN_DISTANCE_PYRAMINX, "{scr}");
        tip_counts.insert(tips.len());
    }
    assert!(tip_counts.len() >= 4, "{tip_counts:?}");
}

#[test]
fn square_uno_nel_modello_di_tnoodle() {
    let mut rng = SeededRng::new(5);
    for _ in 0..25 {
        let scr = generate("sq1", &mut rng).unwrap();
        assert!(scr.starts_with('('), "{scr}");
        let moves = notation::parse(&scr, Puzzle::Sq1).unwrap().moves;
        // nessuna "/" impossibile, e l'inverso riporta al risolto
        let state = square1::apply(&square1::Square1State::default(), &moves).unwrap_or_else(|e| panic!("{scr}: {}", e.0));
        assert!(!square1::is_solved(&state), "{scr}");
        let back = square1::apply(&state, &notation::invert(&moves)).unwrap();
        assert!(square1::is_solved(&back), "{scr}");
    }
}

#[test]
fn tre_per_tre_e_blind() {
    let mut rng = SeededRng::new(6);
    let mut orientations = BTreeSet::new();
    for i in 0..40 {
        let bld = i % 2 == 1;
        let scr = generate(if bld { "333ni" } else { "333" }, &mut rng).unwrap();
        let names: Vec<&str> = scr.split(' ').collect();
        let plain: Vec<usize> = names.iter().map_while(|n| move_index(n)).collect();
        let wide = &names[plain.len()..];
        assert!(plain.len() >= 2 && plain.len() <= 21, "{scr}");
        assert!(plain.windows(2).all(|w| w[0] / 3 != w[1] / 3), "{scr}");
        // due facce opposte di fila stanno sempre nello stesso ordine (D U, L R, B F nello scramble,
        // cioè U D, R L, F B nella soluzione): niente doppioni come "U D U"
        assert!(plain.windows(2).all(|w| w[1] / 3 != w[0] / 3 + 3), "{scr}");
        assert!(!cube3::within_one_move(&SOLVED.apply_moves(&plain)));
        if bld {
            assert!(wide.len() <= 2 && wide.iter().all(|m| m.contains('w')), "{scr}");
            orientations.insert(wide.join(" "));
        } else {
            assert!(wide.is_empty(), "{scr}");
        }
    }
    assert!(orientations.len() >= 8, "{orientations:?}");
}

fn check_partial(cc: &CubieCube) {
    assert!(cc.is_valid());
    assert_eq!(cc.ep[4..8], [4, 5, 6, 7]);
    assert_eq!(cc.eo[4..8], [0; 4]);
    for pos in [4, 6, 7] {
        assert_eq!((usize::from(cc.cp[pos]), cc.co[pos]), (pos, 0));
    }
    for pos in [8, 10, 11] {
        assert_eq!((usize::from(cc.ep[pos]), cc.eo[pos]), (pos, 0));
    }
    assert_ne!((cc.cp[5], cc.co[5], cc.ep[9], cc.eo[9]), (5, 0, 9, 0));
}

/// Solo una metà mescolata, l'altra risolta, stato raggiungibile e non risolto.
fn check_half(cc: &CubieCube, corners: bool) {
    assert!(cc.is_valid());
    if corners {
        assert_eq!((cc.ep, cc.eo), (SOLVED.ep, SOLVED.eo));
        assert_eq!(parity(&cc.cp), 0);
    } else {
        assert_eq!((cc.cp, cc.co), (SOLVED.cp, SOLVED.co));
        assert_eq!(parity(&cc.ep), 0);
    }
    assert_ne!(*cc, SOLVED);
}

#[test]
fn stati_vincolati_degli_eventi_non_wca() {
    let mut rng = SeededRng::new(7);
    let mut states = BTreeSet::new();
    for _ in 0..100 {
        let cc = non_wca::partial_cube(&mut rng);
        check_partial(&cc);
        states.insert(cc);
    }
    assert!(states.len() > 95);
    for corners in [true, false] {
        let mut states = Vec::new();
        for _ in 0..200 {
            let cc = non_wca::half_cube(corners, &mut rng);
            check_half(&cc, corners);
            states.push(cc);
        }
        assert!(states.iter().collect::<BTreeSet<_>>().len() > 195);
        // tutti i pezzi si muovono e si girano, anche l'ultimo
        let n = if corners { 8 } else { 12 };
        for pos in 0..n {
            let (moved, turned) = if corners {
                (states.iter().any(|s| usize::from(s.cp[pos]) != pos), states.iter().any(|s| s.co[pos] != 0))
            } else {
                (states.iter().any(|s| usize::from(s.ep[pos]) != pos), states.iter().any(|s| s.eo[pos] != 0))
            };
            assert!(moved && turned, "pezzo {pos}");
        }
    }
    for _ in 0..100 {
        let cc = non_wca::no_bar_cube(&mut rng);
        assert!(!non_wca::has_bar(&training::corners_to_2x2(&cc).map(|s| s / 4)));
        assert_eq!(cc.co.iter().map(|&o| u32::from(o)).sum::<u32>() % 3, 0);
        assert_eq!((cc.cp[6], cc.co[6]), (6, 0));
    }
    assert!(non_wca::has_bar(&std::array::from_fn(|i| i / 4)));
}

#[test]
fn scramble_degli_eventi_non_wca() {
    let mut rng = SeededRng::new(8);
    let puzzle = get_puzzle(Puzzle::Cube3).unwrap();
    for kind in ["333lsls", "333corners", "333edges"] {
        for _ in 0..10 {
            let scr = generate(kind, &mut rng).unwrap();
            assert!(scr.split(' ').count() <= 21, "{scr}");
            let cc = cube_of(&scr);
            match NonWca::from_name(kind).unwrap() {
                NonWca::Lsll => check_partial(&cc),
                other => check_half(&cc, other == NonWca::Corners),
            }
            // sul modello geometrico: gli stessi colori del cubo a pezzi
            let moves: Vec<&str> = scr.split(' ').collect();
            let state = puzzle.apply(&puzzle.solved_state(), &moves).unwrap();
            assert_eq!(state.as_slice(), cc.to_facelets().as_slice());
            if kind == "333corners" {
                // spigoli e centri restano al loro posto
                for (face, row) in state.chunks(9).enumerate() {
                    for at in [1, 3, 4, 5, 7] {
                        assert_eq!(usize::from(row[at]), face, "{scr}");
                    }
                }
            }
        }
    }
    let cube2 = get_puzzle(Puzzle::Cube2).unwrap();
    for _ in 0..20 {
        let scr = generate("222nobar", &mut rng).unwrap();
        let moves: Vec<&str> = scr.split(' ').collect();
        assert_eq!(moves.len(), 11);
        // sul modello del 2x2: nessuna coppia dello stesso colore su nessuna faccia
        let state = cube2.apply(&cube2.solved_state(), &moves).unwrap();
        let colors: [usize; 24] = std::array::from_fn(|i| usize::from(state[i]));
        assert!(!non_wca::has_bar(&colors), "{scr}");
    }
}

/// Lo scramble di un caso dà proprio quel caso, con lo strato risolto sotto.
fn check_case(case_id: &str, rng: &mut SeededRng) -> String {
    let scr = generate(&cases::case_channel(case_id, "yellow", "green"), rng).unwrap();
    let case = cases::find_case(case_id).unwrap();
    if !case.set.on_cube() {
        // il puzzle vero dopo lo scramble; lo Skewb si guarda con lo strato risolto al suo colore
        let moves = notation::parse(&scr, case.set.puzzle()).unwrap().moves;
        let state = match case.set {
            CaseSet::Ns => cases_geo::alg_state(case.set, &notation::invert(&moves).join(" ")).unwrap(),
            _ => cases_geo::after(case.set.puzzle(), &moves).unwrap(),
        };
        assert!(cases_geo::valid_state(case.set, &state), "{case_id}: {scr}");
        assert_eq!(cases_geo::variants(case.set, &state).into_iter().min(), cases::key_of(case_id), "{case_id}: {scr}");
        // mai l'algoritmo al contrario
        let alg = notation::invert(&notation::parse(&case.alg, case.set.puzzle()).unwrap().moves);
        assert_ne!(moves, alg, "{case_id}: {scr}");
        return scr;
    }
    let mut cc = cube_of(&scr);
    if case.set.is_2x2() {
        cc = CubieCube { cp: cc.cp, co: cc.co, ..SOLVED };
    }
    assert_eq!(cases::case_key(case.set, &cc), cases::case_key(case.set, &cases::case_cube(case_id).unwrap()), "{case_id}: {scr}");
    assert!(cases::valid_state(case.set, &cc), "{case_id}: {scr}");
    scr
}

#[test]
fn scramble_dei_casi() {
    let mut rng = SeededRng::new(9);
    for case_id in ["oll_1", "oll_27", "oll_57", "pll_Ua", "pll_Gd", "pll_V", "cll_S_B", "cll_PBL_Diag"] {
        check_case(case_id, &mut rng);
    }
    // non l'algoritmo al contrario: una sequenza lunga come uno scramble, su tutte le facce
    for case_id in ["pll_H", "pll_Ua", "pll_T", "oll_27", "coll_S_B", "zbll_T1_3"] {
        for _ in 0..5 {
            let scr = check_case(case_id, &mut rng);
            let moves: Vec<&str> = scr.split(' ').collect();
            assert!((training::MIN_CASE_LENGTH..=training::MAX_LENGTH).contains(&moves.len()), "{case_id}: {scr}");
            assert!(moves.iter().map(|m| &m[..1]).collect::<BTreeSet<_>>().len() >= 4, "{case_id}: {scr}");
        }
    }
    // qualche caso di ogni set: i colori cambiano solo il canale, le mosse restano le stesse
    for set in CaseSet::ALL {
        let ids: Vec<&str> = cases::cases_of(set).iter().map(|c| c.id.as_str()).collect();
        for case_id in sample(&mut rng, &ids, 6) {
            let scr = check_case(case_id, &mut rng);
            let moves: Vec<&str> = scr.split(' ').collect();
            if !set.on_cube() {
                assert!(moves.len() <= if set.puzzle() == Puzzle::Megaminx { 46 } else { 12 }, "{case_id}: {scr}");
                assert!(set.puzzle() != Puzzle::Megaminx || !scr.contains("++") && !scr.contains("--"), "{case_id}: {scr}");
            } else if set.is_2x2() {
                assert!(moves.iter().all(|m| "URF".contains(&m[..1])), "{case_id}: {scr}"); // 2x2: solo U R F
                assert!(moves.len() <= 11, "{case_id}: {scr}");
            } else {
                assert!(moves.len() <= training::MAX_LENGTH, "{case_id}: {scr}");
            }
            for top in ["white", "yellow"] {
                assert_eq!(cases::parse_case_channel(&cases::case_channel(case_id, top, "green")).0, case_id);
            }
        }
    }
    // ogni caso dei set nuovi, non solo un campione
    for set in [CaseSet::Tcll, CaseSet::Ls, CaseSet::L4e, CaseSet::MinxOll, CaseSet::MinxPll, CaseSet::Ns] {
        for case in cases::cases_of(set) {
            check_case(&case.id, &mut rng);
        }
    }
    for case_id in ["wv_3", "tcll_p_Hammer_1", "ls_5_Pinwheel_2", "l4e_9", "moll_100", "mpll_30", "ns_pi_7"] {
        let scrambles: BTreeSet<String> = (0..10).map(|_| check_case(case_id, &mut rng)).collect();
        assert!(scrambles.len() >= 8, "{case_id}: {scrambles:?}");
    }
    // lo stesso caso non dà sempre lo stesso scramble
    let scrambles: BTreeSet<String> = (0..10).map(|_| check_case("pll_T", &mut rng)).collect();
    assert!(scrambles.len() >= 9);
}
