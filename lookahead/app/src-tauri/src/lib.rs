//! Guscio Tauri di Look Ahead: finestra, comandi dell'interfaccia e tick del timer.
//!
//! Tutta la logica sta in [`core::Core`]; qui ogni comando prende lo stato, chiama un metodo
//! e restituisce il risultato. I comandi girano fuori dal thread della finestra
//! (`#[tauri::command(async)]`): un calcolo lungo non blocca mai l'interfaccia.

pub mod core;
pub mod scrambles;

use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tauri::{Emitter, Manager, State};

use crate::core::{Boot, Core, CoreResult, Imported, KeyOut, Patch, ScrambleInfo, SessionInfo, SessionState, TimerOut};

type Shared = Mutex<Core>;

fn with<T>(state: &State<'_, Shared>, f: impl FnOnce(&mut Core) -> T) -> T {
    f(&mut state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// Tutto quello che serve per disegnare la finestra la prima volta. `now` è l'orologio
/// dell'interfaccia (`performance.now()`, in secondi).
#[tauri::command(async)]
fn boot(state: State<'_, Shared>, now: f64) -> Boot {
    with(&state, |core| {
        core.sync_clock(now);
        core.boot()
    })
}

/// Un tasto premuto o rilasciato; `t` è l'istante dell'evento sull'orologio dell'interfaccia.
#[tauri::command(async)]
fn timer_key(state: State<'_, Shared>, down: bool, key: u32, space: bool, t: f64) -> KeyOut {
    with(&state, |core| core.key(down, key, space, t))
}

#[tauri::command(async)]
fn timer_cancel(state: State<'_, Shared>) -> KeyOut {
    with(&state, Core::cancel)
}

#[tauri::command(async)]
fn timer_blur(state: State<'_, Shared>) -> KeyOut {
    with(&state, Core::blur)
}

#[tauri::command(async)]
fn manual_entry(state: State<'_, Shared>, text: String) -> CoreResult<Patch> {
    with(&state, |core| core.manual_entry(&text))
}

#[tauri::command(async)]
fn set_penalty(state: State<'_, Shared>, id: String, penalty: i64) -> CoreResult<Patch> {
    with(&state, |core| core.set_penalty(&id, penalty))
}

#[tauri::command(async)]
fn set_comment(state: State<'_, Shared>, id: String, comment: String) -> CoreResult<Patch> {
    with(&state, |core| core.set_comment(&id, &comment))
}

#[tauri::command(async)]
fn delete_solve(state: State<'_, Shared>, id: String) -> CoreResult<Patch> {
    with(&state, |core| core.delete_solve(&id))
}

#[tauri::command(async)]
fn undo_delete(state: State<'_, Shared>) -> CoreResult<Option<SessionState>> {
    with(&state, Core::undo_delete)
}

#[tauri::command(async)]
fn redo_delete(state: State<'_, Shared>) -> CoreResult<Option<SessionState>> {
    with(&state, Core::redo_delete)
}

#[tauri::command(async)]
fn next_scramble(state: State<'_, Shared>) -> CoreResult<ScrambleInfo> {
    with(&state, Core::next_scramble)
}

#[tauri::command(async)]
fn previous_scramble(state: State<'_, Shared>) -> CoreResult<ScrambleInfo> {
    with(&state, Core::previous_scramble)
}

#[tauri::command(async)]
fn session_list(state: State<'_, Shared>) -> Vec<SessionInfo> {
    with(&state, |core| core.session_list())
}

#[tauri::command(async)]
fn select_session(state: State<'_, Shared>, id: String) -> CoreResult<SessionState> {
    with(&state, |core| core.select_session(&id))
}

#[tauri::command(async)]
fn select_event(state: State<'_, Shared>, event: String) -> CoreResult<SessionState> {
    with(&state, |core| core.select_event(&event))
}

#[tauri::command(async)]
fn new_session(state: State<'_, Shared>, event: Option<String>, name: Option<String>) -> CoreResult<SessionState> {
    with(&state, |core| core.new_session(event.as_deref(), name.as_deref()))
}

#[tauri::command(async)]
fn open_training(state: State<'_, Shared>, set: String) -> CoreResult<SessionState> {
    with(&state, |core| core.open_training(&set))
}

#[tauri::command(async)]
fn rename_session(state: State<'_, Shared>, id: String, name: String) -> CoreResult<Vec<SessionInfo>> {
    with(&state, |core| core.rename_session(&id, &name))
}

#[tauri::command(async)]
fn delete_session(state: State<'_, Shared>, id: String) -> CoreResult<SessionState> {
    with(&state, |core| core.delete_session(&id))
}

#[derive(serde::Serialize)]
struct SettingsChanged {
    settings: serde_json::Map<String, Value>,
    session: SessionState,
}

#[tauri::command(async)]
fn set_setting(state: State<'_, Shared>, key: String, value: Value) -> CoreResult<SettingsChanged> {
    with(&state, |core| core.set_setting(&key, value)).map(|(settings, session)| SettingsChanged { settings, session })
}

#[tauri::command(async)]
fn import_legacy(state: State<'_, Shared>) -> CoreResult<Imported> {
    with(&state, Core::import_legacy)
}

#[tauri::command(async)]
fn dismiss_legacy(state: State<'_, Shared>) -> CoreResult<()> {
    with(&state, Core::dismiss_legacy)
}

/// La cartella dei dati: quella dell'app, o `LOOKAHEAD_DATA_DIR` (prove e test).
fn data_dir(app: &tauri::App) -> PathBuf {
    match std::env::var_os("LOOKAHEAD_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir().expect("cartella dei dati dell'app"),
    }
}

/// La cartella dell'app Python, che si legge soltanto: `%APPDATA%\LookAhead`, o
/// `LOOKAHEAD_LEGACY_DIR`.
fn legacy_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("LOOKAHEAD_LEGACY_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("APPDATA")?).join("LookAhead"),
    };
    dir.is_dir().then_some(dir)
}

/// Mentre il tempo scorre aggiorna le cifre: manda all'interfaccia solo ciò che cambia.
fn start_ticker(app: tauri::AppHandle) {
    thread::Builder::new()
        .name("tick".to_owned())
        .spawn(move || {
            let mut last: Option<TimerOut> = None;
            loop {
                let events = {
                    let state = app.state::<Shared>();
                    with(&state, Core::tick)
                };
                let Some(events) = events else {
                    last = None;
                    thread::sleep(Duration::from_millis(30));
                    continue;
                };
                let fresh: Vec<TimerOut> = events
                    .into_iter()
                    .filter(|e| {
                        let display = matches!(e, TimerOut::Display { .. });
                        let same = display && last.as_ref() == Some(e);
                        if display {
                            last = Some(e.clone());
                        }
                        !same
                    })
                    .collect();
                if !fresh.is_empty() && app.emit("timer", &fresh).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(8));
            }
        })
        .expect("thread del tick");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let core = Core::open(&data_dir(app).join("lookahead.db"), legacy_dir())?;
            app.manage(Mutex::new(core));
            start_ticker(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot,
            timer_key,
            timer_cancel,
            timer_blur,
            manual_entry,
            set_penalty,
            set_comment,
            delete_solve,
            undo_delete,
            redo_delete,
            next_scramble,
            previous_scramble,
            session_list,
            select_session,
            select_event,
            new_session,
            open_training,
            rename_session,
            delete_session,
            set_setting,
            import_legacy,
            dismiss_legacy
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let state = window.state::<Shared>();
                with(&state, |core| core.shutdown());
            }
        })
        .run(tauri::generate_context!())
        .expect("errore durante l'avvio di Look Ahead");
}
