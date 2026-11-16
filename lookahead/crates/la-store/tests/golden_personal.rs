//! Profilo e obiettivi dell'app Python (`personal.json` e la parte "personal" dei backup)
//! contro quello che ne ricava l'app Python (`golden/personal.json`, da
//! `tools/dati_oro/personale.py`).

use la_core::model::Lang;
use la_core::progress::{Goal, GoalPlace, GoalStatus, goal_place, goal_status, goal_text};
use la_core::timefmt::format_ms;
use la_store::legacy::{LegacyError, parse_backup, parse_personal, parse_sessions, session_id};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Golden {
    now: i64,
    sessions: Value,
    personal: Value,
    goals: Vec<GoalRow>,
    personal_old: Value,
    goals_old: Vec<GoalRow>,
    skipped: usize,
    backup: Value,
    backup_plain: Value,
    restored: Restored,
}

/// Un obiettivo come lo tiene l'app Python dopo aver letto il file.
#[derive(Deserialize, Debug)]
struct GoalRow {
    text: String,
    created: i64,
    deadline: i64,
    completed: Option<i64>,
    event: Option<String>,
    /// L'identificativo vecchio della sessione.
    session: Option<String>,
    kind: Option<String>,
    done: bool,
    archived: bool,
    status: String,
    place: String,
}

#[derive(Deserialize)]
struct Restored {
    name: String,
    bio: String,
    goals: usize,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/personal.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

fn status_name(status: GoalStatus) -> &'static str {
    match status {
        GoalStatus::Active => "active",
        GoalStatus::Done => "done",
        GoalStatus::Expired => "expired",
    }
}

fn place_name(place: GoalPlace) -> &'static str {
    match place {
        GoalPlace::Active => "active",
        GoalPlace::Missed => "missed",
        GoalPlace::Archive => "archive",
    }
}

fn check(goals: &[Goal], rows: &[GoalRow], now: i64) {
    assert_eq!(goals.len(), rows.len());
    let fmt = |ms: i64| format_ms(ms, false, ".", false);
    for (goal, row) in goals.iter().zip(rows) {
        let label = format!("{row:?}");
        assert_eq!(goal_text(goal, &fmt, Lang::It), row.text, "{label}");
        assert_eq!((goal.created, goal.deadline, goal.completed), (row.created, row.deadline, row.completed), "{label}");
        assert_eq!((goal.done, goal.archived), (row.done, row.archived), "{label}");
        assert_eq!(goal.event, row.event, "{label}");
        assert_eq!(goal.session, row.session.as_deref().map(session_id), "{label}");
        assert_eq!(goal.rule.as_ref().map(|r| r.kind().as_str().to_owned()), row.kind, "{label}");
        assert_eq!(status_name(goal_status(goal, now)), row.status, "{label}");
        assert_eq!(place_name(goal_place(goal, now)), row.place, "{label}");
    }
}

#[test]
fn profilo_e_obiettivi_di_personal_json() {
    let g = golden();
    let personal = parse_personal(&g.personal, g.now).unwrap();
    assert_eq!((personal.name.as_str(), personal.bio.as_str()), ("Ada Rossi", "CFOP, 3x3 e blind · sub-12 entro l'anno"));
    assert!(personal.avatar.ends_with("avatar.png"));
    assert_eq!(personal.skipped_goals, g.skipped);
    assert!(g.goals.len() >= 13, "un obiettivo per tipo, più quelli finiti e scaduti");
    check(&personal.goals, &g.goals, g.now);
    // tutti i tipi, e i tre posti in cui può stare un obiettivo
    for kind in ["record", "count", "streak", "daily", "pb", "daymean", "success"] {
        assert!(g.goals.iter().any(|r| r.kind.as_deref() == Some(kind)), "{kind}");
    }
    for place in ["active", "missed", "archive"] {
        assert!(g.goals.iter().any(|r| r.place == place), "{place}");
    }

    // gli obiettivi di una sessione ritrovano la sessione importata dallo stesso PC
    let sessions = parse_sessions(&g.sessions.to_string(), Lang::It, false, g.now).unwrap().sessions;
    let scoped: Vec<&Goal> = personal.goals.iter().filter(|goal| goal.session.is_some()).collect();
    assert!(scoped.len() >= 3);
    for goal in scoped {
        let session = sessions.iter().find(|s| Some(s.id) == goal.session).expect("la sessione dell'obiettivo");
        assert_eq!(Some(session.event.as_str()), goal.event.as_deref());
    }

    // letto due volte dà gli stessi identificativi, tutti diversi tra loro
    let again = parse_personal(&g.personal, g.now + 1000).unwrap();
    let ids: Vec<_> = personal.goals.iter().map(|goal| goal.id).collect();
    assert_eq!(ids, again.goals.iter().map(|goal| goal.id).collect::<Vec<_>>());
    assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), ids.len());
}

#[test]
fn obiettivi_scaduti_dei_file_vecchi() {
    let g = golden();
    // senza `goals_version` gli scaduti erano già nell'archivio, e ci restano
    let old = parse_personal(&g.personal_old, g.now).unwrap();
    check(&old.goals, &g.goals_old, g.now);
    assert!(g.goals_old.iter().all(|r| r.place != "missed"));
    let moved = g.goals.iter().zip(&g.goals_old).filter(|(new, old)| new.archived != old.archived).count();
    assert_eq!(moved, 1, "uno solo era scaduto senza essere stato chiuso");
    // un numero di versione che non è un intero vale come mancante
    for version in [json!(true), json!("2"), json!(2.5), json!(1)] {
        let mut data = g.personal_old.clone();
        data["goals_version"] = version.clone();
        check(&parse_personal(&data, g.now).unwrap().goals, &g.goals_old, g.now);
    }
    let mut data = g.personal_old.clone();
    data["goals_version"] = json!(3);
    check(&parse_personal(&data, g.now).unwrap().goals, &g.goals, g.now);
}

#[test]
fn profilo_rovinato() {
    assert_eq!(parse_personal(&json!([1, 2]), 0), Err(LegacyError::Shape));
    // i campi del tipo sbagliato valgono come vuoti
    let personal = parse_personal(&json!({"name": 7, "bio": null, "avatar": ["x"], "goals": "nessuno"}), 0).unwrap();
    assert_eq!((personal.name.as_str(), personal.bio.as_str(), personal.avatar.as_str(), personal.goals.len(), personal.skipped_goals), ("", "", "", 0, 0));
    let goal = |extra: Value| {
        let mut goal = json!({"id": "g", "text": "x", "created": 100.0, "deadline": 200.0, "done": false, "event": "333"});
        goal.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        parse_personal(&json!({"goals": [goal]}), 150_000).unwrap()
    };
    assert_eq!(goal(json!({})).goals.len(), 1);
    // senza le date, con un tipo sconosciuto o senza il tempo che la regola richiede: saltato
    for broken in [
        json!({"created": "ieri"}),
        json!({"deadline": null}),
        json!({"kind": "boh", "count": 1}),
        json!({"kind": "record", "metric": "ao12", "count": 1}),
        json!({"kind": "record", "metric": "ao12", "target": -5.0, "count": 1}),
        json!({"kind": "count", "metric": "media", "count": 3}),
        json!({"kind": "count", "metric": "ao5", "count": -3}),
    ] {
        let read = goal(broken.clone());
        assert_eq!((read.goals.len(), read.skipped_goals), (0, 1), "{broken}");
    }
    // due obiettivi con lo stesso identificativo restano due
    let twice = json!({"id": "g", "text": "x", "created": 100.0, "deadline": 200.0, "done": false});
    let read = parse_personal(&json!({"goals": [twice.clone(), twice]}), 0).unwrap();
    assert_eq!(read.goals.len(), 2);
    assert_ne!(read.goals[0].id, read.goals[1].id);
    // la sessione conta solo se c'è anche l'evento
    let read = parse_personal(&json!({"goals": [{"text": "x", "created": 1.0, "deadline": 2.0, "session": "abc"}]}), 0).unwrap();
    assert_eq!((read.goals[0].session, read.goals[0].event.clone()), (None, None));
}

#[test]
fn backup_con_profilo_e_obiettivi() {
    let g = golden();
    let (data, document) = parse_backup(&g.backup.to_string(), Lang::It, false, g.now).unwrap();
    assert_eq!(data.sessions.len(), 2);
    let personal = parse_personal(&document["personal"], g.now).unwrap();
    assert_eq!((personal.name, personal.bio, personal.goals.len()), (g.restored.name, g.restored.bio, g.restored.goals));
    check(&personal.goals, &g.goals, g.now);
    // un backup di prima del profilo non ha quella parte
    let (_, plain) = parse_backup(&g.backup_plain.to_string(), Lang::It, false, g.now).unwrap();
    assert!(plain.get("personal").is_none());
}
