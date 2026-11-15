//! `stats` contro i risultati dell'app Python (`golden/stats*.json`).

use std::collections::BTreeMap;

use la_core::stats::{
    Kind, SessionStats, average_of, best_values, mean_of, pb_indices, ranks_of, rolling_stat, trim_count,
};
use la_core::{Penalty, Val};
use serde::Deserialize;
use serde::de::DeserializeOwned;

fn golden<T: DeserializeOwned>(name: &str) -> T {
    let path = format!("{}/../../golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn kind(name: &str) -> Kind {
    name.parse().unwrap()
}

fn penalties(codes: &[i64]) -> Vec<Penalty> {
    codes.iter().map(|&c| Penalty::from_code(c)).collect()
}

#[derive(Deserialize)]
struct StatsGolden {
    kinds: Vec<String>,
    sessions: Vec<Session>,
    windows: Vec<Window>,
    trim_count: Vec<Trim>,
}

#[derive(Deserialize)]
struct Session {
    name: String,
    millis: bool,
    raws: Vec<i64>,
    pens: Vec<i64>,
    dates: Vec<i64>,
    vals: Vec<Val>,
    series: BTreeMap<String, Vec<Val>>,
    pb: BTreeMap<String, Vec<usize>>,
    best: BTreeMap<String, (Val, i64)>,
    current: BTreeMap<String, Val>,
    mean: Val,
    count_ok: usize,
    raw_total: i64,
}

#[derive(Deserialize)]
struct Window {
    millis: bool,
    values: Vec<Val>,
    ao: Val,
    mo: Val,
}

#[derive(Deserialize)]
struct Trim {
    n: usize,
    k: usize,
}

#[test]
fn sessioni_intere() {
    let g: StatsGolden = golden("stats.json");
    assert!(g.sessions.len() > 50);
    let mut compared = 0;
    for s in &g.sessions {
        let label = format!("{} (millis {})", s.name, s.millis);
        let mut st = SessionStats::from_columns(s.raws.clone(), penalties(&s.pens), s.dates.clone(), s.millis);
        assert_eq!(st.vals(), s.vals, "valori di {label}");
        for name in &g.kinds {
            assert_eq!(st.series(kind(name)), s.series[name], "{name} di {label}");
            compared += s.series[name].len();
        }
        for (name, expected) in &s.pb {
            assert_eq!(&pb_indices(st.series(kind(name))), expected, "PB di {name} in {label}");
        }
        for (name, &expected) in &s.current {
            assert_eq!(st.current(kind(name)), expected, "{name} attuale di {label}");
        }
        for (name, &(value, index)) in &s.best {
            let got = st.best(kind(name));
            if value.is_none() {
                assert_eq!(got, None, "migliore {name} di {label}");
            } else if value.is_dnf() {
                // Con una serie di soli DNF l'app Python indica la solve 0 anche quando lì la
                // media non esiste ancora; qui l'indice è quello della prima media vera.
                let (got_value, got_index) = got.unwrap();
                assert!(got_value.is_dnf(), "migliore {name} di {label}");
                assert!(st.series(kind(name))[got_index].is_dnf());
            } else {
                assert_eq!(got, Some((value, index as usize)), "migliore {name} di {label}");
            }
        }
        assert_eq!(st.mean(), s.mean, "media di {label}");
        assert_eq!(st.count_ok(), s.count_ok, "solve valide di {label}");
        assert_eq!(st.raw_total(), s.raw_total, "tempo totale di {label}");
    }
    assert!(compared > 70_000, "confrontati solo {compared} valori");
}

#[test]
fn finestre_singole() {
    let g: StatsGolden = golden("stats.json");
    assert!(g.windows.len() > 100);
    for w in &g.windows {
        assert_eq!(average_of(&w.values, w.millis), w.ao, "ao{} di {:?}", w.values.len(), w.values);
        assert_eq!(mean_of(&w.values, w.millis), w.mo, "mo{} di {:?}", w.values.len(), w.values);
    }
    for t in &g.trim_count {
        assert_eq!(trim_count(t.n), t.k, "esclusi in ao{}", t.n);
    }
}

#[derive(Deserialize)]
struct OpsGolden {
    cases: Vec<OpsCase>,
}

#[derive(Deserialize)]
struct OpsCase {
    millis: bool,
    kinds: Vec<String>,
    raws: Vec<i64>,
    pens: Vec<i64>,
    dates: Vec<i64>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    op: String,
    #[serde(default)]
    index: usize,
    #[serde(default)]
    raw: i64,
    #[serde(default)]
    penalty: i64,
    #[serde(default)]
    date: i64,
    series: BTreeMap<String, Vec<Val>>,
    vals: Vec<Val>,
    dates: Vec<i64>,
}

#[test]
fn modifiche_una_alla_volta() {
    let g: OpsGolden = golden("stats_ops.json");
    let mut steps = 0;
    for (c, case) in g.cases.iter().enumerate() {
        let mut st = SessionStats::from_columns(case.raws.clone(), penalties(&case.pens), case.dates.clone(), case.millis);
        for name in &case.kinds {
            st.series(kind(name));
        }
        for (i, step) in case.steps.iter().enumerate() {
            let penalty = Penalty::from_code(step.penalty);
            match step.op.as_str() {
                "append" => st.append(step.raw, penalty, step.date),
                "update" => st.update(step.index, step.raw, penalty),
                "remove" => st.remove(step.index),
                "insert" => st.insert(step.index, step.raw, penalty, step.date),
                other => panic!("operazione sconosciuta: {other}"),
            }
            let label = format!("caso {c}, passo {i} ({})", step.op);
            assert_eq!(st.vals(), step.vals, "valori dopo {label}");
            assert_eq!(st.dates(), step.dates, "date dopo {label}");
            for name in &case.kinds {
                let k = kind(name);
                assert_eq!(st.cached(k).unwrap(), step.series[name], "{name} dopo {label}");
                // la cache aggiornata a pezzi deve valere quanto un calcolo da capo
                assert_eq!(st.cached(k).unwrap(), rolling_stat(st.vals(), k, case.millis), "{name} da capo dopo {label}");
            }
            steps += 1;
        }
    }
    assert_eq!(steps, 360);
}

#[derive(Deserialize)]
struct RanksGolden {
    cases: Vec<RanksCase>,
}

#[derive(Deserialize)]
struct RanksCase {
    n: usize,
    pools: Vec<Pool>,
    top: (Vec<i64>, Vec<i64>),
    ranks: Vec<Vec<u32>>,
}

#[derive(Deserialize)]
struct Pool {
    values: Vec<Val>,
    dates: Vec<i64>,
}

#[test]
fn classifica_dei_pb() {
    let g: RanksGolden = golden("stats_ranks.json");
    assert_eq!(g.cases.len(), 8);
    for (c, case) in g.cases.iter().enumerate() {
        let pools: Vec<(&[Val], &[i64])> = case.pools.iter().map(|p| (&p.values[..], &p.dates[..])).collect();
        let top = best_values(&pools, case.n);
        let expected: Vec<(i64, i64)> = case.top.0.iter().copied().zip(case.top.1.iter().copied()).collect();
        assert_eq!(top, expected, "classifica del caso {c}");
        for (p, pool) in case.pools.iter().enumerate() {
            assert_eq!(ranks_of(&pool.values, &pool.dates, &top), case.ranks[p], "posizioni del caso {c}, serie {p}");
        }
    }
}
