//! `search` contro i risultati dell'app Python (`golden/search.json`). I giorni si leggono
//! con un fuso fisso (+01:00), come nei dati.
//!
//! Differenze volute rispetto all'app Python (chieste dall'utente):
//! - un intero positivo puro (`12`, `5`) trova anche la solve con quel numero (1-based) oltre ai
//!   tempi `n.xx` (`Query::time_or_numbers`), e `#42` trova solo la solve #42;
//! - `pb2 single` / `single pb2` trovano il PB2 singolo, mentre un `pb`/`pbN` nudo accompagnato da
//!   parole libere (`tps pb2`) cerca quelle parole nel commento anziché il PB con quel commento.

use std::collections::BTreeMap;

use chrono::{FixedOffset, NaiveDate};
use la_core::calendar::midnight_ms;
use la_core::model::{Session, SessionKind, Solve};
use la_core::search::{Field, Query, matching, normalize, parse_query};
use la_core::{Ms, Penalty};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    offset_seconds: i32,
    parsed: Vec<Parsed>,
    today: NaiveDate,
    sessions: BTreeMap<String, SessionRow>,
    matches: Vec<Match>,
    normalize: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Parsed {
    text: String,
    today: NaiveDate,
    query: QueryRow,
}

#[derive(Deserialize, Debug, PartialEq)]
struct QueryRow {
    words: Vec<String>,
    time_ranges: Vec<(Option<Ms>, Option<Ms>)>,
    date_ranges: Vec<(i64, i64)>,
    dnf: bool,
    plus2: bool,
    clean: bool,
    annotated: bool,
    fields: Vec<(String, String)>,
    ranks: Vec<(String, usize)>,
    empty: bool,
}

#[derive(Deserialize)]
struct SessionRow {
    name: String,
    event: String,
    kind: String,
    /// tempo, penalità, scramble, data, commento, caso, ricostruzione
    solves: Vec<(i64, i64, String, i64, String, String, String)>,
}

#[derive(Deserialize)]
struct Match {
    text: String,
    alone: BTreeMap<String, Vec<usize>>,
    ranked: BTreeMap<String, Vec<usize>>,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/search.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn row_of(q: &Query, tz: &FixedOffset) -> QueryRow {
    let open = |v: Ms| (v != Ms::MIN && v != Ms::MAX).then_some(v);
    let field = |f: Field| match f {
        Field::Comment => "comment",
        Field::Recon => "recon",
        Field::Case => "case",
        Field::Scramble => "scramble",
    };
    let mut time_ranges: Vec<(Option<Ms>, Option<Ms>)> = q.time_ranges.iter().map(|&(a, b)| (open(a), open(b))).collect();
    // Gli interi positivi puri stanno in `time_or_numbers` perché valgono anche come numero della
    // solve; qui li riportiamo nella fascia di tempo per verificare la parità con i dati d'oro.
    time_ranges.extend(q.time_or_numbers.iter().map(|&(a, b, _)| (open(a), open(b))));
    QueryRow {
        words: q.words.clone(),
        time_ranges,
        date_ranges: q.date_ranges.iter().map(|&(a, b)| (midnight_ms(tz, a), midnight_ms(tz, b))).collect(),
        dnf: q.dnf,
        plus2: q.plus2,
        clean: q.clean,
        annotated: q.annotated,
        fields: q.fields.iter().map(|(f, v)| (field(*f).to_owned(), v.clone())).collect(),
        ranks: q.ranks.iter().map(|(k, pos)| (k.to_string(), *pos)).collect(),
        empty: q.is_empty(),
    }
}

fn session_of(row: &SessionRow) -> Session {
    let solves = row
        .solves
        .iter()
        .map(|(raw, pen, scramble, date, comment, case, recon)| {
            let mut s = Solve::new(*raw, Penalty::from_code(*pen), scramble.as_str(), *date);
            s.comment = comment.clone();
            s.case = case.clone();
            s.recon = recon.clone();
            s
        })
        .collect();
    let mut session = Session::new(row.name.as_str(), &row.event, 0, false);
    session.kind = SessionKind::from_name(&row.kind).unwrap();
    session.with_solves(solves)
}

#[test]
fn lettura_della_ricerca() {
    let g = golden();
    let tz = FixedOffset::east_opt(g.offset_seconds).unwrap();
    assert!(g.parsed.len() > 400);
    for c in &g.parsed {
        let got = row_of(&parse_query(&c.text, c.today), &tz);
        assert_eq!(got, c.query, "ricerca {:?} il {}", c.text, c.today);
    }
}

#[test]
fn solve_trovate() {
    let g = golden();
    let tz = FixedOffset::east_opt(g.offset_seconds).unwrap();
    let sessions: BTreeMap<&str, Session> = g.sessions.iter().map(|(k, row)| (k.as_str(), session_of(row))).collect();
    let pool = [sessions["A"].stats(), sessions["B"].stats()];
    let mut found = 0;
    // Per gli interi positivi puri da soli (`"12"`, `"5"`), la nuova app trova anche la solve con
    // quel numero (indice `n - 1`) oltre ai tempi `n.xx` dell'app Python.
    let expected_with_number = |text: &str, session: &Session, expected: &[usize]| -> Vec<usize> {
        let mut out = expected.to_vec();
        if !text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit())
            && let Ok(n) = text.parse::<usize>()
            && (1..=session.solves().len()).contains(&n)
            && !out.contains(&(n - 1))
        {
            out.push(n - 1);
            out.sort_unstable();
        }
        out
    };
    for m in &g.matches {
        let q = parse_query(&m.text, g.today);
        for (key, expected) in &m.alone {
            let session = &sessions[key.as_str()];
            let got = matching(session, &q, &tz, None);
            let want = expected_with_number(&m.text, session, expected);
            assert_eq!(got, want, "ricerca {:?} nella sessione {key}", m.text);
            found += got.len();
        }
        for (key, expected) in &m.ranked {
            let session = &sessions[key.as_str()];
            let got = matching(session, &q, &tz, Some(&pool));
            let want = expected_with_number(&m.text, session, expected);
            assert_eq!(got, want, "ricerca {:?} nella sessione {key}, classifica comune", m.text);
        }
    }
    assert!(found > 1000, "trovate solo {found} solve in tutto");
}

#[test]
fn testo_senza_accenti() {
    for (text, expected) in &golden().normalize {
        assert_eq!(&normalize(text), expected, "{text:?}");
    }
}
