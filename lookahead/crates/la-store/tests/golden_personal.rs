//! Profilo e obiettivi dell'app Python (`personal.json` e la parte "personal" dei backup)
//! contro quello che ne ricava l'app Python (`golden/personal.json`, da
//! `tools/dati_oro/personale.py`).
//!
//! Diverso apposta: gli obiettivi. La nuova app ha solo obiettivi misurabili fatti come una
//! frase (`la_core::goals`): di quelli dell'app Python restano record, PB, "più volte" e "di
//! fila", con le stesse date; quelli di solo testo, giornalieri, della media della giornata e
//! di percentuale di successo si saltano. La sessione di un obiettivo diventa il suo evento.

use la_core::goals::{Aim, Goal, Scope};
use la_core::model::Lang;
use la_store::legacy::{LegacyError, parse_backup, parse_personal};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Golden {
    now: i64,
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
    created: i64,
    deadline: i64,
    completed: Option<i64>,
    event: Option<String>,
    kind: Option<String>,
    done: bool,
    archived: bool,
}

#[derive(Deserialize)]
struct Restored {
    name: String,
    bio: String,
}

/// I tipi dell'app Python che ci sono ancora.
const KEPT: [&str; 4] = ["record", "pb", "count", "streak"];

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/personal.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

fn kept(rows: &[GoalRow]) -> Vec<&GoalRow> {
    rows.iter().filter(|r| r.kind.as_deref().is_some_and(|k| KEPT.contains(&k))).collect()
}

fn check(goals: &[Goal], rows: &[GoalRow]) {
    let rows = kept(rows);
    assert_eq!(goals.len(), rows.len());
    for (goal, row) in goals.iter().zip(rows) {
        let label = format!("{row:?}");
        assert_eq!((goal.created, goal.start, goal.end), (row.created, row.created, Some(row.deadline)), "{label}");
        assert_eq!(goal.completed, row.done.then(|| row.completed.unwrap_or(row.created)), "{label}");
        assert_eq!(goal.archived, row.archived, "{label}");
        assert_eq!(goal.scope, row.event.clone().map_or(Scope::All, Scope::Event), "{label}");
        let kind = match (goal.rule.aim, goal.rule.in_a_row) {
            (_, true) => "streak",
            (Aim::Pb, _) => "pb",
            (Aim::Under(_), _) if goal.rule.count == 1 => "record",
            _ => "count",
        };
        assert_eq!(Some(kind), row.kind.as_deref(), "{label}");
    }
}

#[test]
fn profilo_e_obiettivi_di_personal_json() {
    let g = golden();
    let personal = parse_personal(&g.personal, g.now).unwrap();
    assert_eq!((personal.name.as_str(), personal.bio.as_str()), ("Ada Rossi", "CFOP, 3x3 e blind · sub-12 entro l'anno"));
    assert!(personal.avatar.ends_with("avatar.png"));
    assert!(g.goals.len() >= 13, "un obiettivo per tipo, più quelli finiti e scaduti");
    check(&personal.goals, &g.goals);
    // i rovinati più quelli di un tipo che non c'è più
    assert_eq!(personal.skipped_goals, g.skipped + g.goals.len() - kept(&g.goals).len());
    for kind in KEPT {
        assert!(g.goals.iter().any(|r| r.kind.as_deref() == Some(kind)), "{kind}");
    }
    // tutti gli eventi, solo per "fare solve"
    assert!(personal.goals.iter().any(|goal| goal.scope == Scope::All && matches!(goal.rule.aim, Aim::Solves { .. })));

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
    check(&old.goals, &g.goals_old);
    let moved = g.goals.iter().zip(&g.goals_old).filter(|(new, old)| new.archived != old.archived).count();
    assert_eq!(moved, 1, "uno solo era scaduto senza essere stato chiuso");
    // un numero di versione che non è un intero vale come mancante
    for version in [json!(true), json!("2"), json!(2.5), json!(1)] {
        let mut data = g.personal_old.clone();
        data["goals_version"] = version.clone();
        check(&parse_personal(&data, g.now).unwrap().goals, &g.goals_old);
    }
    let mut data = g.personal_old.clone();
    data["goals_version"] = json!(3);
    check(&parse_personal(&data, g.now).unwrap().goals, &g.goals);
}

#[test]
fn profilo_rovinato() {
    assert_eq!(parse_personal(&json!([1, 2]), 0), Err(LegacyError::Shape));
    // i campi del tipo sbagliato valgono come vuoti
    let personal = parse_personal(&json!({"name": 7, "bio": null, "avatar": ["x"], "goals": "nessuno"}), 0).unwrap();
    assert_eq!((personal.name.as_str(), personal.bio.as_str(), personal.avatar.as_str(), personal.goals.len(), personal.skipped_goals), ("", "", "", 0, 0));
    let base = json!({"id": "g", "text": "x", "created": 100.0, "deadline": 200.0, "done": false, "event": "333", "kind": "count", "count": 3});
    let goal = |extra: Value| {
        let mut goal = base.clone();
        goal.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        parse_personal(&json!({"goals": [goal]}), 150_000).unwrap()
    };
    assert_eq!(goal(json!({})).goals.len(), 1);
    // senza le date, di solo testo, con un tipo sconosciuto o che non c'è più, senza il tempo
    // che la regola richiede, un tempo senza evento: saltato
    for broken in [
        json!({"created": "ieri"}),
        json!({"deadline": null}),
        json!({"deadline": 50.0}),
        json!({"kind": null}),
        json!({"kind": "boh"}),
        json!({"kind": "daily", "target": 20000.0}),
        json!({"kind": "record", "metric": "ao12", "count": 1}),
        json!({"kind": "record", "metric": "ao12", "target": -5.0, "count": 1}),
        json!({"kind": "record", "target": 9000.0, "event": null}),
        json!({"kind": "count", "metric": "media", "count": 3}),
        json!({"kind": "count", "metric": "ao5", "count": -3}),
        json!({"kind": "count", "metric": "ao5"}),
    ] {
        let read = goal(broken.clone());
        assert_eq!((read.goals.len(), read.skipped_goals), (0, 1), "{broken}");
    }
    // due obiettivi con lo stesso identificativo restano due
    let read = parse_personal(&json!({"goals": [base.clone(), base]}), 0).unwrap();
    assert_eq!(read.goals.len(), 2);
    assert_ne!(read.goals[0].id, read.goals[1].id);
}

#[test]
fn backup_con_profilo_e_obiettivi() {
    let g = golden();
    let (data, document) = parse_backup(&g.backup.to_string(), Lang::It, false, g.now).unwrap();
    assert_eq!(data.sessions.len(), 2);
    let personal = parse_personal(&document["personal"], g.now).unwrap();
    assert_eq!((personal.name, personal.bio), (g.restored.name, g.restored.bio));
    check(&personal.goals, &g.goals);
    // un backup di prima del profilo non ha quella parte
    let (_, plain) = parse_backup(&g.backup_plain.to_string(), Lang::It, false, g.now).unwrap();
    assert!(plain.get("personal").is_none());
}
