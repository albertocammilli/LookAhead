//! I casi dell'Algorithm trainer contro l'app Python (`golden/cases.json`): elenco, stati,
//! chiavi, probabilità e, ripetendo le stesse estrazioni, stati casuali e scelta del caso.

use std::collections::BTreeMap;

use la_puzzles::cases::{self, AlgError, CaseSet, Extraction};
use la_puzzles::cubie::CubieCube;
use la_puzzles::orientation;
use la_puzzles::rng::ReplayRng;
use serde::Deserialize;

type CubeRow = (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>);

#[derive(Deserialize)]
struct Golden {
    sets: BTreeMap<String, String>,
    two_by_two: Vec<String>,
    cases: Vec<CaseRow>,
    groups: BTreeMap<String, Vec<(String, Vec<(String, Vec<String>)>)>>,
    algs: Vec<AlgRow>,
    states: Vec<StateRow>,
    normalize: Vec<NormalizeRow>,
    random: Vec<RandomRow>,
    extraction: Vec<ExtractionRow>,
    channels: Channels,
    orientation: Orientation,
}

#[derive(Deserialize)]
struct CaseRow {
    id: String,
    set: String,
    group: String,
    sub: String,
    name: String,
    label: String,
    /// Gruppo, sottogruppo, nome ed etichetta in inglese.
    en: (String, String, String, String),
    alg: String,
    cube: CubeRow,
    key: Vec<u8>,
    states: usize,
    prob: f64,
}

#[derive(Deserialize)]
struct AlgRow {
    alg: String,
    two: bool,
    cube: Option<CubeRow>,
    error: Option<String>,
    error_en: Option<String>,
}

#[derive(Deserialize)]
struct StateRow {
    cube: CubeRow,
    valid: Vec<bool>,
    keys: Option<Vec<Vec<u8>>>,
    counts: Option<Vec<usize>>,
}

#[derive(Deserialize)]
struct NormalizeRow {
    cube: CubeRow,
    out: CubeRow,
}

#[derive(Deserialize)]
struct RandomRow {
    case: String,
    draws: Vec<(usize, f64)>,
    cube: CubeRow,
}

#[derive(Deserialize)]
struct ExtractionRow {
    ids: Vec<String>,
    mode: String,
    deck: Vec<String>,
    deck_after: Vec<String>,
    means: Vec<Option<f64>>,
    draws: Vec<(usize, f64)>,
    case: String,
}

#[derive(Deserialize)]
struct Channels {
    made: Vec<MadeChannel>,
    parsed: Vec<(String, (String, String))>,
}

#[derive(Deserialize)]
struct MadeChannel {
    case: String,
    top: String,
    front: String,
    channel: String,
}

#[derive(Deserialize)]
struct Orientation {
    orders: Vec<OrderRow>,
    names: Vec<(String, String, String)>,
}

#[derive(Deserialize)]
struct OrderRow {
    top: String,
    fronts: Vec<String>,
    orders: BTreeMap<String, Option<String>>,
}

fn golden() -> Golden {
    let path = format!("{}/../../golden/cases.json", env!("CARGO_MANIFEST_DIR"));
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

/// I set dell'app Python. WV, TCLL, LS, L4E, Megaminx e NS sono solo della nuova app: li
/// controlla `set_nuovi.rs`.
const SETS: [CaseSet; 7] = [CaseSet::Oll, CaseSet::Pll, CaseSet::Coll, CaseSet::Zbls, CaseSet::Zbll, CaseSet::Cll, CaseSet::Eg];

#[test]
fn elenco_dei_casi() {
    let g = golden();
    // l'app Python metteva il CLL prima del COLL; qui ogni set si legge da solo, l'ordine tra
    // un set e l'altro non conta più
    let order = [CaseSet::Oll, CaseSet::Pll, CaseSet::Cll, CaseSet::Coll, CaseSet::Zbls, CaseSet::Zbll, CaseSet::Eg];
    let all: Vec<_> = order.into_iter().flat_map(cases::cases_of).collect();
    assert_eq!(all.len(), g.cases.len());
    for (case, want) in all.into_iter().zip(&g.cases) {
        let what = &want.id;
        assert_eq!(case.id, want.id);
        assert_eq!(case.set.as_str(), want.set, "{what}");
        assert_eq!(case.alg, want.alg, "{what}");
        assert_eq!(
            (case.group_text(true), case.sub_text(true), case.name_text(true), case.label(true)),
            (want.group.as_str(), want.sub.as_str(), want.name.as_str(), want.label.as_str()),
            "{what}"
        );
        assert_eq!(
            (case.group_text(false), case.sub_text(false), case.name_text(false), case.label(false)),
            (want.en.0.as_str(), want.en.1.as_str(), want.en.2.as_str(), want.en.3.as_str()),
            "{what} in inglese"
        );
        let cc = cases::case_cube(&case.id).unwrap();
        assert_eq!(cc, cube(&want.cube), "stato, {what}");
        assert_eq!(cases::case_key(case.set, &cc), want.key, "chiave, {what}");
        assert_eq!(cases::state_count(case.set, &cc), want.states, "stati, {what}");
        let prob = cases::probabilities(case.set)[case.id.as_str()];
        assert!((prob - want.prob).abs() <= 1e-15, "probabilità, {what}: {prob} invece di {}", want.prob);
        assert_eq!(cases::find_case(&case.id), Some(case));
    }
    for set in SETS {
        assert_eq!(g.sets[set.as_str()], set.name());
        assert_eq!(g.two_by_two.iter().any(|s| s == set.as_str()), set.is_2x2());
    }
    assert_eq!(g.sets.len(), SETS.len());
}

#[test]
fn gruppi_e_sottogruppi() {
    let g = golden();
    for set in SETS {
        let want = &g.groups[set.as_str()];
        let got = cases::groups_of(set);
        assert_eq!(got.len(), want.len(), "{set:?}");
        for ((group, list), (want_group, want_subs)) in got.iter().zip(want) {
            assert_eq!(group, want_group, "{set:?}");
            let subs = cases::subgroups_of(list);
            assert_eq!(subs.len(), want_subs.len(), "{set:?} {group}");
            for ((sub, sub_cases), (want_sub, want_ids)) in subs.iter().zip(want_subs) {
                assert_eq!(sub, want_sub, "{set:?} {group}");
                assert_eq!(&sub_cases.iter().map(|c| c.id.clone()).collect::<Vec<_>>(), want_ids, "{set:?} {group} {sub}");
            }
        }
    }
}

#[test]
fn stato_di_un_algoritmo() {
    let g = golden();
    let mut errors = 0;
    for row in &g.algs {
        let what = format!("{:?} (2x2: {})", row.alg, row.two);
        match (cases::alg_cube(&row.alg, row.two), &row.cube) {
            (Ok(got), Some(want)) => assert_eq!(got, cube(want), "{what}"),
            (Err(e), None) => {
                assert!(matches!(e, AlgError::Notation(_)), "{what}");
                assert_eq!(Some(&e.message(true)), row.error.as_ref(), "{what}");
                assert_eq!(Some(&e.message(false)), row.error_en.as_ref(), "{what}");
                errors += 1;
            }
            (got, want) => panic!("{what}: {got:?} invece di {:?}", want.is_some()),
        }
    }
    assert!(errors >= 4 && g.algs.len() >= 30);
}

#[test]
fn stati_visti_da_ogni_set() {
    let g = golden();
    let mut seen_valid = [false; 7];
    for (i, row) in g.states.iter().enumerate() {
        let cc = cube(&row.cube);
        for (s, set) in SETS.into_iter().enumerate() {
            assert_eq!(cases::valid_state(set, &cc), row.valid[s], "stato {i}, {set:?}");
            seen_valid[s] |= row.valid[s];
            if let (Some(keys), Some(counts)) = (&row.keys, &row.counts) {
                assert_eq!(cases::case_key(set, &cc), keys[s], "chiave dello stato {i}, {set:?}");
                assert_eq!(cases::state_count(set, &cc), counts[s], "stati dello stato {i}, {set:?}");
            }
        }
    }
    assert_eq!(seen_valid, [true; 7]);
    for (i, row) in g.normalize.iter().enumerate() {
        assert_eq!(cases::normalize_2x2(&cube(&row.cube)), Ok(cube(&row.out)), "2x2 numero {i}");
    }
    assert!(g.normalize.len() >= 60);
}

#[test]
fn stati_casuali_con_le_stesse_estrazioni() {
    let g = golden();
    for (i, row) in g.random.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let got = cases::random_case_cube(&row.case, &mut rng).unwrap();
        assert_eq!(got, cube(&row.cube), "{} (numero {i})", row.case);
        assert!(rng.finished(), "{}: estrazioni avanzate", row.case);
        let set = cases::find_case(&row.case).unwrap().set;
        assert!(cases::valid_state(set, &got));
        assert_eq!(cases::case_key(set, &got), cases::case_key(set, &cases::case_cube(&row.case).unwrap()));
    }
    assert!(g.random.len() >= 250);
    assert_eq!(cases::random_case_cube("boh", &mut ReplayRng::new(Vec::new())), None);
}

#[test]
fn scelta_del_prossimo_caso() {
    let g = golden();
    for (i, row) in g.extraction.iter().enumerate() {
        let mut rng = ReplayRng::new(row.draws.clone());
        let mut deck = row.deck.clone();
        let means: BTreeMap<&str, f64> = row.ids.iter().zip(&row.means).filter_map(|(c, m)| Some((c.as_str(), (*m)?))).collect();
        let got = cases::next_case(&row.ids, Extraction::from_name(&row.mode), &mut rng, &mut deck, &|c| means.get(c).copied());
        assert_eq!(got.as_deref(), Some(row.case.as_str()), "estrazione {i} ({})", row.mode);
        assert_eq!(deck, row.deck_after, "mazzo dopo l'estrazione {i}");
        assert!(rng.finished(), "estrazione {i}: numeri avanzati");
    }
    assert!(g.extraction.len() >= 100);
    assert_eq!(cases::next_case(&[], Extraction::Random, &mut ReplayRng::new(Vec::new()), &mut Vec::new(), &|_| None), None);
    for mode in [Extraction::Deck, Extraction::Random, Extraction::Real, Extraction::Adaptive] {
        assert_eq!(Extraction::from_name(mode.as_str()), mode);
    }
}

#[test]
fn canali_e_orientamenti() {
    let g = golden();
    for row in &g.channels.made {
        assert_eq!(cases::case_channel(&row.case, &row.top, &row.front), row.channel);
    }
    for (channel, want) in &g.channels.parsed {
        assert_eq!(&cases::parse_case_channel(channel), want, "{channel}");
    }
    for row in &g.orientation.orders {
        assert_eq!(orientation::fronts(&row.top), row.fronts, "{}", row.top);
        for (front, want) in &row.orders {
            assert_eq!(&orientation::face_order(&row.top, front), want, "{} sopra, {front} davanti", row.top);
        }
    }
    assert_eq!(g.orientation.orders.len(), 7);
    for (color, it, en) in &g.orientation.names {
        assert_eq!((orientation::color_name(color, true), orientation::color_name(color, false)), (it.as_str(), en.as_str()));
    }
}
