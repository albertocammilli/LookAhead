//! Lo stato dell'app dall'inizio alla fine: una solve con la barra, il tempo scritto a mano,
//! penalità, annulla, sessioni, impostazioni, import dei dati dell'app Python. Il database è
//! in memoria (o in una cartella temporanea): i dati veri non si toccano mai.

use la_core::timer::TimerState;
use la_store::db::Db;
use la_app::core::{AlgItem, Core, KeyOut, PROFILE_WEEKS, ShowcaseItem, TimerOut};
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
fn fmc_soluzioni_e_medie() {
    let mut core = core();
    let state = core.select_event("333fm").unwrap();
    assert_eq!(state.info.event, "333fm");
    let scr = state.scramble.text.clone();
    let parts: Vec<&str> = scr.split(' ').collect();
    assert_eq!(&parts[..3], ["R'", "U'", "F"]);
    assert_eq!(&parts[parts.len() - 3..], ["R'", "U'", "F"]);

    // soluzione vuota o incompleta rifiutata
    assert!(core.submit_fmc("").is_err());
    assert!(core.submit_fmc("R U").is_err());

    // costruiamo 3 soluzioni esatte con 28, 29, 31 mosse (inserendo mosse che si annullano o lo scramble inverso)
    let invert_scr = |s: &str| {
        s.split_whitespace()
            .rev()
            .map(|m| match m.strip_suffix('\'') {
                Some(b) => b.to_owned(),
                None if m.ends_with('2') => m.to_owned(),
                None => format!("{m}'"),
            })
            .collect::<Vec<_>>()
            .join(" ")
    };

    let inv1 = invert_scr(&scr);
    let check1 = core.fmc_check(&inv1);
    assert!(check1.solved && !check1.over_limit && check1.error.is_empty());
    let m1 = check1.moves as i64;
    let p1 = core.submit_fmc(&inv1).unwrap();
    assert_eq!(p1.rows[0].time, m1.to_string());
    assert_eq!(p1.rows[0].raw, "");
    assert_eq!(p1.rows[0].recon, inv1);
    assert_eq!(p1.summary.span, "-");

    // +2 ignorato su FMC; la ricostruzione ha ms == 0 (non millisecondi)
    let id1 = p1.rows[0].id.clone();
    let p_plus2 = core.set_penalty(&id1, 2000).unwrap();
    assert_eq!(p_plus2.rows[0].pen, 0);
    let recon = core.recon_info(&id1).unwrap();
    assert!(recon.solved && recon.ms == 0 && recon.tps.is_empty());

    // altre due solve per verificare la mo3 arrotondata al centesimo
    let scr2 = p1.scramble.text.clone();
    let inv2 = format!("{} U U'", invert_scr(&scr2));
    let m2 = core.fmc_check(&inv2).moves as i64;
    let p2 = core.submit_fmc(&inv2).unwrap();
    let scr3 = p2.scramble.text.clone();
    let inv3 = format!("{} R R' F F'", invert_scr(&scr3));
    let m3 = core.fmc_check(&inv3).moves as i64;
    let p3 = core.submit_fmc(&inv3).unwrap();
    let expected_mo3 = ((m1 + m2 + m3) * 1000 * 2 + 30) / 60 * 10;
    let want_mo3 = format!("{}.{:02}", expected_mo3 / 1000, (expected_mo3 % 1000) / 10);
    let mo3_row = p3.stats.iter().find(|s| s.kind == "mo3").unwrap();
    assert_eq!(mo3_row.current, want_mo3);

    // DNF conservando la bozza
    let p_dnf = core.submit_fmc_dnf("R U // bozza").unwrap();
    assert_eq!(p_dnf.rows[0].time, "DNF");
    assert_eq!(p_dnf.rows[0].recon, "R U // bozza");

    // Profilo e Record formattano in mosse e non sommano al tempo di cubo
    let rec = core.profile_records("333fm");
    assert_eq!(rec.cards[0].value, m1.min(m2).min(m3).to_string());
    assert_eq!(rec.cards[1].value, want_mo3);
    let page = core.profile_page().unwrap();
    assert_eq!(page.time, "0 s");
}

#[test]
fn primo_avvio_e_una_solve_con_la_barra() {
    let mut core = core();
    let boot = core.boot();
    assert_eq!((boot.name, boot.sessions.len(), boot.events.len()), ("LookAhead", 1, 21));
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

/// "+2 già compreso" (app per telefono): in un tempo scritto il +2 non cambia il tempo mostrato,
/// in uno cronometrato i 2 secondi si aggiungono sempre.
#[test]
fn piu2_compreso_nei_tempi_scritti() {
    let dir = std::env::temp_dir().join(format!("lookahead-core-{}", uuid::Uuid::now_v7()));
    let path = dir.join("dati").join("lookahead.db");
    let mut core = Core::open(&path, None).unwrap();
    core.set_setting("language", json!("it")).unwrap();
    core.manual_entry("1634").unwrap();
    let id = core.session_state().rows[0].id.clone();
    let p = core.set_penalty_with(&id, 2000, true).unwrap();
    assert_eq!((p.rows[0].time.as_str(), p.rows[0].raw.as_str()), ("16.34+", "14.34"));
    // DNF e ritorno: il numero scritto resta 16.34
    let p = core.set_penalty_with(&id, -1, true).unwrap();
    assert_eq!(p.rows[0].time, "DNF");
    let p = core.set_penalty_with(&id, 0, true).unwrap();
    assert_eq!(p.rows[0].time, "16.34");
    let p = core.set_penalty_with(&id, 2000, true).unwrap();
    let p2 = core.set_penalty_with(&id, 0, true).unwrap();
    assert_eq!((p.rows[0].time.as_str(), p2.rows[0].time.as_str()), ("16.34+", "16.34"));
    // senza l'impostazione il +2 si aggiunge anche ai tempi scritti
    let p = core.set_penalty_with(&id, 2000, false).unwrap();
    assert_eq!(p.rows[0].time, "18.34+");
    core.set_penalty(&id, 0).unwrap();
    // un tempo scritto sotto i 2 secondi non può comprendere il +2: si aggiunge
    core.manual_entry("150").unwrap();
    let corto = core.session_state().rows[1].id.clone();
    assert_eq!(core.set_penalty_with(&corto, 2000, true).unwrap().rows[0].time, "3.50+");
    // il tempo scritto con il "+" comprende già il +2: toglierlo lascia il numero scritto
    core.manual_entry("16.48+").unwrap();
    let piu = core.session_state().rows[2].id.clone();
    assert_eq!(core.set_penalty_with(&piu, 0, true).unwrap().rows[0].time, "16.48");
    // una solve cronometrata prende sempre i 2 secondi
    solve(&mut core, 100.0, 10.0);
    let tempo = core.session_state().rows[3].id.clone();
    assert_eq!(core.set_penalty_with(&tempo, 2000, true).unwrap().rows[0].time, "12.00+");
    // riaperto, il database ha i tempi cambiati
    core.shutdown();
    drop(core);
    let mut core = Core::open(&path, None).unwrap();
    let rows = core.session_state().rows;
    assert_eq!(rows.iter().map(|r| r.time.as_str()).collect::<Vec<_>>(), ["16.34", "3.50+", "16.48", "12.00+"]);
    drop(core);
    let _ = std::fs::remove_dir_all(dir);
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
fn scramble_scritto_a_mano() {
    let mut core = core();
    let shown = core.boot().session.scramble.text;
    assert!(core.set_custom_scramble("   \n ").is_err());
    let mine = core.set_custom_scramble(" R  U\nR' U' ").unwrap();
    assert_eq!((mine.text.as_str(), mine.has_previous), ("R U R' U'", true));
    // quello di prima resta tra i precedenti
    assert_eq!(core.previous_scramble().unwrap().text, shown);
    core.next_scramble().unwrap();
    let p = core.manual_entry("1000").unwrap();
    assert_eq!(p.rows[0].scramble, "R U R' U'");
    // nell'Algorithm trainer no: lo scramble viene dal caso
    core.open_training("pll").unwrap();
    assert!(core.set_custom_scramble("R U").is_err());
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

/// Un listener che manda i canali annunciati dalla scorta a chi fa la prova.
fn listener() -> (la_app::scrambles::Listener, std::sync::mpsc::Receiver<String>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    (std::sync::Arc::new(move |channel: &str| drop(tx.lock().unwrap().send(channel.to_owned()))), rx)
}

#[test]
fn lo_scramble_e_la_scorta_restano_dopo_la_chiusura() {
    let dir = std::env::temp_dir().join(format!("lookahead-scramble-{}", uuid::Uuid::now_v7()));
    let path = dir.join("lookahead.db");
    let (used, shown) = {
        let mut core = Core::open(&path, None).unwrap();
        let used = core.boot().session.scramble.text;
        core.manual_entry("1234").unwrap();
        let shown = core.session_state().scramble.text;
        core.shutdown();
        (used, shown)
    };
    // all'avvio dell'app torna lo scramble lasciato, con i precedenti, senza aspettare nulla
    let (listener, heard) = listener();
    let mut core = Core::open_with(&path, None, Some(listener)).unwrap();
    let boot = core.boot();
    assert_eq!(boot.session.scramble.text, shown);
    assert!(boot.session.scramble.has_previous);
    assert_eq!(core.previous_scramble().unwrap().text, used);
    assert_eq!(core.next_scramble().unwrap().text, shown);
    // il prossimo è nuovo: uno scramble preso dalla scorta non torna mai
    let fresh = core.next_scramble().unwrap().text;
    assert!(fresh != shown && fresh != used && fresh.split(' ').count() >= 15);
    assert!(heard.try_recv().is_err());
    core.startup_done();
    core.shutdown();
    drop(core);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn al_primo_avvio_lo_scramble_arriva_senza_far_aspettare() {
    let dir = std::env::temp_dir().join(format!("lookahead-primo-{}", uuid::Uuid::now_v7()));
    let path = dir.join("lookahead.db");
    let (listener, heard) = listener();
    let mut core = Core::open_with(&path, None, Some(listener)).unwrap();
    assert_eq!(core.boot().session.scramble.text, "");
    let channel = heard.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    assert_eq!(channel, "333");
    let info = core.scramble_ready(&channel).unwrap();
    assert!(info.text.split(' ').count() >= 15);
    // già mostrato: una seconda notizia non cambia nulla
    assert!(core.scramble_ready(&channel).is_none());
    let patch = core.manual_entry("1234").unwrap();
    assert_eq!(patch.rows[0].scramble, info.text);
    core.shutdown();
    drop(core);
    // riaprendo c'è lo scramble mostrato dopo la solve
    let mut core = Core::open(&path, None).unwrap();
    assert_eq!(core.boot().session.scramble.text, patch.scramble.text);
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
    // solo il record, senza "New" davanti
    assert!(records[3].iter().any(|line| line == "Single PB!"), "{records:?}");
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
fn record_di_sempre_e_record_della_sessione() {
    let mut core = core();
    for text in ["1000", "1100", "1200", "1300", "1400"] {
        core.manual_entry(text).unwrap();
    }
    // classifica di tutto l'evento: il primo posto è il record di sempre
    let state = core.session_state();
    assert!(!state.ranks.session_only);
    assert_eq!(state.ranks.ever, [Some(0), Some(4), None]);
    assert_eq!(state.ranks.global_single, state.ranks.single);
    assert_eq!(state.ranks.global_ao5, state.ranks.ao5);

    // in una sessione nuova dello stesso evento i record della sessione non sono di sempre
    core.new_session(None, Some("seconda")).unwrap();
    for text in ["1150", "1050", "1500", "1600", "1700"] {
        core.manual_entry(text).unwrap();
    }
    let state = core.session_state();
    assert_eq!(state.ranks.single.iter().find(|r| r.1 == 1), None, "il 10.50 è secondo dopo il 10.00 dell'altra sessione");
    assert_eq!(state.ranks.global_single, state.ranks.single);
    assert_eq!(state.ranks.ever, [None, None, None]);

    let (_, state) = core.set_setting("notify_session_only", json!(true)).unwrap();
    let state = state.unwrap_or_else(|| core.session_state());
    assert!(state.ranks.session_only);
    assert_eq!(state.ranks.single.iter().find(|r| r.1 == 1), Some(&(1, 1)));
    assert_eq!(state.ranks.global_single.iter().find(|r| r.1 == 2), Some(&(1, 2)));
    assert_eq!(state.ranks.ever, [None, None, None]);

    // un 9.00 è record della sessione e di sempre
    let patch = core.manual_entry("900").unwrap();
    assert_eq!(patch.ranks.single.iter().find(|r| r.1 == 1), Some(&(5, 1)));
    assert_eq!(patch.ranks.global_single.iter().find(|r| r.1 == 1), Some(&(5, 1)));
    assert_eq!(patch.ranks.ever[0], Some(5));

    // nell'allenamento niente classifica e niente record di sempre
    core.open_training("pll").unwrap();
    core.manual_entry("300").unwrap();
    assert_eq!(core.session_state().ranks, la_app::core::Ranks::default());
}

#[test]
fn notifiche_pb_sessione_e_generale() {
    let mut core = core();
    core.set_setting("notify_session_only", json!(true)).unwrap();
    core.set_setting("pb_rank_max", json!(5)).unwrap();
    core.set_setting("notify_rank_kinds", json!(["single"])).unwrap();
    core.set_setting("notify_kinds", json!(["single"])).unwrap();

    // prima sessione: 10.00 + 11 solve lente (12 solve totali, abbastanza storico per PB3 globale)
    core.manual_entry("1000").unwrap();
    for i in 0..11 {
        core.manual_entry(&(1500 + i * 10).to_string()).unwrap();
    }

    // seconda sessione: 8.00 è PB1 sia nella sessione che in generale -> mai "of the session"
    core.new_session(None, Some("seconda")).unwrap();
    let p_pb = core.manual_entry("800").unwrap();
    assert_eq!(p_pb.records, vec!["Single PB!".to_owned()]);
    assert!(!p_pb.records.iter().any(|l| l.contains("session")));

    // 8 solve lente nella seconda sessione così ha >= 8 valori precedenti per PB2 di sessione
    for i in 0..8 {
        core.manual_entry(&(1600 + i * 10).to_string()).unwrap();
    }

    // 9.50 è PB2 sia nella sessione (dopo 8.00) sia in generale (dopo 8.00, prima di 10.00):
    // parità PB2 -> mostra solo il generale
    let p_pari = core.manual_entry("950").unwrap();
    assert_eq!(p_pari.ranks.single.iter().find(|r| r.0 == 9), Some(&(9, 2)));
    assert_eq!(p_pari.ranks.global_single.iter().find(|r| r.0 == 9), Some(&(9, 2)));
    assert_eq!(p_pari.records, vec!["PB2 single!".to_owned()]);

    // terza sessione: 8 solve lente, poi 9.80 -> PB nella sessione (1°) e PB3 generale (dopo 8.00 e 9.50)
    core.new_session(None, Some("terza")).unwrap();
    for i in 0..8 {
        core.manual_entry(&(1700 + i * 10).to_string()).unwrap();
    }
    let p_entrambi = core.manual_entry("980").unwrap();
    assert_eq!(p_entrambi.ranks.single.iter().find(|r| r.0 == 8), Some(&(8, 1)));
    assert_eq!(p_entrambi.ranks.global_single.iter().find(|r| r.0 == 8), Some(&(8, 3)));
    assert_eq!(p_entrambi.records, vec!["Single PB of the session!".to_owned(), "PB3 single!".to_owned()]);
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

/// I set di ogni evento: sessione dell'evento giusto, scramble del caso, statistiche per caso,
/// obiettivi e algoritmi conosciuti nel Profilo.
#[test]
fn set_degli_altri_eventi() {
    let mut core = core();
    let sets = [
        ("wv", "WV", "333", "slot", 27),
        ("tcll", "TCLL", "222", "top", 86),
        ("ls", "LS", "222", "top", 486),
        ("l4e", "L4E", "pyram", "pyraminx", 35),
        ("minx_oll", "Mega OLL", "minx", "megaminx", 259),
        ("minx_pll", "Mega PLL", "minx", "megaminx", 151),
        ("ns", "NS", "skewb", "skewb", 134),
    ];
    for (set, name, event, view, total) in sets {
        let info = core.select_event(event).unwrap().info;
        assert_eq!(info.kind, "normal");
        assert!(la_core::events::find_event(event).unwrap().training.contains(&set), "{set} nel menu di {event}");
        let state = core.open_training(set).unwrap();
        assert_eq!((state.info.kind, state.info.event.as_str()), ("training", event), "{set}");
        assert!(state.info.name.starts_with(&format!("Algorithm trainer {name} (")), "{}", state.info.name);
        assert_eq!(state.scramble.case_view, view);
        assert!(!state.scramble.text.is_empty() && !state.scramble.case_name.is_empty() && !state.scramble.case_cells.is_empty(), "{set}");
        let info = core.training_info().unwrap();
        assert_eq!((info.set_name, info.total, info.selected, info.view), (name, total, total, view));
        assert_eq!(info.colors, ["333", "222"].contains(&event), "{set}");

        // un caso solo: due solve, la media e il nome del caso nella lista
        let case = state.scramble.case.clone();
        let state = core.set_training_cases(std::slice::from_ref(&case)).unwrap();
        assert_eq!(state.scramble.case, case);
        core.manual_entry("200").unwrap();
        core.manual_entry("400").unwrap();
        let info = core.training_info().unwrap();
        let item = info.groups.iter().flat_map(|g| &g.subs).flat_map(|s| &s.cases).find(|c| c.id == case).unwrap();
        assert_eq!((item.count, item.mean.as_str(), info.selected, info.measured), (2, "3.00", 1, 1), "{set}");
        assert!(core.session_state().rows.iter().all(|r| r.case_label == item.label), "{set}");

        // un obiettivo su quel caso, e il set nel Profilo
        let form = la_app::core::GoalForm { event: event.to_owned(), set: set.to_owned(), case: case.clone(), target: "1.00".to_owned(), ..goal_form("under") };
        assert!(core.add_goal(&form).unwrap().iter().any(|g| g.scope.contains(name)), "{set}");
        core.set_profile_algs(vec![AlgItem { set: set.to_owned(), known: 9999 }]).unwrap();
        let page = core.profile_page().unwrap();
        assert_eq!((page.algs[0].name, page.algs[0].known, page.algs[0].total, page.algs[0].trained), (name, total, total, 1));
    }
    // il 3x3 a una mano tiene il suo evento
    core.select_event("333oh").unwrap();
    assert_eq!(core.open_training("wv").unwrap().info.event, "333oh");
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

fn setup(event: &str, cutoff: &str, limit: &str) -> la_app::core::RoundSetup {
    la_app::core::RoundSetup {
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

fn goal_form(aim: &str) -> la_app::core::GoalForm {
    la_app::core::GoalForm {
        aim: aim.to_owned(),
        target: String::new(),
        stat: "single".to_owned(),
        count: 1,
        in_a_row: false,
        event: "333".to_owned(),
        set: String::new(),
        case: String::new(),
        when: "within".to_owned(),
        unit: "week".to_owned(),
        span: 1,
    }
}

#[test]
fn obiettivi() {
    use la_app::core::GoalForm;
    let dir = std::env::temp_dir().join(format!("lookahead-obiettivi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("lookahead.db");
    {
        let mut core = Core::open(&path, None).unwrap();
        assert!(core.goals().is_empty());
        // frasi che non hanno senso: l'errore è un testo da mostrare
        assert!(core.add_goal(&goal_form("")).is_err(), "senza che cosa");
        assert!(core.add_goal(&GoalForm { event: String::new(), target: "12".to_owned(), ..goal_form("under") }).is_err(), "un tempo per tutti gli eventi");
        assert!(core.add_goal(&GoalForm { target: "boh".to_owned(), ..goal_form("under") }).is_err());
        assert!(core.add_goal(&goal_form("pb")).is_err(), "senza un PB da battere");
        assert!(core.add_goal(&GoalForm { when: String::new(), ..goal_form("solves") }).is_err(), "senza il tempo");
        assert!(core.add_goal(&GoalForm { span: 0, ..goal_form("solves") }).is_err());
        assert!(core.add_goal(&GoalForm { count: 3, in_a_row: true, ..goal_form("solves") }).is_err(), "di fila anche i DNF");
        let two = GoalForm { target: "13".to_owned(), count: 2, ..goal_form("under") };
        assert_eq!(core.goal_preview(&two).unwrap(), "2 singles under 13.00  ·  3x3  ·  within 1 week");
        assert!(core.goals().is_empty(), "l'anteprima non crea niente");

        let goals = core.add_goal(&GoalForm { event: String::new(), count: 3, when: "ever".to_owned(), ..goal_form("solves") }).unwrap();
        let g = &goals[0];
        assert_eq!((g.title.as_str(), g.scope.as_str(), g.when.as_str(), g.place, g.countdown.as_str()), ("3 solves", "All events", "no deadline", "active", ""));
        // due singoli sotto 13 secondi (1 ms dopo, così l'ordine per `created` è deterministico)
        std::thread::sleep(std::time::Duration::from_millis(2));
        let goals = core.add_goal(&two).unwrap();
        let count = &goals[1];
        assert_eq!((count.title.as_str(), count.scope.as_str(), count.best, count.progress.as_str()), ("2 singles under 13.00", "3x3", 0.0, "0 / 2"));
        assert!(!count.countdown.is_empty());

        assert!(core.manual_entry("1200").unwrap().records.iter().all(|r| !r.contains("Goal")));
        assert_eq!(core.goals()[1].best, 0.5);
        core.manual_entry("1500").unwrap();
        let patch = core.manual_entry("1250").unwrap();
        assert_eq!(patch.records.iter().filter(|r| r.starts_with("Goal reached!")).count(), 2, "{:?}", patch.records);
        // raggiunto: resta al suo posto, pieno, finché non si archivia
        let done = &core.goals()[1];
        assert_eq!((done.place, done.reached, done.best, done.countdown.as_str()), ("done", true, 1.0, ""));
        assert!(done.archive.starts_with("Reached on "), "{}", done.archive);
        assert_eq!(core.space_goals().len(), 2);
        // un obiettivo raggiunto non si annuncia due volte
        assert!(core.manual_entry("1100").unwrap().records.iter().all(|r| !r.contains("Goal")));

        // battere il PB: quello di adesso è 11.00 (un istante dopo, così la solve resta prima della partenza)
        std::thread::sleep(std::time::Duration::from_millis(2));
        let goals = core.add_goal(&goal_form("pb")).unwrap();
        assert_eq!(goals[2].title, "New single PB");
        assert!(goals[2].progress.starts_with("none yet → 11.00"), "{}", goals[2].progress);
        // uno in corso non si archivia, uno raggiunto sì
        let pb = goals[2].id.clone();
        assert_eq!(core.archive_goal(&pb).unwrap()[2].place, "active");
        let id = goals[1].id.clone();
        assert_eq!(core.archive_goal(&id).unwrap()[1].place, "archive");
        assert_eq!(core.space_goals().len(), 2);
        // "Riprova" lo riporta in corso, da adesso (le solve dello stesso millisecondo contano)
        std::thread::sleep(std::time::Duration::from_millis(5));
        let again = core.restart_goal(&id).unwrap();
        let goal = again.iter().find(|g| g.id == id).unwrap();
        assert_eq!((goal.place, goal.reached, goal.best), ("active", false, 0.0));
        assert!(core.archive_goal("boh").is_err());
        // togliere una penalità può far raggiungere un obiettivo
        // "14.90+" sono 12.90 con 2 secondi di penalità
        core.manual_entry("1490+").unwrap();
        core.manual_entry("1480+").unwrap();
        assert!(!core.goals().iter().find(|g| g.id == id).unwrap().reached);
        let rows = core.session_state().rows;
        let n = rows.len();
        core.set_penalty(&rows[n - 2].id, 0).unwrap();
        assert!(!core.goals().iter().find(|g| g.id == id).unwrap().reached);
        core.set_penalty(&rows[n - 1].id, 0).unwrap();
        assert!(core.goals().iter().find(|g| g.id == id).unwrap().reached);
    }
    // gli obiettivi restano dopo la chiusura
    let mut core = Core::open(&path, None).unwrap();
    let goals = core.goals();
    assert_eq!(goals.len(), 3);
    assert_eq!(goals.iter().filter(|g| g.reached).count(), 2);
    let left = core.delete_goal(&goals[0].id).unwrap();
    assert_eq!(left.len(), 2);
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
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
    assert_eq!(frames.last(), Some(&la_app::preview::preview(la_puzzles::Puzzle::Cube3, "")));
    assert_ne!(frames[0], frames[1]);
    // un giro per mossa, per animarla (i giri sono provati in tests/giri.rs)
    let turns = core.recon_turns(&id).unwrap();
    assert_eq!(turns.len(), moves.len());
    assert!(turns.iter().all(|t| matches!(t, Some(la_app::preview::Turn::Layer { .. }))));

    // mosse che non risolvono, e testo che non è una mossa
    let (_, info) = core.set_recon(&id, "R U R' U'").unwrap();
    assert_eq!((info.stm, info.solved, info.error.as_str()), (4, false, ""));
    let (_, info) = core.set_recon(&id, "R boh U").unwrap();
    assert!(!info.error.is_empty() && !info.solved);
    assert!(core.recon_frames(&id).is_err());
    assert!(core.recon_turns(&id).is_err());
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
    core.add_goal(&la_app::core::GoalForm { count: 100, ..goal_form("solves") }).unwrap();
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

// -- profilo, immagini, grafico grande ---------------------------------------------------------

const MB: usize = 1024 * 1024;

fn temp_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("lookahead-{name}-{}", uuid::Uuid::now_v7()))
}

fn base64_of(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn bytes_of(base64: &str) -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(base64).unwrap()
}

/// Un file che comincia come un PNG, lungo `len` byte: il tipo si riconosce dai primi byte.
fn png(len: usize, fill: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len.max(8), fill);
    bytes
}

fn data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64_of(bytes))
}

/// `personal.json`, un backup e le immagini come li scrive l'app Python
/// (`tools/dati_oro/personale.py`).
fn golden_personal() -> serde_json::Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/personal.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

/// Quanti obiettivi dell'app Python ci sono ancora (record, PB, più volte e di fila): gli
/// altri tipi non si portano.
fn golden_kept(golden: &serde_json::Value) -> usize {
    golden["goals"].as_array().unwrap().iter().filter(|g| matches!(g["kind"].as_str(), Some("record" | "pb" | "count" | "streak"))).count()
}

#[test]
fn nome_bio_e_immagine_del_profilo() {
    let dir = temp_dir("profilo");
    let path = dir.join("lookahead.db");
    let mut core = Core::open(&path, None).unwrap();
    let empty = core.profile_card().unwrap();
    assert_eq!((empty.name.as_str(), empty.bio.as_str(), empty.image.as_str()), ("", "", ""));
    assert_eq!(core.round_defaults("333").unwrap().competitor, "");

    // una riga ciascuno, senza spazi attorno, lunghi al massimo come nei campi dell'app Python
    let card = core.set_profile_card("  Ada Rossi\n", " CFOP,\tsub-12 entro l'anno ").unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str()), ("Ada Rossi", "CFOP, sub-12 entro l'anno"));
    let long = core.set_profile_card(&"n".repeat(200), &"è".repeat(500)).unwrap();
    assert_eq!((long.name.chars().count(), long.bio.chars().count()), (80, 180));
    core.set_profile_card("Ada Rossi", "CFOP").unwrap();
    // il nome del profilo è il concorrente proposto nella preparazione della gara
    let defaults = core.round_defaults("222").unwrap();
    assert_eq!((defaults.competitor.as_str(), defaults.event.as_str(), defaults.format), ("Ada Rossi", "222", "ao5"));

    let image = png(40_000, 7);
    let card = core.set_profile_image(&data_url(&image)).unwrap();
    assert_eq!((card.name.as_str(), card.image == data_url(&image)), ("Ada Rossi", true));
    assert_eq!(std::fs::read(dir.join("profilo.png")).unwrap(), image);

    // oltre 2 MB, o non un'immagine: un errore chiaro, e resta l'immagine di prima
    let error = core.set_profile_image(&data_url(&png(2 * MB + 1, 1))).err().expect("deve essere rifiutata");
    assert!(error.contains("too large") && error.contains("the limit is 2.0 MB"), "{error}");
    core.set_setting("language", json!("it")).unwrap();
    let error = core.set_profile_image(&data_url(&png(3 * MB, 1))).err().expect("deve essere rifiutata");
    assert_eq!(error, "L'immagine è troppo grande: 3,0 MB, il massimo è 2,0 MB.");
    for bad in ["ciao", "data:image/png;base64,Y2lhbw==", "data:text/plain;base64,Y2lhbw==", "data:image/png;base64,???"] {
        assert_eq!(core.set_profile_image(bad).err().expect("deve essere rifiutata"), "Il file non è un'immagine (PNG, JPEG, WebP, GIF o BMP).", "{bad}");
    }
    assert!(core.profile_card().unwrap().image == data_url(&image));
    // 2 MB esatti vanno bene
    assert!(core.set_profile_image(&data_url(&png(2 * MB, 2))).is_ok());
    core.set_profile_image(&data_url(&image)).unwrap();

    // tutto resta dopo la chiusura
    core.shutdown();
    drop(core);
    let mut core = Core::open(&path, None).unwrap();
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str(), card.image == data_url(&image)), ("Ada Rossi", "CFOP", true));
    // stringa vuota: l'immagine si toglie, nome e bio restano
    assert_eq!(core.set_profile_image("").unwrap().image, "");
    assert!(!dir.join("profilo.png").exists());
    assert_eq!(core.profile_card().unwrap().name, "Ada Rossi");
    core.shutdown();
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);

    // con il database in memoria anche l'immagine resta in memoria
    let mut memory = self::core();
    assert!(memory.set_profile_image(&data_url(&image)).unwrap().image == data_url(&image));
    assert!(memory.profile_card().unwrap().image == data_url(&image));
}

#[test]
fn immagine_di_sfondo() {
    let dir = temp_dir("sfondo");
    let path = dir.join("lookahead.db");
    let mut core = Core::open(&path, None).unwrap();
    assert_eq!((core.background_image(), core.boot().settings["bg_image"].clone()), (String::new(), json!("")));

    // lo sfondo può superare il limite dell'immagine del profilo; `bg_image` dice il nome del file
    let image = png(3 * MB, 9);
    assert!(core.set_background_image(&data_url(&image)).unwrap() == data_url(&image));
    assert_eq!(core.boot().settings["bg_image"], json!("sfondo.png"));
    assert_eq!(std::fs::metadata(dir.join("sfondo.png")).unwrap().len(), (3 * MB) as u64);
    // oltre 25 MB (come nell'app Python) si rifiuta, e resta lo sfondo di prima
    let error = core.set_background_image(&data_url(&png(25 * MB + 1, 1))).err().expect("deve essere rifiutata");
    assert!(error.contains("too large") && error.contains("the limit is 25.0 MB"), "{error}");
    assert!(core.set_background_image("data:image/png;base64,Y2lhbw==").is_err());
    assert!(core.background_image() == data_url(&image));
    assert_eq!(core.boot().settings["bg_image"], json!("sfondo.png"));

    // l'impostazione non si cambia a mano: resta il nome del file che c'è
    let (settings, _) = core.set_setting("bg_image", json!("C:\\altrove\\foto.png")).unwrap();
    assert_eq!(settings["bg_image"], json!("sfondo.png"));
    assert!(dir.join("sfondo.png").is_file());
    // resta dopo la chiusura
    core.shutdown();
    drop(core);
    let mut core = Core::open(&path, None).unwrap();
    assert!(core.background_image() == data_url(&image));
    assert_eq!(core.boot().settings["bg_image"], json!("sfondo.png"));

    // vuota toglie lo sfondo: dal comando, dall'impostazione, da "Ripristina tutto"
    assert_eq!(core.set_background_image("").unwrap(), "");
    assert_eq!(core.boot().settings["bg_image"], json!(""));
    assert!(!dir.join("sfondo.png").exists());
    let small = png(500, 3);
    core.set_background_image(&data_url(&small)).unwrap();
    let (settings, _) = core.set_setting("bg_image", json!("")).unwrap();
    assert_eq!((settings["bg_image"].clone(), core.background_image()), (json!(""), String::new()));
    assert!(!dir.join("sfondo.png").exists());
    core.set_background_image(&data_url(&small)).unwrap();
    core.set_setting("bg_image_opacity", json!(80)).unwrap();
    let (settings, _) = core.reset_settings().unwrap();
    assert_eq!((settings["bg_image"].clone(), settings["bg_image_opacity"].clone(), core.background_image()), (json!(""), json!(35), String::new()));
    assert!(!dir.join("sfondo.png").exists());
    core.shutdown();
    drop(core);

    // un percorso lasciato in `bg_image` da un import fatto prima che lo sfondo si copiasse:
    // all'apertura l'immagine si copia tra i dati, se il file c'è
    let outside = dir.join("foto delle vacanze.png");
    std::fs::write(&outside, &small).unwrap();
    Db::open(&path).unwrap().set_setting("bg_image", &json!(outside.to_string_lossy()), 0).unwrap();
    let mut core = Core::open(&path, None).unwrap();
    assert_eq!(core.boot().settings["bg_image"], json!("sfondo.png"));
    assert!(core.background_image() == data_url(&small));
    core.shutdown();
    drop(core);
    // ...e se il file non c'è l'impostazione torna vuota
    std::fs::remove_file(dir.join("sfondo.png")).unwrap();
    Db::open(&path).unwrap().set_setting("bg_image", &json!("C:\\non\\esiste.png"), 0).unwrap();
    let mut core = Core::open(&path, None).unwrap();
    assert_eq!((core.boot().settings["bg_image"].clone(), core.background_image()), (json!(""), String::new()));
    core.shutdown();
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn profilo_della_persona() {
    let mut core = core();
    let page = core.profile_page().unwrap();
    assert!(page.records.is_empty() && page.records_auto && page.since.is_empty() && page.main_event.is_empty());
    assert_eq!(page.activity.len(), 7 * PROFILE_WEEKS);
    assert_eq!(page.goals_total, 0);

    // tre solve di 2x2, due di 3x3, poi due di PLL nell'Algorithm trainer
    core.select_event("222").unwrap();
    for text in ["300", "250", "dnf"] {
        core.manual_entry(text).unwrap();
    }
    core.select_event("333").unwrap();
    for text in ["1200", "1100"] {
        core.manual_entry(text).unwrap();
    }
    core.open_training("pll").unwrap();
    core.set_training_cases(&["pll_H".to_owned()]).unwrap();
    for text in ["200", "300"] {
        core.manual_entry(text).unwrap();
    }
    let page = core.profile_page().unwrap();
    // le solve sono quelle delle sessioni normali; il tempo di cubo anche l'allenamento
    assert_eq!(page.solves, "5");
    assert!(!page.since.is_empty());
    assert_eq!((page.main_event.as_str(), page.main_auto), ("222", true));
    // senza scelte: il singolo degli eventi con più solve
    assert!(page.records_auto);
    let records: Vec<_> = page.records.iter().map(|r| (r.event.as_str(), r.stat.as_str(), r.value.as_str(), r.puzzle)).collect();
    assert_eq!(records, [("222", "single", "2.50", "cube2"), ("333", "single", "11.00", "cube3")]);
    let today = page.activity.iter().rev().find(|d| !d.future).unwrap();
    assert_eq!(today.count, 7);
    assert!(today.events.starts_with("2x2 3"), "{}", today.events);
    assert!(today.events.contains("PLL 2"), "{}", today.events);
    assert_eq!((page.streak.length, page.streak.longest, page.streak.active), (1, 1, true));
    let pll = page.sets.iter().find(|s| s.set == "pll").unwrap();
    assert_eq!((pll.trained, pll.total, pll.known), (1, 21, 0));
    assert!(page.algs.is_empty());

    // scelti a mano: restano quelli, anche senza un record
    core.set_profile_showcase(Some(vec![ShowcaseItem { event: "333".into(), stat: "mo3".into(), cube: "RS3M".into() }])).unwrap();
    core.set_profile_main_event("333").unwrap();
    core.set_profile_algs(vec![AlgItem { set: "pll".into(), known: 30 }]).unwrap();
    core.set_profile_wca("https://www.worldcubeassociation.org/persons/2019ROSS01").unwrap();
    let page = core.profile_page().unwrap();
    assert!(!page.records_auto && !page.main_auto);
    assert_eq!((page.records.len(), page.records[0].value.as_str(), page.records[0].cube.as_str()), (1, "-", "RS3M"));
    assert_eq!((page.algs.len(), page.algs[0].known, page.algs[0].total), (1, 21, 21));
    assert_eq!((page.wca.as_str(), page.wca_url.as_str()), ("2019ROSS01", "https://www.worldcubeassociation.org/persons/2019ROSS01"));
    assert!(core.set_profile_wca("2019ROS01").is_err());
    assert_eq!(core.profile_page().unwrap().wca, "2019ROSS01", "un ID sbagliato non tocca quello di prima");
    // tutti tolti: la vetrina resta vuota, non torna quella dell'app
    core.set_profile_showcase(Some(Vec::new())).unwrap();
    let page = core.profile_page().unwrap();
    assert!(page.records.is_empty() && !page.records_auto);
}

#[test]
fn backup_con_e_senza_profilo() {
    let dir = temp_dir("backup-profilo");
    let mut core = Core::open(&dir.join("lookahead.db"), None).unwrap();
    core.manual_entry("1234").unwrap();
    let (avatar, background) = (png(2000, 5), png(9000, 6));
    core.set_profile_card("Ada Rossi", "CFOP").unwrap();
    core.set_profile_wca("2019ross01").unwrap();
    core.set_profile_main_event("333oh").unwrap();
    core.set_profile_main_cube("YJ MGC").unwrap();
    core.set_profile_showcase(Some(vec![ShowcaseItem { event: "333".into(), stat: "ao5".into(), cube: "GAN 14".into() }])).unwrap();
    core.set_profile_algs(vec![AlgItem { set: "pll".into(), known: 21 }]).unwrap();
    core.set_profile_showcase_icons(true).unwrap();
    core.set_profile_image(&data_url(&avatar)).unwrap();
    core.set_background_image(&data_url(&background)).unwrap();
    assert!(core.backup_left_out().is_empty());
    let backup = core.export_backup().unwrap();
    let document: serde_json::Value = serde_json::from_str(&backup).unwrap();
    assert_eq!(
        document["profile"],
        json!({
            "name": "Ada Rossi", "bio": "CFOP", "wca": "2019ROSS01", "main_event": "333oh", "main_cube": "YJ MGC",
            "showcase": [{"event": "333", "stat": "ao5", "cube": "GAN 14"}], "showcase_icons": true,
            "algs": [{"set": "pll", "known": 21}],
        })
    );
    let before = core.profile_doc().unwrap();
    assert_eq!(document["files"]["avatar"], json!({"name": "profilo.png", "data": base64_of(&avatar)}));
    assert_eq!(document["files"]["background"], json!({"name": "sfondo.png", "data": base64_of(&background)}));
    // `bg_image` è del dispositivo: non viaggia con le impostazioni
    assert!(document["settings"].get("bg_image").is_none() && document["settings"].get("bg_image_opacity").is_some());

    // dopo il backup si cambia tutto, e il ripristino rimette com'era
    core.set_profile_card("Un altro", "").unwrap();
    core.set_profile_wca("").unwrap();
    core.set_profile_showcase(None).unwrap();
    core.set_profile_image("").unwrap();
    core.set_background_image(&data_url(&png(300, 1))).unwrap();
    let restored = core.restore_backup(&backup).unwrap();
    assert_eq!((restored.profile, restored.background, restored.left_out.len()), (true, true, 0));
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str(), card.image == data_url(&avatar)), ("Ada Rossi", "CFOP", true));
    assert_eq!(core.profile_doc().unwrap(), before);
    assert!(core.background_image() == data_url(&background));
    assert_eq!(restored.boot.settings["bg_image"], json!("sfondo.png"));
    // la copia di sicurezza ha il profilo di prima del ripristino
    let copy: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&restored.safety_copy).unwrap()).unwrap();
    assert_eq!((copy["profile"]["name"].clone(), copy["files"].get("avatar").is_none()), (json!("Un altro"), true));

    // un backup senza quella parte (quelli di prima) lascia profilo e immagini come sono
    let mut plain = document.clone();
    for key in ["profile", "files"] {
        plain.as_object_mut().unwrap().remove(key);
    }
    core.set_profile_card("Rimasto", "com'era").unwrap();
    let restored = core.restore_backup(&plain.to_string()).unwrap();
    assert_eq!((restored.profile, restored.background, restored.sessions), (false, false, 1));
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str(), card.image == data_url(&avatar)), ("Rimasto", "com'era", true));
    assert!(core.background_image() == data_url(&background));

    // con il profilo ma senza immagini: l'immagine del profilo si toglie (come nell'app Python),
    // lo sfondo resta
    let mut bare = document.clone();
    bare["files"] = json!({});
    let restored = core.restore_backup(&bare.to_string()).unwrap();
    assert_eq!((restored.profile, restored.background), (true, false));
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.image.as_str()), ("Ada Rossi", ""));
    assert!(core.background_image() == data_url(&background));

    // immagini del backup che non si possono usare: restano quelle di adesso, e il ripristino lo dice
    core.set_profile_image(&data_url(&avatar)).unwrap();
    core.set_setting("language", json!("it")).unwrap();
    let mut broken = document.clone();
    broken["files"]["avatar"]["data"] = json!(base64_of(&png(2 * MB + 5, 1)));
    broken["files"]["background"]["data"] = json!(base64_of(b"non sono un'immagine"));
    broken["settings"]["language"] = json!("it");
    let restored = core.restore_backup(&broken.to_string()).unwrap();
    assert_eq!((restored.profile, restored.background), (true, false));
    assert_eq!(
        restored.left_out,
        [
            "immagine del profilo: L'immagine è troppo grande: 2,0 MB, il massimo è 2,0 MB.",
            "immagine di sfondo: Il file non è un'immagine (PNG, JPEG, WebP, GIF o BMP).",
        ]
    );
    assert!(core.profile_card().unwrap().image == data_url(&avatar));
    assert!(core.background_image() == data_url(&background));

    // un file con il solo profilo è un backup valido; senza niente no
    let only = json!({"format": "lookahead", "version": 1, "profile": {"name": "Solo il nome", "bio": ""}});
    let restored = core.restore_backup(&only.to_string()).unwrap();
    assert_eq!((restored.profile, restored.sessions, core.profile_card().unwrap().name.as_str()), (true, 0, "Solo il nome"));
    assert!(core.restore_backup(&json!({"format": "lookahead", "version": 1}).to_string()).is_err());

    // un'immagine oltre 25 MB (messa a mano nella cartella) resta fuori dal backup, e si sa
    core.set_profile_image(&data_url(&avatar)).unwrap();
    std::fs::write(dir.join("sfondo.png"), png(25 * MB + 1, 4)).unwrap();
    assert_eq!(core.backup_left_out(), ["immagine di sfondo (26 MB)"]);
    let document: serde_json::Value = serde_json::from_str(&core.export_backup().unwrap()).unwrap();
    assert!(document["files"].get("background").is_none() && document["files"].get("avatar").is_some());
    core.shutdown();
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backup_dell_app_python_con_profilo_e_obiettivi() {
    let golden = golden_personal();
    let dir = temp_dir("backup-python");
    let mut core = Core::open(&dir.join("lookahead.db"), None).unwrap();
    core.manual_entry("900").unwrap();
    core.add_goal(&goal_form("solves")).unwrap();
    core.set_profile_card("Di prima", "").unwrap();

    let kept = golden_kept(&golden);
    assert_eq!(kept, 8);
    let restored = core.restore_backup(&golden["backup"].to_string()).unwrap();
    assert_eq!((restored.sessions, restored.solves, restored.goals, restored.settings), (2, 5, kept, true));
    assert_eq!((restored.profile, restored.background, restored.left_out.len()), (true, true, 0));
    // nome, bio e immagine (in base64 nel backup) del profilo
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str()), ("Ada Rossi", "CFOP, 3x3 e blind · sub-12 entro l'anno"));
    assert_eq!(card.image, format!("data:image/png;base64,{}", golden["avatar"].as_str().unwrap()));
    assert_eq!(std::fs::read(dir.join("profilo.png")).unwrap(), bytes_of(golden["avatar"].as_str().unwrap()));
    // lo sfondo: il file arriva dal backup, `bg_image` non resta il percorso del PC di prima
    assert_eq!(core.background_image(), format!("data:image/png;base64,{}", golden["background"].as_str().unwrap()));
    assert_eq!((restored.boot.settings["bg_image"].clone(), restored.boot.settings["bg_image_opacity"].clone()), (json!("sfondo.png"), json!(40)));

    // gli obiettivi del backup prendono il posto di quelli di prima
    let goals = core.goals();
    assert_eq!(goals.len(), kept);
    let goal = |part: &str| goals.iter().find(|g| g.title.contains(part)).unwrap_or_else(|| panic!("{part}"));
    // scaduto ancora al suo posto, scaduto e chiuso (la versione 2 non sposta niente)
    assert_eq!(goal("8.00").place, "missed");
    assert_eq!(goal("4.00").place, "archive");
    // la sessione di un obiettivo diventa il suo evento; "fare solve" vale per tutti gli eventi
    assert_eq!(goal("12.00").scope, "3x3");
    assert!(goals.iter().any(|g| g.scope == "Tutti gli eventi" || g.scope == "All events"));

    // ripristinato una seconda volta non raddoppia niente
    let again = core.restore_backup(&golden["backup"].to_string()).unwrap();
    assert_eq!((again.goals, core.goals().len(), core.session_list().len()), (kept, kept, 2));

    // lo stesso backup senza `goals_version` (file più vecchi): gli scaduti restano in archivio
    let mut old = golden["backup"].clone();
    old["personal"].as_object_mut().unwrap().remove("goals_version");
    core.restore_backup(&old.to_string()).unwrap();
    assert!(core.goals().iter().all(|g| g.place != "missed"));
    assert_eq!(core.goals().len(), kept);

    // un backup di prima del profilo (solo le sessioni) lascia profilo, obiettivi e immagini
    core.set_profile_card("Cambiato dopo", "").unwrap();
    let restored = core.restore_backup(&golden["backup_plain"].to_string()).unwrap();
    assert_eq!((restored.sessions, restored.goals, restored.profile, restored.background), (2, 0, false, false));
    assert_eq!((core.profile_card().unwrap().name.as_str(), core.goals().len()), ("Cambiato dopo", kept));
    assert!(!core.profile_card().unwrap().image.is_empty() && !core.background_image().is_empty());

    // con il profilo ma senza l'immagine (non c'era, o era troppo grande): l'immagine si toglie
    let mut bare = golden["backup"].clone();
    bare["files"] = json!({});
    let restored = core.restore_backup(&bare.to_string()).unwrap();
    assert_eq!((restored.profile, restored.background), (true, false));
    assert_eq!(core.profile_card().unwrap().image, "");
    assert!(!core.background_image().is_empty(), "lo sfondo che c'era resta");
    core.shutdown();
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_di_profilo_e_obiettivi_dell_app_python() {
    let golden = golden_personal();
    let dir = temp_dir("import-personale");
    let legacy = dir.join("LookAhead");
    std::fs::create_dir_all(&legacy).unwrap();
    // la cartella come la lascia l'app Python; l'immagine del profilo è indicata con il
    // percorso che aveva su quel PC (qui non esiste: si trova accanto, con lo stesso nome)
    let (avatar, background) = (bytes_of(golden["avatar"].as_str().unwrap()), bytes_of(golden["background"].as_str().unwrap()));
    let mut settings = golden["settings"].clone();
    settings["bg_image"] = json!(legacy.join("la mia foto.png").to_string_lossy());
    std::fs::write(legacy.join("sessions.json"), golden["sessions"].to_string()).unwrap();
    std::fs::write(legacy.join("settings.json"), settings.to_string()).unwrap();
    std::fs::write(legacy.join("personal.json"), golden["personal"].to_string()).unwrap();
    std::fs::write(legacy.join("avatar.png"), &avatar).unwrap();
    std::fs::write(legacy.join("la mia foto.png"), &background).unwrap();
    let names = ["sessions.json", "settings.json", "personal.json", "avatar.png", "la mia foto.png"];
    let before: Vec<Vec<u8>> = names.iter().map(|name| std::fs::read(legacy.join(name)).unwrap()).collect();

    let mut core = Core::open(&dir.join("dati").join("lookahead.db"), Some(legacy.clone())).unwrap();
    let imported = core.import_legacy().unwrap();
    let kept = golden_kept(&golden);
    assert_eq!((imported.sessions, imported.solves, imported.goals, imported.profile, imported.left_out.len()), (2, 5, kept, true, 0));
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str()), ("Ada Rossi", "CFOP, 3x3 e blind · sub-12 entro l'anno"));
    assert_eq!(card.image, format!("data:image/png;base64,{}", golden["avatar"].as_str().unwrap()));
    assert_eq!(core.round_defaults("333").unwrap().competitor, "Ada Rossi");
    // lo sfondo indicato dalle impostazioni vecchie è stato copiato tra i dati
    assert_eq!(core.background_image(), format!("data:image/png;base64,{}", golden["background"].as_str().unwrap()));
    assert_eq!((imported.boot.settings["bg_image"].clone(), imported.boot.settings["bg_image_opacity"].clone()), (json!("sfondo.png"), json!(40)));
    assert_eq!(std::fs::read(dir.join("dati").join("sfondo.png")).unwrap(), background);
    // gli obiettivi che ci sono ancora
    let goals = core.goals();
    assert_eq!(goals.len(), kept);
    let goal = |part: &str| goals.iter().find(|g| g.title.contains(part)).unwrap_or_else(|| panic!("{part}"));
    assert_eq!((goal("12.00").scope.as_str(), goal("8.00").place, goal("4.00").place), ("3x3", "missed", "archive"));
    let ids: Vec<String> = goals.iter().map(|g| g.id.clone()).collect();

    // un secondo import non crea doppioni: stessi obiettivi, stesso profilo
    let again = core.import_legacy().unwrap();
    assert_eq!((again.sessions, again.solves, again.goals, again.profile, again.left_out.len()), (0, 0, 0, false, 0));
    assert_eq!(core.goals().iter().map(|g| g.id.clone()).collect::<Vec<_>>(), ids);
    assert_eq!(core.profile_card().unwrap(), card);

    // anche dopo la chiusura; e ciò che si è cambiato qui dopo l'import non viene sovrascritto
    core.set_profile_card("Ada R.", "Roux").unwrap();
    let missed = goals.iter().find(|g| g.title.contains("8.00")).unwrap().id.clone();
    core.archive_goal(&missed).unwrap();
    core.shutdown();
    drop(core);
    let mut core = Core::open(&dir.join("dati").join("lookahead.db"), Some(legacy.clone())).unwrap();
    let third = core.import_legacy().unwrap();
    assert_eq!((third.sessions, third.goals, third.profile), (0, 0, false));
    let card = core.profile_card().unwrap();
    assert_eq!((card.name.as_str(), card.bio.as_str(), card.image.is_empty()), ("Ada R.", "Roux", false));
    assert_eq!(core.goals().len(), kept);
    assert_eq!(core.goals().iter().find(|g| g.id == missed).unwrap().place, "archive");

    // un'immagine del profilo troppo grande non si porta, e l'import lo dice
    core.set_profile_image("").unwrap();
    std::fs::write(legacy.join("avatar.png"), png(2 * MB + 1, 1)).unwrap();
    let big = core.import_legacy().unwrap();
    assert_eq!((big.left_out.len(), big.profile, core.profile_card().unwrap().image.as_str()), (1, false, ""));
    assert!(big.left_out[0].starts_with("immagine del profilo: L'immagine è troppo grande"), "{}", big.left_out[0]);
    std::fs::write(legacy.join("avatar.png"), &avatar).unwrap();

    // i file dell'app Python non sono stati toccati
    for (name, bytes) in names.iter().zip(&before) {
        assert_eq!(&std::fs::read(legacy.join(name)).unwrap(), bytes, "{name}");
    }
    core.shutdown();
    drop(core);

    // senza `personal.json` e senza sfondo: si importano solo le sessioni, il resto resta com'è
    std::fs::remove_file(legacy.join("personal.json")).unwrap();
    std::fs::remove_file(legacy.join("la mia foto.png")).unwrap();
    let mut fresh = Core::open(&dir.join("altri").join("lookahead.db"), Some(legacy.clone())).unwrap();
    fresh.set_background_image(&data_url(&png(100, 2))).unwrap();
    let imported = fresh.import_legacy().unwrap();
    assert_eq!((imported.sessions, imported.goals, imported.profile, imported.left_out.len()), (2, 0, false, 0));
    assert_eq!((fresh.profile_card().unwrap().name.as_str(), fresh.goals().len()), ("", 0));
    assert_eq!(imported.boot.settings["bg_image"], json!("sfondo.png"), "lo sfondo scelto qui resta");
    assert!(!fresh.background_image().is_empty());
    fresh.shutdown();
    drop(fresh);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Due sessioni del 3x3 e una del 2x2; resta aperta la prima (nata con il nome inglese, prima
/// di scegliere la lingua). Restituisce i loro identificativi.
fn chart_sessions(core: &mut Core) -> (String, String, String) {
    core.set_setting("language", json!("it")).unwrap();
    for text in ["1010", "1050", "1110", "1150", "1210", "1250", "1310", "1350", "1390", "dnf"] {
        core.manual_entry(text).unwrap();
    }
    let first = core.session_state().info.id;
    let second = core.new_session(None, Some("Di sera")).unwrap().info.id;
    for text in ["1210", "1250+", "dnf", "1300"] {
        core.manual_entry(text).unwrap();
    }
    let small = core.select_event("222").unwrap().info.id;
    for text in ["300", "400", "500"] {
        core.manual_entry(text).unwrap();
    }
    core.select_session(&first).unwrap();
    (first, second, small)
}

#[test]
fn confronto_tra_sessioni_nel_grafico() {
    let mut core = core();
    let (first, second, small) = chart_sessions(&mut core);
    let kinds = ["single".to_owned(), "ao5".to_owned(), "boh".to_owned(), "mo3".to_owned()];

    // le altre sessioni nell'ordine chiesto; identificativi sconosciuti e doppioni si saltano
    let ids = [small.clone(), "boh".to_owned(), uuid::Uuid::now_v7().to_string(), second.clone(), small.clone()];
    let compared = core.chart_compare(&ids, &kinds);
    assert_eq!(compared.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.event.as_str())).collect::<Vec<_>>(), [
        (small.as_str(), "Sessione 2 (2x2)", "222"),
        (second.as_str(), "Di sera", "333")
    ]);
    assert_eq!(compared[0].data.single, [Some(3000), Some(4000), Some(5000)]);
    assert_eq!(compared[0].data.averages, [("ao5".to_owned(), vec![None, None, None]), ("mo3".to_owned(), vec![None, None, Some(4000)])]);
    assert_eq!(compared[1].data.single, [Some(12100), Some(12500), None, Some(13000)]);
    assert_eq!((compared[1].data.dnf.clone(), compared[1].data.pb.clone(), compared[1].data.dates.len()), (vec![2], vec![0], 4));
    // per la sessione aperta sono gli stessi numeri di `chart_data`
    let own = core.chart_compare(&[first.clone()], &kinds);
    assert_eq!(own[0].data, core.chart_data(&kinds));
    assert!(core.chart_compare(&[], &kinds).is_empty());
    // la sessione aperta non cambia
    assert_eq!(core.session_state().info.id, first);

    // le statistiche dell'intervallo visibile: una colonna per sessione, la sessione aperta per prima
    let stats = core.chart_stats(&[second.clone(), first.clone(), "boh".to_owned()], 0, 99);
    assert_eq!(stats.columns.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect::<Vec<_>>(), [(first.as_str(), "Session 1 (3x3)"), (second.as_str(), "Di sera")]);
    assert_eq!((stats.title.as_str(), stats.range.as_str(), stats.whole), ("Statistiche dell'intervallo visibile", "Solve 1–10 di 10  (tutte)", true));
    let cells = |stats: &la_app::core::ChartStats, label: &str| -> Vec<String> {
        stats.rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("{label}")).cells.clone()
    };
    assert_eq!(cells(&stats, "Solve"), ["10", "4"]);
    assert_eq!(cells(&stats, "Riuscite"), ["9  (90%)", "3  (75%)"]);
    assert_eq!(cells(&stats, "DNF"), ["1", "1"]);
    assert_eq!(cells(&stats, "+2"), ["0", "1"]);
    assert_eq!(cells(&stats, "Migliore"), ["10.10", "12.10"]);
    assert_eq!(cells(&stats, "Peggiore"), ["13.90", "13.00"]);
    assert_eq!(cells(&stats, "Media (mean)"), ["12.03", "12.53"]);
    assert_eq!(cells(&stats, "Mediana"), ["12.10", "12.50"]);
    assert_eq!(cells(&stats, "mo3 migliore"), ["10.57", "DNF"]);
    assert_eq!(cells(&stats, "ao5 migliore"), ["11.03", "-"]);
    assert_eq!(cells(&stats, "ao5 attuale"), ["13.50", "-"]);
    assert_eq!(cells(&stats, "ao12 attuale"), ["-", "-"]);
    // il tempo del timer: il +2 di "1250+" non conta
    assert_eq!(cells(&stats, "Tempo passato a risolvere"), ["1 min", "35 s"]);
    let today = {
        use chrono::Datelike;
        let now = chrono::Local::now();
        format!("{} {} {}", now.day(), ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"][now.month0() as usize], now.year())
    };
    assert_eq!(cells(&stats, "Prima solve"), [today.clone(), today]);
    // i titoli dei gruppi non hanno valori; le righe dei migliori sono in evidenza
    let heads: Vec<&str> = stats.rows.iter().filter(|r| r.head).map(|r| r.label.as_str()).collect();
    assert_eq!(heads, ["Conteggi", "Tempi", "Medie migliori", "Medie attuali (fine intervallo)", "Progressi", "Sub-X", "Tempo"]);
    assert!(stats.rows.iter().all(|r| r.cells.len() == if r.head { 0 } else { 2 }));
    assert!(stats.rows.iter().find(|r| r.label == "Migliore").unwrap().strong && !stats.rows.iter().find(|r| r.label == "Peggiore").unwrap().strong);
    // le soglie sub-X sono quelle della sessione aperta, contate in ogni colonna
    let sub: Vec<&la_app::core::StatsRow> = stats.rows.iter().filter(|r| r.label.starts_with("sub-")).collect();
    assert!(!sub.is_empty());
    assert_eq!(cells(&stats, "sub-12"), ["4  (44%)", "0  (0%)"]);

    // un intervallo: la stessa finestra di posizioni per tutte; chi non ci arriva resta vuota
    let part = core.chart_stats(&[second.clone(), small.clone()], 3, 5);
    assert_eq!((part.title.as_str(), part.range.as_str(), part.whole), ("Statistiche dell'intervallo visibile", "Solve 4–6 di 10", false));
    assert_eq!(cells(&part, "Solve"), ["3", "1", "-"]);
    assert_eq!(cells(&part, "Media (mean)"), ["12.03", "13.00", "-"]);
    assert_eq!(cells(&part, "Migliore"), ["11.50", "13.00", "-"]);
    assert_eq!(cells(&part, "mo3 migliore"), ["12.03", "-", "-"]);
    // da sola e per intero: sono le statistiche di tutta la sessione
    let alone = core.chart_stats(&[], 0, 9);
    assert_eq!((alone.title.as_str(), alone.columns.len(), alone.whole), ("Statistiche di tutta la sessione", 1, true));
    assert_eq!(cells(&alone, "Solve"), ["10"]);
    // in inglese
    core.set_setting("language", json!("en")).unwrap();
    let english = core.chart_stats(&[], 2, 4);
    assert_eq!((english.title.as_str(), english.range.as_str()), ("Visible range statistics", "Solves 3–5 of 10"));
    assert_eq!(cells(&english, "best ao5"), ["-"]);
    assert_eq!(cells(&english, "Mean"), ["11.57"]);
    // una sessione vuota non rompe niente
    let empty = core.new_session(None, None).unwrap().info.id;
    let none = core.chart_stats(&[], 0, 9);
    assert_eq!((none.range.as_str(), none.columns[0].id.as_str()), ("", empty.as_str()));
    assert!(none.rows.iter().filter(|r| !r.head).all(|r| r.cells == ["-"]));
}

#[test]
fn distribuzione_dei_tempi() {
    let mut core = core();
    let (first, second, small) = chart_sessions(&mut core);

    // tutta la sessione: classi da 0,2 s tra 10 e 14, il DNF contato a parte
    let all = core.chart_histogram(&[], 0, 99);
    assert_eq!(all.edges, (0..=20).map(|i| 10_000 + 200 * i).collect::<Vec<i64>>());
    assert_eq!((all.labels.len(), all.labels[0].as_str(), all.labels[1].as_str(), all.labels[20].as_str()), (21, "10.0", "10.2", "14.0"));
    assert_eq!((all.bins.len(), all.bins[0].as_str(), all.bins[1].as_str(), all.bins[19].as_str()), (20, "< 10.2 s", "10.2 – 10.4 s", "≥ 13.8 s"));
    assert_eq!(all.series.len(), 1);
    assert!(!all.percent);
    let own = &all.series[0];
    assert_eq!((own.id.as_str(), own.name.as_str(), own.n, own.dnf), (first.as_str(), "Session 1 (3x3)", 9, 1));
    let filled: Vec<usize> = own.counts.iter().enumerate().filter(|(_, c)| **c > 0).map(|(i, _)| i).collect();
    assert_eq!(filled, [0, 2, 5, 7, 10, 12, 15, 17, 19]);
    assert_eq!(own.counts.iter().sum::<u64>(), 9);
    assert!((own.shares.iter().sum::<f64>() - 100.0).abs() < 1e-9 && (own.shares[0] - 100.0 / 9.0).abs() < 1e-9);
    // media e mediana della sessione aperta, da segnare sul grafico
    assert_eq!(all.markers.iter().map(|m| (m.kind, m.ms, m.text.as_str())).collect::<Vec<_>>(), [("mean", 12_030, "media 12.03"), ("median", 12_100, "mediana 12.10")]);

    // un intervallo di posizioni, estremi compresi: solo quelle solve
    let part = core.chart_histogram(&[], 2, 4);
    assert_eq!((part.series[0].n, part.series[0].dnf, part.series[0].counts.iter().sum::<u64>()), (3, 0, 3));
    assert_eq!((part.bins.len(), part.labels[0].as_str(), part.labels[10].as_str()), (10, "11.1", "12.1"));
    assert_eq!(part.markers[0].text, "media 11.57");
    // oltre la fine si taglia; il solo DNF non ha classi
    let tail = core.chart_histogram(&[], 8, 500);
    assert_eq!((tail.series[0].n, tail.series[0].dnf), (1, 1));
    let dnf = core.chart_histogram(&[], 9, 9);
    assert_eq!((dnf.series[0].n, dnf.series[0].dnf, dnf.edges.clone(), dnf.series[0].counts.clone(), dnf.markers.len()), (0, 1, vec![0, 1000], vec![0], 0));
    let nothing = core.chart_histogram(&[], 50, 60);
    assert_eq!((nothing.series[0].n, nothing.series[0].dnf, nothing.series[0].shares.clone()), (0, 0, vec![0.0]));

    // con altre sessioni: le stesse classi per tutte, sullo stesso intervallo, in percentuale
    let ids = [second.clone(), "boh".to_owned(), first.clone(), small.clone(), second.clone()];
    let both = core.chart_histogram(&ids, 0, 99);
    assert!(both.percent);
    assert_eq!(both.series.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.n, s.dnf)).collect::<Vec<_>>(), [
        (first.as_str(), "Session 1 (3x3)", 9, 1),
        (second.as_str(), "Di sera", 3, 1),
        (small.as_str(), "Sessione 2 (2x2)", 3, 0)
    ]);
    for series in &both.series {
        assert_eq!(series.counts.len(), both.edges.len() - 1);
        assert_eq!(series.counts.iter().sum::<u64>(), series.n as u64);
        assert!((series.shares.iter().sum::<f64>() - 100.0).abs() < 1e-9);
    }
    // i tempi del 2x2 allargano le classi: da 3 a 14 secondi, una ogni mezzo secondo
    assert_eq!((both.edges[0], both.edges[1], *both.edges.last().unwrap()), (3000, 3500, 14_000));
    assert_eq!((both.bins[0].as_str(), both.labels[1].as_str()), ("< 3.5 s", "3.5"));
    // le sessioni a confronto si tagliano allo stesso intervallo di quella aperta
    let cut = core.chart_histogram(&[second.clone(), small.clone()], 1, 2);
    assert_eq!(cut.series.iter().map(|s| (s.n, s.dnf)).collect::<Vec<_>>(), [(2, 0), (1, 1), (2, 0)]);
    let beyond = core.chart_histogram(&[small.clone()], 3, 9);
    assert_eq!(beyond.series.iter().map(|s| (s.n, s.dnf)).collect::<Vec<_>>(), [(6, 1), (0, 0)]);
    // la media segnata resta quella della sessione aperta
    assert_eq!(beyond.markers[0].kind, "mean");
    // la sessione aperta non cambia
    assert_eq!(core.session_state().info.id, first);
}

#[test]
fn reload_from_db_conserva_scramble_e_annulla_su_modifiche_altrove() {
    use la_store::db::{SyncBatch, SyncSession, SyncSetting, SyncSolve};

    let mut core = core();
    core.manual_entry("1200").unwrap();
    core.manual_entry("1100").unwrap();
    let main_id = uuid::Uuid::parse_str(&core.session_state().info.id).unwrap();
    let other_id = uuid::Uuid::parse_str(&core.select_event("222").unwrap().info.id).unwrap();
    core.select_session(&main_id.to_string()).unwrap();

    // eliminiamo la seconda solve per popolare lo stack di annulla, poi avanziamo di uno scramble
    let del_id = core.session_state().rows[1].id.clone();
    core.delete_solve(&del_id).unwrap();
    let prev_scr = core.session_state().scramble.text;
    let active_scr = core.next_scramble().unwrap().text;
    assert_ne!(active_scr, prev_scr);
    assert!(core.session_state().can_undo);

    // una sincronizzazione remota porta un'impostazione e una solve in un'altra sessione
    let future = chrono::Utc::now().timestamp_millis() + 60_000;
    let batch = SyncBatch {
        sessions: Vec::new(),
        solves: vec![SyncSolve {
            id: uuid::Uuid::now_v7(),
            session_id: other_id,
            ord: 1024,
            raw: 3200,
            penalty: 0,
            scramble: "R U R'".to_owned(),
            date: future,
            comment: String::new(),
            case_id: String::new(),
            recon: String::new(),
            updated_at: future,
            deleted_at: None,
            input: "manual".to_owned(),
        }],
        settings: vec![SyncSetting { key: "millis".to_owned(), value: json!(true), updated_at: future }],
        records: Vec::new(),
    };
    core.db().apply_remote(&batch, 1).unwrap();
    core.reload_from_db().unwrap();

    // lo scramble attivo, la cronologia e lo stack di annulla restano intatti
    let state = core.session_state();
    assert_eq!(state.info.id, main_id.to_string());
    assert_eq!(state.scramble.text, active_scr);
    assert!(state.scramble.has_previous);
    assert!(state.can_undo);
    assert_eq!(core.previous_scramble().unwrap().text, prev_scr);
    assert_eq!(core.next_scramble().unwrap().text, active_scr);
    assert!(core.settings().bool("millis"));

    // se la sessione aperta cambia evento da remoto, lo scramble si rigenera e l'annulla si azzera
    let change_event = SyncBatch {
        sessions: vec![SyncSession {
            id: main_id,
            name: "Ora è 4x4".to_owned(),
            event: "444".to_owned(),
            kind: "normal".to_owned(),
            training_set: String::new(),
            training_cases: Vec::new(),
            position: 0,
            created: 1,
            used: future + 1,
            updated_at: future + 1,
            deleted_at: None,
            mobile: false,
        }],
        ..Default::default()
    };
    core.db().apply_remote(&change_event, 2).unwrap();
    core.reload_from_db().unwrap();
    let state = core.session_state();
    assert_eq!(state.info.event, "444");
    assert_ne!(state.scramble.text, active_scr);
    assert!(!state.scramble.has_previous);

    // se la sessione aperta viene eliminata da remoto, si passa all'altra e si azzera tutto
    let delete_open = SyncBatch {
        sessions: vec![SyncSession {
            id: main_id,
            name: "Ora è 4x4".to_owned(),
            event: "444".to_owned(),
            kind: "normal".to_owned(),
            training_set: String::new(),
            training_cases: Vec::new(),
            position: 0,
            created: 1,
            used: future + 2,
            updated_at: future + 2,
            deleted_at: Some(future + 2),
            mobile: false,
        }],
        ..Default::default()
    };
    core.db().apply_remote(&delete_open, 3).unwrap();
    core.reload_from_db().unwrap();
    let state = core.session_state();
    assert_eq!(state.info.id, other_id.to_string());
    assert!(!state.can_undo);
    assert!(!state.scramble.has_previous);
}

#[test]
fn ripristino_backup_e_import_segnano_avatar_dirty_monotono() {
    let dir = temp_dir("avatar-dirty");
    let mut core = Core::open(&dir.join("lookahead.db"), None).unwrap();
    let avatar = png(1200, 4);
    core.set_profile_card("Ada", "CFOP").unwrap();
    core.set_profile_image(&data_url(&avatar)).unwrap();
    let backup = core.export_backup().unwrap();

    // simuliamo una sincronizzazione avvenuta con un timestamp futuro (clock skew)
    let future_ts = chrono::Utc::now().timestamp_millis() + 60_000;
    core.db().set_meta("avatar_dirty", "0").unwrap();
    core.db().set_meta("avatar_updated_at", &future_ts.to_string()).unwrap();

    // ripristino del backup con avatar: avatar_dirty torna "1" e avatar_updated_at cresce in modo monotono
    core.restore_backup(&backup).unwrap();
    assert_eq!(core.db().meta("avatar_dirty").unwrap().as_deref(), Some("1"));
    let ts_after_restore: i64 = core.db().meta("avatar_updated_at").unwrap().unwrap().parse().unwrap();
    assert!(ts_after_restore > future_ts, "{ts_after_restore} > {future_ts}");

    // ripristino di un backup con profilo ma senza avatar (rimozione): segna comunque dirty e cresce
    core.db().set_meta("avatar_dirty", "0").unwrap();
    let mut bare: serde_json::Value = serde_json::from_str(&backup).unwrap();
    bare["files"] = json!({});
    core.restore_backup(&bare.to_string()).unwrap();
    assert_eq!(core.db().meta("avatar_dirty").unwrap().as_deref(), Some("1"));
    let ts_after_remove: i64 = core.db().meta("avatar_updated_at").unwrap().unwrap().parse().unwrap();
    assert!(ts_after_remove > ts_after_restore, "{ts_after_remove} > {ts_after_restore}");

    // import dall'app Python con avatar: segna dirty e timestamp monotono
    let legacy = dir.join("legacy");
    std::fs::create_dir_all(&legacy).unwrap();
    let golden = golden_personal();
    std::fs::write(legacy.join("sessions.json"), golden["sessions"].to_string()).unwrap();
    std::fs::write(legacy.join("personal.json"), golden["personal"].to_string()).unwrap();
    std::fs::write(legacy.join("avatar.png"), bytes_of(golden["avatar"].as_str().unwrap())).unwrap();
    let mut fresh = Core::open(&dir.join("import").join("lookahead.db"), Some(legacy)).unwrap();
    fresh.db().set_meta("avatar_updated_at", &future_ts.to_string()).unwrap();
    fresh.import_legacy().unwrap();
    assert_eq!(fresh.db().meta("avatar_dirty").unwrap().as_deref(), Some("1"));
    let ts_import: i64 = fresh.db().meta("avatar_updated_at").unwrap().unwrap().parse().unwrap();
    assert!(ts_import > future_ts, "{ts_import} > {future_ts}");

    core.shutdown();
    fresh.shutdown();
    drop(core);
    drop(fresh);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn first_run_non_salva_sessione_vuota_e_usa_updated_at_uno() {
    let dir = temp_dir("first-run");
    let path = dir.join("lookahead.db");
    {
        let mut core = Core::open(&path, None).unwrap();
        core.first_run("it-IT").unwrap();
        assert_eq!(core.boot().settings["language"], json!("it"));
        assert_eq!(core.boot().session.info.name, "Sessione 1 (3x3)");
        // nessuna sessione vuota scritta su SQLite né accodata per il cloud
        assert_eq!(core.db().counts().unwrap().sessions, 0);
        let batch = core.db().dirty_batch(100).unwrap();
        assert!(batch.sessions.is_empty(), "nessuna sessione vuota dirty: {:?}", batch.sessions);
        let lang = batch.settings.iter().find(|s| s.key == "language").expect("impostazione language dirty");
        assert_eq!(lang.value, json!("it"));
        assert_eq!(lang.updated_at, 1);
        core.shutdown();
    }
    // riaprendo senza solve, la sessione predefinita nasce comunque nella lingua salvata
    let mut reopened = Core::open(&path, None).unwrap();
    assert_eq!(reopened.boot().settings["language"], json!("it"));
    assert_eq!(reopened.boot().session.info.name, "Sessione 1 (3x3)");
    assert_eq!(reopened.db().counts().unwrap().sessions, 0);
    reopened.shutdown();
    drop(reopened);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn errori_localizzati_in_inglese_e_italiano() {
    let mut core = core();
    // lingua predefinita: inglese
    assert_eq!(core.manual_entry("boh").unwrap_err(), "invalid time");
    assert_eq!(core.select_event("boh").unwrap_err(), "unknown event");
    assert_eq!(core.new_session(Some("boh"), None).unwrap_err(), "unknown event");
    assert_eq!(core.open_training("boh").unwrap_err(), "unknown case group");
    assert_eq!(core.select_session("boh").unwrap_err(), "unknown session");
    assert_eq!(core.delete_session("boh").unwrap_err(), "unknown session");
    let sid = core.session_state().info.id;
    assert_eq!(core.rename_session(&sid, "  ").unwrap_err(), "empty name");
    assert_eq!(core.rename_session("boh", "X").unwrap_err(), "unknown session");
    assert_eq!(core.set_comment("boh", "x").unwrap_err(), "unknown solve");
    assert_eq!(core.row_in(uuid::Uuid::now_v7(), 0).unwrap_err(), "solve not found");
    assert_eq!(core.average_at("boh", 0).unwrap_err(), "unknown average");
    assert_eq!(core.average_in(uuid::Uuid::now_v7(), "ao5", 4).unwrap_err(), "session not found");
    assert_eq!(core.import_legacy().unwrap_err(), "no data to import");
    let dnf_id = core.add_dnf().unwrap().rows[0].id.clone();
    assert_eq!(core.set_penalty(&dnf_id, 0).unwrap_err(), "DNF without a time: there is no time to restore");
    core.select_event("clock").unwrap();
    core.manual_entry("800").unwrap();
    let clock_id = core.session_state().rows[0].id.clone();
    assert_eq!(core.recon_frames(&clock_id).unwrap_err(), "no reconstruction for this puzzle");
    assert_eq!(core.recon_turns(&clock_id).unwrap_err(), "no reconstruction for this puzzle");
    // timer in uso
    core.key(true, SPACE, true, 1.0);
    assert_eq!(core.manual_entry("1000").unwrap_err(), "timer in use");
    core.cancel();

    // in italiano tornano i testi italiani
    core.set_setting("language", json!("it")).unwrap();
    assert_eq!(core.manual_entry("boh").unwrap_err(), "tempo non valido");
    assert_eq!(core.select_event("boh").unwrap_err(), "evento sconosciuto");
    assert_eq!(core.open_training("boh").unwrap_err(), "gruppo di casi sconosciuto");
    assert_eq!(core.select_session("boh").unwrap_err(), "sessione sconosciuta");
    assert_eq!(core.rename_session(&sid, "  ").unwrap_err(), "nome vuoto");
    assert_eq!(core.set_comment("boh", "x").unwrap_err(), "solve sconosciuta");
    assert_eq!(core.row_in(uuid::Uuid::now_v7(), 0).unwrap_err(), "solve non trovata");
    assert_eq!(core.average_at("boh", 0).unwrap_err(), "media sconosciuta");
    assert_eq!(core.average_in(uuid::Uuid::now_v7(), "ao5", 4).unwrap_err(), "sessione non trovata");
    assert_eq!(core.import_legacy().unwrap_err(), "nessun dato da importare");
    assert_eq!(core.recon_frames(&clock_id).unwrap_err(), "nessuna ricostruzione per questo puzzle");
    core.key(true, SPACE, true, 5.0);
    assert_eq!(core.manual_entry("1000").unwrap_err(), "timer in uso");
    core.cancel();
}

#[test]
fn separa_sessioni_mobile_blocca_solve_sul_dispositivo_opposto() {
    let mut core = Core::with_db(Db::open_in_memory().unwrap(), None).unwrap();
    let pc_id = core.session_state().info.id.clone();
    assert!(!core.session_state().info.mobile);

    // Crea una sessione mobile
    core.set_mobile_device(true);
    let mob_state = core.new_session(Some("333"), Some("3x3 mobile")).unwrap();
    let mob_id = mob_state.info.id.clone();
    assert!(mob_state.info.mobile);

    // Torna sul PC: con l'impostazione spenta si possono fare solve nella sessione mobile
    core.set_mobile_device(false);
    assert!(!core.solve_blocked());
    core.manual_entry("1000").unwrap();

    // Accende "tieni separate le sessioni mobile"
    core.set_setting("separate_mobile_sessions", json!(true)).unwrap();
    assert!(core.solve_blocked());
    // Tutte le vie di inserimento sul PC sono bloccate nella sessione mobile
    assert!(core.manual_entry("1100").is_err());
    assert!(core.add_dnf().is_err());
    assert!(core.add_timed_solve(10_000, la_core::Penalty::Ok, la_core::model::Input::Keyboard).is_err());
    let key_out = core.key(true, SPACE, true, 1.0);
    assert!(!key_out.handled);
    assert_eq!(core.timer_state(), la_core::timer::TimerState::Idle);

    // `select_event` su PC sceglie la sessione PC e sblocca
    let switched = core.select_event("333").unwrap();
    assert_eq!(switched.info.id, pc_id);
    assert!(!core.solve_blocked());
    core.manual_entry("1200").unwrap();

    // Su telefono con la sessione PC aperta: solve bloccate
    core.set_mobile_device(true);
    assert!(core.solve_blocked());
    assert!(core.manual_entry("1300").is_err());
    assert!(core.add_timed_solve(13_000, la_core::Penalty::Ok, la_core::model::Input::Touch).is_err());

    // `select_origin_session` su telefono apre la sessione mobile e sblocca
    let back_mob = core.select_origin_session("333", Some("3x3 mobile")).unwrap();
    assert_eq!(back_mob.info.id, mob_id);
    assert!(!core.solve_blocked());
    core.add_timed_solve(13_000, la_core::Penalty::Ok, la_core::model::Input::Touch).unwrap();
}

#[test]
fn bpa_wpa_e_zona_pb_prossima_media() {
    let mut core = core();
    let kinds = vec!["ao5".to_owned(), "ao12".to_owned()];

    // Con 3 solve non basta ancora per ao5
    for t in ["1500", "1600", "1700"] {
        core.manual_entry(t).unwrap();
    }
    assert_eq!(core.next_averages(&kinds), vec![None, None]);

    // Con 4 solve c'è già BPA/WPA di ao5, ma non essendoci ancora nessun PB ao5 non è in zona PB
    core.manual_entry("1400").unwrap();
    let info = core.next_averages(&kinds);
    let ao5 = info[0].as_ref().expect("con 4 solve c'è BPA/WPA di ao5");
    assert_eq!((ao5.kind.as_str(), ao5.bpa.as_str(), ao5.wpa.as_str()), ("ao5", "15.00", "16.00"));
    assert!(!ao5.pb_possible);
    assert!(info[1].is_none());

    // 5ª solve -> PB ao5 della prima sessione = 15.00 ([15, 16, 17, 14, 14] -> avg(14,15,16) = 15.00)
    // Ultimi 4 adesso: [16, 17, 14, 14] -> ordinati [14, 14, 16, 17] -> BPA 14.67, WPA 15.67
    core.manual_entry("1400").unwrap();
    let ao5 = core.next_averages(&kinds)[0].clone().unwrap();
    assert!(ao5.pb_possible);
    assert!(!ao5.pb_guaranteed);
    assert!(!ao5.pb_session_only);
    assert!(ao5.pb_needed.is_some());

    // Seconda sessione con 4 solve veloci (< event_best 15.00): PB generale garantito anche con DNF
    core.new_session(Some("333"), Some("Veloce")).unwrap();
    for t in ["1300", "1300", "1300", "1300"] {
        core.manual_entry(t).unwrap();
    }
    let guar = core.next_averages(&kinds)[0].clone().unwrap();
    assert!(guar.pb_possible);
    assert!(guar.pb_guaranteed);
    assert!(!guar.pb_session_only);
    assert_eq!(guar.pb_needed, None);

    // Terza sessione più lenta (event_best 13.00 imbattibile, ma si può battere il PB di sessione 19.00)
    core.new_session(Some("333"), Some("Lenta")).unwrap();
    for t in ["1900", "1900", "1900", "1900", "1900", "1700", "1700", "1700"] {
        core.manual_entry(t).unwrap();
    }
    let slow_ao5 = core.next_averages(&kinds)[0].clone().unwrap();
    // Ultimi 4: [19, 17, 17, 17] -> BPA 17.00, WPA 17.67; session PB = 17.67 -> sotto 19.00 ma serve <= 17.67 per battere 17.67
    assert!(slow_ao5.pb_possible);
    assert!(!slow_ao5.pb_guaranteed);
    assert!(slow_ao5.pb_session_only);
    assert!(slow_ao5.pb_needed.is_some());

    // Con la 9ª solve (17.00) il PB della sessione diventa 17.00: adesso 17.00..17.00 non può più batterlo
    core.manual_entry("1700").unwrap();
    let out_of_pace = core.next_averages(&kinds)[0].clone().unwrap();
    assert!(!out_of_pace.pb_possible);
    assert_eq!(out_of_pace.pb_needed, None);

    // In allenamento e in FMC non compaiono
    core.open_training("pll").unwrap();
    assert_eq!(core.next_averages(&kinds), vec![None, None]);
}
