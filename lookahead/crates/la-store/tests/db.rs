//! Il database locale: quello che si scrive si rilegge uguale, le eliminazioni lasciano un
//! segnaposto, le scritture piccole danno lo stesso risultato di una scrittura completa.

use la_core::Penalty;
use la_core::model::{Input, Lang, SessionKind, Sessions, Solve, Training};
use la_core::stats::Kind;
use la_store::db::{Counts, Db, DbError, Record};
use serde_json::json;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;

fn solve(raw: i64, penalty: Penalty, at: i64) -> Solve {
    let mut s = Solve::new(raw, penalty, format!("R U R' {raw}"), NOW + at);
    s.input = [Input::Keyboard, Input::Stackmat, Input::Touch, Input::Manual, Input::Unknown][(raw % 5) as usize];
    s.comment = if raw % 2 == 0 { "pari, con \"virgolette\" e accenti èà".to_owned() } else { String::new() };
    s
}

/// Tre sessioni: una normale con le solve, una di allenamento, una vuota.
fn sample() -> Sessions {
    let mut sessions = Sessions::new(Vec::new(), None, Lang::It, false, NOW);
    for i in 0..40 {
        let penalty = [Penalty::Ok, Penalty::Ok, Penalty::Plus2, Penalty::Dnf][i % 4];
        sessions.current_mut().add_solve(solve(9000 + 37 * i as i64, penalty, i as i64 * 20_000));
    }
    let training = Training { set: "pll".to_owned(), cases: vec!["pll_Ua".to_owned(), "pll_H".to_owned()] };
    let trainer = sessions.new_session("333", None, SessionKind::Training, training, NOW + 5);
    for i in 0..6 {
        let mut s = solve(2000 + i, Penalty::Ok, 900_000 + i * 9000);
        s.case = if i % 2 == 0 { "pll_Ua" } else { "pll_H" }.to_owned();
        s.recon = "R U R' // prova".to_owned();
        trainer.add_solve(s);
    }
    sessions.new_session("222", Some("Vuota"), SessionKind::Normal, Training::default(), NOW + 9);
    sessions
}

/// Tutto ciò che conta di un elenco di sessioni, per confrontarne due.
fn picture(sessions: &Sessions) -> Vec<String> {
    let mut out = vec![format!("aperta {}", sessions.current_id())];
    for s in sessions.all() {
        out.push(format!("{} {} {} {} {} {:?} {} {}", s.id, s.name, s.event, s.created, s.used, s.training, s.kind.as_str(), s.solves().len()));
        for x in s.solves() {
            out.push(format!("  {} {} {} {} {} {:?} {} {} {}", x.id, x.raw, x.penalty.code(), x.scramble, x.date, x.comment, x.case, x.recon, x.input.as_str()));
        }
        out.push(format!("  ao5 {:?}", s.clone().series(Kind::Ao(5)).last()));
    }
    out
}

fn reload(db: &Db) -> Sessions {
    db.load_sessions(Lang::It, false, NOW + 99).unwrap()
}

#[test]
fn quello_che_si_scrive_si_rilegge() {
    let db = Db::open_in_memory().unwrap();
    // database vuoto: nasce la prima sessione, ma niente è scritto finché non lo si chiede
    let empty = reload(&db);
    assert_eq!((empty.all().len(), empty.current().name.as_str()), (1, "Sessione 1 (3x3)"));
    assert_eq!(db.counts().unwrap(), Counts { sessions: 0, solves: 0, deleted_sessions: 0, deleted_solves: 0 });
    let sessions = sample();
    db.save_all(&sessions, NOW).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    assert_eq!(db.counts().unwrap(), Counts { sessions: 3, solves: 46, deleted_sessions: 0, deleted_solves: 0 });
    // riscrivere tutto non cambia nulla e non lascia segnaposto
    db.save_all(&sessions, NOW + 1).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    assert_eq!(db.counts().unwrap().deleted_solves, 0);
    // con i millesimi le statistiche si ricalcolano dagli stessi dati
    let millis = db.load_sessions(Lang::En, true, NOW).unwrap();
    assert!(millis.millis() && millis.all()[0].solves().len() == 40);
}

#[test]
fn scritture_piccole() {
    let db = Db::open_in_memory().unwrap();
    let mut sessions = sample();
    db.save_all(&sessions, NOW).unwrap();
    let first = sessions.all()[0].id;
    // solve nuova
    let new = solve(7777, Penalty::Ok, 5_000_000);
    sessions.find_mut(first).unwrap().add_solve(new.clone());
    db.append_solve(first, &new, NOW + 10).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    // +2 e commento
    let s = sessions.find_mut(first).unwrap();
    s.set_penalty(40, Penalty::Plus2).unwrap();
    s.set_comment(40, "bella");
    db.update_solve(&s.solves()[40], NOW + 11).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    // eliminare una solve a metà e annullare: torna al suo posto
    let s = sessions.find_mut(first).unwrap();
    let removed = s.delete_solve(17);
    assert!(db.delete_solve(removed.id, NOW + 12).unwrap());
    assert!(!db.delete_solve(removed.id, NOW + 12).unwrap());
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    assert_eq!(db.counts().unwrap().deleted_solves, 1);
    let s = sessions.find_mut(first).unwrap();
    s.insert_solve(17, removed.clone());
    assert!(db.restore_solve(removed.id, NOW + 13).unwrap());
    assert!(!db.restore_solve(removed.id, NOW + 13).unwrap());
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    assert_eq!(db.counts().unwrap().deleted_solves, 0);
    // una solve dopo quella ripristinata resta in fondo
    let last = solve(8888, Penalty::Dnf, 6_000_000);
    sessions.find_mut(first).unwrap().add_solve(last.clone());
    db.append_solve(first, &last, NOW + 14).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    // una solve che non esiste
    assert!(!db.update_solve(&solve(1, Penalty::Ok, 0), NOW).unwrap());
    assert!(!db.delete_solve(Uuid::now_v7(), NOW).unwrap());
}

#[test]
fn elenco_delle_sessioni() {
    let db = Db::open_in_memory().unwrap();
    let mut sessions = sample();
    db.save_all(&sessions, NOW).unwrap();
    let ids: Vec<Uuid> = sessions.all().iter().map(|s| s.id).collect();
    // rinomina, riordina, cambia sessione aperta
    sessions.find_mut(ids[1]).unwrap().name = "PLL di sera".to_owned();
    sessions.reorder(&[ids[2], ids[0], ids[1]]);
    sessions.set_current(ids[0]);
    db.save_session_list(&sessions, NOW + 20).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    // solo la sessione aperta
    sessions.set_current(ids[1]);
    db.set_current_session(ids[1]).unwrap();
    assert_eq!(reload(&db).current_id(), ids[1]);
    // una sessione nuova, scritta da sola
    let position = sessions.all().len();
    let new = sessions.new_session("sq1", None, SessionKind::Normal, Training::default(), NOW + 30).clone();
    db.save_session(&new, position, NOW + 30).unwrap();
    db.set_current_session(new.id).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    // eliminare una sessione lascia i segnaposto, suoi e delle sue solve
    sessions.delete_session(ids[0], NOW + 40);
    db.save_session_list(&sessions, NOW + 40).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    assert_eq!(db.counts().unwrap(), Counts { sessions: 3, solves: 6, deleted_sessions: 1, deleted_solves: 40 });
    // eliminate tutte: ne nasce una vuota
    for id in [ids[1], ids[2], new.id] {
        sessions.delete_session(id, NOW + 50);
    }
    db.save_session_list(&sessions, NOW + 50).unwrap();
    assert_eq!(picture(&reload(&db)), picture(&sessions));
    assert_eq!(db.counts().unwrap().sessions, 1);
}

#[test]
fn impostazioni_documenti_e_valori_del_dispositivo() {
    let db = Db::open_in_memory().unwrap();
    assert!(db.settings().unwrap().is_empty());
    db.set_setting("inspection", &json!(true), NOW).unwrap();
    db.set_setting("stats_averages", &json!([5, 12, 100]), NOW).unwrap();
    db.set_setting("theme", &json!("notte"), NOW).unwrap();
    db.set_setting("theme", &json!("giorno"), NOW + 1).unwrap();
    let settings = db.settings().unwrap();
    assert_eq!(settings.len(), 3);
    assert_eq!((&settings["inspection"], &settings["stats_averages"], &settings["theme"]), (&json!(true), &json!([5, 12, 100]), &json!("giorno")));
    db.remove_setting("theme").unwrap();
    assert_eq!(db.settings().unwrap().len(), 2);

    let goal = Record { id: Uuid::now_v7(), data: json!({"text": "ao12 sotto 15", "target": 15000}) };
    let other = Record { id: Uuid::now_v7(), data: json!({"text": "100 solve"}) };
    db.save_record("goal", &goal, NOW).unwrap();
    db.save_record("goal", &other, NOW).unwrap();
    db.save_record("competition", &Record { id: goal.id, data: json!({"event": "333"}) }, NOW).unwrap();
    assert_eq!(db.records("goal").unwrap(), [goal.clone(), other.clone()]);
    assert_eq!(db.records("competition").unwrap().len(), 1);
    let changed = Record { id: goal.id, data: json!({"text": "ao12 sotto 14"}) };
    db.save_record("goal", &changed, NOW + 1).unwrap();
    assert!(db.delete_record("goal", other.id, NOW + 2).unwrap());
    assert!(!db.delete_record("goal", other.id, NOW + 2).unwrap());
    assert_eq!(db.records("goal").unwrap(), [changed]);
    assert!(db.records("niente").unwrap().is_empty());

    assert_eq!(db.meta("imported").unwrap(), None);
    db.set_meta("imported", "1").unwrap();
    db.set_meta("imported", "2").unwrap();
    assert_eq!(db.meta("imported").unwrap().as_deref(), Some("2"));
}

#[test]
fn file_su_disco_e_versioni() {
    let dir = std::env::temp_dir().join(format!("lookahead-db-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lookahead.db");
    let sessions = sample();
    {
        let db = Db::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), 3);
        db.save_all(&sessions, NOW).unwrap();
    }
    // riaperto: gli stessi dati, nessuna copia (lo schema non è cambiato)
    {
        let db = Db::open(&path).unwrap();
        assert_eq!(picture(&reload(&db)), picture(&sessions));
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().ends_with(".bak")).count(), 0);
    // un file di una versione più nuova non si tocca
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA user_version = 99").unwrap();
    }
    match Db::open(&path) {
        Err(DbError::Newer { found: 99, known: 3 }) => {}
        other => panic!("atteso un errore di versione, non {:?}", other.err()),
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sincronizzazione_dirty_conflitti_e_pulizia() {
    let db = Db::open_in_memory().unwrap();
    let mut sessions = sample();
    db.save_all(&sessions, NOW).unwrap();
    // le chiavi del dispositivo non entrano mai nei blocchi da inviare
    db.set_setting("ui_scale", &json!(125), NOW).unwrap();
    db.set_setting("left_column_width", &json!(280), NOW).unwrap();
    db.set_setting("millis", &json!(true), NOW).unwrap();
    let goal = Record { id: Uuid::now_v7(), data: json!({"aim": "solves"}) };
    db.save_record("goal", &goal, NOW).unwrap();

    let batch = db.dirty_batch(500).unwrap();
    assert_eq!(batch.sessions.len(), 3);
    assert_eq!(batch.solves.len(), 46);
    assert_eq!(batch.settings.len(), 1);
    assert_eq!(batch.settings[0].key, "millis");
    assert_eq!(batch.records.len(), 1);

    // una modifica mentre il push era in corso resta dirty anche dopo clear_dirty sul vecchio blocco
    let first_id = sessions.all()[0].solves()[0].id;
    let mut edited = sessions.all()[0].solves()[0].clone();
    edited.comment = "modificata in volo".to_owned();
    db.update_solve(&edited, NOW + 50).unwrap();
    db.clear_dirty(&batch).unwrap();
    assert_eq!(db.dirty_count().unwrap(), 1);
    let rest = db.dirty_batch(500).unwrap();
    assert_eq!(rest.solves.len(), 1);
    assert_eq!(rest.solves[0].id, first_id);
    db.clear_dirty(&rest).unwrap();
    assert_eq!(db.dirty_count().unwrap(), 0);

    // rinominare una sola sessione sporca solo quella sessione, non le altre
    let sid = sessions.all()[1].id;
    sessions.find_mut(sid).unwrap().name = "Solo questa".to_owned();
    db.save_session_list(&sessions, NOW + 60).unwrap();
    let renamed = db.dirty_batch(500).unwrap();
    assert_eq!(renamed.sessions.len(), 1);
    assert_eq!(renamed.sessions[0].id, sid);
    db.clear_dirty(&renamed).unwrap();

    // conflitti su apply_remote:
    // - più vecchio si ignora
    // - a parità di updated_at vince l'eliminazione
    // - più recente vince (anche il ripristino dopo un'eliminazione, es. annulla)
    // - le chiavi del dispositivo arrivate dal cloud si ignorano
    let mut older = rest.solves[0].clone();
    older.comment = "vecchio".to_owned();
    older.updated_at = NOW + 10;
    let mut tie_delete = rest.solves[0].clone();
    tie_delete.deleted_at = Some(NOW + 50);
    tie_delete.updated_at = NOW + 50;
    let mut remote_device_setting = la_store::db::SyncSetting { key: "ui_scale".into(), value: json!(90), updated_at: NOW + 999 };
    let remote_synced_setting = la_store::db::SyncSetting { key: "millis".into(), value: json!(false), updated_at: NOW + 100 };

    let mut page = la_store::db::SyncBatch::default();
    page.solves.push(older);
    page.settings.push(remote_device_setting.clone());
    page.settings.push(remote_synced_setting);
    let changed = db.apply_remote(&page, 10).unwrap();
    assert_eq!(changed, 1); // solo `millis`, né la solve vecchia né `ui_scale`
    assert_eq!(db.settings().unwrap()["ui_scale"], json!(125));
    assert_eq!(db.settings().unwrap()["millis"], json!(false));
    assert_eq!(db.meta("sync_cursor").unwrap().as_deref(), Some("10"));
    assert_eq!(db.dirty_count().unwrap(), 0);

    // a parità di timestamp vince l'eliminazione
    let mut del_page = la_store::db::SyncBatch::default();
    del_page.solves.push(tie_delete.clone());
    assert_eq!(db.apply_remote(&del_page, 11).unwrap(), 1);
    assert_eq!(db.counts().unwrap().deleted_solves, 1);

    // un annulla più recente ripristina la solve
    let mut revive = tie_delete;
    revive.deleted_at = None;
    revive.updated_at = NOW + 80;
    let mut rev_page = la_store::db::SyncBatch::default();
    rev_page.solves.push(revive);
    assert_eq!(db.apply_remote(&rev_page, 12).unwrap(), 1);
    assert_eq!(db.counts().unwrap().deleted_solves, 0);

    // clear_synced_data pulisce tutto tranne le impostazioni del dispositivo
    remote_device_setting.updated_at = NOW;
    db.clear_synced_data().unwrap();
    assert!(!db.has_user_data().unwrap());
    assert_eq!(db.settings().unwrap().get("ui_scale"), Some(&json!(125)));
    assert_eq!(db.settings().unwrap().get("millis"), None);
    assert_eq!(db.meta("sync_cursor").unwrap(), None);
}

/// L'origine della solve (`Input`) si salva, si rilegge, va nel blocco da inviare; il cloud non
/// la conosce ancora, quindi una solve che torna senza non perde quella locale.
#[test]
fn origine_della_solve() {
    let db = Db::open_in_memory().unwrap();
    let sessions = sample();
    db.save_all(&sessions, NOW).unwrap();
    let sid = sessions.current_id();
    let toccata = Solve::new(12_345, Penalty::Ok, "R U", NOW + 1).with_input(Input::Touch);
    db.append_solve(sid, &toccata, NOW + 1).unwrap();

    let riletta = reload(&db);
    let s = riletta.all().iter().flat_map(|s| s.solves()).find(|s| s.id == toccata.id).unwrap();
    assert_eq!(s.input, Input::Touch);

    let batch = db.dirty_batch(500).unwrap();
    let inviata = batch.solves.iter().find(|s| s.id == toccata.id).unwrap().clone();
    assert_eq!(inviata.input, "touch");
    db.clear_dirty(&batch).unwrap();

    // dal cloud senza il campo (JSON di oggi): il commento nuovo arriva, l'origine resta
    let mut dal_cloud: la_store::db::SyncSolve = serde_json::from_value({
        let mut v = serde_json::to_value(&inviata).unwrap();
        v.as_object_mut().unwrap().remove("input");
        v
    })
    .unwrap();
    assert_eq!(dal_cloud.input, "");
    dal_cloud.comment = "dal PC".to_owned();
    dal_cloud.updated_at = NOW + 500;
    let mut pagina = la_store::db::SyncBatch::default();
    pagina.solves.push(dal_cloud.clone());
    assert_eq!(db.apply_remote(&pagina, 20).unwrap(), 1);
    let s = reload(&db).all().iter().flat_map(|s| s.solves()).find(|s| s.id == toccata.id).unwrap().clone();
    assert_eq!((s.comment.as_str(), s.input), ("dal PC", Input::Touch));

    // con il campo, quello del cloud vince come il resto della riga
    dal_cloud.input = "stackmat".to_owned();
    dal_cloud.updated_at = NOW + 600;
    let mut pagina = la_store::db::SyncBatch::default();
    pagina.solves.push(dal_cloud);
    db.apply_remote(&pagina, 21).unwrap();
    let s = reload(&db).all().iter().flat_map(|s| s.solves()).find(|s| s.id == toccata.id).unwrap().clone();
    assert_eq!(s.input, Input::Stackmat);
}
