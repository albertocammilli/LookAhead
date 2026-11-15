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
    assert_eq!(state.unwrap().rows[0].time, "1:23.450");
    let (_, state) = core.set_setting("decimal_sep", json!(",")).unwrap();
    assert_eq!(state.unwrap().rows[0].time, "1:23,450");
    let (_, state) = core.set_setting("stats_averages", json!([5, 3, 5])).unwrap();
    assert_eq!(state.unwrap().stats.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["single", "mo3", "ao3", "ao5"]);
    // un valore non valido non cambia nulla
    let (settings, _) = core.set_setting("language", json!("fr")).unwrap();
    assert_eq!(settings["language"], json!("en"));
    // ispezione: la barra avvia i 15 secondi; la lista non cambia e non viene rimandata
    assert!(core.set_setting("inspection", json!(true)).unwrap().1.is_none());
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

#[test]
fn classifica_ricerca_medie_e_record() {
    let mut core = core();
    let mut records = Vec::new();
    for text in ["1500", "1200", "1300", "1100", "1400", "1250"] {
        records.push(core.manual_entry(text).unwrap().records);
    }
    // la prima solve non è un record di niente; l'11.00 batte tutti i singoli di prima
    assert!(records[0].is_empty(), "{records:?}");
    assert!(records[3].iter().any(|line| line.contains("PB") && line.contains("single")), "{records:?}");
    // la seconda ao5 (12.50) batte la prima (13.00)
    assert!(records[5].iter().any(|line| line.contains("PB") && line.contains("ao5")), "{records:?}");

    let state = core.session_state();
    // classifica dei singoli: 11.00, 12.00, 12.50, 13.00, 14.00; il 15.00 resta fuori dai primi 5
    assert_eq!(state.ranks.single, [(1, 2), (2, 4), (3, 1), (4, 5), (5, 3)]);
    assert_eq!(state.ranks.ao5, [(4, 2), (5, 1)]);
    assert!(state.ranks.ao12.is_empty());
    let flags: Vec<(bool, bool)> = state.rows.iter().map(|r| (r.pb, r.pb5)).collect();
    assert_eq!(flags, [(true, false), (true, false), (false, false), (true, false), (false, true), (false, true)]);

    // un record nuovo sposta anche le righe vecchie
    let patch = core.manual_entry("1000").unwrap();
    assert_eq!(patch.ranks.single, [(1, 3), (2, 5), (3, 2), (5, 4), (6, 1)]);

    assert_eq!(core.search(""), None);
    assert_eq!(core.search("   "), None);
    assert_eq!(core.search("<12.5"), Some(vec![1, 3, 6]));
    assert_eq!(core.search("dnf"), Some(vec![]));

    let detail = core.average_at("ao5", 5).unwrap();
    assert_eq!((detail.kind.as_str(), detail.value.as_str(), detail.first, detail.last, detail.trimmed), ("ao5", "12.50", 1, 5, 1));
    let times: Vec<&str> = detail.rows.iter().map(|r| r.time.as_str()).collect();
    assert_eq!(times, ["12.00", "13.00", "(11.00)", "(14.00)", "12.50"]);
    assert_eq!(detail.rows.iter().map(|r| r.tag).collect::<Vec<_>>(), ["", "", "best", "worst", ""]);
    assert_eq!((detail.best.as_str(), detail.worst.as_str(), detail.sigma.as_str()), ("11.00", "14.00", "0.40"));
    assert!(detail.text.starts_with("ao5: 12.50\n2. 12.00   "));

    let detail = core.average_at("mo3", 2).unwrap();
    assert_eq!((detail.value.as_str(), detail.trimmed), ("13.33", 0));
    assert!(detail.rows.iter().all(|r| !r.excluded));
    // la media non esiste ancora
    assert!(core.average_at("ao5", 3).is_err());
    assert!(core.average_at("ao5", 99).is_err());
    assert!(core.average_at("boh", 5).is_err());

    // nell'allenamento non c'è classifica
    core.open_training("pll").unwrap();
    core.manual_entry("300").unwrap();
    assert_eq!(core.session_state().ranks.single, []);
}

#[test]
fn niente_ispezione_negli_eventi_blind() {
    let mut core = core();
    core.set_setting("inspection", json!(true)).unwrap();
    // 3x3: la barra avvia i 15 secondi
    core.key(true, SPACE, true, 1.0);
    core.key(false, SPACE, true, 1.1);
    assert_eq!(core.timer_state(), TimerState::Inspect);
    core.cancel();
    assert_eq!(core.timer_state(), TimerState::Idle);
    // 3BLD: la barra prepara subito la solve
    core.select_event("333bf").unwrap();
    core.key(true, SPACE, true, 2.0);
    assert_eq!(core.timer_state(), TimerState::Hold);
    core.cancel();
    // tornando al 3x3 l'ispezione torna
    core.select_event("333").unwrap();
    core.key(true, SPACE, true, 3.0);
    core.key(false, SPACE, true, 3.1);
    assert_eq!(core.timer_state(), TimerState::Inspect);
}

#[test]
fn allenamento_dei_casi() {
    let mut core = core();
    assert!(core.training_info().is_none(), "una sessione normale non ha casi");
    let state = core.open_training("pll").unwrap();
    assert_eq!((state.info.kind, state.scramble.case_view, state.scramble.case_size, state.scramble.case_rings), ("training", "top", 3, 1));
    assert_eq!(state.scramble.case_cells.len(), 21);
    assert_eq!(state.scramble.faces.len(), 6);
    let info = core.training_info().unwrap();
    assert_eq!((info.set.as_str(), info.set_name, info.view, info.total, info.selected), ("pll", "PLL", "top", 21, 21));
    assert_eq!(info.groups.iter().map(|g| g.subs.iter().map(|s| s.cases.len()).sum::<usize>()).sum::<usize>(), 21);
    assert_eq!((info.baseline.as_str(), info.measured), ("-", 0));
    assert!(info.fastest.is_none());

    // solo due casi: gli scramble portano a quelli, a turno
    let chosen = ["pll_H".to_owned(), "pll_Ua".to_owned(), "boh".to_owned()];
    let state = core.set_training_cases(&chosen).unwrap();
    assert!(["pll_Ua", "pll_H"].contains(&state.scramble.case.as_str()));
    let mut seen = Vec::new();
    for text in ["100", "200", "dnf", "400"] {
        seen.push(core.session_state().scramble.case.clone());
        core.manual_entry(text).unwrap();
    }
    assert!(seen.iter().all(|c| c == "pll_Ua" || c == "pll_H"), "{seen:?}");
    assert!(seen.contains(&"pll_Ua".to_owned()) && seen.contains(&"pll_H".to_owned()), "con il mazzo escono tutti e due: {seen:?}");
    let state = core.session_state();
    assert!(state.rows.iter().all(|r| r.case_label == "Ua" || r.case_label == "H"), "{:?}", state.rows.iter().map(|r| &r.case_label).collect::<Vec<_>>());

    let info = core.training_info().unwrap();
    assert_eq!((info.selected, info.measured), (2, 2));
    let items: Vec<_> = info.groups.iter().flat_map(|g| &g.subs).flat_map(|s| &s.cases).collect();
    assert_eq!(items.iter().filter(|c| c.selected).map(|c| c.id.as_str()).collect::<Vec<_>>().len(), 2);
    assert_eq!(items.iter().map(|c| c.count).sum::<usize>(), 4);
    assert_eq!(items.iter().map(|c| c.dnf).sum::<usize>(), 1);
    let (fast, slow) = (info.fastest.unwrap(), info.slowest.unwrap());
    assert!(fast.delta.starts_with('\u{2212}') && slow.delta.starts_with('+'), "{fast:?} {slow:?}");

    // almeno un caso deve restare; nelle sessioni normali non c'è niente da scegliere
    assert!(core.set_training_cases(&[]).is_err());
    assert!(core.set_training_cases(&["oll_1".to_owned()]).is_err(), "un caso di un altro set non conta");
    core.select_event("333").unwrap();
    assert!(core.set_training_cases(&chosen).is_err());
    // la scelta resta con la sessione
    assert_eq!(core.open_training("pll").unwrap().info.count, 4);
    assert_eq!(core.training_info().unwrap().selected, 2);
}

/// Un pacchetto dello Stackmat all'istante `at` dell'orologio dell'ascolto.
fn packet(core: &mut Core, at: f64, time_ms: u32, running: bool) -> KeyOut {
    let state = la_stackmat::StackmatState { on: true, time_ms, running, head: if running { ' ' } else { 'I' }, stamp: at, ..Default::default() };
    core.stackmat_packet(state, at)
}

#[test]
fn stackmat_rilevato_da_solo() {
    let mut core = core();
    core.sync_clock(500.0);
    assert!(!core.boot().stackmat_live);
    // arriva il segnale: il timer passa allo Stackmat e lo dice una volta sola
    let out = packet(&mut core, 1.0, 0, false);
    assert!(out.events.contains(&TimerOut::StackmatLive { live: true }), "{:?}", out.events);
    assert!(!packet(&mut core, 1.1, 0, false).events.contains(&TimerOut::StackmatLive { live: true }));
    assert!(core.boot().stackmat_live);
    // con lo Stackmat la barra non fa partire nulla
    core.key(true, SPACE, true, 501.2);
    core.key(false, SPACE, true, 501.3);
    assert_eq!(core.timer_state(), TimerState::Idle);

    // una solve di un secondo: parte, corre, si ferma
    for step in 0..10u32 {
        packet(&mut core, 2.05 + 0.1 * f64::from(step), 50 + 100 * step, true);
    }
    assert_eq!(core.timer_state(), TimerState::Running);
    let out = packet(&mut core, 3.05, 1000, false);
    let patch = out.patch.expect("la solve dello Stackmat è registrata");
    assert_eq!((patch.count, patch.rows[0].time.as_str()), (1, "1.00"));

    // DNF senza tempo: una solve senza tempo del timer
    packet(&mut core, 3.2, 1000, false);
    let patch = core.add_dnf().unwrap();
    assert_eq!((patch.count, patch.rows[0].time.as_str(), patch.rows[0].raw.as_str(), patch.rows[0].pen), (2, "DNF", "", -1));
    // e resta un DNF: tolta la penalità sarebbe uno 0.00
    let id = patch.rows[0].id.clone();
    assert!(core.set_penalty(&id, 0).is_err());

    // il segnale sparisce a timer fermo: si torna alla barra
    let out = core.stackmat_packet(la_stackmat::StackmatState::default(), 5.0);
    assert!(out.events.contains(&TimerOut::StackmatLive { live: false }), "{:?}", out.events);
    core.key(true, SPACE, true, 510.0);
    assert_eq!(core.timer_state(), TimerState::Hold);
    core.cancel();

    // con l'inserimento manuale non si ascolta
    core.set_setting("input_method", json!("manual")).unwrap();
    assert!(!core.stackmat_listening());
}

fn setup(event: &str, cutoff: &str, limit: &str) -> lookahead_app_lib::core::RoundSetup {
    lookahead_app_lib::core::RoundSetup {
        event: event.to_owned(),
        cutoff: cutoff.to_owned(),
        limit: limit.to_owned(),
        name: String::new(),
        round_name: "Finale".to_owned(),
        competitor: "Chi gareggia".to_owned(),
        group: String::new(),
        competitor_id: String::new(),
        target: "13".to_owned(),
    }
}

#[test]
fn un_turno_di_gara() {
    let mut core = core();
    let defaults = core.round_defaults("444").unwrap();
    assert_eq!((defaults.format, defaults.cutoff.as_str(), defaults.limit.as_str(), defaults.cutoff_attempts), ("ao5", "2:30", "4:00", 2));
    assert!(core.start_round(&setup("333", "2:00", "1:00")).is_err(), "cutoff oltre il limite");
    assert!(core.start_round(&setup("333", "boh", "")).is_err());
    assert!(core.round_view().is_none());

    let view = core.start_round(&setup("333", "", "20")).unwrap();
    assert_eq!((view.label.as_str(), view.total, view.limit.as_str(), view.extras_left, view.name.as_str()), ("1", 5, "20", 2, "Competition"));
    assert!(view.scramble.split(' ').count() >= 15 && view.results.is_empty() && view.pending.is_none());
    assert!(core.boot().round.is_some());

    // in gara l'ispezione è obbligatoria: la barra avvia i 15 secondi, poi la solve
    core.key(true, SPACE, true, 10.0);
    core.key(false, SPACE, true, 10.1);
    assert_eq!(core.timer_state(), TimerState::Inspect);
    core.key(true, SPACE, true, 12.0);
    core.sync_clock(12.5);
    core.tick();
    core.key(false, SPACE, true, 12.5);
    assert_eq!(core.timer_state(), TimerState::Running);
    let out = core.key(true, SPACE, true, 24.5);
    core.key(false, SPACE, true, 24.6);
    // il tempo non è una solve: è il tentativo da confermare
    assert!(out.patch.is_none());
    let pending = out.round.unwrap().pending.unwrap();
    assert_eq!((pending.time.as_str(), pending.pen), ("12.00", 0));
    assert_eq!(core.session_state().rows.len(), 0);
    // finché non si conferma non si va avanti
    assert!(core.round_manual("1000").is_err() && core.round_extra().is_err());
    assert_eq!(core.round_penalty(2000).unwrap().pending.unwrap().time, "14.00+");
    let (view, result) = core.round_confirm().unwrap();
    let view = view.unwrap();
    assert!(result.is_none());
    assert_eq!((view.label.as_str(), view.results.clone()), ("2", vec!["14.00".to_owned()]));

    // scramble sbagliato: si passa alla riserva, una volta sola per tentativo
    let second = view.scramble.clone();
    let view = core.round_extra().unwrap();
    assert_eq!((view.label.as_str(), view.extras_left), ("E1", 1));
    assert_ne!(view.scramble, second);
    core.round_manual("1100").unwrap();
    core.round_confirm().unwrap();
    // 19.00 con il +2 arriva al tempo limite di 20: DNF
    core.round_manual("1900").unwrap();
    let view = core.round_penalty(2000).unwrap();
    assert!(view.pending.as_ref().unwrap().over_limit);
    assert_eq!(view.pending.unwrap().time, "DNF");
    core.round_confirm().unwrap();
    // DNF senza tempo: resta DNF qualunque penalità si scelga
    core.round_dnf().unwrap();
    assert_eq!(core.round_penalty(0).unwrap().pending.unwrap().pen, -1);
    let (view, _) = core.round_confirm().unwrap();
    let view = view.unwrap();
    // prima dell'ultimo tentativo: 14.00, 11.00, DNF, DNF → la media è già DNF
    assert_eq!((view.label.as_str(), view.bpa.as_str(), view.wpa.as_str()), ("5", "DNF", "DNF"));
    assert_eq!(view.needed.unwrap().kind, "impossible");
    core.round_manual("1300").unwrap();
    let (view, result) = core.round_confirm().unwrap();
    assert!(view.is_none() && core.round_view().is_none());
    let result = result.unwrap();
    assert_eq!((result.best.as_str(), result.average.as_str(), result.attempts.len()), ("11.00", "DNF", 5));
    assert_eq!(result.attempts[1].label, "2 (E1)");
    assert!(result.line.starts_with("3x3 average DNF: "), "{}", result.line);

    // lo storico tiene il turno; le solve della sessione non sono cambiate
    let history = core.round_history().unwrap();
    assert_eq!((history.len(), history[0].round_name.as_str(), history[0].limit.as_str()), (1, "Finale", "20"));
    assert_eq!(core.session_state().rows.len(), 0);
    // i limiti usati si ricordano per l'evento
    assert_eq!(core.round_defaults("333").unwrap().limit, "20");
    // fuori dalla gara l'ispezione torna quella delle impostazioni
    core.key(true, SPACE, true, 100.0);
    assert_eq!(core.timer_state(), TimerState::Hold);
    core.cancel();

    // un turno abbandonato non lascia niente; il cutoff ferma il turno dopo due tentativi
    core.start_round(&setup("333", "10", "")).unwrap();
    core.cancel_round().unwrap();
    core.start_round(&setup("333", "10", "")).unwrap();
    core.round_manual("1200").unwrap();
    core.round_confirm().unwrap();
    core.round_manual("1100").unwrap();
    let (_, result) = core.round_confirm().unwrap();
    let result = result.expect("senza un tempo sotto il cutoff il turno finisce");
    assert_eq!((result.made_cutoff, result.attempts.len(), result.average.as_str()), (false, 2, "-"));
    let history = core.delete_round(&result.id).unwrap();
    assert_eq!(history.len(), 1);
}

#[test]
fn il_tuo_spazio() {
    use chrono::Datelike;
    let mut core = core();
    let today = chrono::Local::now().date_naive().num_days_from_ce();
    let empty = core.space_on(today);
    assert_eq!((empty.streak.length, empty.streak.active, empty.today_count, empty.busiest), (0, false, 0, 0));
    assert_eq!((empty.improvement.today.as_str(), empty.improvement.delta.as_str(), empty.improvement.faster), ("-", "", None));
    // 17 settimane intere; l'ultima contiene oggi e i giorni dopo oggi sono segnati
    assert_eq!(empty.activity.len(), 17 * 7);
    let today_text = chrono::Local::now().date_naive().to_string();
    let at = empty.activity.iter().position(|d| d.date == today_text).expect("oggi è nell'ultima settimana");
    assert!(at >= 16 * 7 && empty.activity[at + 1..].iter().all(|d| d.future) && empty.activity[..=at].iter().all(|d| !d.future));

    core.manual_entry("1000").unwrap();
    core.manual_entry("1200").unwrap();
    // anche le solve dell'allenamento contano per streak e attività, non per il confronto
    core.open_training("pll").unwrap();
    core.manual_entry("300").unwrap();
    core.select_event("333").unwrap();
    let space = core.space_on(today);
    assert_eq!((space.streak.length, space.streak.active, space.streak.longest, space.today_count, space.busiest), (1, true, 1, 3, 3));
    assert_eq!(space.activity[at].count, 3);
    assert_eq!((space.improvement.today.as_str(), space.improvement.today_count, space.improvement.usual.as_str()), ("11.00", 2, "-"));
    // visto da domani: le solve di oggi sono "il solito", la serie resta in piedi ma non è attiva
    let tomorrow = core.space_on(today + 1);
    assert_eq!((tomorrow.streak.length, tomorrow.streak.active), (1, false));
    assert_eq!((tomorrow.improvement.usual.as_str(), tomorrow.improvement.usual_count, tomorrow.improvement.today.as_str()), ("11.00", 2, "-"));
    // dopodomani la serie è finita
    assert_eq!(core.space_on(today + 2).streak.length, 0);
}

#[test]
fn import_da_cstimer() {
    let golden: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/cstimer.json")).unwrap()).unwrap();
    // il primo export d'oro che contiene almeno una sessione con solve
    let (text, expected) = golden["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|case| {
            let text = case["text"].as_str()?;
            let parsed = la_store::cstimer::parse_cstimer(text).ok()?;
            let solves: usize = parsed.sessions.iter().map(|s| s.solves.len()).sum();
            (solves > 0).then(|| (text.to_owned(), (parsed.sessions.iter().filter(|s| !s.solves.is_empty()).count(), solves)))
        })
        .expect("un export con delle solve");
    let mut core = core();
    assert!(core.import_cstimer("non è un export").is_err());
    let out = core.import_cstimer(&text).unwrap();
    assert_eq!((out.sessions, out.solves), expected);
    // la sessione vuota dell'avvio è sostituita da quelle importate
    assert_eq!(out.boot.sessions.len(), expected.0);
    assert_eq!(out.boot.sessions.iter().map(|s| s.count).sum::<usize>(), expected.1);
    // durante una solve non si importa
    core.key(true, SPACE, true, 1.0);
    assert!(core.import_cstimer(&text).is_err());
}

fn goal_form(kind: &str) -> lookahead_app_lib::core::GoalForm {
    lookahead_app_lib::core::GoalForm {
        kind: kind.to_owned(),
        text: String::new(),
        event: "333".to_owned(),
        session_only: false,
        period: "duration".to_owned(),
        days_long: 7.0,
        metric: "single".to_owned(),
        target: String::new(),
        count: 1,
        days: 1,
        consecutive: false,
        pct: 80,
    }
}

#[test]
fn obiettivi() {
    let dir = std::env::temp_dir().join(format!("lookahead-obiettivi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("lookahead.db");
    {
        let mut core = Core::open(&path, None).unwrap();
        assert!(core.goals().is_empty());
        // scelte che non hanno senso: l'errore è un testo da mostrare
        assert!(core.add_goal(&goal_form("text")).is_err(), "senza testo");
        assert!(core.add_goal(&lookahead_app_lib::core::GoalForm { event: String::new(), target: "12".to_owned(), ..goal_form("record") }).is_err());
        assert!(core.add_goal(&lookahead_app_lib::core::GoalForm { target: "boh".to_owned(), ..goal_form("count") }).is_err());
        assert!(core.add_goal(&goal_form("pb")).is_err(), "senza un PB da battere");

        let goals = core.add_goal(&lookahead_app_lib::core::GoalForm { text: " Imparare la ZBLL ".to_owned(), event: String::new(), ..goal_form("text") }).unwrap();
        assert_eq!((goals.len(), goals[0].title.as_str(), goals[0].scope.as_str(), goals[0].place, goals[0].measurable, goals[0].fraction), (1, "Imparare la ZBLL", "All events", "active", false, None));
        // due singoli sotto 13 secondi
        let goals = core.add_goal(&lookahead_app_lib::core::GoalForm { target: "13".to_owned(), count: 2, ..goal_form("count") }).unwrap();
        let count = &goals[1];
        assert_eq!((count.scope.as_str(), count.fraction, count.progress.as_str()), ("3x3", Some(0.0), "0 / 2 solves under 13.00"));
        assert!(count.title.contains("13.00"), "{}", count.title);

        assert!(core.manual_entry("1200").unwrap().records.iter().all(|r| !r.contains("Goal")));
        assert_eq!(core.goals()[1].fraction, Some(0.5));
        core.manual_entry("1500").unwrap();
        let patch = core.manual_entry("1250").unwrap();
        assert!(patch.records.iter().any(|r| r.starts_with("Goal reached!")), "{:?}", patch.records);
        let done = &core.goals()[1];
        assert_eq!((done.place, done.done, done.countdown.as_str()), ("archive", true, "Completed"));
        assert!(done.archive.starts_with("Completed on "), "{}", done.archive);
        // un obiettivo completato non si annuncia due volte
        assert!(core.manual_entry("1100").unwrap().records.iter().all(|r| !r.contains("Goal")));

        // battere il PB: il tempo da battere è il PB di adesso
        let goals = core.add_goal(&goal_form("pb")).unwrap();
        assert!(goals[2].title.contains("11.00"), "{}", goals[2].title);
        // quelli di solo testo si segnano a mano; "ricomincia" li riporta in corso
        let id = goals[0].id.clone();
        assert_eq!(core.set_goal_done(&id, true).unwrap()[0].place, "archive");
        let again = core.restart_goal(&id).unwrap();
        let text = again.iter().find(|g| g.id == id).unwrap();
        assert_eq!((text.place, text.done), ("active", false));
        assert!(core.set_goal_done("boh", true).is_err());
    }
    // gli obiettivi restano dopo la chiusura
    let mut core = Core::open(&path, None).unwrap();
    let goals = core.goals();
    assert_eq!(goals.len(), 3);
    let archived: Vec<_> = goals.iter().filter(|g| g.place == "archive").collect();
    assert_eq!((archived.len(), archived[0].progress.as_str()), (1, "3 / 2 solves under 13.00"));
    let left = core.delete_goal(&archived[0].id).unwrap();
    assert_eq!(left.len(), 2);
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn profilo() {
    use lookahead_app_lib::core::ProfileQuery;
    let mut core = core();
    // senza solve: niente da mostrare, ma niente si rompe
    let empty = core.profile(&ProfileQuery::default());
    assert_eq!((empty.event.as_str(), empty.events.len(), empty.report.n, empty.activity.total, empty.overall.n), ("", 0, 0, 0, 0));
    assert!(empty.records.is_empty() && empty.trend.is_empty() && empty.insights.is_empty() && empty.chart.single.is_empty());
    assert_eq!(empty.activity.days.len(), 53 * 7);

    for text in ["1500", "1200", "dnf", "1300", "1100", "1400", "1250+"] {
        core.manual_entry(text).unwrap();
    }
    // l'allenamento dei casi conta per l'attività, non per record e statistiche
    core.open_training("pll").unwrap();
    core.manual_entry("300").unwrap();
    core.select_event("222").unwrap();
    core.manual_entry("400").unwrap();

    let today = chrono::Local::now().date_naive().to_string();
    let data = core.profile(&ProfileQuery { event: "333".to_owned(), period: "day".to_owned(), start: String::new(), group: "day".to_owned() });
    assert_eq!(data.events.iter().map(|e| (e.id.as_str(), e.count)).collect::<Vec<_>>(), [("333", 7), ("222", 1)]);
    assert_eq!((data.event.as_str(), data.overall.n, data.overall.dnf, data.overall.plus2, data.overall.best.as_str()), ("333", 7, 1, 1, "11.00"));
    assert_eq!((data.report.kind, data.report.start.as_str(), data.report.n, data.report.is_current, data.report.days_active), ("day", today.as_str(), 9, true, 1));
    let event = data.report.events.iter().find(|e| e.id == "333").expect("il 3x3 è nel riepilogo");
    assert_eq!((event.n, event.stats.best.as_str()), (7, "11.00"));
    assert!(event.pbs.iter().any(|pb| pb.kind == "single" && pb.value == "11.00"), "{:?}", event.pbs);
    // i record: il singolo è passato da 15.00 a 12.00 a 11.00
    let single = data.records.iter().find(|r| r.kind == "single").unwrap();
    assert_eq!((single.value.as_str(), single.previous.as_str(), single.history.len()), ("11.00", "12.00", 3));
    assert_eq!(single.history.iter().map(|h| h.0.as_str()).collect::<Vec<_>>(), ["11.00", "12.00", "15.00"]);
    assert!(data.records.iter().any(|r| r.kind == "ao5"));
    // un solo giorno nell'andamento, e il grafico ha tutte le solve dell'evento
    assert_eq!((data.group, data.trend.len(), data.trend[0].n, data.trend[0].dnf), ("day", 1, 7, 1));
    assert_eq!((data.chart.single.len(), data.chart.dnf.clone(), data.chart.pb.clone()), (7, vec![2], vec![0, 1, 4]));
    assert_eq!((data.activity.total, data.activity.days_active, data.activity.streak, data.activity.first_day.as_str()), (9, 1, 1, today.as_str()));
    assert_eq!(data.activity.weekdays.iter().sum::<usize>(), 9);
    // senza evento chiesto vale quello della sessione aperta
    assert_eq!(core.profile(&ProfileQuery::default()).event, "222");
    // una settimana del passato: vuota, non è quella corrente, comincia di lunedì
    let before = core.profile(&ProfileQuery { period: "week".to_owned(), start: "2020-01-01".to_owned(), ..Default::default() });
    assert_eq!((before.report.is_current, before.report.n, before.report.start.as_str(), before.report.next_start.as_str()), (false, 0, "2019-12-30", "2020-01-06"));

    // confronto: oggi contro un giorno senza solve
    let (a, b) = core.profile_compare("333", (&today, &today), ("2020-01-01", "2020-01-31")).unwrap();
    // il "12.50+" scritto a mano comprende già il +2
    assert_eq!((a.n, a.mean.as_str(), b.n, b.mean.as_str()), (7, "12.92", 0, "-"));
    assert!(core.profile_compare("333", ("boh", &today), (&today, &today)).is_err());
}


#[test]
fn ricostruzione_di_una_solve() {
    let mut core = core();
    core.manual_entry("1000").unwrap();
    let state = core.session_state();
    let (id, scramble) = (state.rows[0].id.clone(), state.rows[0].scramble.clone());
    let empty = core.recon_info(&id).unwrap();
    assert_eq!((empty.available, empty.stm, empty.solved, empty.error.as_str()), (true, 0, false, ""));

    // la soluzione più semplice: lo scramble al contrario, su due righe con il nome della fase
    let moves: Vec<&str> = scramble.split(' ').collect();
    let inverse: Vec<String> = moves
        .iter()
        .rev()
        .map(|m| match m.strip_suffix('\'') {
            Some(base) => base.to_owned(),
            None if m.ends_with('2') => (*m).to_owned(),
            None => format!("{m}'"),
        })
        .collect();
    let text = format!("{} // inizio\n{} // fine", inverse[..5].join(" "), inverse[5..].join(" "));
    let (patch, info) = core.set_recon(&id, &text).unwrap();
    assert_eq!(patch.rows[0].recon, text);
    assert_eq!((info.stm, info.solved, info.error.as_str(), info.moves.len(), info.puzzle), (moves.len(), true, "", moves.len(), "cube3"));
    assert_eq!(info.lines, [("inizio".to_owned(), 5), ("fine".to_owned(), moves.len() - 5)]);
    // 10 secondi: mosse al secondo
    assert_eq!(info.tps, format!("{:.2}", moves.len() as f64 / 10.0));
    // gli stati: uno dopo lo scramble e uno per mossa; l'ultimo è il cubo risolto
    let frames = core.recon_frames(&id).unwrap();
    assert_eq!(frames.len(), moves.len() + 1);
    assert_eq!(frames.last(), Some(&lookahead_app_lib::preview::preview(la_puzzles::Puzzle::Cube3, "")));
    assert_ne!(frames[0], frames[1]);

    // mosse che non risolvono, e testo che non è una mossa
    let (_, info) = core.set_recon(&id, "R U R' U'").unwrap();
    assert_eq!((info.stm, info.solved, info.error.as_str()), (4, false, ""));
    let (_, info) = core.set_recon(&id, "R boh U").unwrap();
    assert!(!info.error.is_empty() && !info.solved);
    assert!(core.recon_frames(&id).is_err());
    // il Clock non ha ricostruzioni
    core.select_event("clock").unwrap();
    core.manual_entry("800").unwrap();
    let clock = core.session_state().rows[0].id.clone();
    assert!(!core.recon_info(&clock).unwrap().available);
}


#[test]
fn backup_e_ripristino() {
    let dir = std::env::temp_dir().join(format!("lookahead-backup-{}", uuid::Uuid::now_v7()));
    let mut core = Core::open(&dir.join("lookahead.db"), None).unwrap();
    for text in ["1500", "1200", "dnf"] {
        core.manual_entry(text).unwrap();
    }
    let id = core.session_state().rows[1].id.clone();
    core.set_comment(&id, "bella").unwrap();
    core.set_recon(&id, "R U R' U'").unwrap();
    core.open_training("pll").unwrap();
    core.set_training_cases(&["pll_Ua".to_owned(), "pll_H".to_owned()]).unwrap();
    core.manual_entry("300").unwrap();
    core.set_setting("stats_averages", json!([5, 12])).unwrap();
    core.add_goal(&lookahead_app_lib::core::GoalForm { text: "Imparare la ZBLL".to_owned(), ..goal_form("text") }).unwrap();
    core.start_round(&setup("333", "", "")).unwrap();
    for _ in 0..5 {
        core.round_manual("1000").unwrap();
        core.round_confirm().unwrap();
    }
    let backup = core.export_backup().unwrap();
    let before = core.boot();

    // dopo il backup si cambia tutto...
    core.select_event("333").unwrap();
    let first = core.session_state().rows[0].id.clone();
    core.delete_solve(&first).unwrap();
    core.manual_entry("900").unwrap();
    core.set_setting("stats_averages", json!([50])).unwrap();
    let goal = core.goals()[0].id.clone();
    core.delete_goal(&goal).unwrap();
    let round = core.round_history().unwrap()[0].id.clone();
    core.delete_round(&round).unwrap();
    core.new_session(Some("222"), None).unwrap();
    core.manual_entry("400").unwrap();

    // ...e il ripristino rimette com'era, lasciando una copia dello stato di prima
    assert!(core.restore_backup("non è un backup").is_err());
    assert!(core.restore_backup("{\"format\": \"altro\"}").is_err());
    let restored = core.restore_backup(&backup).unwrap();
    assert_eq!((restored.sessions, restored.solves, restored.goals, restored.rounds, restored.settings), (2, 4, 1, 1, true));
    assert!(std::path::Path::new(&restored.safety_copy).is_file(), "{}", restored.safety_copy);
    assert_eq!(restored.boot.sessions, before.sessions);
    assert_eq!(restored.boot.settings["stats_averages"], json!([5, 12]));
    assert_eq!((core.goals().len(), core.round_history().unwrap().len()), (1, 1));
    // la sessione che era aperta al momento del backup, con le sue solve com'erano
    assert_eq!((restored.boot.session.info.kind, restored.boot.session.rows.len()), ("training", 1));
    assert_eq!(core.training_info().unwrap().selected, 2);
    let state = core.select_event("333").unwrap();
    assert_eq!(state.rows.iter().map(|r| r.time.as_str()).collect::<Vec<_>>(), ["15.00", "12.00", "DNF"]);
    assert_eq!((state.rows[1].comment.as_str(), state.rows[1].recon.as_str()), ("bella", "R U R' U'"));

    // i dati ripristinati sono anche sul disco
    drop(core);
    let mut core = Core::open(&dir.join("lookahead.db"), None).unwrap();
    assert_eq!(core.boot().sessions.iter().map(|s| s.count).sum::<usize>(), 4);
    // la copia di sicurezza è a sua volta un backup che si può ripristinare
    let copy = std::fs::read_to_string(&restored.safety_copy).unwrap();
    let undone = core.restore_backup(&copy).unwrap();
    assert_eq!((undone.sessions, undone.goals, undone.rounds), (3, 0, 0));
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn ripristino_di_un_backup_dell_app_python() {
    let mut core = core();
    core.manual_entry("900").unwrap();
    let backup = json!({
        "format": "cstimerpro", "version": 2, "current": "abc",
        "sessions": [
            {"id": "abc", "name": "Mia sessione", "event": "333", "solves": [[12340, 0, "R U", 1700000000.5, "ok"], [15000, 2000, "F2", 1700000100.0, ""]]},
            {"id": "def", "name": "Due per due", "event": "222", "solves": [[4000, -1, "R", 1700000200.0, ""]]},
        ],
    });
    let restored = core.restore_backup(&backup.to_string()).unwrap();
    assert_eq!((restored.sessions, restored.solves, restored.settings), (2, 3, false));
    // le sessioni del backup prendono il posto di quelle di prima
    assert_eq!(restored.boot.sessions.iter().map(|s| (s.name.as_str(), s.count)).collect::<Vec<_>>(), [("Mia sessione", 2), ("Due per due", 1)]);
    assert_eq!(restored.boot.session.rows.iter().map(|r| r.time.as_str()).collect::<Vec<_>>(), ["12.34", "17.00+"]);
    assert_eq!(restored.boot.session.rows[0].comment, "ok");
    // un file che non si dichiara un backup non tocca niente
    assert!(core.restore_backup(&json!({"sessions": []}).to_string()).is_err());
    assert_eq!(core.boot().sessions.len(), 2);
}


#[test]
fn primo_avvio_lingua_e_ripristino_delle_impostazioni() {
    let mut core = core();
    assert!(core.boot().welcome, "nessuna solve e benvenuto non ancora visto");
    core.first_run("it-IT").unwrap();
    assert_eq!(core.boot().settings["language"], json!("it"));
    // anche la sessione vuota dell'avvio prende il nome italiano
    assert_eq!(core.boot().session.info.name, "Sessione 1 (3x3)");
    // solo la prima volta: dopo vale la scelta fatta
    core.set_setting("language", json!("en")).unwrap();
    core.first_run("it-IT").unwrap();
    assert_eq!(core.boot().settings["language"], json!("en"));

    core.set_setting("hold_time", json!(0.8)).unwrap();
    core.set_setting("stats_averages", json!([5])).unwrap();
    core.set_setting("onboarding_done", json!(true)).unwrap();
    assert!(!core.boot().welcome);
    let (settings, state) = core.reset_settings().unwrap();
    assert_eq!((settings["hold_time"].clone(), settings["stats_averages"].clone()), (json!(0.3), json!([5, 12, 25, 50, 100, 1000])));
    assert_eq!(state.stats.len(), 8);
    // la lingua non si tocca
    assert_eq!(settings["language"], json!("en"));

    // con una solve il benvenuto non compare più, comunque
    let mut fresh = core_with_solve();
    assert!(!fresh.boot().welcome);
}

fn core_with_solve() -> Core {
    let mut core = core();
    core.manual_entry("1000").unwrap();
    core
}


#[test]
fn ordine_delle_sessioni_e_lingua_dopo_l_import() {
    let dir = std::env::temp_dir().join(format!("lookahead-ordine-{}", uuid::Uuid::now_v7()));
    let path = dir.join("lookahead.db");
    {
        let mut core = Core::open(&path, None).unwrap();
        core.manual_entry("1000").unwrap();
        core.new_session(Some("222"), Some("Seconda")).unwrap();
        core.new_session(Some("444"), Some("Terza")).unwrap();
        let ids: Vec<String> = core.session_list().iter().map(|s| s.id.clone()).collect();
        // la terza in testa; quella non nominata resta in fondo
        let list = core.reorder_sessions(&[ids[2].clone(), ids[0].clone()]).unwrap();
        assert_eq!(list.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), [ids[2].as_str(), ids[0].as_str(), ids[1].as_str()]);
    }
    // l'ordine resta dopo la chiusura
    let core = Core::open(&path, None).unwrap();
    assert_eq!(core.session_list().iter().map(|s| s.name.as_str()).collect::<Vec<_>>()[0], "Terza");
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}
