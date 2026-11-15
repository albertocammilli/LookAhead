//! `model` contro i risultati dell'app Python (`golden/model.json`): nomi predefiniti ed
//! elenco delle sessioni. La lettura dei file vecchi si prova in `la-store`.

use la_core::model::{Lang, SessionKind, Sessions, Training, default_name_number, session_name};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    names: Names,
    scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
struct Names {
    numbers: Vec<NameNumber>,
    session_names: Vec<SessionName>,
}

#[derive(Deserialize)]
struct NameNumber {
    name: String,
    number: Option<u64>,
}

#[derive(Deserialize)]
struct SessionName {
    number: u64,
    event: String,
    it: String,
    en: String,
}

#[derive(Deserialize)]
struct Scenario {
    lang: String,
    now: i64,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    op: String,
    #[serde(default)]
    event: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    set: String,
    #[serde(default)]
    cases: Vec<String>,
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    order: Vec<usize>,
    now: i64,
    current: usize,
    queries: Queries,
    sessions: Vec<SessionState>,
}

/// nome, evento, tipo, gruppo di casi, casi, creazione, ultimo uso
type SessionState = (String, String, String, String, Vec<String>, i64, i64);

#[derive(Deserialize)]
struct Queries {
    for_event: Vec<(String, String, Option<String>, Option<usize>)>,
    unique: Vec<(String, String)>,
    default: Vec<(String, String, String, String)>,
    next: u64,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/model.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn kind(name: &str) -> SessionKind {
    SessionKind::from_name(name).unwrap()
}

#[test]
fn nomi_predefiniti() {
    let g = golden();
    assert!(g.names.numbers.len() > 20);
    for c in &g.names.numbers {
        assert_eq!(default_name_number(&c.name), c.number, "numero di {:?}", c.name);
    }
    assert!(g.names.session_names.len() > 40);
    for c in &g.names.session_names {
        assert_eq!(session_name(c.number, &c.event, Lang::It), c.it);
        assert_eq!(session_name(c.number, &c.event, Lang::En), c.en);
    }
}

#[test]
fn elenco_delle_sessioni_un_passo_alla_volta() {
    let g = golden();
    let mut steps = 0;
    for (n, scenario) in g.scenarios.iter().enumerate() {
        let lang = if scenario.lang == "en" { Lang::En } else { Lang::It };
        let mut all = Sessions::new(Vec::new(), None, lang, false, scenario.now);
        for (i, step) in scenario.steps.iter().enumerate() {
            let label = format!("scenario {n}, passo {i} ({})", step.op);
            let id_at = |all: &Sessions, index: usize| all.all()[index].id;
            match step.op.as_str() {
                "new" => {
                    let training = Training { set: step.set.clone(), cases: step.cases.clone() };
                    all.new_session(&step.event, step.name.as_deref(), kind(&step.kind), training, step.now);
                }
                "delete" => all.delete_session(id_at(&all, step.index.unwrap()), step.now),
                "reorder" => {
                    let ids: Vec<_> = step.order.iter().map(|&j| id_at(&all, j)).collect();
                    all.reorder(&ids);
                }
                "touch" => all.touch(step.index.map(|j| id_at(&all, j)), step.now),
                "rename" => {
                    let id = id_at(&all, step.index.unwrap());
                    all.find_mut(id).unwrap().name = step.name.clone().unwrap();
                }
                "open" => assert!(all.set_current(id_at(&all, step.index.unwrap()))),
                other => panic!("operazione sconosciuta: {other}"),
            }
            let got: Vec<_> = all
                .all()
                .iter()
                .map(|s| {
                    let kind = s.kind.as_str().to_owned();
                    (s.name.clone(), s.event.clone(), kind, s.training.set.clone(), s.training.cases.clone(), s.created, s.used)
                })
                .collect();
            assert_eq!(got, step.sessions, "sessioni dopo {label}");
            let current = all.all().iter().position(|s| s.id == all.current_id());
            assert_eq!(current, Some(step.current), "sessione aperta dopo {label}");

            let q = &step.queries;
            for (event, k, set, expected) in &q.for_event {
                let found = all.session_for_event(event, kind(k), set.as_deref());
                let index = found.map(|s| all.all().iter().position(|x| x.id == s.id).unwrap());
                assert_eq!(index, *expected, "sessione di {event} {k} {set:?} dopo {label}");
            }
            for (base, expected) in &q.unique {
                assert_eq!(&all.unique_name(base), expected, "nome unico di {base:?} dopo {label}");
            }
            for (event, k, set, expected) in &q.default {
                assert_eq!(&all.default_name(event, kind(k), set), expected, "nome predefinito dopo {label}");
            }
            assert_eq!(all.next_session_number(), q.next, "prossimo numero dopo {label}");
            steps += 1;
        }
    }
    assert_eq!(steps, 240);
}
