//! Guscio Tauri di Look Ahead: finestra, comandi dell'interfaccia e tick del timer.
//!
//! Tutta la logica sta in [`core::Core`]; qui ogni comando prende lo stato, chiama un metodo
//! e restituisce il risultato. I comandi girano fuori dal thread della finestra
//! (`#[tauri::command(async)]`): un calcolo lungo non blocca mai l'interfaccia.

pub mod audio;
pub mod avvio;
pub mod core;
pub mod preview;
pub mod scrambles;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tauri::webview::PageLoadEvent;
use tauri::{Emitter, Manager, State};

use crate::core::{AverageDetail, Boot, ChartData, CsImported, ReconView, Restored, GoalForm, GoalView, Space, RoundDefaults, RoundSetup, RoundSummary, RoundView, TrainingInfo, Core, CoreResult, Imported, KeyOut, Patch, ScrambleInfo, SessionInfo, SessionState, TimerOut};
use crate::core::{ChartSeries, ChartStats, Histogram, ProfileCard};
use crate::core::{ActivityView, CompareView, ProfileHead, RangeSpec, RecordsView, SummaryView, TrendView};
use crate::core::{DescribeView, ProfileData, ProfileQuery};

/// Il core, aperto in un thread mentre nasce la finestra (vedi `open_core`): i comandi arrivati
/// prima aspettano che ci sia.
#[derive(Default)]
struct Shared {
    core: Mutex<Option<Core>>,
    opened: Condvar,
}

impl Shared {
    fn put(&self, core: Core) {
        *self.core.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(core);
        self.opened.notify_all();
    }
}

/// L'ascolto dello Stackmat in corso, con la configurazione con cui è partito e l'ultimo stato
/// detto all'interfaccia.
#[derive(Default)]
struct Ears {
    listener: Option<(audio::AudioConfig, audio::Listener)>,
    status: Option<audio::AudioStatus>,
}

type SharedEars = Mutex<Ears>;

/// Come ascoltare lo Stackmat con le impostazioni attuali; `None` se non si deve ascoltare.
fn audio_config(core: &Core) -> Option<audio::AudioConfig> {
    let settings = core.settings();
    core.stackmat_listening().then(|| audio::AudioConfig {
        device: settings.str("stackmat_device").to_owned(),
        protocol: la_stackmat::Protocol::from_name(settings.str("stackmat_protocol")),
        use_header: settings.bool("stackmat_use_header"),
        channel: usize::try_from(settings.int("stackmat_channel")).unwrap_or(0),
    })
}

/// Avvia, ferma o riavvia l'ascolto secondo le impostazioni: all'avvio e dopo ogni modifica.
fn sync_listener(app: &tauri::AppHandle) {
    let wanted = with(&app.state::<Shared>(), |core| audio_config(core));
    let ears = app.state::<SharedEars>();
    let mut ears = ears.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if ears.listener.as_ref().map(|(config, _)| config) == wanted.as_ref() {
        return;
    }
    // lasciar cadere l'ascolto di prima lo ferma
    ears.listener = None;
    if let Some(config) = wanted {
        let handle = app.clone();
        let listener = audio::Listener::start(config.clone(), move |event, local_now| match event {
            audio::AudioEvent::State(state) => {
                let out = with(&handle.state::<Shared>(), |core| core.stackmat_packet(state, local_now));
                if !out.events.is_empty() || out.patch.is_some() {
                    let _ = handle.emit("stackmat", &out);
                }
            }
            audio::AudioEvent::Status(status) => {
                let ears = handle.state::<SharedEars>();
                ears.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).status = Some(status.clone());
                let _ = handle.emit("stackmat_status", &status);
            }
            audio::AudioEvent::Level(level) => {
                let _ = handle.emit("stackmat_level", level);
            }
        });
        ears.listener = Some((config, listener));
    } else {
        ears.status = Some(audio::AudioStatus::off());
        let _ = app.emit("stackmat_status", audio::AudioStatus::off());
    }
}

#[tauri::command(async)]
fn reset_settings(app: tauri::AppHandle, state: State<'_, Shared>) -> CoreResult<SettingsChanged> {
    let out = with(&state, Core::reset_settings).map(|(settings, session)| SettingsChanged { settings, session: Some(session) });
    sync_listener(&app);
    out
}

/// Lo stato dell'ascolto dello Stackmat, per l'indicatore.
#[tauri::command(async)]
fn stackmat_status(ears: State<'_, SharedEars>) -> audio::AudioStatus {
    ears.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).status.clone().unwrap_or_else(audio::AudioStatus::off)
}

/// I dispositivi di ingresso audio tra cui scegliere.
#[tauri::command(async)]
fn audio_devices() -> Vec<String> {
    audio::input_devices()
}

/// DNF senza tempo sullo scramble mostrato.
#[tauri::command(async)]
fn add_dnf(state: State<'_, Shared>) -> CoreResult<Patch> {
    with(&state, Core::add_dnf)
}

fn with<T>(state: &Shared, f: impl FnOnce(&mut Core) -> T) -> T {
    let mut slot = state.core.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    while slot.is_none() {
        slot = state.opened.wait(slot).unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    f(slot.as_mut().expect("core aperto"))
}

/// Tutto quello che serve per disegnare la finestra la prima volta. `now` è l'orologio
/// dell'interfaccia (`performance.now()`, in secondi).
#[tauri::command(async)]
fn boot(state: State<'_, Shared>, now: f64, locale: String) -> Boot {
    avvio::mark("boot_chiesto");
    with(&state, |core| {
        core.sync_clock(now);
        // un errore qui non deve fermare l'avvio: resta la lingua predefinita
        let _ = core.first_run(&locale);
        let boot = core.boot();
        avvio::mark("boot");
        boot
    })
}

/// La pagina ha disegnato il primo contenuto: manda le sue tappe per la cronologia dell'avvio,
/// e da qui parte il lavoro che non serviva al primo disegno.
#[tauri::command(async)]
fn app_ready(app: tauri::AppHandle, marks: Vec<(String, f64)>) {
    for (name, ms) in &marks {
        avvio::mark_at(name, *ms);
    }
    background(&app);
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
fn reorder_sessions(state: State<'_, Shared>, ids: Vec<String>) -> CoreResult<Vec<SessionInfo>> {
    with(&state, |core| core.reorder_sessions(&ids))
}

#[tauri::command(async)]
fn delete_session(state: State<'_, Shared>, id: String) -> CoreResult<SessionState> {
    with(&state, |core| core.delete_session(&id))
}

#[derive(serde::Serialize)]
struct SettingsChanged {
    settings: serde_json::Map<String, Value>,
    session: Option<SessionState>,
}

#[tauri::command(async)]
fn set_setting(app: tauri::AppHandle, state: State<'_, Shared>, key: String, value: Value) -> CoreResult<SettingsChanged> {
    let out = with(&state, |core| core.set_setting(&key, value)).map(|(settings, session)| SettingsChanged { settings, session });
    // metodo di inserimento o impostazioni dello Stackmat cambiati: l'ascolto si adegua
    sync_listener(&app);
    out
}

#[tauri::command(async)]
fn import_legacy(state: State<'_, Shared>) -> CoreResult<Imported> {
    with(&state, Core::import_legacy)
}

#[tauri::command(async)]
fn dismiss_legacy(state: State<'_, Shared>) -> CoreResult<()> {
    with(&state, Core::dismiss_legacy)
}

/// Le solve della sessione aperta che rispettano la ricerca; niente se la ricerca è vuota.
#[tauri::command(async)]
fn search_solves(state: State<'_, Shared>, text: String) -> Option<Vec<usize>> {
    with(&state, |core| core.search(&text))
}

/// I tempi della media `kind` che finisce alla solve in posizione `end`.
#[tauri::command(async)]
fn average_at(state: State<'_, Shared>, kind: String, end: usize) -> CoreResult<AverageDetail> {
    with(&state, |core| core.average_at(&kind, end))
}

/// La vista dell'Algorithm trainer per la sessione aperta; niente nelle sessioni normali.
#[tauri::command(async)]
fn training_info(state: State<'_, Shared>) -> Option<TrainingInfo> {
    with(&state, Core::training_info)
}

/// Cambia i casi da allenare nella sessione aperta.
#[tauri::command(async)]
fn set_training_cases(state: State<'_, Shared>, cases: Vec<String>) -> CoreResult<SessionState> {
    with(&state, |core| core.set_training_cases(&cases))
}

/// I numeri del grafico della sessione aperta.
#[tauri::command(async)]
fn chart_data(state: State<'_, Shared>, kinds: Vec<String>) -> ChartData {
    with(&state, |core| core.chart_data(&kinds))
}

/// Gli stessi numeri per altre sessioni, da mettere a confronto nel grafico grande.
#[tauri::command(async)]
fn chart_compare(state: State<'_, Shared>, ids: Vec<String>, kinds: Vec<String>) -> Vec<ChartSeries> {
    with(&state, |core| core.chart_compare(&ids, &kinds))
}

/// Le statistiche dell'intervallo visibile del grafico (posizioni da `from` a `to`, estremi
/// compresi), per la sessione aperta e per quelle a confronto.
#[tauri::command(async)]
fn chart_stats(state: State<'_, Shared>, ids: Vec<String>, from: usize, to: usize) -> ChartStats {
    with(&state, |core| core.chart_stats(&ids, from, to))
}

/// La distribuzione dei tempi dello stesso intervallo, sulle stesse classi per tutte le sessioni.
#[tauri::command(async)]
fn chart_histogram(state: State<'_, Shared>, ids: Vec<String>, from: usize, to: usize) -> Histogram {
    with(&state, |core| core.chart_histogram(&ids, from, to))
}

// -- profilo e immagine di sfondo ----------------------------------------------------------------

/// Nome, bio e immagine del profilo (l'immagine come data URL).
#[tauri::command(async)]
fn profile_card(state: State<'_, Shared>) -> CoreResult<ProfileCard> {
    with(&state, |core| core.profile_card())
}

#[tauri::command(async)]
fn set_profile_card(state: State<'_, Shared>, name: String, bio: String) -> CoreResult<ProfileCard> {
    with(&state, |core| core.set_profile_card(&name, &bio))
}

/// Cambia l'immagine del profilo (data URL); vuoto = toglila.
#[tauri::command(async)]
fn set_profile_image(state: State<'_, Shared>, data_url: String) -> CoreResult<ProfileCard> {
    with(&state, |core| core.set_profile_image(&data_url))
}

/// L'immagine di sfondo come data URL; vuoto se non c'è.
#[tauri::command(async)]
fn background_image(state: State<'_, Shared>) -> String {
    with(&state, |core| core.background_image())
}

/// Cambia l'immagine di sfondo (data URL); vuoto = toglila. L'impostazione `bg_image` segue.
#[tauri::command(async)]
fn set_background_image(state: State<'_, Shared>, data_url: String) -> CoreResult<String> {
    with(&state, |core| core.set_background_image(&data_url))
}

/// Le immagini che il backup lascia fuori perché troppo grandi, già scritte.
#[tauri::command(async)]
fn backup_left_out(state: State<'_, Shared>) -> Vec<String> {
    with(&state, |core| core.backup_left_out())
}

/// "Il tuo spazio": streak, giornata rispetto al solito, attività.
#[tauri::command(async)]
fn space(state: State<'_, Shared>) -> Space {
    with(&state, |core| core.space())
}

/// Importa le sessioni di un export di csTimer (il testo del file).
#[tauri::command(async)]
fn import_cstimer(state: State<'_, Shared>, text: String) -> CoreResult<CsImported> {
    with(&state, |core| core.import_cstimer(&text))
}

// -- ricostruzione -----------------------------------------------------------------------------

#[tauri::command(async)]
fn recon_info(state: State<'_, Shared>, id: String) -> CoreResult<ReconView> {
    with(&state, |core| core.recon_info(&id))
}

#[derive(serde::Serialize)]
struct ReconSaved {
    patch: Patch,
    info: ReconView,
}

#[tauri::command(async)]
fn set_recon(state: State<'_, Shared>, id: String, text: String) -> CoreResult<ReconSaved> {
    with(&state, |core| core.set_recon(&id, &text)).map(|(patch, info)| ReconSaved { patch, info })
}

/// Gli stati del puzzle durante la ricostruzione, per riprodurla.
#[tauri::command(async)]
fn recon_frames(state: State<'_, Shared>, id: String) -> CoreResult<Vec<preview::Preview>> {
    with(&state, |core| core.recon_frames(&id))
}

/// Il giro di ogni mossa della ricostruzione, per animarla.
#[tauri::command(async)]
fn recon_turns(state: State<'_, Shared>, id: String) -> CoreResult<Vec<Option<preview::Turn>>> {
    with(&state, |core| core.recon_turns(&id))
}

// -- profilo -----------------------------------------------------------------------------------

/// Il Profilo com'è oggi: tutto in una volta (vedi `core/profile_v1.rs`).
#[tauri::command(async)]
fn profile(state: State<'_, Shared>, query: ProfileQuery) -> ProfileData {
    with(&state, |core| core.profile(&query))
}

/// Confronto tra due intervalli di giorni, per il Profilo com'è oggi.
#[tauri::command(async)]
fn profile_compare(state: State<'_, Shared>, event: String, a: (String, String), b: (String, String)) -> CoreResult<(DescribeView, DescribeView)> {
    with(&state, |core| core.v1_profile_compare(&event, (&a.0, &a.1), (&b.0, &b.1)))
}

/// L'intestazione del Profilo: eventi, da quando si cuba e i dati di tutto lo storico.
#[tauri::command(async)]
fn profile_head(state: State<'_, Shared>, event: String) -> ProfileHead {
    with(&state, |core| core.profile_head(&event))
}

/// Il riepilogo di un giorno, una settimana, un mese o un anno.
#[tauri::command(async)]
fn profile_summary(state: State<'_, Shared>, event: String, period: String, start: String) -> SummaryView {
    with(&state, |core| core.profile_summary(&event, &period, &start))
}

#[tauri::command(async)]
fn profile_records(state: State<'_, Shared>, event: String) -> RecordsView {
    with(&state, |core| core.profile_records(&event))
}

#[tauri::command(async)]
fn profile_trend(state: State<'_, Shared>, event: String, group: String) -> TrendView {
    with(&state, |core| core.profile_trend(&event, &group))
}

/// Confronto tra due intervalli di giorni dello stesso evento (estremi compresi).
#[tauri::command(async)]
fn profile_compare_view(state: State<'_, Shared>, event: String, a: RangeSpec, b: RangeSpec) -> CoreResult<CompareView> {
    with(&state, |core| core.profile_compare(&event, &a, &b))
}

/// L'attività di un anno (0 = gli ultimi 12 mesi).
#[tauri::command(async)]
fn profile_activity(state: State<'_, Shared>, event: String, year: i32) -> ActivityView {
    with(&state, |core| core.profile_activity(&event, year))
}

// -- obiettivi ---------------------------------------------------------------------------------

#[tauri::command(async)]
fn goals(state: State<'_, Shared>) -> Vec<GoalView> {
    with(&state, |core| core.goals())
}

#[tauri::command(async)]
fn add_goal(state: State<'_, Shared>, form: GoalForm) -> CoreResult<Vec<GoalView>> {
    with(&state, |core| core.add_goal(&form))
}

#[tauri::command(async)]
fn set_goal_done(state: State<'_, Shared>, id: String, done: bool) -> CoreResult<Vec<GoalView>> {
    with(&state, |core| core.set_goal_done(&id, done))
}

#[tauri::command(async)]
fn archive_goal(state: State<'_, Shared>, id: String) -> CoreResult<Vec<GoalView>> {
    with(&state, |core| core.archive_goal(&id))
}

#[tauri::command(async)]
fn restart_goal(state: State<'_, Shared>, id: String) -> CoreResult<Vec<GoalView>> {
    with(&state, |core| core.restart_goal(&id))
}

#[tauri::command(async)]
fn delete_goal(state: State<'_, Shared>, id: String) -> CoreResult<Vec<GoalView>> {
    with(&state, |core| core.delete_goal(&id))
}

// -- gara --------------------------------------------------------------------------------------

#[tauri::command(async)]
fn round_defaults(state: State<'_, Shared>, event: String) -> CoreResult<RoundDefaults> {
    with(&state, |core| core.round_defaults(&event))
}

#[tauri::command(async)]
fn start_round(state: State<'_, Shared>, setup: RoundSetup) -> CoreResult<RoundView> {
    with(&state, |core| core.start_round(&setup))
}

#[tauri::command(async)]
fn round_manual(state: State<'_, Shared>, text: String) -> CoreResult<RoundView> {
    with(&state, |core| core.round_manual(&text))
}

#[tauri::command(async)]
fn round_dnf(state: State<'_, Shared>) -> CoreResult<RoundView> {
    with(&state, Core::round_dnf)
}

#[tauri::command(async)]
fn round_penalty(state: State<'_, Shared>, penalty: i64) -> CoreResult<RoundView> {
    with(&state, |core| core.round_penalty(penalty))
}

#[derive(serde::Serialize)]
struct RoundStep {
    round: Option<RoundView>,
    /// A turno finito: il risultato, già nello storico.
    result: Option<RoundSummary>,
}

#[tauri::command(async)]
fn round_confirm(state: State<'_, Shared>) -> CoreResult<RoundStep> {
    with(&state, Core::round_confirm).map(|(round, result)| RoundStep { round, result })
}

#[tauri::command(async)]
fn round_extra(state: State<'_, Shared>) -> CoreResult<RoundView> {
    with(&state, Core::round_extra)
}

#[tauri::command(async)]
fn cancel_round(state: State<'_, Shared>) -> CoreResult<()> {
    with(&state, Core::cancel_round)
}

#[tauri::command(async)]
fn round_history(state: State<'_, Shared>) -> CoreResult<Vec<RoundSummary>> {
    with(&state, |core| core.round_history())
}

#[tauri::command(async)]
fn delete_round(state: State<'_, Shared>, id: String) -> CoreResult<Vec<RoundSummary>> {
    with(&state, |core| core.delete_round(&id))
}

/// Scrive il backup di tutti i dati nella cartella Download e ne restituisce il percorso.
#[tauri::command(async)]
fn export_backup(app: tauri::AppHandle, state: State<'_, Shared>) -> CoreResult<String> {
    let text = with(&state, |core| core.export_backup())?;
    let name = format!("lookahead-backup-{}.json", chrono::Local::now().format("%Y-%m-%d"));
    save_download(app, name, text.into_bytes())
}

/// Rimette i dati di un backup (il testo del file scelto).
#[tauri::command(async)]
fn restore_backup(app: tauri::AppHandle, state: State<'_, Shared>, text: String) -> CoreResult<Restored> {
    let out = with(&state, |core| core.restore_backup(&text));
    sync_listener(&app);
    out
}

/// Salva un file nella cartella Download (il foglio della gara in PNG) e ne restituisce il
/// percorso. Il nome viene ripulito: niente cartelle, solo lettere, cifre, spazi, `-`, `_`, `.`.
#[tauri::command(async)]
fn save_download(app: tauri::AppHandle, name: String, bytes: Vec<u8>) -> CoreResult<String> {
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect();
    let clean = clean.trim_matches(['.', ' ']).to_owned();
    if clean.is_empty() {
        return Err("nome del file non valido".to_owned());
    }
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let (stem, extension) = clean.rsplit_once('.').unwrap_or((&clean, "png"));
    // mai sovrascrivere: "nome (2).png"
    let mut path = dir.join(format!("{stem}.{extension}"));
    let mut copy = 1;
    while path.exists() {
        copy += 1;
        path = dir.join(format!("{stem} ({copy}).{extension}"));
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

/// La forma di un modello ad adesivi (una volta per tipo di puzzle); niente per Square-1 e Clock.
#[tauri::command(async)]
fn puzzle_model(puzzle: String) -> Option<preview::Model> {
    la_puzzles::Puzzle::from_name(&puzzle).and_then(preview::model)
}

/// Lo stato del puzzle dopo uno scramble, da disegnare.
#[tauri::command(async)]
fn puzzle_preview(puzzle: String, scramble: String) -> CoreResult<preview::Preview> {
    let kind = la_puzzles::Puzzle::from_name(&puzzle).ok_or("puzzle sconosciuto")?;
    Ok(preview::preview(kind, &scramble))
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

/// Apre i dati mentre la finestra nasce: il thread principale resta libero di servire la pagina
/// alla WebView, che altrimenti aspetterebbe anche lei.
fn open_core(app: tauri::AppHandle, path: PathBuf) {
    avvio::mark("core_inizio");
    let notify = app.clone();
    // lo scramble che mancava all'avvio (nessuno salvato): appena c'è va all'interfaccia
    let listener: scrambles::Listener = Arc::new(move |channel: &str| {
        if let Some(info) = with(&notify.state::<Shared>(), |core| core.scramble_ready(channel)) {
            let _ = notify.emit("scramble", &info);
        }
    });
    match Core::open_with(&path, legacy_dir(), Some(listener)) {
        Ok(core) => app.state::<Shared>().put(core),
        // senza dati l'app non può partire: come quando si aprivano in `setup`
        Err(error) => {
            eprintln!("errore durante l'avvio di Look Ahead: {error}");
            std::process::exit(1);
        }
    }
    avvio::mark("core_fine");
    // se la pagina non dice mai di aver disegnato, il lavoro di fondo parte lo stesso
    thread::sleep(Duration::from_secs(3));
    background(&app);
}

/// Il lavoro che non serve al primo disegno, una volta sola: rifornimento della scorta degli
/// scramble e ascolto dello Stackmat. Su un PC lento toglierebbe tempo alla WebView.
fn background(app: &tauri::AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    with(&app.state::<Shared>(), Core::startup_done);
    sync_listener(app);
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
    avvio::mark("main");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // qui la finestra c'è già (Tauri la crea prima di `setup`)
            avvio::mark("setup");
            app.manage(Shared::default());
            app.manage(SharedEars::default());
            let (handle, path) = (app.handle().clone(), data_dir(app).join("lookahead.db"));
            thread::Builder::new().name("apertura".to_owned()).spawn(move || open_core(handle, path))?;
            start_ticker(app.handle().clone());
            Ok(())
        })
        .on_page_load(|_, payload| {
            avvio::mark(match payload.event() {
                PageLoadEvent::Started => "pagina_inizio",
                PageLoadEvent::Finished => "pagina_fine",
            })
        })
        .invoke_handler(tauri::generate_handler![
            boot,
            app_ready,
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
            dismiss_legacy,
            puzzle_model,
            puzzle_preview,
            search_solves,
            average_at,
            training_info,
            set_training_cases,
            stackmat_status,
            audio_devices,
            add_dnf,
            round_defaults,
            start_round,
            round_manual,
            round_dnf,
            round_penalty,
            round_confirm,
            round_extra,
            cancel_round,
            round_history,
            delete_round,
            save_download,
            chart_data,
            chart_compare,
            chart_stats,
            chart_histogram,
            profile_card,
            set_profile_card,
            set_profile_image,
            background_image,
            set_background_image,
            backup_left_out,
            space,
            import_cstimer,
            goals,
            add_goal,
            set_goal_done,
            archive_goal,
            restart_goal,
            delete_goal,
            profile_head,
            profile_summary,
            profile_records,
            profile_trend,
            profile_compare_view,
            profile,
            profile_compare,
            profile_activity,
            recon_info,
            set_recon,
            recon_frames,
            recon_turns,
            export_backup,
            restore_backup,
            reset_settings,
            reorder_sessions
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let state = window.state::<Shared>();
                with(&state, |core| core.shutdown());
                window.state::<SharedEars>().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).listener = None;
            }
        })
        .run(tauri::generate_context!())
        .expect("errore durante l'avvio di Look Ahead");
}
