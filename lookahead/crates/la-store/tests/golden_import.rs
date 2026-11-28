//! Lettura dei file dell'app Python e degli export di csTimer contro i risultati dell'app
//! Python (`golden/model.json`, `golden/cstimer.json`).
//!
//! Differenza voluta: l'app Rust supporta anche 5x5, 6x6, 7x7, 4BLD, 5BLD e FTO (`NATIVE_EVENTS`),
//! che l'app Python non aveva e quindi riportava a `333` (nei file dell'app) o saltava (negli
//! export di csTimer).

use std::collections::{BTreeMap, HashSet};

use la_core::Penalty;
use la_core::events::cstimer_event;
use la_core::model::{Lang, Session, SessionKind, Sessions, Solve, Training};
use la_store::cstimer::parse_cstimer;
use la_store::legacy::{LegacyError, parse_competitions, parse_sessions};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Eventi aggiunti nell'app Rust che non esistevano nell'app Python dei dati d'oro.
const NATIVE_EVENTS: &[&str] = &["555", "666", "777", "444bf", "555bf", "333fm", "fto"];

fn load<T: DeserializeOwned>(folder: &str, name: &str) -> T {
    let path = format!("{folder}/{name}");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

fn golden<T: DeserializeOwned>(name: &str) -> T {
    load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden"), name)
}

#[derive(Deserialize, Debug, PartialEq)]
struct SessionRow {
    name: String,
    event: String,
    kind: String,
    set: String,
    cases: Vec<String>,
    /// tempo, penalità, scramble, data, commento, caso, ricostruzione
    solves: Vec<(i64, i64, String, i64, String, String, String)>,
    created: Option<i64>,
    used: Option<i64>,
}

fn row_of(s: &Session, dates: bool) -> SessionRow {
    SessionRow {
        name: s.name.clone(),
        event: s.event.clone(),
        kind: s.kind.as_str().to_owned(),
        set: s.training.set.clone(),
        cases: s.training.cases.clone(),
        solves: s
            .solves()
            .iter()
            .map(|x| (x.raw, x.penalty.code(), x.scramble.clone(), x.date, x.comment.clone(), x.case.clone(), x.recon.clone()))
            .collect(),
        created: dates.then_some(s.created),
        used: dates.then_some(s.used),
    }
}

fn current_index(all: &Sessions) -> usize {
    all.all().iter().position(|s| s.id == all.current_id()).unwrap()
}

#[derive(Deserialize)]
struct ModelGolden {
    legacy: Vec<LegacyCase>,
    now: i64,
}

#[derive(Deserialize)]
struct LegacyCase {
    doc: Value,
    #[serde(default)]
    error: bool,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    current: usize,
    #[serde(default)]
    sessions: Vec<SessionRow>,
}

#[test]
fn file_dell_app_python() {
    let g: ModelGolden = golden("model.json");
    assert!(g.legacy.len() > 20);
    let (sessions, solves) = check_legacy(&g);
    assert!(sessions > 40 && solves > 100, "{sessions} sessioni, {solves} solve");
}

/// Confronta ogni documento; restituisce quante sessioni e quante solve ha confrontato.
fn check_legacy(g: &ModelGolden) -> (usize, usize) {
    let (mut sessions, mut solves) = (0, 0);
    for (n, case) in g.legacy.iter().enumerate() {
        let text = serde_json::to_string(&case.doc).unwrap();
        let parsed = parse_sessions(&text, Lang::It, false, g.now);
        if case.error {
            assert_eq!(parsed.err(), Some(LegacyError::Shape), "documento {n}: {text}");
            continue;
        }
        let data = parsed.unwrap_or_else(|e| panic!("documento {n}: {e}"));
        // leggere due volte dà gli stessi identificativi, tutti diversi tra loro
        let again = parse_sessions(&text, Lang::It, false, g.now + 1).unwrap();
        let ids = |d: &[Session]| d.iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(&data.sessions), ids(&again.sessions), "documento {n}");
        let mut seen = HashSet::new();
        for (s, t) in data.sessions.iter().zip(&again.sessions) {
            assert!(seen.insert(s.id), "sessione ripetuta nel documento {n}");
            for (a, b) in s.solves().iter().zip(t.solves()) {
                assert_eq!(a.id, b.id);
                assert!(seen.insert(a.id), "solve ripetuta nel documento {n}");
            }
        }

        let all = Sessions::new(data.sessions, data.current, Lang::It, false, g.now);
        let mut got: Vec<SessionRow> = all.all().iter().map(|s| row_of(s, !case.default)).collect();
        // Nei dati d'oro dell'app Python gli eventi aggiunti qui (es. "777" nel documento 15)
        // venivano riportati a "333" perché sconosciuti; verifichiamo che cambi solo quell'evento.
        for (row, exp) in got.iter_mut().zip(&case.sessions) {
            if row.event != exp.event && exp.event == "333" && NATIVE_EVENTS.contains(&row.event.as_str()) {
                row.event = "333".to_owned();
            }
        }
        assert_eq!(got, case.sessions, "sessioni del documento {n}");
        assert_eq!(current_index(&all), case.current, "sessione aperta del documento {n}");
        sessions += got.len();
        solves += got.iter().map(|s| s.solves.len()).sum::<usize>();
    }
    (sessions, solves)
}

#[test]
fn file_che_non_sono_json() {
    for text in ["", "{", "[1, 2", "{\"sessions\": [}"] {
        assert!(matches!(parse_sessions(text, Lang::It, false, 0), Err(LegacyError::Json(_))), "{text:?}");
    }
}

#[derive(Deserialize)]
struct CsTimerGolden {
    now: i64,
    cases: Vec<CsTimerCase>,
}

#[derive(Deserialize)]
struct CsTimerCase {
    label: String,
    text: String,
    stores: BTreeMap<String, CsTimerResult>,
}

#[derive(Deserialize)]
struct CsTimerResult {
    #[serde(default)]
    error: bool,
    #[serde(default)]
    imported: (usize, usize),
    #[serde(default)]
    skipped: Vec<String>,
    #[serde(default)]
    current: usize,
    #[serde(default)]
    sessions: Vec<SessionRow>,
}

/// L'elenco di partenza, come lo prepara l'esportatore dei dati d'oro.
fn start(kind: &str, now: i64) -> Sessions {
    let mut all = Sessions::new(Vec::new(), None, Lang::It, false, now);
    match kind {
        "nuovo" => {}
        "usato" => all.current_mut().add_solve(Solve::new(10000, Penalty::Ok, "R", now + 5000)),
        "due" => {
            all.new_session("222", None, SessionKind::Normal, Training::default(), now);
        }
        "evento" => all.current_mut().event = "pyram".to_owned(),
        other => panic!("elenco sconosciuto: {other}"),
    }
    all
}

#[test]
fn export_di_cstimer() {
    let g: CsTimerGolden = golden("cstimer.json");
    assert!(g.cases.len() >= 12);
    let solves = check_cstimer(&g);
    assert!(solves > 150, "importate solo {solves} solve in tutto");
}

/// Estrae `(scr_type, count)` da una voce `skipped` dei dati d'oro (`"nome (tipo, N tempi)"`).
fn skipped_info(entry: &str) -> Option<(&str, usize)> {
    let inner = entry.rsplit_once('(')?.1.strip_suffix(')')?;
    let (scr_type, rest) = inner.split_once(", ")?;
    let count = rest.split_whitespace().next()?.parse().ok()?;
    Some((scr_type, count))
}

/// Confronta ogni export in ogni elenco di partenza; restituisce quante solve ha importato.
fn check_cstimer(g: &CsTimerGolden) -> usize {
    let mut solves = 0;
    for case in &g.cases {
        for (kind, expected) in &case.stores {
            let label = format!("{} in un elenco {kind}", case.label);
            let parsed = parse_cstimer(&case.text);
            if expected.error {
                assert!(parsed.is_err(), "{label}: doveva fallire");
                continue;
            }
            let parsed = parsed.unwrap_or_else(|e| panic!("{label}: {e}"));
            // Le sessioni con tipi csTimer ora supportati (es. 555wca, 666wca) non vengono più
            // saltate ma importate: separiamo quelle dalle altre e verifichiamo tutto il resto.
            let mut extra_sessions = 0usize;
            let mut extra_solves = 0usize;
            let mut still_skipped = Vec::new();
            for s in &expected.skipped {
                if let Some((scr, n)) = skipped_info(s)
                    && cstimer_event(scr).is_some_and(|ev| NATIVE_EVENTS.contains(&ev))
                {
                    extra_sessions += 1;
                    extra_solves += n;
                } else {
                    still_skipped.push(s.clone());
                }
            }
            let skipped: Vec<String> =
                parsed.skipped.iter().map(|s| format!("{} ({}, {} tempi)", s.name, s.scr_type, s.count)).collect();
            assert_eq!(skipped, still_skipped, "sessioni saltate, {label}");

            let (extra, legacy): (Vec<_>, Vec<_>) =
                parsed.sessions.into_iter().partition(|s| NATIVE_EVENTS.contains(&s.event.as_str()));
            assert_eq!(extra.len(), extra_sessions, "sessioni di nuovi eventi, {label}");
            assert_eq!(extra.iter().map(|s| s.solves.len()).sum::<usize>(), extra_solves, "solve di nuovi eventi, {label}");

            let mut all = start(kind, g.now);
            assert_eq!(all.add_imported(legacy), expected.imported, "quante importate, {label}");
            let got: Vec<SessionRow> = all.all().iter().map(|s| row_of(s, true)).collect();
            assert_eq!(got, expected.sessions, "sessioni, {label}");
            assert_eq!(current_index(&all), expected.current, "sessione aperta, {label}");
            solves += expected.imported.1 + extra_solves;
        }
    }
    solves
}

#[test]
fn nuovi_eventi_da_cstimer() {
    let text = r#"{
        "session1": [[[0, 62000], "Rw U2 Fw", "", 1700000100]],
        "session2": [[[0, 125000], "3Rw U2 3Fw", "", 1700000200]],
        "session3": [[[0, 210000], "3Lw U2 3Dw", "", 1700000300]],
        "session4": [[[0, 180000], "Rw U2 x", "", 1700000400]],
        "session5": [[[0, 320000], "Rw U2 3Rw", "", 1700000500]],
        "session6": [[[0, 19500], "U R' F BR", "", 1700000600]],
        "session7": [[[0, 99999], "boh", "", 1700000700]],
        "properties": {
            "sessionData": "{\"1\":{\"name\":\"5x5\",\"opt\":{\"scrType\":\"555wca\"},\"rank\":1},\"2\":{\"name\":\"6x6\",\"opt\":{\"scrType\":\"666wca\"},\"rank\":2},\"3\":{\"name\":\"7x7\",\"opt\":{\"scrType\":\"777wca\"},\"rank\":3},\"4\":{\"name\":\"4BLD\",\"opt\":{\"scrType\":\"444bld\"},\"rank\":4},\"5\":{\"name\":\"5BLD\",\"opt\":{\"scrType\":\"555bld\"},\"rank\":5},\"6\":{\"name\":\"FTO\",\"opt\":{\"scrType\":\"fto\"},\"rank\":6},\"7\":{\"name\":\"8x8\",\"opt\":{\"scrType\":\"888wca\"},\"rank\":7}}"
        }
    }"#;
    let parsed = parse_cstimer(text).unwrap();
    let events: Vec<&str> = parsed.sessions.iter().map(|s| s.event.as_str()).collect();
    assert_eq!(events, ["555", "666", "777", "444bf", "555bf", "fto"]);
    assert_eq!(parsed.skipped.len(), 1);
    assert_eq!(parsed.skipped[0].scr_type, "888wca");
}

/// Lo stesso confronto sui dati veri dell'utente, esportati fuori dal progetto con
/// `tools/esporta_dati_oro.py veri` (vedi `tools/dati_oro/veri.py`).
#[test]
#[ignore = "serve LOOKAHEAD_USCITA_VERI con i dati veri esportati"]
fn dati_veri() {
    let folder = std::env::var("LOOKAHEAD_USCITA_VERI").expect("LOOKAHEAD_USCITA_VERI non impostata");
    let (sessions, solves) = check_legacy(&load(&folder, "model.json"));
    let imported = check_cstimer(&load(&folder, "cstimer.json"));
    println!("file dell'app: {sessions} sessioni, {solves} solve; csTimer: {imported} solve importate");
}

#[derive(Deserialize)]
struct CompetitionGolden {
    history: Vec<HistoryCase>,
}

#[derive(Deserialize)]
struct HistoryCase {
    doc: Value,
    #[serde(default)]
    error: bool,
    #[serde(default)]
    limits: BTreeMap<String, (i64, i64)>,
    #[serde(default)]
    rounds: Vec<RoundRow>,
}

#[derive(Deserialize, Debug, PartialEq)]
struct RoundRow {
    date: i64,
    event: String,
    fmt: String,
    name: String,
    round_name: String,
    competitor: String,
    cutoff: i64,
    limit: i64,
    group: String,
    competitor_id: String,
    /// tempo, penalità, scramble, data, riserva, tempo limite, risultato
    attempts: Vec<(i64, i64, String, i64, String, i64, la_core::Val)>,
}

#[test]
fn storico_delle_gare() {
    let g: CompetitionGolden = golden("competition.json");
    assert!(g.history.len() > 20);
    let (mut rounds, mut refused) = (0, 0);
    for (n, case) in g.history.iter().enumerate() {
        let parsed = parse_competitions(&case.doc);
        if case.error {
            assert_eq!(parsed.err(), Some(LegacyError::Shape), "documento {n}: {}", case.doc);
            refused += 1;
            continue;
        }
        let data = parsed.unwrap_or_else(|e| panic!("documento {n}: {e}"));
        let got: Vec<RoundRow> = data
            .rounds
            .iter()
            .map(|r| RoundRow {
                date: r.date,
                event: r.event.clone(),
                fmt: r.format.as_str().to_owned(),
                name: r.name.clone(),
                round_name: r.round_name.clone(),
                competitor: r.competitor.clone(),
                cutoff: r.cutoff,
                limit: r.limit,
                group: r.group.clone(),
                competitor_id: r.competitor_id.clone(),
                attempts: r
                    .attempts
                    .iter()
                    .map(|a| (a.raw, a.penalty.code(), a.scramble.clone(), a.date, a.extra.clone(), a.limit, a.value()))
                    .collect(),
            })
            .collect();
        assert_eq!(got, case.rounds, "turni del documento {n}");
        assert_eq!(data.limits, case.limits, "limiti del documento {n}");
        let ids: HashSet<_> = data.rounds.iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), data.rounds.len(), "identificativi ripetuti nel documento {n}");
        assert_eq!(parse_competitions(&case.doc).unwrap(), data, "la seconda lettura deve dare gli stessi turni");
        rounds += got.len();
    }
    assert!(rounds >= 10 && refused >= 12, "{rounds} turni letti, {refused} documenti rifiutati");
}
