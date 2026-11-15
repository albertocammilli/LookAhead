//! Lo stato dell'app dall'inizio alla fine: una solve con la barra, il tempo scritto a mano,
//! penalità, annulla, sessioni, impostazioni, import dei dati dell'app Python. Il database è
//! in memoria (o in una cartella temporanea): i dati veri non si toccano mai.

use la_core::timer::TimerState;
use la_store::db::Db;
use lookahead_app_lib::core::{Core, KeyOut, TimerOut};
use serde_json::json;

const SPACE: u32 = 32;

fn core() -> Core {
    Core::with_db(Db::open_in_memory().unwrap(), None).unwrap()
}

fn texts(out: &KeyOut) -> Vec<String> {
    out.events
        .iter()
        .filter_map(|e| match e {
            TimerOut::Display { text, tone } => Some(format!("{text} {tone}")),
            _ => None,
        })
        .collect()
}

/// Una solve con la barra: tenuta mezzo secondo, rilasciata, fermata dopo `seconds`.
fn solve(core: &mut Core, start: f64, seconds: f64) -> KeyOut {
    assert!(core.key(true, SPACE, true, start).handled);
    core.sync_clock(start + 0.5);
    core.tick().unwrap();
    core.key(false, SPACE, true, start + 0.5);
    assert_eq!(core.timer_state(), TimerState::Running);
    let out = core.key(true, SPACE, true, start + 0.5 + seconds);
    core.key(false, SPACE, true, start + 0.6 + seconds);
    assert_eq!(core.timer_state(), TimerState::Idle);
    out
}

#[test]
fn primo_avvio_e_una_solve_con_la_barra() {
    let mut core = core();
    let boot = core.boot();
    assert_eq!((boot.name, boot.sessions.len(), boot.events.len()), ("Look Ahead", 1, 14));
    assert_eq!(boot.session.info.name, "Session 1 (3x3)");
    assert_eq!(boot.display.text, "0.00");
    assert!(boot.legacy.is_none());
    let scramble = boot.session.scramble.text.clone();
    assert!(scramble.split(' ').count() >= 15 && !boot.session.scramble.has_previous);
    assert_eq!(boot.session.stats.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["single", "mo3", "ao5", "ao12", "ao25", "ao50", "ao100", "ao1000"]);

    // premuta troppo poco: si torna a riposo, nessuna solve
    let out = core.key(true, SPACE, true, 10.0);
    assert_eq!(texts(&out), ["0.00 timer_hold"]);
    let out = core.key(false, SPACE, true, 10.1);
    assert!(out.patch.is_none() && core.timer_state() == TimerState::Idle);

    let out = solve(&mut core, 20.0, 12.345);
    let patch = out.patch.clone().expect("la solve è registrata");
    assert_eq!((patch.from, patch.count, patch.rows.len()), (0, 1, 1));
    assert_eq!((patch.rows[0].time.as_str(), patch.rows[0].raw.as_str(), patch.rows[0].pen), ("12.34", "12.34", 0));
    assert_eq!(patch.rows[0].scramble, scramble);
    assert!(patch.rows[0].pb);
    assert_ne!(patch.scramble.text, scramble);
    assert!(patch.scramble.has_previous);
    assert_eq!(patch.display.text, "12.34");
    assert_eq!(texts(&out).last().unwrap(), "12.34 timer_idle");
    assert_eq!((patch.summary.count, patch.summary.solved, patch.summary.mean.as_str()), (1, 1, "12.34"));
    assert_eq!((patch.stats[0].current.as_str(), patch.stats[0].best.as_str(), patch.stats[0].best_at), ("12.34", "12.34", Some(0)));
    assert_eq!((patch.stats[2].current.as_str(), patch.stats[2].best.as_str()), ("-", "-"));

    // cinque solve: compare l'ao5
    for i in 0..4 {
        solve(&mut core, 100.0 + 30.0 * f64::from(i), 10.0 + f64::from(i));
    }
    let state = core.session_state();
    assert_eq!(state.rows.len(), 5);
    assert_eq!(state.rows[4].ao5, "11.78");
    assert_eq!(state.rows[3].ao5, "");
    assert_eq!(state.stats[2].current, "11.78");
    assert_eq!(state.rows.iter().filter(|r| r.pb).count(), 2);
}

#[test]
fn tempo_scritto_penalita_e_annulla() {
    let mut core = core();
    let p = core.manual_entry("1234").unwrap();
    assert_eq!(p.rows[0].time, "12.34");
    let p = core.manual_entry("16.48+").unwrap();
    assert_eq!((p.rows[0].time.as_str(), p.rows[0].raw.as_str(), p.rows[0].pen), ("16.48+", "14.48", 2000));
    core.manual_entry("900").unwrap();
    assert!(core.manual_entry("boh").is_err());
    let rows = core.session_state().rows;
    let (first, second, third) = (rows[0].id.clone(), rows[1].id.clone(), rows[2].id.clone());

    // +2, DNF e ritorno
    let p = core.set_penalty(&third, 2000).unwrap();
    assert_eq!((p.from, p.rows[0].time.as_str(), p.display.text.as_str()), (2, "11.00+", "11.00+"));
    let p = core.set_penalty(&third, -1).unwrap();
    assert_eq!((p.rows[0].time.as_str(), p.summary.solved), ("DNF", 2));
    let p = core.set_penalty(&third, 0).unwrap();
    assert_eq!(p.rows[0].time, "9.00");
    assert!(core.set_penalty("boh", 0).is_err());

    let p = core.set_comment(&second, "  bella  ").unwrap();
    assert_eq!((p.from, p.rows[0].comment.as_str()), (1, "bella"));

    // elimina quella in mezzo, annulla, rifai
    let p = core.delete_solve(&second).unwrap();
    assert_eq!((p.from, p.count, p.rows.len(), p.can_undo, p.can_redo), (1, 2, 1, true, false));
    let state = core.undo_delete().unwrap().unwrap();
    assert_eq!(state.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>(), [first.clone(), second.clone(), third.clone()]);
    assert_eq!(state.rows[1].comment, "bella");
    assert!(!state.can_undo && state.can_redo);
    let state = core.redo_delete().unwrap().unwrap();
    assert_eq!(state.rows.len(), 2);
    assert!(core.redo_delete().unwrap().is_none());
    core.undo_delete().unwrap();
    assert!(core.undo_delete().unwrap().is_none());
}

#[test]
fn sessioni_ed_eventi() {
    let mut core = core();
    core.manual_entry("1000").unwrap();
    let first = core.session_state().info.id;
    // cambio di evento: nasce la sessione del 2x2, con uno scramble da 11 mosse
    let state = core.select_event("222").unwrap();
    assert_eq!((state.info.name.as_str(), state.info.event.as_str(), state.rows.len()), ("Session 2 (2x2)", "222", 0));
    assert_eq!(state.scramble.text.split(' ').count(), 11);
    core.manual_entry("345").unwrap();
    // tornando al 3x3 si riapre la sua sessione, non una nuova
    let state = core.select_event("333").unwrap();
    assert_eq!((state.info.id.as_str(), state.rows.len()), (first.as_str(), 1));
    assert_eq!(core.session_list().len(), 2);
    assert!(core.select_event("boh").is_err());
    // sessione nuova dello stesso evento, rinominata, poi eliminata
    let state = core.new_session(None, Some("Di sera")).unwrap();
    assert_eq!((state.info.name.as_str(), state.info.event.as_str()), ("Di sera", "333"));
    let third = state.info.id.clone();
    let list = core.rename_session(&third, " Di mattina ").unwrap();
    assert_eq!(list[2].name, "Di mattina");
    assert!(core.rename_session(&third, "  ").is_err());
    let state = core.delete_session(&third).unwrap();
    assert_eq!(core.session_list().len(), 2);
    assert_ne!(state.info.id, third);
    let state = core.select_session(&first).unwrap();
    assert_eq!(state.rows[0].time, "10.00");
    // Algorithm trainer: la sessione dei PLL con i suoi 21 casi, e scramble che portano a un caso
    let state = core.open_training("pll").unwrap();
    assert_eq!((state.info.kind, state.info.name.as_str()), ("training", "Algorithm trainer PLL (3x3)"));
    assert!(state.scramble.case.starts_with("pll_") && !state.scramble.case_name.is_empty());
    let case = state.scramble.case.clone();
    let p = core.manual_entry("250").unwrap();
    assert_eq!(p.rows[0].case, case);
    let again = core.open_training("pll").unwrap();
    assert_eq!(again.info.id, state.info.id);
    assert_eq!(core.open_training("cll").unwrap().info.event, "222");
    assert!(core.open_training("boh").is_err());
}

#[test]
fn scramble_avanti_e_indietro() {
    let mut core = core();
    let first = core.boot().session.scramble.text;
    let second = core.next_scramble().unwrap();
    assert!(second.has_previous && second.text != first);
    let back = core.previous_scramble().unwrap();
    assert_eq!((back.text.as_str(), back.has_previous), (first.as_str(), false));
    // di nuovo avanti: lo stesso di prima, non uno nuovo
    assert_eq!(core.next_scramble().unwrap().text, second.text);
    // la solve usa lo scramble mostrato
    core.previous_scramble().unwrap();
    let p = core.manual_entry("1000").unwrap();
    assert_eq!(p.rows[0].scramble, first);
}

#[test]
fn impostazioni() {
    let mut core = core();
    core.manual_entry("12345").unwrap();
    let (settings, state) = core.set_setting("millis", json!(true)).unwrap();
    assert_eq!(settings["millis"], json!(true));
    assert_eq!(state.rows[0].time, "1:23.450");
    let (_, state) = core.set_setting("decimal_sep", json!(",")).unwrap();
    assert_eq!(state.rows[0].time, "1:23,450");
    let (_, state) = core.set_setting("stats_averages", json!([5, 3, 5])).unwrap();
    assert_eq!(state.stats.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["single", "mo3", "ao3", "ao5"]);
    // un valore non valido non cambia nulla
    let (settings, _) = core.set_setting("language", json!("fr")).unwrap();
    assert_eq!(settings["language"], json!("en"));
    // ispezione: la barra avvia i 15 secondi
    core.set_setting("inspection", json!(true)).unwrap();
    core.key(true, SPACE, true, 5.0);
    core.key(false, SPACE, true, 5.1);
    assert_eq!(core.timer_state(), TimerState::Inspect);
    assert!(core.manual_entry("100").is_err(), "a timer in uso non si scrive");
    assert!(core.cancel().handled);
    assert_eq!(core.timer_state(), TimerState::Idle);
    // inserimento manuale con ispezione: la penalità dell'ispezione vale per il tempo scritto
    core.set_setting("input_method", json!("manual")).unwrap();
    core.key(true, SPACE, true, 100.0);
    core.key(false, SPACE, true, 100.1);
    let out = core.key(true, SPACE, true, 115.6);
    assert!(out.events.contains(&TimerOut::InspectionDone { penalty: 2000 }));
    let p = core.manual_entry("1000").unwrap();
    assert_eq!((p.rows[0].time.as_str(), p.rows[0].pen), ("12,000+", 2000));
}

#[test]
fn i_dati_restano_dopo_la_chiusura() {
    let dir = std::env::temp_dir().join(format!("lookahead-core-{}", uuid::Uuid::now_v7()));
    let path = dir.join("dati").join("lookahead.db");
    let ids = {
        let mut core = Core::open(&path, None).unwrap();
        core.set_setting("language", json!("it")).unwrap();
        core.manual_entry("1234").unwrap();
        solve(&mut core, 5.0, 9.87);
        core.select_event("sq1").unwrap();
        core.manual_entry("2000").unwrap();
        let rows = core.session_state().rows;
        core.set_penalty(&rows[0].id, 2000).unwrap();
        core.shutdown();
        core.session_list()
    };
    let mut core = Core::open(&path, None).unwrap();
    assert_eq!(core.session_list(), ids);
    let boot = core.boot();
    assert_eq!(boot.settings["language"], json!("it"));
    assert_eq!((boot.session.info.event.as_str(), boot.session.rows[0].time.as_str(), boot.display.text.as_str()), ("sq1", "22.00+", "22.00+"));
    let state = core.select_event("333").unwrap();
    assert_eq!(state.rows.iter().map(|r| r.time.as_str()).collect::<Vec<_>>(), ["12.34", "9.87"]);
    core.shutdown();
    drop(core);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn import_dei_dati_dell_app_python() {
    let dir = std::env::temp_dir().join(format!("lookahead-legacy-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let sessions = json!({
        "current": "b",
        "sessions": [
            {"id": "a", "name": "Sessione 1 (3x3)", "event": "333", "solves": [[12340, 0, "R U R'", 1_790_000_000.5, ""], [9870, 2000, "F2", 1_790_000_100.0, "bella"]]},
            {"id": "b", "name": "Sessione 2 (2x2)", "event": "222", "solves": [[3450, -1, "R U", 1_790_000_200.0, ""]]},
            {"id": "c", "name": "Fasi", "event": "333", "kind": "phases", "solves": [[1, 0, "", 1.0, ""]]}
        ]
    });
    std::fs::write(dir.join("sessions.json"), sessions.to_string()).unwrap();
    std::fs::write(dir.join("settings.json"), json!({"language": "it", "millis": true, "settings_version": 2}).to_string()).unwrap();
    let before = std::fs::read(dir.join("sessions.json")).unwrap();

    let mut core = Core::with_db(Db::open_in_memory().unwrap(), Some(dir.clone())).unwrap();
    let found = core.boot().legacy.expect("i dati dell'app Python si vedono");
    assert_eq!((found.sessions, found.solves), (2, 3));
    let imported = core.import_legacy().unwrap();
    assert_eq!((imported.sessions, imported.solves), (2, 3));
    assert!(imported.boot.legacy.is_none(), "già importati: non si chiede più");
    assert_eq!(imported.boot.settings["language"], json!("it"));
    assert_eq!(imported.boot.sessions.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sessione 1 (3x3)", "Sessione 2 (2x2)"]);
    // si apre la sessione che era aperta nell'app Python; i millesimi vengono dalle sue impostazioni
    assert_eq!((imported.boot.session.info.event.as_str(), imported.boot.session.rows[0].time.as_str()), ("222", "DNF"));
    let state = core.select_event("333").unwrap();
    assert_eq!(state.rows.iter().map(|r| r.time.as_str()).collect::<Vec<_>>(), ["12.340", "11.870+"]);
    assert_eq!(state.rows[1].comment, "bella");
    // un secondo import non crea doppioni
    let again = core.import_legacy().unwrap();
    assert_eq!((again.sessions, again.solves, again.boot.sessions.len()), (0, 0, 2));
    // i file dell'app Python non sono stati toccati
    assert_eq!(std::fs::read(dir.join("sessions.json")).unwrap(), before);
    core.shutdown();
    std::fs::remove_dir_all(&dir).unwrap();
}
