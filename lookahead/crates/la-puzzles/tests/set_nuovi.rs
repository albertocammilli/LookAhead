//! I set che l'app Python non aveva: Winter Variation, TCLL, LS, L4E, OLL e PLL del Megaminx,
//! NS. Gli stati si costruiscono pezzo per pezzo, senza guardare la lista dei casi: la lista
//! deve coprirli tutti, una volta sola, e ogni algoritmo deve risolvere davvero il suo caso.

use std::collections::{BTreeMap, BTreeSet};

use la_puzzles::Puzzle;
use la_puzzles::cases::{self, CaseSet};
use la_puzzles::cases_geo::{self as geo, Stickers};
use la_puzzles::cubie::{CubieCube, SOLVED};
use la_puzzles::geometry::get_puzzle;
use la_puzzles::models::{State, is_solved};
use la_puzzles::notation;
use la_puzzles::rng::SeededRng;

const NEW: [CaseSet; 7] = [CaseSet::Wv, CaseSet::Tcll, CaseSet::Ls, CaseSet::L4e, CaseSet::MinxOll, CaseSet::MinxPll, CaseSet::Ns];

fn permutations(n: u8) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = vec![Vec::new()];
    for k in 0..n {
        out = out
            .into_iter()
            .flat_map(|p| {
                (0..=p.len()).map(move |at| {
                    let mut q = p.clone();
                    q.insert(at, k);
                    q
                })
            })
            .collect();
    }
    out
}

/// Le cifre di `n` in una base, `len` posti.
fn digits(n: usize, base: usize, len: usize) -> Vec<usize> {
    (0..len as u32).map(|i| n / base.pow(i) % base).collect()
}

/// La chiave di ogni caso possibile del set, con il numero dei suoi stati.
type Keys = BTreeMap<Vec<u8>, usize>;

fn count(keys: &mut Keys, key: Vec<u8>) {
    *keys.entry(key).or_default() += 1;
}

/// Gli stati di un set del 3x3 o del 2x2, dagli angoli sopra e nello slot.
fn cube_states(set: CaseSet) -> Keys {
    let mut keys = Keys::new();
    if set == CaseSet::Wv {
        // la coppia pronta (R U R' dal risolto) e gli angoli sopra girati in ogni modo
        let ready = SOLVED.apply_moves(&[3, 0, 5]);
        for co in (0..81).map(|n| digits(n, 3, 4)).filter(|co| co.iter().sum::<usize>() % 3 == 0) {
            let mut ll = SOLVED;
            for (i, o) in co.iter().enumerate() {
                ll.co[i] = *o as u8;
            }
            let cc = ll.mul(&ready);
            assert!(cases::valid_state(set, &cc));
            count(&mut keys, cases::case_key(set, &cc));
        }
        return keys;
    }
    for p in permutations(5) {
        for co in (0..243).map(|n| digits(n, 3, 5)).filter(|co| co.iter().sum::<usize>() % 3 == 0) {
            let mut cc: CubieCube = SOLVED;
            cc.cp[..5].copy_from_slice(&p);
            for (i, o) in co.iter().enumerate() {
                cc.co[i] = *o as u8;
            }
            let wanted = match set {
                CaseSet::Tcll => p[4] == 4 && co[4] != 0,
                _ => p[4] != 4,
            };
            assert_eq!(cases::valid_state(set, &cc), wanted);
            if wanted {
                count(&mut keys, cases::case_key(set, &cc));
            }
        }
    }
    keys
}

/// Gli stati di un set degli altri puzzle. Non si costruiscono a mano: partendo dal risolto si
/// compongono tutti gli algoritmi del set (e le mosse libere) finché non ne escono di nuovi, e
/// si confronta il totale con quello calcolato contando i pezzi.
fn reached(set: CaseSet, expected: usize) -> Keys {
    let puzzle = set.puzzle();
    let mut generators: Vec<Stickers> = cases::cases_of(set).iter().map(|c| cases::case_stickers(&c.id).unwrap().clone()).collect();
    if set != CaseSet::Ns {
        generators.push(geo::after(puzzle, &["U"]).unwrap());
    } else {
        // lo stesso stato tenuto in un altro modo
        let more: Vec<Stickers> = generators.iter().flat_map(|s| (0..geo::same_case_len(set, s)).map(|i| geo::same_case_at(set, s, i)).collect::<Vec<_>>()).collect();
        generators.extend(more);
    }
    let start = geo::solved(puzzle);
    let mut seen: BTreeSet<Stickers> = BTreeSet::from([start.clone()]);
    let mut queue = vec![start];
    while let Some(s) = queue.pop() {
        for g in &generators {
            let next = geo::mul(&s, g);
            if !seen.contains(&next) {
                assert!(geo::valid_state(set, &next));
                seen.insert(next.clone());
                queue.push(next);
            }
        }
        assert!(seen.len() <= expected, "{set:?}: più stati di quelli possibili");
    }
    assert_eq!(seen.len(), expected, "{set:?}: stati raggiunti");
    let mut keys = Keys::new();
    for s in &seen {
        count(&mut keys, geo::variants(set, s).into_iter().min().unwrap());
    }
    keys
}

/// Gli orientamenti dell'ultimo strato del Megaminx: 3⁴ · 2⁴, a meno dei cinque giri di U.
fn minx_orientations() -> usize {
    let mut keys = BTreeSet::new();
    for c in (0..243).map(|n| digits(n, 3, 5)).filter(|c| c.iter().sum::<usize>() % 3 == 0) {
        for e in (0..32).map(|n| digits(n, 2, 5)).filter(|e| e.iter().sum::<usize>() % 2 == 0) {
            let turned = |k: usize| (0..5).map(|i| (c[(i + k) % 5], e[(i + k) % 5])).collect::<Vec<_>>();
            keys.insert((0..5).map(turned).min().unwrap());
        }
    }
    keys.len()
}

fn list_keys(set: CaseSet) -> BTreeSet<Vec<u8>> {
    let cases = cases::cases_of(set);
    let keys: BTreeSet<Vec<u8>> = cases.iter().map(|c| cases::key_of(&c.id).unwrap()).collect();
    assert_eq!(keys.len(), cases.len(), "{set:?}: casi doppi");
    keys
}

/// Le probabilità di ogni caso sono gli stati contati qui, il risolto escluso.
fn check_probabilities(set: CaseSet, keys: &Keys) {
    let total: usize = keys.values().sum();
    for (id, p) in cases::probabilities(set) {
        let want = keys[&cases::key_of(id).unwrap()] as f64 / total as f64;
        assert!((p - want).abs() < 1e-12, "{id}: {p} invece di {want}");
    }
    assert!((cases::probabilities(set).values().sum::<f64>() - 1.0).abs() < 1e-9);
}

#[test]
fn set_del_cubo_completi() {
    for (set, states, total) in [(CaseSet::Wv, 27, 27), (CaseSet::Tcll, 2 * 648, 86), (CaseSet::Ls, 7776, 486)] {
        let keys = cube_states(set);
        assert_eq!((keys.values().sum::<usize>(), keys.len()), (states, total), "{set:?}");
        assert_eq!(list_keys(set), keys.keys().cloned().collect(), "{set:?}: copertura");
        check_probabilities(set, &keys);
    }
    // TCLL: 43 casi per verso; LS: nove gruppi da 54
    assert_eq!(cases::groups_of(CaseSet::Tcll).iter().map(|g| (g.0, g.1.len())).collect::<Vec<_>>(), [("TCLL+", 43), ("TCLL\u{2212}", 43)]);
    assert!(cases::groups_of(CaseSet::Tcll).iter().zip([1, 2]).all(|(g, twist)| g.1.iter().all(|c| cases::case_cube(&c.id).unwrap().co[4] == twist)));
    let ls = cases::groups_of(CaseSet::Ls);
    assert!(ls.len() == 9 && ls.iter().all(|g| g.1.len() == 54 && cases::subgroups_of(&g.1).iter().all(|s| s.1.len() == 6)));
}

#[test]
fn set_degli_altri_puzzle_completi() {
    // stati contando i pezzi: L4E 12 · 8 per i tre giri del vertice U; PLL (5!/2)²; NS centri
    // 5!/2 per 3 · 3 modi di girare gli angoli sopra
    for (set, states, total) in [(CaseSet::L4e, 12 * 8 * 3, 35), (CaseSet::MinxPll, 60 * 60, 151), (CaseSet::Ns, 60 * 9, 134)] {
        let mut keys = reached(set, states);
        let solved = geo::variants(set, &geo::solved(set.puzzle())).into_iter().min().unwrap();
        assert!(keys.remove(&solved).is_some());
        assert_eq!(keys.len(), total, "{set:?}");
        assert_eq!(list_keys(set), keys.keys().cloned().collect(), "{set:?}: copertura");
        check_probabilities(set, &keys);
    }
    // OLL: conta solo l'orientamento
    assert_eq!(minx_orientations(), 260);
    assert_eq!(list_keys(CaseSet::MinxOll).len(), 259);
    assert!((cases::probabilities(CaseSet::MinxOll).values().sum::<f64>() - 1.0).abs() < 1e-9);
    assert!(list_keys(CaseSet::MinxOll).iter().all(|k| k[..11].contains(&0)), "il risolto non è un caso");
}

/// Ogni algoritmo, letto e applicato al suo caso sul modello del puzzle vero, lo risolve.
#[test]
fn ogni_algoritmo_risolve_il_suo_caso() {
    for set in NEW {
        for case in cases::cases_of(set) {
            // sul 2x2 e gli altri con il loro modello, non con quello del 3x3
            let kind = set.puzzle();
            let puzzle = get_puzzle(kind).unwrap();
            let moves = notation::parse(&case.alg, kind).unwrap().moves;
            assert!(moves.len() <= 21, "{}: {} mosse", case.id, moves.len());
            let start = puzzle.apply(&puzzle.solved_state(), &notation::invert(&moves)).unwrap();
            assert_ne!(start, puzzle.solved_state(), "{}: non fa niente", case.id);
            let end = puzzle.apply(&start, &moves).unwrap();
            assert!(is_solved(kind, &State::Stickers(end)), "{}", case.id);
            // e lo stato del catalogo, con l'algoritmo sopra, arriva dove deve
            let Some(s) = cases::case_stickers(&case.id) else { continue };
            let done = geo::mul(s, &geo::after(kind, &moves).unwrap());
            let colors: Vec<u8> = done.iter().map(|&i| puzzle.solved[usize::from(i)]).collect();
            assert!(is_solved(kind, &State::Stickers(colors)), "{}: {}", case.id, case.alg);
        }
    }
}

/// WV: dopo l'algoritmo i primi due strati sono risolti e la faccia sopra è orientata.
#[test]
fn wv_lascia_una_pll() {
    let puzzle = get_puzzle(Puzzle::Cube3).unwrap();
    for case in cases::cases_of(CaseSet::Wv) {
        // una permutazione qualsiasi dell'ultimo strato davanti: non deve cambiare niente
        let pll = notation::parse("R U R' U' R' F R2 U' R' U' R U R' F'", Puzzle::Cube3).unwrap().moves;
        let alg = notation::parse(&case.alg, Puzzle::Cube3).unwrap().moves;
        let start = [pll.clone(), notation::invert(&alg)].concat();
        let end = puzzle.apply(&puzzle.solved_state(), &[start, alg].concat()).unwrap();
        assert_eq!(&end[..9], &[0; 9], "{}", case.id);
    }
    assert!(cases::cases_of(CaseSet::Wv).iter().any(|c| c.alg == "R U' R'"), "l'inserimento semplice");
}

#[test]
fn stati_casuali_dei_set_nuovi() {
    let mut rng = SeededRng::new(4);
    for set in NEW {
        let mut seen = BTreeSet::new();
        for case in cases::cases_of(set) {
            let key = cases::key_of(&case.id).unwrap();
            for _ in 0..3 {
                if set.on_cube() {
                    let cc = cases::random_case_cube(&case.id, &mut rng).unwrap();
                    assert!(cases::valid_state(set, &cc), "{}", case.id);
                    assert_eq!(cases::case_key(set, &cc), key, "{}", case.id);
                    assert_eq!(cases::random_case_stickers(&case.id, &mut rng), None);
                } else {
                    let s = cases::random_case_stickers(&case.id, &mut rng).unwrap();
                    assert!(geo::valid_state(set, &s), "{}", case.id);
                    assert_eq!(geo::variants(set, &s).into_iter().min().unwrap(), key, "{}", case.id);
                    assert_eq!(cases::random_case_cube(&case.id, &mut rng), None);
                    seen.insert(s);
                }
            }
        }
        assert!(set.on_cube() || seen.len() > cases::cases_of(set).len(), "{set:?}: sempre lo stesso stato");
    }
}

#[test]
fn viste_dall_alto() {
    for (kind, n) in [(Puzzle::Pyraminx, 27), (Puzzle::Megaminx, 26), (Puzzle::Skewb, 17), (Puzzle::Cube3, 0)] {
        let view = geo::top_view(kind);
        assert_eq!(view.len(), n, "{kind:?}");
        assert!(view.iter().flat_map(|t| &t.outline).flatten().all(|v| (0.0..=100.0).contains(v)), "{kind:?}");
    }
    let cells = |id: &str| geo::cells(cases::find_case(id).unwrap().set, cases::case_stickers(id).unwrap());
    // OLL: solo il colore sopra, sempre dieci pezzi e il centro
    for case in cases::cases_of(CaseSet::MinxOll) {
        let c = cells(&case.id);
        assert!(c.chars().all(|x| x == '0' || x == 'g') && c.matches('0').count() == 11 && !c.starts_with("00000000000"), "{}: {c}", case.id);
    }
    assert!(cells("mpll_1").starts_with("00000000000"));
    let l4e = cells("l4e_1");
    assert_eq!(l4e.matches('g').count(), 11, "{l4e}");
    // disegni tutti diversi: ogni caso si riconosce
    for set in [CaseSet::L4e, CaseSet::MinxOll, CaseSet::MinxPll, CaseSet::Ns] {
        let all: BTreeSet<String> = cases::cases_of(set).iter().map(|c| cells(&c.id)).collect();
        assert_eq!(all.len(), cases::cases_of(set).len(), "{set:?}");
    }
}
