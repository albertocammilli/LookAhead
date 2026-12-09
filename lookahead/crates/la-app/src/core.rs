//! Lo stato dell'app e le sue operazioni, senza nulla di Tauri: sessioni, impostazioni, timer,
//! scramble e database. I comandi dell'interfaccia (`lib.rs`) sono involucri sottili attorno a
//! questo, così tutto si prova con dei test normali.
//!
//! L'interfaccia non fa conti: riceve righe già pronte (tempo, medie, etichette) e, dopo ogni
//! modifica, solo la parte della lista che è cambiata ([`Patch`]).

mod backup;
mod chart;
mod competition;
mod goals;
mod images;
mod personal;
pub mod profile;
mod profile_page;
mod profile_v1;
mod space;
mod training;

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

pub use backup::Restored;
pub use chart::{ChartSeries, ChartStats, CompareChoice, FULL_LINES, FullSeries, HistMarker, HistSeries, Histogram, StatsRow};
pub use personal::{AlgItem, ProfileCard, ProfileDoc, SHOWCASE_MAX, ShowcaseItem, wca_id, wca_url};
pub use profile_page::{AlgView, PROFILE_WEEKS, ProfileDay, ProfilePage, ProfileStreak, ShowcaseView};
pub use competition::{AttemptView, NeededView, PendingView, RoundDefaults, RoundSetup, RoundSummary, RoundView};
pub use goals::{GoalForm, GoalView};
pub use profile_v1::{DescribeView, ProfileData, ProfileQuery};
pub use profile::{ActivityView, Bars, CompareView, HistView, InsightCardGroup, InsightItem, InsightsView, PeriodPoint, ProfileHead, RangeSpec, RangeView, RecordHistory, RecordsView, SubXCompare, SummaryView, Tile, TimeSeriesView, TrendView};
pub use space::Space;
pub use training::{CaseGroup, CaseItem, CaseSub, TrainingInfo};

use la_core::analysis::SessionRef;
use la_core::competition::Needed;
use la_core::events::{self, Event, EventScoring};
use la_core::model::{Input, Lang, Session, SessionId, SessionKind, Sessions, Solve, Training};
use la_core::progress::{Hit, HitPeriod, record_hits};
use la_core::search;
use la_core::settings::Settings;
use la_core::stats::{Kind, SessionStats, best_values, needed_for_pb, next_bpa_wpa, pb_indices, ranks_of, trim_count};
use la_core::timefmt::{IntUnit, format_ms, format_solve_for, format_span, format_value_for, parse_manual, round_avg, truncate};
use la_core::timer::{Method, Timer, TimerConfig, TimerEvent, TimerState};
use la_core::undo::{DeletedSolve, UndoStack};
use la_core::{Ms, PLUS2_MS, Penalty, Val};
use la_puzzles::cases::{self, Extraction};
use la_scramble::SystemRng;
use la_store::db::{Db, DbError};
use la_store::legacy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::scrambles::{self, Scrambles};

/// Chiave di `meta` con lo scramble mostrato e la scorta degli eventi: valori del dispositivo,
/// come `scrambles.json` dell'app Python.
const SCRAMBLES_KEY: &str = "scrambles";

/// Errore mostrato all'interfaccia: un testo.
pub type CoreResult<T> = Result<T, String>;

fn db_err(e: DbError) -> String {
    e.to_string()
}

// -- quello che vede l'interfaccia -----------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct EventInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub puzzle: &'static str,
    pub wca: bool,
    pub blind: bool,
    /// `time` (millisecondi) o `moves` (mosse OBTM per l'FMC).
    pub scoring: &'static str,
    pub hint: &'static str,
    pub training: &'static [&'static str],
}

impl EventInfo {
    fn of(e: &'static Event) -> EventInfo {
        EventInfo {
            id: e.id,
            name: e.name,
            short: e.short_name(),
            puzzle: e.puzzle,
            wca: e.wca,
            blind: e.blind,
            scoring: match e.scoring {
                EventScoring::Time => "time",
                EventScoring::Moves => "moves",
            },
            hint: e.hint,
            training: e.training,
        }
    }
}

/// Esito del controllo in diretta di una soluzione FMC scritta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FmcCheckView {
    pub moves: usize,
    pub solved: bool,
    pub over_limit: bool,
    pub empty: bool,
    pub error: String,
    pub preview: Option<crate::preview::Preview>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub event: String,
    pub kind: &'static str,
    pub count: usize,
    /// Vero se la sessione è stata creata sull'app mobile.
    pub mobile: bool,
}

/// Una riga della lista dei tempi.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Row {
    pub id: String,
    /// Tempo finale con la penalità: `12.34`, `14.34+`, `DNF`.
    pub time: String,
    /// Tempo del timer, senza penalità (vuoto in un DNF senza tempo).
    pub raw: String,
    /// 0, 2000 (+2) o -1 (DNF).
    pub pen: i64,
    pub date: i64,
    pub ao5: String,
    pub ao12: String,
    pub scramble: String,
    pub comment: String,
    pub case: String,
    /// Nome corto del caso, per la lista.
    pub case_label: String,
    pub recon: String,
    /// Record progressivo della sessione: il singolo, la ao5 e la ao12 che finiscono qui.
    pub pb: bool,
    pub pb5: bool,
    pub pb12: bool,
}

/// Posizioni nella classifica dei record (1 = PB, 2 = PB2...): per ogni statistica le solve
/// in classifica, come coppie (posizione della solve, posto). Sono poche: stanno a parte
/// perché un record nuovo sposta anche le righe vecchie.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Ranks {
    pub single: Vec<(usize, u32)>,
    pub ao5: Vec<(usize, u32)>,
    pub ao12: Vec<(usize, u32)>,
    /// Classifica tra tutte le sessioni normali dell'evento (1 = PB, 2 = PB2...).
    /// Uguale a `single`/`ao5`/`ao12` quando `session_only` è falso.
    pub global_single: Vec<(usize, u32)>,
    pub global_ao5: Vec<(usize, u32)>,
    pub global_ao12: Vec<(usize, u32)>,
    /// La classifica è della sola sessione aperta ("solo i record della sessione"): i posti
    /// sono record della sessione, non di sempre.
    pub session_only: bool,
    /// Le solve della sessione che hanno il record di sempre dell'evento (tra tutte le sue
    /// sessioni normali) per singolo, ao5 e ao12: le pastiglie d'oro pieno.
    pub ever: [Option<usize>; 3],
}

/// Migliore (BPA) e peggiore (WPA) media possibile al prossimo risultato e soglia PB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextAverageInfo {
    pub kind: String,
    pub bpa: String,
    pub wpa: String,
    pub pb_possible: bool,
    pub pb_guaranteed: bool,
    pub pb_needed: Option<String>,
    /// Vero se può battere solo il PB della sessione aperta e non quello di sempre dell'evento.
    pub pb_session_only: bool,
}

/// I numeri del grafico della sessione: tempi in millisecondi, `None` dove non c'è un valore
/// (DNF, o media che non esiste ancora).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ChartData {
    pub single: Vec<Option<i64>>,
    /// Le medie chieste: nome e serie.
    pub averages: Vec<(String, Vec<Option<i64>>)>,
    /// Posizioni dei DNF e dei record progressivi del singolo.
    pub dnf: Vec<usize>,
    pub pb: Vec<usize>,
    /// Data di ogni solve (millisecondi dall'epoca Unix).
    pub dates: Vec<i64>,
}

/// Quello che si ricava dalla ricostruzione di una solve.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ReconView {
    /// Il puzzle ha una notazione per le ricostruzioni (Clock no).
    pub available: bool,
    pub text: String,
    /// Mosse in STM e mosse al secondo.
    pub stm: usize,
    pub tps: String,
    /// Il tempo della solve senza penalità, in millisecondi (0 = nessuno): quello dei TPS e
    /// della riproduzione a velocità 1×.
    pub ms: i64,
    /// Per ogni riga con delle mosse: il commento dopo `//` e le sue mosse.
    pub lines: Vec<(String, usize)>,
    /// Le mosse risolvono lo scramble.
    pub solved: bool,
    /// Vuoto se la ricostruzione si legge.
    pub error: String,
    pub moves: Vec<String>,
    /// Modello del puzzle, per la riproduzione.
    pub puzzle: &'static str,
}

/// Un tempo di una media, nella finestra "tempi di una media".
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AverageRow {
    pub index: usize,
    pub id: String,
    pub time: String,
    pub scramble: String,
    /// Escluso dal conto (il migliore e il peggiore delle aoN).
    pub excluded: bool,
    /// `best`, `worst` o niente.
    pub tag: &'static str,
}

/// Una media con i tempi che la compongono.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AverageDetail {
    pub kind: String,
    pub value: String,
    /// Prima e ultima solve (posizioni da 0).
    pub first: usize,
    pub last: usize,
    /// Tempi esclusi per lato (0 nelle medie semplici).
    pub trimmed: usize,
    pub best: String,
    pub worst: String,
    pub sigma: String,
    pub rows: Vec<AverageRow>,
    /// Tutto in testo, da copiare.
    pub text: String,
}

/// Una riga della tabella delle statistiche.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StatRow {
    /// `single`, `mo3`, `ao5`...
    pub kind: String,
    pub current: String,
    pub best: String,
    /// Posizione della solve (o dell'ultima solve della media) migliore.
    pub best_at: Option<usize>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Summary {
    pub count: usize,
    /// Solve senza DNF.
    pub solved: usize,
    pub mean: String,
    /// Tempo passato a risolvere: somma dei tempi del timer (DNF compresi, senza i +2).
    pub span: String,
}

/// La sessione aperta, per intero.
#[derive(Clone, Debug, Serialize)]
pub struct SessionState {
    pub info: SessionInfo,
    pub rows: Vec<Row>,
    pub stats: Vec<StatRow>,
    pub summary: Summary,
    pub ranks: Ranks,
    pub scramble: ScrambleInfo,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Quello che è cambiato dopo una modifica: le righe da `from` in poi sostituiscono la coda
/// della lista.
#[derive(Clone, Debug, Serialize)]
pub struct Patch {
    pub from: usize,
    pub rows: Vec<Row>,
    pub count: usize,
    pub stats: Vec<StatRow>,
    pub summary: Summary,
    pub ranks: Ranks,
    pub scramble: ScrambleInfo,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Testo e colore del tempo a riposo.
    pub display: Display,
    /// Record fatti con la solve appena aggiunta: una riga per notifica.
    pub records: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Display {
    pub text: String,
    pub tone: &'static str,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ScrambleInfo {
    pub text: String,
    /// Caso dell'allenamento a cui porta lo scramble (vuoto nelle sessioni normali).
    pub case: String,
    pub case_name: String,
    /// Disegno del caso (vedi `core::training`) e come impaginarlo: vista, lato, giri di lati.
    pub case_cells: String,
    pub case_view: &'static str,
    pub case_size: usize,
    pub case_rings: usize,
    /// Nell'allenamento: le facce del cubo (URFDLB) che colorano le facce del modello, secondo
    /// i colori con cui si tiene il cubo. Vuoto nelle sessioni normali.
    pub faces: String,
    pub has_previous: bool,
}

/// Un evento del timer per l'interfaccia.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TimerOut {
    Display { text: String, tone: &'static str },
    State { state: &'static str },
    Started,
    Alert { seconds: u8 },
    /// Inserimento manuale con ispezione: penalità (codice) da applicare al tempo scritto.
    InspectionDone { penalty: i64 },
    StackmatLost,
    StackmatRejected { time: String },
    /// Il timer è passato allo Stackmat (o è tornato alla barra): solo a timer fermo.
    StackmatLive { live: bool },
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct KeyOut {
    pub handled: bool,
    pub events: Vec<TimerOut>,
    /// Presente quando il tasto ha chiuso una solve.
    pub patch: Option<Patch>,
    /// In gara: il turno com'è adesso (il tempo appena fermato è un tentativo da confermare).
    pub round: Option<RoundView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Boot {
    pub name: &'static str,
    pub version: &'static str,
    pub settings: serde_json::Map<String, Value>,
    pub events: Vec<EventInfo>,
    pub sessions: Vec<SessionInfo>,
    pub session: SessionState,
    pub display: Display,
    /// Dati dell'app Python trovati sul PC e non ancora importati.
    pub legacy: Option<LegacyFound>,
    /// In questo momento i tempi arrivano da uno Stackmat.
    pub stackmat_live: bool,
    /// Il turno di gara in corso.
    pub round: Option<RoundView>,
    /// Primo avvio: nessuna solve e benvenuto non ancora visto.
    pub welcome: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct LegacyFound {
    pub sessions: usize,
    pub solves: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Imported {
    pub sessions: usize,
    pub solves: usize,
    /// Obiettivi portati da `personal.json`.
    pub goals: usize,
    /// Nome, bio o immagine del profilo portati (solo dove qui erano vuoti).
    pub profile: bool,
    /// Immagini (profilo, sfondo) che non si sono potute portare, con il motivo.
    pub left_out: Vec<String>,
    pub boot: Boot,
}

/// Il risultato dell'import da csTimer.
#[derive(Clone, Debug, Serialize)]
pub struct CsImported {
    pub sessions: usize,
    pub solves: usize,
    /// Sessioni saltate perché di eventi che l'app non ha: nome e tipo di scramble.
    pub skipped: Vec<String>,
    pub boot: Boot,
}

// -- stato ---------------------------------------------------------------------------------------

/// Le impostazioni che cambiano i testi della lista, delle statistiche o della classifica.
const LIST_KEYS: [&str; 9] = [
    "millis",
    "decimal_sep",
    "stats_averages",
    "timer_averages",
    "language",
    "pb_rank_max",
    "notify_session_only",
    "training_top",
    "training_front",
];

/// Lo scramble mostrato e quelli di prima.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    channel: String,
    text: String,
    case: String,
    /// Scramble già passati, dal più vecchio: "Precedente" torna indietro di uno.
    history: Vec<(String, String)>,
    /// Quelli da cui si è tornati indietro: "Prossimo" li riprende prima di chiederne di nuovi.
    ahead: Vec<(String, String)>,
}

/// Quello che si salva degli scramble: per quale sessione era lo scramble mostrato, e la scorta.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedScrambles {
    session: String,
    shown: Shown,
    stock: std::collections::BTreeMap<String, Vec<String>>,
}

pub struct Core {
    db: Db,
    sessions: Sessions,
    settings: Settings,
    undo: UndoStack,
    timer: Timer,
    scrambles: Scrambles,
    shown: Shown,
    /// Casi rimasti del giro nell'allenamento ("tutti prima di ripetere").
    deck: Vec<String>,
    /// Disegni dei casi già calcolati.
    drawings: HashMap<String, String>,
    /// Arriva il segnale di uno Stackmat, e l'ultimo stato detto all'interfaccia.
    stackmat_live: bool,
    stackmat_told: bool,
    /// Il turno di gara in corso.
    round: Option<competition::ActiveRound>,
    /// Gli obiettivi, dal più vecchio.
    goals: Vec<la_core::goals::Goal>,
    /// La cartella del database (niente con il database in memoria).
    data_dir: Option<std::path::PathBuf>,
    /// Penalità dell'ispezione da applicare al prossimo tempo scritto a mano.
    manual_penalty: Penalty,
    /// L'orologio dell'interfaccia (secondi) all'ultimo evento, e quando è arrivato.
    clock: Option<(f64, Instant)>,
    /// Cartella dei dati dell'app Python, se c'è.
    legacy_dir: Option<std::path::PathBuf>,
    /// Immagine del profilo e di sfondo: file accanto al database.
    images: images::Images,
    /// Vero sull'app mobile (`la-mobile`), falso sul PC.
    mobile_device: bool,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Core {
    /// Apre il database (creandolo al primo avvio) e prepara il primo scramble.
    pub fn open(db_path: &Path, legacy_dir: Option<std::path::PathBuf>) -> CoreResult<Core> {
        Core::open_with(db_path, legacy_dir, None)
    }

    /// Come [`Core::open`], per l'avvio dell'app: con `listener` non aspetta mai i risolutori.
    /// Il primo scramble è quello salvato alla chiusura; se non c'è, lo scramble resta vuoto,
    /// `listener` sente quando ne arriva uno e allora [`Core::scramble_ready`] lo mostra. Anche
    /// il rifornimento della scorta aspetta, fino a [`Core::startup_done`].
    pub fn open_with(db_path: &Path, legacy_dir: Option<std::path::PathBuf>, listener: Option<scrambles::Listener>) -> CoreResult<Core> {
        if let Some(dir) = db_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut core = Core::build(Db::open(db_path).map_err(db_err)?, legacy_dir, listener)?;
        core.data_dir = db_path.parent().map(Path::to_path_buf);
        if let Some(dir) = &core.data_dir {
            core.images = images::Images::in_dir(dir);
            core.settle_background()?;
        }
        Ok(core)
    }

    pub fn with_db(db: Db, legacy_dir: Option<std::path::PathBuf>) -> CoreResult<Core> {
        Core::build(db, legacy_dir, None)
    }

    fn build(db: Db, legacy_dir: Option<std::path::PathBuf>, listener: Option<scrambles::Listener>) -> CoreResult<Core> {
        let saved_settings = db.settings().map_err(db_err)?;
        let mut settings = Settings::from_saved(&saved_settings);
        // Migrazione una tantum per i database già importati dall'app Python dove `training_top`
        // era rimasto al vecchio predefinito ("white"/"green", versione 3): porta al nuovo
        // predefinito ("yellow"/"green") lasciando comunque libera ogni scelta successiva.
        if db.meta("training_orientation_default_v4").map_err(db_err)?.is_none() {
            let ver = saved_settings
                .get("training_orientation_version")
                .and_then(Value::as_i64)
                .unwrap_or(3);
            if ver <= 3
                && saved_settings.get("training_top").and_then(Value::as_str) == Some("white")
                && saved_settings.get("training_front").and_then(Value::as_str).is_none_or(|f| f == "green")
            {
                let now = now_ms();
                if settings.set("training_top", Value::from("yellow")) {
                    db.set_setting("training_top", settings.get("training_top"), now).map_err(db_err)?;
                }
                if settings.set("training_front", Value::from("green")) {
                    db.set_setting("training_front", settings.get("training_front"), now).map_err(db_err)?;
                }
            }
            db.set_meta("training_orientation_default_v4", "1").map_err(db_err)?;
        }
        let sessions = db.load_sessions(settings.lang(), settings.bool("millis"), now_ms()).map_err(db_err)?;
        let timer = Timer::new(settings.timer_config(false));
        let mut core = Core {
            db,
            sessions,
            settings,
            undo: UndoStack::new(),
            timer,
            scrambles: Scrambles::start(),
            shown: Shown::default(),
            deck: Vec::new(),
            drawings: HashMap::new(),
            stackmat_live: false,
            stackmat_told: false,
            round: None,
            goals: Vec::new(),
            data_dir: None,
            manual_penalty: Penalty::Ok,
            clock: None,
            legacy_dir,
            images: images::Images::in_memory(),
            mobile_device: false,
        };
        core.load_goals()?;
        core.configure_timer();
        let wait = listener.is_none();
        if let Some(listener) = listener {
            core.scrambles.set_listener(listener);
        }
        core.first_scramble(wait);
        core.refresh_idle_text();
        core.timer.take_events();
        Ok(core)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn timer_state(&self) -> TimerState {
        self.timer.state()
    }

    /// Accesso al database locale (per la sincronizzazione e il controllo account).
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Indica se questo `Core` gira sull'app mobile (`true`) o sul PC (`false`).
    pub fn set_mobile_device(&mut self, mobile: bool) {
        self.mobile_device = mobile;
    }

    /// Vero se l'impostazione `separate_mobile_sessions` impedisce nuove solve nella sessione
    /// aperta da questo dispositivo (sessione del PC su telefono o viceversa). Le gare restano libere.
    pub fn solve_blocked(&self) -> bool {
        self.round.is_none()
            && self.settings.bool("separate_mobile_sessions")
            && self.session().mobile != self.mobile_device
    }

    /// Messaggio localizzato quando nuove solve nella sessione aperta sono bloccate.
    pub fn solve_blocked_message(&self) -> String {
        if self.mobile_device {
            self.tr(
                "Sessione del PC: passa a una sessione mobile per fare nuove solve.",
                "Desktop session: switch to a mobile session to record new solves.",
            )
            .to_owned()
        } else {
            self.tr(
                "Sessione mobile: passa a una sessione PC per fare nuove solve.",
                "Mobile session: switch to a desktop session to record new solves.",
            )
            .to_owned()
        }
    }

    /// Imposta nome e origine mobile della sessione segnaposto in memoria (quando il database non
    /// ha ancora sessioni salvate), senza scrivere una sessione vuota su disco.
    pub fn prepare_mobile_placeholder(&mut self, name: &str) {
        if self.sessions.all().len() == 1 && self.session().solves().is_empty() {
            let s = self.sessions.current_mut();
            s.name = name.to_owned();
            s.mobile = true;
        }
    }

    /// La sessione normale creata su mobile usata più di recente per `event` (escludendo
    /// opzionalmente `exclude`), se esiste.
    pub fn mobile_session_for_event(&self, event: &str, exclude: Option<&str>) -> Option<String> {
        let exclude = exclude.and_then(|id| Uuid::parse_str(id).ok());
        self.sessions
            .session_for_event_origin(event, SessionKind::Normal, None, true, exclude)
            .map(|s| s.id.to_string())
    }

    /// Apre la sessione normale usata più di recente per `event` che appartiene a questo
    /// dispositivo (`mobile_device`), oppure ne crea una nuova (con `default_name` se dato).
    pub fn select_origin_session(&mut self, event: &str, default_name: Option<&str>) -> CoreResult<SessionState> {
        self.idle()?;
        let event = events::find_event(event).ok_or_else(|| self.tr("evento sconosciuto", "unknown event").to_owned())?.id;
        match self.sessions.session_for_event_origin(event, SessionKind::Normal, None, self.mobile_device, None).map(|s| s.id) {
            Some(id) => self.open_session(id)?,
            None => self.create_session(event, default_name, SessionKind::Normal, Training::default())?,
        }
        Ok(self.session_state())
    }

    /// Scrive una copia di sicurezza JSON accanto al database (es. prima di cambiare account).
    pub fn save_safety_backup(&self, prefix: &str) -> CoreResult<String> {
        let Some(dir) = &self.data_dir else { return Ok(String::new()) };
        let path = dir.join(format!("{prefix}-{}.json", now_ms()));
        std::fs::write(&path, self.export_backup()?).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Salva una copia di sicurezza dei dati presenti prima di accedere a un account e ne
    /// memorizza il nome in `meta.pre_login_backup`, così all'uscita o all'eliminazione
    /// dell'account l'utente può scegliere di ripristinarla.
    pub fn save_pre_login_backup(&self) -> CoreResult<String> {
        let Some(dir) = &self.data_dir else { return Ok(String::new()) };
        let name = format!("prima-dell-accesso-{}.json", now_ms());
        let path = dir.join(&name);
        std::fs::write(&path, self.export_backup()?).map_err(|e| e.to_string())?;
        self.db.set_meta("pre_login_backup", &name).map_err(db_err)?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Vero se esiste una copia locale salvata prima dell'accesso pronta da ripristinare.
    pub fn has_pre_login_backup(&self) -> bool {
        let Some(dir) = &self.data_dir else { return false };
        let Ok(Some(name)) = self.db.meta("pre_login_backup") else { return false };
        !name.is_empty() && dir.join(name).is_file()
    }

    /// Ripristina la copia locale salvata prima dell'accesso e scollega il dispositivo dall'account.
    pub fn restore_pre_login_backup(&mut self) -> CoreResult<()> {
        let Some(dir) = &self.data_dir else { return Ok(()) };
        let name = self.db.meta("pre_login_backup").map_err(db_err)?.unwrap_or_default();
        if name.is_empty() {
            return Ok(());
        }
        let path = dir.join(&name);
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        self.restore_backup(&text)?;
        for key in [
            "sync_user_id",
            "sync_cursor",
            "sync_last_at",
            "avatar_path",
            "avatar_hash",
            "avatar_updated_at",
            "avatar_dirty",
            "pre_login_backup",
        ] {
            let _ = self.db.delete_meta(key);
        }
        Ok(())
    }

    /// Dimentica il riferimento alla copia pre-accesso (il file JSON resta comunque su disco).
    pub fn clear_pre_login_backup_link(&self) {
        let _ = self.db.delete_meta("pre_login_backup");
    }

    /// Svuota i dati sincronizzabili locali (database + foto profilo su disco) e rilegge il core
    /// per caricare solo i dati dell'account a cui si sta accedendo.
    pub fn clear_account_data(&mut self) -> CoreResult<()> {
        self.db.clear_synced_data().map_err(db_err)?;
        let _ = self.images.remove(images::Slot::Profile);
        self.reload_from_db()
    }

    /// Rilegge impostazioni, sessioni e obiettivi dal database locale dopo una sincronizzazione
    /// dal cloud o un cambio account (solo a timer fermo e fuori dalla gara).
    pub fn reload_from_db(&mut self) -> CoreResult<()> {
        self.idle()?;
        if self.round.is_some() {
            return Ok(());
        }
        let prev_session_id = self.sessions.current_id();
        let prev_solves = self.sessions.current().solves().to_vec();
        let prev_shown = self.shown.clone();
        let settings = Settings::from_saved(&self.db.settings().map_err(db_err)?);
        let sessions = self.db.load_sessions(settings.lang(), settings.bool("millis"), now_ms()).map_err(db_err)?;
        self.settings = settings;
        self.sessions = sessions;
        self.load_goals()?;
        let same_session = self.sessions.current_id() == prev_session_id;
        // conserva lo stack di annulla se la sessione aperta e le sue solve non sono cambiate
        if !same_session || self.sessions.current().solves() != prev_solves.as_slice() {
            self.undo = UndoStack::new();
        }
        self.configure_timer();
        // conserva lo scramble attivo (e la bozza FMC) finché la sessione aperta e il canale valgono ancora
        if !same_session || !self.still_fits(&prev_shown) {
            self.reset_scrambles();
        }
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(())
    }

    /// Regole del timer per la sessione aperta: l'ispezione non vale mai negli eventi blind.
    fn timer_config(&self) -> TimerConfig {
        let mut config = self.settings.timer_config(self.stackmat_live);
        match &self.round {
            // in gara l'ispezione è obbligatoria, tranne che per i blindfolded e l'FMC
            Some(round) => config.inspection = round.event().allows_inspection(),
            None if !events::get_event(&self.session().event).allows_inspection() => config.inspection = false,
            None => {}
        }
        config
    }

    /// Applica le regole del timer; a timer in uso si rimanda al ritorno a riposo.
    fn configure_timer(&mut self) {
        let config = self.timer_config();
        if self.timer.state() == TimerState::Idle && *self.timer.config() != config {
            self.timer.configure(config);
        }
    }

    fn millis(&self) -> bool {
        self.settings.bool("millis")
    }

    fn sep(&self) -> &str {
        self.settings.str("decimal_sep")
    }

    // -- orologio --------------------------------------------------------------------------------

    /// Registra l'istante di un evento dell'interfaccia (secondi del suo orologio).
    pub fn sync_clock(&mut self, js_seconds: f64) {
        self.clock = Some((js_seconds, Instant::now()));
    }

    /// Adesso, sull'orologio dell'interfaccia.
    fn now(&self) -> f64 {
        self.clock.map_or(0.0, |(js, at)| js + at.elapsed().as_secs_f64())
    }

    // -- righe e statistiche ---------------------------------------------------------------------

    fn session(&self) -> &Session {
        self.sessions.current()
    }

    fn session_info(s: &Session) -> SessionInfo {
        SessionInfo {
            id: s.id.to_string(),
            name: s.name.clone(),
            event: s.event.clone(),
            kind: s.kind.as_str(),
            count: s.solves().len(),
            mobile: s.mobile,
        }
    }

    pub fn session_list(&self) -> Vec<SessionInfo> {
        self.sessions.all().iter().map(Self::session_info).collect()
    }

    /// La sessione aperta, senza le sue righe (`session_state` le calcola tutte).
    pub fn open_session_info(&self) -> SessionInfo {
        Self::session_info(self.session())
    }

    fn rows_from(&mut self, from: usize) -> Vec<Row> {
        let id = self.sessions.current_id();
        self.rows_in(id, from, usize::MAX)
    }

    /// La riga della solve `pos` della sessione `id`, aperta o no (il telefono la mostra dalle
    /// Statistiche, dove i record vengono da tutte le sessioni dell'evento).
    pub fn row_in(&mut self, id: SessionId, pos: usize) -> CoreResult<Row> {
        self.rows_in(id, pos, 1).into_iter().next().ok_or_else(|| self.tr("solve non trovata", "solve not found").to_owned())
    }

    /// Le righe da `from` (al massimo `count`) della sessione `id`; nessuna se non c'è.
    fn rows_in(&mut self, id: SessionId, from: usize, count: usize) -> Vec<Row> {
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let italian = self.settings.lang() == Lang::It;
        let Some(session) = self.sessions.find_mut(id) else { return Vec::new() };
        let scoring = session.scoring();
        let ao5 = session.series(Kind::Ao(5)).to_vec();
        let ao12 = session.series(Kind::Ao(12)).to_vec();
        let pbs = pb_indices(session.stats().vals());
        let (pbs5, pbs12) = (pb_indices(&ao5), pb_indices(&ao12));
        let text = |v: Val| if v.is_none() { String::new() } else { format_value_for(scoring, v, false, millis, &sep) };
        let end = from.saturating_add(count).min(session.solves().len());
        session.solves()[from.min(end)..end]
            .iter()
            .enumerate()
            .map(|(k, s)| {
                let i = from + k;
                Row {
                    id: s.id.to_string(),
                    time: format_solve_for(scoring, s.raw, s.penalty, millis, &sep),
                    raw: if scoring == EventScoring::Moves {
                        String::new()
                    } else if s.raw > 0 {
                        format_ms(truncate(s.raw, millis), millis, &sep, false)
                    } else {
                        String::new()
                    },
                    pen: s.penalty.code(),
                    date: s.date,
                    ao5: text(ao5[i]),
                    ao12: text(ao12[i]),
                    scramble: s.scramble.clone(),
                    comment: s.comment.clone(),
                    case: s.case.clone(),
                    case_label: cases::find_case(&s.case).map(|c| c.label(italian).to_owned()).unwrap_or_default(),
                    recon: s.recon.clone(),
                    pb: pbs.binary_search(&i).is_ok(),
                    pb5: pbs5.binary_search(&i).is_ok(),
                    pb12: pbs12.binary_search(&i).is_ok(),
                }
            })
            .collect()
    }

    fn stat_rows(&mut self) -> Vec<StatRow> {
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let mut kinds = vec![Kind::Single, Kind::Mo(3)];
        kinds.extend(self.settings.averages().into_iter().map(Kind::Ao));
        let session = self.sessions.current_mut();
        let scoring = session.scoring();
        kinds
            .into_iter()
            .map(|kind| {
                let series = session.series(kind);
                let current = series.last().copied().unwrap_or(Val::NONE);
                // il migliore: il primo dei valori più bassi, tra quelli che esistono
                let best = series.iter().enumerate().filter(|(_, v)| !v.is_none()).min_by_key(|(i, v)| (**v, *i));
                let single = kind == Kind::Single;
                StatRow {
                    kind: kind.to_string(),
                    current: format_value_for(scoring, current, single, millis, &sep),
                    best: best.map_or_else(|| "-".to_owned(), |(_, v)| format_value_for(scoring, *v, single, millis, &sep)),
                    best_at: best.map(|(i, _)| i),
                }
            })
            .collect()
    }

    /// Il valore attuale di ogni statistica di `kinds` ("ao5", "mo3"...), come nella tabella:
    /// vuoto se non c'è ancora (meno solve di quante ne servono) o se il nome non è valido.
    pub fn current_values(&mut self, kinds: &[String]) -> Vec<String> {
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let session = self.sessions.current_mut();
        let scoring = session.scoring();
        kinds
            .iter()
            .map(|k| {
                let Ok(kind) = k.parse::<Kind>() else { return String::new() };
                let current = session.series(kind).last().copied().unwrap_or(Val::NONE);
                if current.is_none() { String::new() } else { format_value_for(scoring, current, kind == Kind::Single, millis, &sep) }
            })
            .collect()
    }

    /// BPA, WPA e soglia PB della prossima solve per ogni statistica (`single`, `moN`, `aoN`) in
    /// `kinds`. Per `single` `bpa` e `wpa` sono vuoti e viene restituito `Some` solo quando esiste
    /// almeno un record precedente da battere.
    pub fn next_averages(&self, kinds: &[String]) -> Vec<Option<NextAverageInfo>> {
        let current = self.session();
        if current.kind == SessionKind::Training || current.scoring() == EventScoring::Moves {
            return vec![None; kinds.len()];
        }
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let unit: i64 = if millis { 1 } else { 10 };
        let session_only_setting = self.settings.bool("notify_session_only");
        let singles = current.stats().series_or_compute(Kind::Single);
        let event = self.event_scope();
        let resolve_pb = |session_best: Option<Ms>, event_best: Option<Ms>, eval: &dyn Fn(Ms) -> Needed| -> (Needed, bool) {
            let event_needed = if session_only_setting {
                Needed::Impossible
            } else {
                event_best.map_or(Needed::Impossible, eval)
            };
            if event_needed != Needed::Impossible {
                (event_needed, false)
            } else {
                match session_best.map(eval) {
                    Some(n_sess) if n_sess != Needed::Impossible => {
                        let beats_event = event_best.is_none_or(|eb| session_best.is_some_and(|sb| sb <= eb));
                        (n_sess, !beats_event)
                    }
                    _ => (Needed::Impossible, false),
                }
            }
        };
        kinds
            .iter()
            .map(|k| {
                let Ok(kind) = k.parse::<Kind>() else { return None };
                let session_best = current.stats().series_or_compute(kind).iter().filter_map(|v| v.ms()).min();
                let event_best = event
                    .iter()
                    .filter_map(|s| s.stats().series_or_compute(kind).iter().filter_map(|v| v.ms()).min())
                    .min();
                let (bpa, wpa, needed, pb_session_only) = match kind {
                    Kind::Single => {
                        let eval = |target: Ms| {
                            if target <= 0 {
                                Needed::Impossible
                            } else {
                                let q = (target + unit - 1).div_euclid(unit);
                                Needed::Below(q * unit)
                            }
                        };
                        let (needed, pb_session_only) = resolve_pb(session_best, event_best, &eval);
                        if needed == Needed::Impossible {
                            return None;
                        }
                        (String::new(), String::new(), needed, pb_session_only)
                    }
                    Kind::Mo(n) => {
                        if n < 2 || singles.len() < n - 1 {
                            return None;
                        }
                        let tail = &singles[singles.len() - (n - 1)..];
                        let sum_fixed: Option<i64> = tail.iter().try_fold(0i64, |acc, v| v.ms().map(|ms| acc + ms));
                        let bpa_val = sum_fixed.map_or(Val::DNF, |sum| Val::time(round_avg(sum, n as i64, millis)));
                        let wpa_val = Val::DNF;
                        let eval = |target: Ms| {
                            let Some(sum_fixed) = sum_fixed else { return Needed::Impossible };
                            if bpa_val.ms().is_none_or(|b| b >= target) {
                                return Needed::Impossible;
                            }
                            let m = n as i64;
                            let q = (target + unit - 1).div_euclid(unit);
                            let limit_sum_excl = ((2 * q - 1) * unit * m + 1).div_euclid(2);
                            let max_x = (limit_sum_excl - 1 - sum_fixed).div_euclid(unit) * unit;
                            Needed::Below(max_x + unit)
                        };
                        let (needed, pb_session_only) = resolve_pb(session_best, event_best, &eval);
                        (
                            format_value_for(EventScoring::Time, bpa_val, false, millis, &sep),
                            format_value_for(EventScoring::Time, wpa_val, false, millis, &sep),
                            needed,
                            pb_session_only,
                        )
                    }
                    Kind::Ao(n) => {
                        if n < 3 || singles.len() < n - 1 {
                            return None;
                        }
                        let tail = &singles[singles.len() - (n - 1)..];
                        let (bpa_val, wpa_val) = next_bpa_wpa(kind, tail, millis)?;
                        let eval = |target: Ms| needed_for_pb(kind, tail, target, millis);
                        let (needed, pb_session_only) = resolve_pb(session_best, event_best, &eval);
                        (
                            format_value_for(EventScoring::Time, bpa_val, false, millis, &sep),
                            format_value_for(EventScoring::Time, wpa_val, false, millis, &sep),
                            needed,
                            pb_session_only,
                        )
                    }
                };
                let pb_possible = needed != Needed::Impossible;
                let pb_guaranteed = needed == Needed::Anything;
                let pb_needed = match needed {
                    Needed::Below(ms) => Some(format_ms(ms, millis, &sep, false)),
                    Needed::Impossible | Needed::Anything => None,
                };
                Some(NextAverageInfo {
                    kind: kind.to_string(),
                    bpa,
                    wpa,
                    pb_possible,
                    pb_guaranteed,
                    pb_needed,
                    pb_session_only,
                })
            })
            .collect()
    }

    fn summary(&self) -> Summary {
        let stats = self.session().stats();
        let scoring = stats.scoring();
        Summary {
            count: stats.len(),
            solved: stats.count_ok(),
            mean: format_value_for(scoring, stats.mean(), false, self.millis(), self.sep()),
            span: if scoring == EventScoring::Moves { format_span(None, true) } else { format_span(Some(stats.raw_total()), true) },
        }
    }

    /// Le sessioni tra cui si fa la classifica dei record: quella aperta (con "solo i record
    /// della sessione") oppure tutte le sessioni normali dell'evento. Nessuna nell'allenamento.
    fn rank_scope(&self) -> Vec<&Session> {
        if self.session().kind != SessionKind::Training && self.settings.bool("notify_session_only") {
            vec![self.session()]
        } else {
            self.event_scope()
        }
    }

    /// Le sessioni normali dell'evento aperto, dove stanno i record di sempre. Nessuna
    /// nell'allenamento.
    fn event_scope(&self) -> Vec<&Session> {
        let current = self.session();
        if current.kind == SessionKind::Training {
            Vec::new()
        } else {
            self.sessions.all().iter().filter(|s| s.event == current.event && s.is_normal()).collect()
        }
    }

    fn ranks(&self) -> Ranks {
        let event = self.event_scope();
        if event.is_empty() {
            return Ranks::default();
        }
        let session_only = self.settings.bool("notify_session_only");
        let n = usize::try_from(self.settings.int("pb_rank_max")).unwrap_or(1).max(1);
        let stats = self.session().stats();
        // il posto (0 = fuori) di ogni valore della sessione tra i primi `n` di `pool`
        let rank = |pool: &[&Session], kind: Kind, n: usize| -> Vec<u32> {
            let series: Vec<_> = pool.iter().map(|s| s.stats().series_or_compute(kind)).collect();
            let pools: Vec<(&[Val], &[i64])> = series.iter().zip(pool).map(|(v, s)| (&**v, s.stats().dates())).collect();
            let top = best_values(&pools, n);
            ranks_of(&stats.series_or_compute(kind), stats.dates(), &top)
        };
        let scope = [self.session()];
        let mut ranks = Ranks { session_only, ..Ranks::default() };
        for (k, kind) in [Kind::Single, Kind::Ao(5), Kind::Ao(12)].into_iter().enumerate() {
            let glob = rank(&event, kind, n);
            let glob_posti: Vec<(usize, u32)> = glob.iter().copied().enumerate().filter(|&(_, r)| r > 0).collect();
            ranks.ever[k] = glob.iter().position(|&r| r == 1);
            let posti = if session_only {
                rank(&scope, kind, n).into_iter().enumerate().filter(|&(_, r)| r > 0).collect()
            } else {
                glob_posti.clone()
            };
            match k {
                0 => {
                    ranks.single = posti;
                    ranks.global_single = glob_posti;
                }
                1 => {
                    ranks.ao5 = posti;
                    ranks.global_ao5 = glob_posti;
                }
                _ => {
                    ranks.ao12 = posti;
                    ranks.global_ao12 = glob_posti;
                }
            }
        }
        ranks
    }

    fn scramble_info(&mut self) -> ScrambleInfo {
        let case = cases::find_case(&self.shown.case);
        let name = case.map(|c| c.name_text(self.settings.lang() == Lang::It).to_owned()).unwrap_or_default();
        let (view, size, rings) = case.map_or(("", 0, 0), |c| training::layout(c.set));
        let training = self.session().kind == SessionKind::Training;
        ScrambleInfo {
            text: self.shown.text.clone(),
            case: self.shown.case.clone(),
            case_name: name,
            case_cells: case.map(|c| self.cells_of(c)).unwrap_or_default(),
            case_view: view,
            case_size: size,
            case_rings: rings,
            faces: if training { training::face_letters(self.settings.str("training_top"), self.settings.str("training_front")) } else { String::new() },
            has_previous: !self.shown.history.is_empty(),
        }
    }

    pub fn session_state(&mut self) -> SessionState {
        SessionState {
            info: Self::session_info(self.session()),
            rows: self.rows_from(0),
            stats: self.stat_rows(),
            summary: self.summary(),
            ranks: self.ranks(),
            scramble: self.scramble_info(),
            can_undo: self.undo.can_undo(),
            can_redo: self.undo.can_redo(),
        }
    }

    fn patch(&mut self, from: usize) -> Patch {
        Patch {
            from,
            rows: self.rows_from(from),
            count: self.session().solves().len(),
            stats: self.stat_rows(),
            summary: self.summary(),
            ranks: self.ranks(),
            scramble: self.scramble_info(),
            can_undo: self.undo.can_undo(),
            can_redo: self.undo.can_redo(),
            display: self.idle_display(),
            records: Vec::new(),
        }
    }

    /// Un testo nella lingua dell'interfaccia.
    fn tr<'a>(&self, it: &'a str, en: &'a str) -> &'a str {
        if self.settings.lang() == Lang::It { it } else { en }
    }

    /// Le notifiche dei record fatti con l'ultima solve della sessione aperta.
    fn record_lines(&self) -> Vec<String> {
        let current = self.session();
        if !self.settings.bool("notify_records") || current.kind == SessionKind::Training {
            return Vec::new();
        }
        let kinds = |key: &str| -> Vec<Kind> {
            self.settings.get(key).as_array().map(|list| list.iter().filter_map(|v| v.as_str()?.parse().ok()).collect()).unwrap_or_default()
        };
        let periods: Vec<HitPeriod> =
            ["ever", "day", "week", "month"].into_iter().filter(|k| self.settings.bool(&format!("notify_{k}"))).filter_map(HitPeriod::from_name).collect();
        let notify_kinds = kinds("notify_kinds");
        let rank_max = usize::try_from(self.settings.int("pb_rank_max")).unwrap_or(1).max(1);
        let rank_kinds = kinds("notify_rank_kinds");
        let all_normal: Vec<SessionRef<'_>> = self.sessions.all().iter().filter(|s| s.is_normal()).map(SessionRef::from).collect();
        let lang = self.settings.lang();
        if !self.settings.bool("notify_session_only") {
            return record_hits(&all_normal, current.into(), &notify_kinds, &periods, rank_max, Some(&rank_kinds), &chrono::Local)
                .iter()
                .map(|hit| hit.message("", lang))
                .collect();
        }
        let sess_hits = record_hits(&[current.into()], current.into(), &notify_kinds, &periods, rank_max, Some(&rank_kinds), &chrono::Local);
        let glob_hits = record_hits(&all_normal, current.into(), &notify_kinds, &periods, rank_max, Some(&rank_kinds), &chrono::Local);
        let sess_label = self.tr(" della sessione", " of the session");
        let rank_of = |h: &Hit| match h {
            Hit::Pb => Some(1),
            Hit::Rank(r) => Some(*r),
            Hit::Best(_) => None,
        };
        let mut out = Vec::new();
        for kind in notify_kinds {
            let sh = sess_hits.iter().find(|h| h.kind == kind);
            let gh = glob_hits.iter().find(|h| h.kind == kind);
            match (sh, gh) {
                (_, Some(g)) if matches!(g.hit, Hit::Pb) => {
                    out.push(g.message("", lang));
                }
                (Some(s), Some(g)) => match (rank_of(&s.hit), rank_of(&g.hit)) {
                    (Some(rs), Some(rg)) if rs == rg => out.push(g.message("", lang)),
                    (Some(rs), Some(rg)) if rs < rg => {
                        out.push(s.message(sess_label, lang));
                        out.push(g.message("", lang));
                    }
                    (Some(_), None) => out.push(s.message(sess_label, lang)),
                    _ => out.push(g.message("", lang)),
                },
                (None, Some(g)) => out.push(g.message("", lang)),
                (Some(s), None) => out.push(s.message(sess_label, lang)),
                (None, None) => {}
            }
        }
        out
    }

    // -- ricerca e medie --------------------------------------------------------------------------

    /// Le solve della sessione aperta che rispettano la ricerca (posizioni, in ordine);
    /// `None` se la ricerca è vuota.
    pub fn search(&self, text: &str) -> Option<Vec<usize>> {
        let today = chrono::Local::now().date_naive();
        let query = search::parse_query(text, today);
        if query.is_empty() {
            return None;
        }
        let scope: Vec<&SessionStats> = self.rank_scope().iter().map(|s| s.stats()).collect();
        Some(search::matching(self.session(), &query, &chrono::Local, (!scope.is_empty()).then_some(&scope[..])))
    }

    // -- ricostruzione ----------------------------------------------------------------------------

    fn puzzle_kind(&self) -> Option<la_puzzles::Puzzle> {
        la_puzzles::Puzzle::from_name(events::get_event(&self.session().event).puzzle)
    }

    /// Analizza la ricostruzione di una solve: mosse, TPS, righe, e se risolve lo scramble.
    pub fn recon_info(&self, id: &str) -> CoreResult<ReconView> {
        let solve = &self.session().solves()[self.index_of(id)?];
        let Some(kind) = self.puzzle_kind().filter(|k| k.has_recon()) else { return Ok(ReconView::default()) };
        let fmc = self.session().scoring() == EventScoring::Moves;
        let raw_ms = if fmc { 0 } else { solve.raw };
        let info = la_puzzles::recon::analyze(kind, &solve.scramble, &solve.recon, raw_ms);
        Ok(ReconView {
            available: true,
            text: solve.recon.clone(),
            stm: info.stm,
            tps: if info.tps > 0.0 { format!("{:.2}", info.tps).replace('.', self.sep()) } else { String::new() },
            ms: raw_ms.max(0),
            lines: info.lines.clone(),
            solved: info.solved,
            error: info.error.as_ref().map(|e| e.message(self.settings.lang() == Lang::It)).unwrap_or_default(),
            moves: info.alg.moves.clone(),
            puzzle: kind.as_str(),
        })
    }

    /// Scrive la ricostruzione di una solve.
    pub fn set_recon(&mut self, id: &str, text: &str) -> CoreResult<(Patch, ReconView)> {
        let i = self.index_of(id)?;
        let text = text.trim();
        let mut updated = self.session().solves()[i].clone();
        updated.recon = text.to_owned();
        self.db.update_solve(&updated, now_ms()).map_err(db_err)?;
        self.sessions.current_mut().set_recon(i, text);
        let info = self.recon_info(id)?;
        Ok((self.patch(i), info))
    }

    /// Gli stati del puzzle durante la ricostruzione: dopo lo scramble, poi dopo ogni mossa. Si
    /// ferma alla prima mossa che non si può fare.
    pub fn recon_frames(&self, id: &str) -> CoreResult<Vec<crate::preview::Preview>> {
        let solve = &self.session().solves()[self.index_of(id)?];
        let kind = self.puzzle_kind().filter(|k| k.has_recon()).ok_or_else(|| self.tr("nessuna ricostruzione per questo puzzle", "no reconstruction for this puzzle").to_owned())?;
        let alg = la_puzzles::notation::parse(&solve.recon, kind).map_err(|e| e.message(self.settings.lang() == Lang::It))?;
        let mut state = la_puzzles::models::apply_scramble(kind, &solve.scramble);
        let mut frames = vec![crate::preview::of_state(state.clone())];
        for mv in &alg.moves {
            match la_puzzles::models::apply_moves(kind, &state, std::slice::from_ref(mv)) {
                Ok(next) => state = next,
                Err(_) => break,
            }
            frames.push(crate::preview::of_state(state.clone()));
        }
        Ok(frames)
    }

    /// Il giro di ogni mossa della ricostruzione, per animarla: il giro `i` porta dallo stato
    /// `i` di [`Core::recon_frames`] al successivo. Si ferma alla stessa mossa degli stati.
    pub fn recon_turns(&self, id: &str) -> CoreResult<Vec<Option<crate::preview::Turn>>> {
        let solve = &self.session().solves()[self.index_of(id)?];
        let kind = self.puzzle_kind().filter(|k| k.has_recon()).ok_or_else(|| self.tr("nessuna ricostruzione per questo puzzle", "no reconstruction for this puzzle").to_owned())?;
        let alg = la_puzzles::notation::parse(&solve.recon, kind).map_err(|e| e.message(self.settings.lang() == Lang::It))?;
        let mut state = la_puzzles::models::apply_scramble(kind, &solve.scramble);
        let mut turns = Vec::new();
        for mv in &alg.moves {
            match la_puzzles::models::apply_moves(kind, &state, std::slice::from_ref(mv)) {
                Ok(next) => state = next,
                Err(_) => break,
            }
            turns.push(crate::preview::turn(kind, mv));
        }
        Ok(turns)
    }

    /// I numeri del grafico della sessione aperta, con le medie chieste (`ao5`, `ao12`...).
    pub fn chart_data(&mut self, kinds: &[String]) -> ChartData {
        let session = self.sessions.current_mut();
        let numbers = |series: &[Val]| -> Vec<Option<i64>> { series.iter().map(|v| v.ms()).collect() };
        let averages = kinds
            .iter()
            .filter_map(|name| name.parse::<Kind>().ok().filter(|k| *k != Kind::Single).map(|kind| (name.clone(), numbers(session.series(kind)))))
            .collect();
        let stats = session.stats();
        ChartData {
            single: numbers(stats.vals()),
            averages,
            dnf: stats.vals().iter().enumerate().filter(|(_, v)| v.is_dnf()).map(|(i, _)| i).collect(),
            pb: pb_indices(stats.vals()),
            dates: stats.dates().to_vec(),
        }
    }

    /// Tempo del timer e +2 di ogni solve della sessione aperta: nel grafico piccolo un DNF sta
    /// all'altezza del suo tempo e il tooltip scrive il +2 (`ChartSeries.raws` / `plus2`).
    pub fn chart_raws(&mut self) -> (Vec<i64>, Vec<bool>) {
        let stats = self.sessions.current_mut().stats();
        let raws = if stats.scoring() == EventScoring::Moves {
            stats.raws().iter().map(|&r| r.saturating_mul(1000)).collect()
        } else {
            stats.raws().to_vec()
        };
        (raws, stats.pens().iter().map(|p| *p == la_core::value::Penalty::Plus2).collect())
    }

    /// La media `kind` (`mo3`, `ao5`...) che finisce alla solve `end`, con i suoi tempi.
    pub fn average_at(&mut self, kind: &str, end: usize) -> CoreResult<AverageDetail> {
        let id = self.sessions.current_id();
        self.average_in(id, kind, end)
    }

    /// Come [`Core::average_at`], nella sessione `id` (aperta o no).
    pub fn average_in(&mut self, id: SessionId, kind: &str, end: usize) -> CoreResult<AverageDetail> {
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let kind: Kind = kind.parse().map_err(|_| self.tr("media sconosciuta", "unknown average").to_owned())?;
        let n = kind.size();
        let too_few = if self.settings.lang() == Lang::It { format!("Servono almeno {n} solve per {kind}") } else { format!("{kind} needs at least {n} solves") };
        let not_found = self.tr("sessione non trovata", "session not found").to_owned();
        let session = self.sessions.find_mut(id).ok_or(not_found)?;
        let scoring = session.scoring();
        let value = session.series(kind).get(end).copied().unwrap_or(Val::NONE);
        if end + 1 < n || value.is_none() {
            return Err(too_few);
        }
        let first = end + 1 - n;
        let vals = &session.stats().vals()[first..=end];
        let trimmed = if matches!(kind, Kind::Ao(_)) { trim_count(n) } else { 0 };
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&j| (vals[j], j));
        let excluded = |j: usize| order[..trimmed].contains(&j) || order[n - trimmed..].contains(&j);
        let best = order[0];
        // il peggiore: tra i valori più alti quello che viene prima
        let worst = (0..n).rev().max_by_key(|&j| vals[j]).unwrap_or(0);
        let counted: Vec<f64> = (0..n).filter(|&j| !excluded(j)).filter_map(|j| vals[j].ms()).map(|ms| ms as f64).collect();
        let sigma = if counted.len() > 1 {
            let mean = counted.iter().sum::<f64>() / counted.len() as f64;
            let variance = counted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / counted.len() as f64;
            format_value_for(scoring, Val::time(truncate(variance.sqrt().round() as i64, millis)), false, millis, &sep)
        } else {
            "-".to_owned()
        };
        let rows: Vec<AverageRow> = session.solves()[first..=end]
            .iter()
            .enumerate()
            .map(|(j, s)| {
                let time = format_solve_for(scoring, s.raw, s.penalty, millis, &sep);
                AverageRow {
                    index: first + j,
                    id: s.id.to_string(),
                    time: if excluded(j) { format!("({time})") } else { time },
                    scramble: s.scramble.clone(),
                    excluded: excluded(j),
                    tag: if j == best { "best" } else if j == worst { "worst" } else { "" },
                }
            })
            .collect();
        let mut text = format!("{kind}: {}\n", format_value_for(scoring, value, false, millis, &sep));
        for row in &rows {
            text.push_str(&format!("{}. {}   {}\n", row.index + 1, row.time, row.scramble));
        }
        Ok(AverageDetail {
            kind: kind.to_string(),
            value: format_value_for(scoring, value, false, millis, &sep),
            first,
            last: end,
            trimmed,
            best: format_value_for(scoring, vals[best], true, millis, &sep),
            worst: format_value_for(scoring, vals[worst], true, millis, &sep),
            sigma,
            rows,
            text,
        })
    }

    /// Il testo del tempo a riposo: l'ultima solve, o lo zero.
    fn idle_display(&self) -> Display {
        if let Some(text) = self.round_idle_text() {
            return Display { text, tone: "timer_idle" };
        }
        let scoring = self.session().scoring();
        let text = match self.session().solves().last() {
            Some(s) => format_solve_for(scoring, s.raw, s.penalty, self.millis(), self.sep()),
            None if scoring == EventScoring::Moves => "-".to_owned(),
            None => format_ms(0, self.millis(), self.sep(), false),
        };
        Display { text, tone: "timer_idle" }
    }

    /// Il tempo da mostrare a timer fermo: l'ultima solve della sessione aperta, o lo zero (come
    /// `Patch::display`, per chi riceve una `SessionState`).
    pub fn idle_text(&self) -> String {
        self.idle_display().text
    }

    fn refresh_idle_text(&mut self) {
        let text = self.idle_display().text;
        self.timer.set_idle_text(&text);
    }

    pub fn boot(&mut self) -> Boot {
        Boot {
            name: la_core::APP_NAME,
            version: env!("CARGO_PKG_VERSION"),
            settings: self.settings.values().clone(),
            events: events::EVENTS.iter().map(EventInfo::of).collect(),
            sessions: self.session_list(),
            session: self.session_state(),
            display: self.idle_display(),
            legacy: self.legacy_found(),
            stackmat_live: self.stackmat_told,
            round: self.round_view(),
            welcome: !self.settings.bool("onboarding_done") && self.sessions.all().iter().all(|s| s.solves().is_empty()),
        }
    }

    // -- scramble ---------------------------------------------------------------------------------

    /// Il canale degli scramble della sessione aperta: l'evento, oppure il prossimo caso.
    fn pick_channel(&mut self) -> (String, String) {
        let session = self.sessions.current();
        if session.kind != SessionKind::Training {
            return (events::get_event(&session.event).scrambler.to_owned(), String::new());
        }
        let means = la_core::insights::case_means(&session.view().cases, session.stats().vals(), self.settings.lang());
        let chosen: Vec<String> = session.training.cases.iter().filter(|c| cases::find_case(c).is_some()).cloned().collect();
        let mode = Extraction::from_name(self.settings.str("training_pick"));
        let case = cases::next_case(&chosen, mode, &mut SystemRng::new(), &mut self.deck, &|c| means.iter().find(|m| m.case == c).and_then(|m| m.mean));
        match case {
            Some(case) => (cases::case_channel(&case, self.settings.str("training_top"), self.settings.str("training_front")), case),
            // nessun caso scelto: uno scramble normale dell'evento
            None => (events::get_event(&session.event).scrambler.to_owned(), String::new()),
        }
    }

    /// Passa a uno scramble nuovo; `keep` mette quello attuale tra i precedenti.
    fn new_scramble(&mut self, keep: bool) {
        if keep && !self.shown.text.is_empty() {
            let old = (std::mem::take(&mut self.shown.text), std::mem::take(&mut self.shown.case));
            self.shown.history.push(old);
            let extra = self.shown.history.len().saturating_sub(50);
            self.shown.history.drain(..extra);
        }
        if let Some((text, case)) = self.shown.ahead.pop() {
            (self.shown.text, self.shown.case) = (text, case);
        } else {
            self.draw(true);
        }
        self.save_scrambles();
    }

    /// Prende uno scramble nuovo per il prossimo canale. Con `wait` lo genera se la scorta è
    /// vuota; senza lo lascia vuoto e la scorta avvisa quando arriva (vedi `scramble_ready`).
    fn draw(&mut self, wait: bool) {
        let (channel, case) = self.pick_channel();
        self.scrambles.want(std::slice::from_ref(&channel));
        self.shown.text = if wait { self.scrambles.take(&channel).unwrap_or_default() } else { self.scrambles.take_or_notify(&channel).unwrap_or_default() };
        self.shown.case = case;
        self.shown.channel = channel;
    }

    /// Il primo scramble dell'avvio: quello mostrato alla chiusura, se è ancora della sessione
    /// aperta, con la scorta salvata. Senza `wait` non si genera nulla qui: al primo avvio le
    /// tabelle del 3x3 costano mezzo secondo, e la finestra non deve aspettarle.
    fn first_scramble(&mut self, wait: bool) {
        let saved = self.db.meta(SCRAMBLES_KEY).ok().flatten().and_then(|text| serde_json::from_str::<SavedScrambles>(&text).ok());
        if let Some(saved) = saved {
            self.scrambles.restore(&saved.stock);
            if saved.session == self.sessions.current_id().to_string() && self.still_fits(&saved.shown) {
                self.shown = saved.shown;
                if !wait {
                    // il rifornimento parte dopo il primo disegno: vedi `startup_done`
                    self.scrambles.hold(true);
                }
                self.scrambles.want(std::slice::from_ref(&self.shown.channel));
                crate::avvio::mark("scramble_salvato");
                return;
            }
        }
        self.draw(wait);
        crate::avvio::mark(if self.shown.text.is_empty() { "scramble_atteso" } else { "scramble_pronto" });
        if !self.shown.text.is_empty() {
            self.save_scrambles();
        }
    }

    /// Lo scramble salvato vale ancora per la sessione aperta: stesso evento, oppure un caso
    /// ancora scelto con gli stessi colori.
    fn still_fits(&self, shown: &Shown) -> bool {
        let session = self.sessions.current();
        let (channel, case_ok) = if shown.case.is_empty() {
            (events::get_event(&session.event).scrambler.to_owned(), session.kind != SessionKind::Training)
        } else {
            let channel = cases::case_channel(&shown.case, self.settings.str("training_top"), self.settings.str("training_front"));
            (channel, session.kind == SessionKind::Training && session.training.cases.contains(&shown.case))
        };
        !shown.text.is_empty() && case_ok && shown.channel == channel
    }

    /// È arrivato lo scramble che mancava all'avvio: lo mostra, se serve ancora e se il timer è
    /// fermo (uno scramble comparso durante la solve finirebbe in una solve fatta su un altro).
    pub fn scramble_ready(&mut self, channel: &str) -> Option<ScrambleInfo> {
        if !self.shown.text.is_empty() || self.shown.channel != channel || self.timer.state() != TimerState::Idle {
            return None;
        }
        self.shown.text = self.scrambles.try_take(channel)?;
        self.save_scrambles();
        Some(self.scramble_info())
    }

    /// La finestra ha disegnato il primo contenuto: da qui la scorta si riempie, poi si scaldano
    /// i risolutori di tutti gli eventi (la prima volta costano fino a mezzo secondo l'uno).
    pub fn startup_done(&mut self) {
        let mut all: Vec<String> = Vec::new();
        for event in &events::EVENTS {
            if !all.iter().any(|c| c == event.scrambler) {
                all.push(event.scrambler.to_owned());
            }
        }
        self.scrambles.warm(&all);
        self.scrambles.hold(false);
    }

    /// Salva lo scramble mostrato e la scorta: subito dopo ogni cambio, così uno scramble preso
    /// dalla scorta non torna mai al prossimo avvio. Un errore qui non ferma nulla.
    fn save_scrambles(&self) {
        let saved = SavedScrambles {
            session: self.sessions.current_id().to_string(),
            shown: self.shown.clone(),
            stock: self.scrambles.snapshot(),
        };
        if let Ok(text) = serde_json::to_string(&saved) {
            let _ = self.db.set_meta(SCRAMBLES_KEY, &text);
        }
    }

    /// Cambio di sessione o di evento: gli scramble di prima non valgono più.
    fn reset_scrambles(&mut self) {
        self.configure_timer();
        self.shown = Shown::default();
        self.deck.clear();
        self.new_scramble(false);
    }

    /// Pulsante "Prossimo scramble".
    pub fn next_scramble(&mut self) -> CoreResult<ScrambleInfo> {
        self.idle()?;
        self.new_scramble(true);
        Ok(self.scramble_info())
    }

    /// Pulsante "Scramble precedente".
    pub fn previous_scramble(&mut self) -> CoreResult<ScrambleInfo> {
        self.idle()?;
        if let Some((text, case)) = self.shown.history.pop() {
            let current = (std::mem::replace(&mut self.shown.text, text), std::mem::replace(&mut self.shown.case, case));
            self.shown.ahead.push(current);
            self.save_scrambles();
        }
        Ok(self.scramble_info())
    }

    /// Pulsante "Scrivi uno scramble" (interfaccia nativa): lo scramble scritto prende il posto
    /// di quello mostrato, che va tra i precedenti come con "Prossimo scramble". Spazi e a capo
    /// diventano uno spazio solo. Non vale nell'Algorithm trainer, dove lo scramble viene dal caso.
    pub fn set_custom_scramble(&mut self, text: &str) -> CoreResult<ScrambleInfo> {
        self.idle()?;
        let it = self.settings.lang() == Lang::It;
        if self.session().kind == SessionKind::Training {
            return Err(if it { "Nell'Algorithm trainer lo scramble viene dal caso" } else { "In the Algorithm trainer the scramble comes from the case" }.to_owned());
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() || text.chars().count() > 2000 {
            return Err(if it { "Scramble non valido" } else { "Invalid scramble" }.to_owned());
        }
        if text == self.shown.text {
            return Ok(self.scramble_info());
        }
        if !self.shown.text.is_empty() {
            let old = (std::mem::take(&mut self.shown.text), std::mem::take(&mut self.shown.case));
            self.shown.history.push(old);
            let extra = self.shown.history.len().saturating_sub(50);
            self.shown.history.drain(..extra);
        }
        self.shown.text = text;
        self.shown.case = String::new();
        self.save_scrambles();
        Ok(self.scramble_info())
    }

    // -- solve ------------------------------------------------------------------------------------

    /// Le modifiche si fanno a timer fermo: durante ispezione e solve l'interfaccia non deve
    /// poter cambiare nulla sotto le mani.
    fn idle(&self) -> CoreResult<()> {
        if self.timer.state() == TimerState::Idle {
            Ok(())
        } else {
            Err(self.tr("timer in uso", "timer in use").to_owned())
        }
    }

    fn index_of(&self, id: &str) -> CoreResult<usize> {
        let unknown = || self.tr("solve sconosciuta", "unknown solve").to_owned();
        let id = Uuid::parse_str(id).map_err(|_| unknown())?;
        self.session().solves().iter().position(|s| s.id == id).ok_or_else(unknown)
    }

    /// Registra una solve nella sessione aperta, con lo scramble mostrato, e passa al prossimo.
    fn add_solve(&mut self, raw: i64, penalty: Penalty, input: Input) -> CoreResult<Patch> {
        self.add_solve_with_recon(raw, penalty, input, String::new())
    }

    fn add_solve_with_recon(&mut self, raw: i64, penalty: Penalty, input: Input, recon: String) -> CoreResult<Patch> {
        if self.solve_blocked() {
            return Err(self.solve_blocked_message());
        }
        let mut solve = Solve::new(raw, penalty, self.shown.text.clone(), now_ms()).with_input(input);
        solve.case = self.shown.case.clone();
        solve.recon = recon;
        let sid = self.sessions.current_id();
        if self.session().solves().is_empty() {
            // la sessione nata vuota si scrive con la sua prima solve
            let position = self.sessions.all().iter().position(|s| s.id == sid).unwrap_or(0);
            self.db.save_session(self.session(), position, solve.date).map_err(db_err)?;
            self.db.set_current_session(sid).map_err(db_err)?;
        }
        self.db.append_solve(sid, &solve, solve.date).map_err(db_err)?;
        self.sessions.current_mut().add_solve(solve);
        self.shown.ahead.clear();
        self.new_scramble(true);
        self.refresh_idle_text();
        self.timer.take_events();
        let n = self.session().solves().len();
        let mut patch = self.patch(n - 1);
        patch.records = self.record_lines();
        // gli obiettivi raggiunti con questa solve: nello stesso riquadro dei record
        let reached = self.check_goals();
        if self.settings.bool("notify_goals") {
            let head = self.tr("Obiettivo raggiunto!", "Goal reached!");
            patch.records.extend(reached.iter().map(|text| format!("{head} {text}")));
        }
        Ok(patch)
    }

    /// DNF senza tempo sullo scramble mostrato: serve quando lo Stackmat non è partito e non
    /// c'è un tempo a cui dare il DNF.
    pub fn add_dnf(&mut self) -> CoreResult<Patch> {
        self.idle()?;
        self.manual_penalty = Penalty::Ok;
        self.add_solve(0, Penalty::Dnf, Input::Manual)
    }

    /// Una solve cronometrata da un timer che non è quello di questo `Core` (il telefono, con
    /// `la-mobile`): il tempo arriva già misurato e si registra come una solve del timer, con
    /// lo scramble mostrato.
    pub fn add_timed_solve(&mut self, raw: i64, penalty: Penalty, input: Input) -> CoreResult<Patch> {
        self.idle()?;
        self.add_solve(raw, penalty, input)
    }

    /// Controllo in diretta della soluzione FMC scritta contro lo scramble aperto.
    pub fn fmc_check(&self, solution: &str) -> FmcCheckView {
        let check = la_puzzles::recon::fmc_check(&self.shown.text, solution);
        FmcCheckView {
            moves: check.moves,
            solved: check.solved,
            over_limit: check.over_limit,
            empty: check.empty,
            error: check.error.as_ref().map(|e| e.message(self.settings.lang() == Lang::It)).unwrap_or_default(),
            preview: check.state.map(crate::preview::of_state),
        }
    }

    /// Registra una soluzione FMC completa e verificata: salva le mosse OBTM in `raw` e il testo
    /// della soluzione in `recon` (così la riproduzione 3D funziona subito).
    pub fn submit_fmc(&mut self, solution: &str) -> CoreResult<Patch> {
        self.idle()?;
        let it = self.settings.lang() == Lang::It;
        if self.session().scoring() != EventScoring::Moves {
            return Err(if it { "Questo evento non è FMC" } else { "This event is not FMC" }.to_owned());
        }
        let check = la_puzzles::recon::fmc_check(&self.shown.text, solution);
        if let Some(err) = check.error {
            return Err(err.message(it));
        }
        if check.empty {
            return Err(if it { "Scrivi la soluzione" } else { "Write your solution" }.to_owned());
        }
        if !check.solved {
            return Err(if it { "La soluzione non risolve il cubo" } else { "Solution does not solve the cube" }.to_owned());
        }
        if check.over_limit {
            return Err(if it { "Oltre il limite WCA di 80 mosse" } else { "Over the 80-move WCA limit" }.to_owned());
        }
        self.add_solve_with_recon(check.moves as i64, Penalty::Ok, Input::Manual, solution.trim().to_owned())
    }

    /// Registra un tentativo FMC come DNF conservando l'eventuale bozza di soluzione in `recon`.
    pub fn submit_fmc_dnf(&mut self, solution: &str) -> CoreResult<Patch> {
        self.idle()?;
        self.add_solve_with_recon(0, Penalty::Dnf, Input::Manual, solution.trim().to_owned())
    }

    /// Tempo scritto a mano (`1234` = 12.34, `16.48+`, `dnf`...).
    pub fn manual_entry(&mut self, text: &str) -> CoreResult<Patch> {
        self.idle()?;
        let unit = match self.settings.str("int_unit") {
            "s" => IntUnit::Seconds,
            "ms" => IntUnit::Millis,
            _ => IntUnit::Centis,
        };
        let (raw, penalty) = parse_manual(text, unit).ok_or_else(|| self.tr("tempo non valido", "invalid time").to_owned())?;
        // la penalità dell'ispezione vale se il tempo scritto non ne porta già una più grave
        let penalty = match (penalty, std::mem::take(&mut self.manual_penalty)) {
            (Penalty::Dnf, _) | (_, Penalty::Dnf) => Penalty::Dnf,
            (Penalty::Plus2, _) | (_, Penalty::Plus2) => Penalty::Plus2,
            _ => Penalty::Ok,
        };
        self.add_solve(raw, penalty, Input::Manual)
    }

    /// Cambia la penalità di una solve (codice 0, 2000 o -1).
    pub fn set_penalty(&mut self, id: &str, code: i64) -> CoreResult<Patch> {
        self.set_penalty_with(id, code, false)
    }

    /// Come [`Core::set_penalty`]; con `plus2_included` (impostazione dell'app per telefono) il
    /// numero scritto a mano comprende già il +2: in una solve scritta a mano ([`Input::Manual`])
    /// dare o togliere il +2 non cambia il tempo mostrato, cambia il tempo senza penalità. Il
    /// numero scritto è `raw` più il +2 se c'è; se senza i 2 secondi non resterebbe un tempo, il
    /// +2 si aggiunge come sempre. Le solve cronometrate prendono sempre i 2 secondi in più.
    pub fn set_penalty_with(&mut self, id: &str, code: i64, plus2_included: bool) -> CoreResult<Patch> {
        self.idle()?;
        let i = self.index_of(id)?;
        let penalty = Penalty::from_code(code);
        let mut updated = self.session().solves()[i].clone();
        if penalty == Penalty::Plus2 && !events::get_event(&self.session().event).allows_plus2() {
            // gli eventi a mosse (FMC) non ammettono +2: nessuna modifica
        } else if penalty != Penalty::Dnf && updated.raw <= 0 {
            return Err(self.tr(
                "DNF senza tempo: non c'è un tempo da ripristinare",
                "DNF without a time: there is no time to restore",
            ).to_owned());
        } else {
            if plus2_included && updated.input == Input::Manual {
                let piu2 = |p: Penalty| if p == Penalty::Plus2 { PLUS2_MS } else { 0 };
                let scritto = updated.raw + piu2(updated.penalty);
                let raw = scritto - piu2(penalty);
                if raw > 0 {
                    updated.raw = raw;
                }
            }
            updated.penalty = penalty;
            self.db.update_solve(&updated, now_ms()).map_err(db_err)?;
            self.sessions.current_mut().set_time(i, updated.raw, penalty).map_err(|e| e.to_string())?;
        }
        self.refresh_idle_text();
        self.timer.take_events();
        // togliere un +2 o un DNF può far raggiungere un obiettivo
        self.check_goals();
        Ok(self.patch(i))
    }

    pub fn set_comment(&mut self, id: &str, comment: &str) -> CoreResult<Patch> {
        let i = self.index_of(id)?;
        let comment = comment.trim();
        let mut updated = self.session().solves()[i].clone();
        updated.comment = comment.to_owned();
        self.db.update_solve(&updated, now_ms()).map_err(db_err)?;
        self.sessions.current_mut().set_comment(i, comment);
        Ok(self.patch(i))
    }

    pub fn delete_solve(&mut self, id: &str) -> CoreResult<Patch> {
        self.idle()?;
        let i = self.index_of(id)?;
        let sid = self.sessions.current_id();
        let solve_id = self.session().solves()[i].id;
        self.db.delete_solve(solve_id, now_ms()).map_err(db_err)?;
        let solve = self.sessions.current_mut().delete_solve(i);
        self.undo.push(DeletedSolve { session_id: sid, index: i, solve });
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.patch(i))
    }

    /// Rimette l'ultima solve eliminata (nella sua sessione, che diventa quella aperta).
    pub fn undo_delete(&mut self) -> CoreResult<Option<SessionState>> {
        self.idle()?;
        let mut next_undo = self.undo.clone();
        let sessions = &self.sessions;
        let Some(action) = next_undo.undo(|id| sessions.find(id).is_some()) else { return Ok(None) };
        if self.sessions.find(action.session_id).is_none() {
            self.undo = next_undo;
            return Ok(None);
        }
        self.db.restore_solve(action.solve.id, now_ms()).map_err(db_err)?;
        self.undo = next_undo;
        if let Some(session) = self.sessions.find_mut(action.session_id) {
            session.insert_solve(action.index, action.solve);
        }
        self.open_session(action.session_id)?;
        Ok(Some(self.session_state()))
    }

    /// Rifà l'ultima eliminazione annullata.
    pub fn redo_delete(&mut self) -> CoreResult<Option<SessionState>> {
        self.idle()?;
        let mut next_undo = self.undo.clone();
        let Some(action) = next_undo.redo() else { return Ok(None) };
        let Some(session) = self.sessions.find(action.session_id) else {
            self.undo = next_undo;
            return Ok(None);
        };
        let pos = session.solves().iter().position(|s| s.id == action.solve.id);
        if pos.is_some() {
            self.db.delete_solve(action.solve.id, now_ms()).map_err(db_err)?;
        }
        self.undo = next_undo;
        if let (Some(i), Some(session)) = (pos, self.sessions.find_mut(action.session_id)) {
            session.delete_solve(i);
        }
        self.open_session(action.session_id)?;
        Ok(Some(self.session_state()))
    }

    // -- sessioni ---------------------------------------------------------------------------------

    fn open_session(&mut self, id: SessionId) -> CoreResult<()> {
        if self.sessions.current_id() != id {
            if self.sessions.find(id).is_none() {
                return Err(self.tr("sessione sconosciuta", "unknown session").to_owned());
            }
            self.db.set_current_session(id).map_err(db_err)?;
            self.sessions.set_current(id);
            self.reset_scrambles();
        }
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(())
    }

    pub fn select_session(&mut self, id: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let id = Uuid::parse_str(id).map_err(|_| self.tr("sessione sconosciuta", "unknown session").to_owned())?;
        self.open_session(id)?;
        Ok(self.session_state())
    }

    /// Cambia evento: si apre la sessione normale di quell'evento usata più di recente, o ne
    /// nasce una. Con `separate_mobile_sessions` attivo preferisce le sessioni di questo dispositivo.
    pub fn select_event(&mut self, event: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let event = events::find_event(event).ok_or_else(|| self.tr("evento sconosciuto", "unknown event").to_owned())?.id;
        let found = if self.settings.bool("separate_mobile_sessions") {
            self.sessions.session_for_event_origin(event, SessionKind::Normal, None, self.mobile_device, None)
        } else {
            self.sessions.session_for_event(event, SessionKind::Normal, None)
        };
        match found.map(|s| s.id) {
            Some(id) => self.open_session(id)?,
            None => self.create_session(event, None, SessionKind::Normal, Training::default())?,
        }
        Ok(self.session_state())
    }

    fn create_session(&mut self, event: &str, name: Option<&str>, kind: SessionKind, training: Training) -> CoreResult<()> {
        let now = now_ms();
        let mut next = self.sessions.clone();
        next.new_session_with_origin(event, name, kind, training, self.mobile_device, now);
        self.db.save_session_list(&next, now).map_err(db_err)?;
        self.sessions = next;
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(())
    }

    /// Sessione nuova dell'evento dato (o di quello della sessione aperta).
    pub fn new_session(&mut self, event: Option<&str>, name: Option<&str>) -> CoreResult<SessionState> {
        self.idle()?;
        let event = event.map_or_else(|| self.session().event.clone(), str::to_owned);
        let event = events::find_event(&event).ok_or_else(|| self.tr("evento sconosciuto", "unknown event").to_owned())?.id;
        self.create_session(event, name, SessionKind::Normal, Training::default())?;
        Ok(self.session_state())
    }

    /// Sessione di Algorithm trainer per un gruppo di casi: quella usata più di recente, o una
    /// nuova con tutti i casi del gruppo.
    pub fn open_training(&mut self, set: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let case_set = cases::CaseSet::from_name(set).ok_or_else(|| self.tr("gruppo di casi sconosciuto", "unknown case group").to_owned())?;
        let event = if case_set.is_2x2() { "222" } else if self.session().event == "333oh" { "333oh" } else { "333" };
        match self.sessions.session_for_event(event, SessionKind::Training, Some(set)).map(|s| s.id) {
            Some(id) => self.open_session(id)?,
            None => {
                let all = cases::cases_of(case_set).iter().map(|c| c.id.clone()).collect();
                self.create_session(event, None, SessionKind::Training, Training { set: set.to_owned(), cases: all })?;
            }
        }
        Ok(self.session_state())
    }

    pub fn rename_session(&mut self, id: &str, name: &str) -> CoreResult<Vec<SessionInfo>> {
        let unknown = || self.tr("sessione sconosciuta", "unknown session").to_owned();
        let id = Uuid::parse_str(id).map_err(|_| unknown())?;
        let name = name.trim();
        if name.is_empty() {
            return Err(self.tr("nome vuoto", "empty name").to_owned());
        }
        if self.sessions.find(id).is_none() {
            return Err(unknown());
        }
        let mut next = self.sessions.clone();
        next.find_mut(id).expect("sessione verificata").name = name.to_owned();
        self.db.save_session_list(&next, now_ms()).map_err(db_err)?;
        self.sessions = next;
        Ok(self.session_list())
    }

    /// Mette le sessioni nell'ordine dato (quelle non nominate restano in fondo, nel loro ordine).
    pub fn reorder_sessions(&mut self, ids: &[String]) -> CoreResult<Vec<SessionInfo>> {
        let ids: Vec<SessionId> = ids.iter().filter_map(|id| Uuid::parse_str(id).ok()).collect();
        let mut next = self.sessions.clone();
        next.reorder(&ids);
        self.db.save_session_list(&next, now_ms()).map_err(db_err)?;
        self.sessions = next;
        Ok(self.session_list())
    }

    pub fn delete_session(&mut self, id: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let id = Uuid::parse_str(id).map_err(|_| self.tr("sessione sconosciuta", "unknown session").to_owned())?;
        let now = now_ms();
        let mut next = self.sessions.clone();
        next.delete_session(id, now);
        self.db.save_session_list(&next, now).map_err(db_err)?;
        self.sessions = next;
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.session_state())
    }

    // -- impostazioni -----------------------------------------------------------------------------

    /// Cambia un'impostazione; restituisce tutte le impostazioni e, se cambia ciò che si legge
    /// nella lista o nelle statistiche (formati, medie, classifica), la sessione aperta.
    pub fn set_setting(&mut self, key: &str, value: Value) -> CoreResult<(serde_json::Map<String, Value>, Option<SessionState>)> {
        let changed = self.settings.update_from(&serde_json::Map::from_iter([(key.to_owned(), value)]));
        let now = now_ms();
        for k in &changed {
            self.db.set_setting(k, self.settings.get(k), now).map_err(db_err)?;
        }
        if changed.iter().any(|k| k == "millis") {
            self.sessions.set_millis(self.millis());
        }
        if changed.iter().any(|k| k == "language") {
            self.sessions.set_lang(self.settings.lang());
        }
        if changed.iter().any(|k| k == "bg_image") {
            self.background_setting_changed()?;
        }
        // il timer si riconfigura solo da fermo: una solve in corso non si tocca
        self.configure_timer();
        self.refresh_idle_text();
        self.timer.take_events();
        let shown = changed.iter().any(|k| LIST_KEYS.contains(&k.as_str()));
        Ok((self.settings.values().clone(), shown.then(|| self.session_state())))
    }

    /// Riporta le impostazioni ai valori predefiniti, tranne lingua, scala e stato della finestra.
    pub fn reset_settings(&mut self) -> CoreResult<(serde_json::Map<String, Value>, SessionState)> {
        let changed = self.settings.reset(None);
        let now = now_ms();
        for key in &changed {
            self.db.set_setting(key, self.settings.get(key), now).map_err(db_err)?;
        }
        // senza `bg_image` lo sfondo non c'è più: il suo file se ne va con l'impostazione
        self.background_setting_changed()?;
        self.sessions.set_millis(self.millis());
        self.configure_timer();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok((self.settings.values().clone(), self.session_state()))
    }

    /// Al primo avvio la lingua segue quella del PC (`locale`: "it-IT", "en-US"...); poi vale
    /// quella scelta nelle impostazioni.
    pub fn first_run(&mut self, locale: &str) -> CoreResult<()> {
        if self.db.meta("first_run").map_err(db_err)?.is_some() {
            return Ok(());
        }
        self.db.set_meta("first_run", &now_ms().to_string()).map_err(db_err)?;
        if !self.db.settings().map_err(db_err)?.contains_key("language") {
            let language = if locale.to_ascii_lowercase().starts_with("it") { "it" } else { "en" };
            if self.settings.set("language", language.into()) {
                // `updated_at = 1`: su un account cloud nuovo si sincronizza normalmente, mentre
                // su un account esistente qualsiasi lingua salvata dall'utente (`updated_at > 1`) vince
                self.db.set_setting("language", self.settings.get("language"), 1).map_err(db_err)?;
                self.sessions.set_lang(self.settings.lang());
                // la sessione vuota nata all'avvio prende il nome nella lingua giusta solo in
                // memoria: si scrive su SQLite con la prima solve, evitando sessioni vuote sul cloud
                if self.sessions.all().len() == 1 && self.session().solves().is_empty() {
                    let name = la_core::model::session_name(1, &self.session().event, self.settings.lang());
                    self.sessions.current_mut().name = name;
                }
            }
        }
        Ok(())
    }

    // -- timer ------------------------------------------------------------------------------------

    fn timer_out(&mut self) -> (Vec<TimerOut>, Option<Patch>) {
        let mut out = Vec::new();
        let mut patch = None;
        for event in self.timer.take_events() {
            match event {
                TimerEvent::Display { text, tone } => out.push(TimerOut::Display { text, tone: tone.as_str() }),
                TimerEvent::State(state) => {
                    if state == TimerState::Idle && self.timer.state() == TimerState::Idle {
                        // tornati a riposo: le impostazioni cambiate nel frattempo valgono da qui
                        self.configure_timer();
                    }
                    out.push(TimerOut::State { state: state.as_str() });
                }
                TimerEvent::Started => out.push(TimerOut::Started),
                TimerEvent::Alert(seconds) => out.push(TimerOut::Alert { seconds }),
                TimerEvent::InspectionDone(penalty) => {
                    self.manual_penalty = penalty;
                    out.push(TimerOut::InspectionDone { penalty: penalty.code() });
                }
                TimerEvent::StackmatLost => out.push(TimerOut::StackmatLost),
                TimerEvent::StackmatRejected(ms) => {
                    out.push(TimerOut::StackmatRejected { time: format_ms(truncate(ms, self.millis()), self.millis(), self.sep(), false) });
                }
                TimerEvent::Finished { raw, penalty } if self.round.is_some() => {
                    // in gara il tempo non è una solve: è il tentativo, da confermare
                    self.round_attempt(raw, penalty);
                    let text = format_solve_for(EventScoring::Time, raw, penalty, self.millis(), self.sep());
                    out.push(TimerOut::Display { text, tone: "timer_idle" });
                }
                TimerEvent::Finished { raw, penalty } => match self.add_solve(raw, penalty, self.timer_input()) {
                    Ok(p) => {
                        out.push(TimerOut::Display { text: p.display.text.clone(), tone: p.display.tone });
                        patch = Some(p);
                    }
                    Err(e) => out.push(TimerOut::Display { text: e, tone: "timer_hold" }),
                },
            }
        }
        (out, patch)
    }

    /// Come cronometra il timer di adesso, per l'origine delle solve.
    fn timer_input(&self) -> Input {
        match self.timer.method() {
            Method::Space => Input::Keyboard,
            Method::Stackmat => Input::Stackmat,
            Method::Manual => Input::Manual,
        }
    }

    // -- Stackmat ---------------------------------------------------------------------------------

    /// Si ascolta l'ingresso audio: metodo "Timer" con lo Stackmat rilevato da solo.
    pub fn stackmat_listening(&self) -> bool {
        self.settings.str("input_method") == "space" && self.settings.bool("stackmat_auto")
    }

    /// Come ascoltare lo Stackmat con le impostazioni attuali; `None` se non si deve ascoltare.
    #[cfg(feature = "audio")]
    pub fn audio_config(&self) -> Option<crate::audio::AudioConfig> {
        let settings = &self.settings;
        self.stackmat_listening().then(|| crate::audio::AudioConfig {
            device: settings.str("stackmat_device").to_owned(),
            protocol: la_stackmat::Protocol::from_name(settings.str("stackmat_protocol")),
            use_header: settings.bool("stackmat_use_header"),
            channel: usize::try_from(settings.int("stackmat_channel")).unwrap_or(0),
        })
    }

    /// Dice all'interfaccia se il timer è passato allo Stackmat: solo a timer fermo e solo se
    /// è cambiato dall'ultima volta (un segnale perso e tornato durante la solve non si vede).
    fn announce_stackmat(&mut self, out: &mut Vec<TimerOut>) {
        let live = self.stackmat_live && self.stackmat_listening();
        if self.timer.state() == TimerState::Idle && live != self.stackmat_told {
            self.stackmat_told = live;
            out.push(TimerOut::StackmatLive { live });
        }
    }

    /// Un pacchetto dello Stackmat (o "segnale perso"). `stamp` del pacchetto e `local_now`
    /// sono sull'orologio dell'ascolto: qui si portano su quello del timer.
    pub fn stackmat_packet(&mut self, mut st: la_stackmat::StackmatState, local_now: f64) -> KeyOut {
        let now = self.now();
        st.stamp += now - local_now;
        if st.on != self.stackmat_live {
            self.stackmat_live = st.on;
            // il cambio di metodo avviene solo a timer fermo: una solve finisce come è partita
            self.configure_timer();
        }
        if self.solve_blocked() && self.timer.state() == TimerState::Idle {
            let mut events = Vec::new();
            self.announce_stackmat(&mut events);
            return KeyOut { handled: false, events, patch: None, round: self.round_view() };
        }
        self.timer.stackmat_state(st, now);
        let (mut events, patch) = self.timer_out();
        self.announce_stackmat(&mut events);
        KeyOut { handled: true, events, patch, round: self.round_view() }
    }

    /// Un tasto premuto o rilasciato all'istante `t` (secondi dell'orologio dell'interfaccia).
    pub fn key(&mut self, down: bool, key: u32, space: bool, t: f64) -> KeyOut {
        self.sync_clock(t);
        if self.solve_blocked() && self.timer.state() == TimerState::Idle {
            return KeyOut::default();
        }
        let handled = if down { self.timer.key_press(key, space, t) } else { self.timer.key_release(key, space, t) };
        let (events, patch) = self.timer_out();
        KeyOut { handled, events, patch, round: self.round_view() }
    }

    /// Esc.
    pub fn cancel(&mut self) -> KeyOut {
        let handled = self.timer.cancel();
        let (events, patch) = self.timer_out();
        KeyOut { handled, events, patch, round: self.round_view() }
    }

    /// La finestra ha perso la tastiera.
    pub fn blur(&mut self) -> KeyOut {
        let now = self.now();
        self.timer.release_keys(now);
        let (events, patch) = self.timer_out();
        KeyOut { handled: true, events, patch, round: self.round_view() }
    }

    /// Aggiorna le cifre mentre il tempo scorre; `None` se il timer non ne ha bisogno.
    pub fn tick(&mut self) -> Option<Vec<TimerOut>> {
        if !self.timer.state().needs_tick() {
            return None;
        }
        let now = self.now();
        self.timer.tick(now);
        let mut events = self.timer_out().0;
        self.announce_stackmat(&mut events);
        Some(events)
    }

    // -- dati dell'app Python ---------------------------------------------------------------------

    fn legacy_text(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.legacy_dir.as_ref()?.join(name)).ok()
    }

    /// Le sessioni dell'app Python sul PC, se ci sono e non sono già state importate.
    pub fn legacy_found(&self) -> Option<LegacyFound> {
        if self.db.meta("legacy_imported").ok()?.is_some() {
            return None;
        }
        let text = self.legacy_text("sessions.json").or_else(|| self.legacy_text("sessions.json.bak"))?;
        let data = legacy::parse_sessions(&text, self.settings.lang(), self.millis(), now_ms()).ok()?;
        let solves = data.sessions.iter().map(|s| s.solves().len()).sum();
        (solves > 0).then_some(LegacyFound { sessions: data.sessions.len(), solves })
    }

    /// Importa sessioni e impostazioni dell'app Python. I suoi file non vengono mai modificati;
    /// le sessioni già importate (stesso identificativo) si saltano.
    pub fn import_legacy(&mut self) -> CoreResult<Imported> {
        self.idle()?;
        let text = self
            .legacy_text("sessions.json")
            .or_else(|| self.legacy_text("sessions.json.bak"))
            .ok_or_else(|| self.tr("nessun dato da importare", "no data to import").to_owned())?;
        let now = now_ms();
        let mut left_out = Vec::new();
        if let Some(saved) = self.legacy_text("settings.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            self.settings = Settings::from_legacy(&saved);
            // tutte, anche quelle uguali al predefinito: una scelta fatta prima (per esempio la
            // lingua del primo avvio) non deve tornare al prossimo avvio
            for (k, v) in self.settings.values() {
                self.db.set_setting(k, v, now).map_err(db_err)?;
            }
            // `bg_image` adesso è il percorso dell'app Python: l'immagine si copia tra i dati
            self.import_background(&mut left_out)?;
        }
        let data = legacy::parse_sessions(&text, self.settings.lang(), self.millis(), now).map_err(|e| e.to_string())?;
        let placeholder = self.sessions.all().len() == 1 && self.sessions.all()[0].solves().is_empty();
        let mut all: Vec<Session> = if placeholder { Vec::new() } else { self.sessions.all().to_vec() };
        let (mut sessions, mut solves) = (0, 0);
        for s in data.sessions {
            if all.iter().all(|x| x.id != s.id) {
                sessions += 1;
                solves += s.solves().len();
                all.push(s);
            }
        }
        let current = data.current.or(Some(self.sessions.current_id()));
        self.sessions = Sessions::new(all, current, self.settings.lang(), self.millis(), now);
        self.db.save_all(&self.sessions, now).map_err(db_err)?;
        // le gare: un file rovinato non ferma l'import delle sessioni
        if let Some(played) = self.legacy_text("competitions.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| legacy::parse_competitions(&v).ok()) {
            self.import_rounds(&played.rounds)?;
        }
        // profilo e obiettivi (`personal.json`): dopo le sessioni, a cui gli obiettivi si legano
        let personal = self.import_personal(now)?;
        left_out.extend(personal.left_out);
        self.db.set_meta("legacy_imported", &now.to_string()).map_err(db_err)?;
        self.undo = UndoStack::new();
        self.configure_timer();
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(Imported { sessions, solves, goals: personal.goals, profile: personal.profile, left_out, boot: self.boot() })
    }

    /// Importa le sessioni di un export di csTimer (il testo del file). Le sessioni di eventi
    /// che l'app non ha (5x5, 6x6...) si saltano e si elencano.
    pub fn import_cstimer(&mut self, text: &str) -> CoreResult<CsImported> {
        self.idle()?;
        if self.round.is_some() {
            return Err(self.tr("Finisci prima la gara", "Finish the competition first").to_owned());
        }
        let parsed = la_store::cstimer::parse_cstimer(text).map_err(|e| e.to_string())?;
        let skipped = parsed.skipped.iter().map(|s| format!("{} ({})", s.name, s.scr_type)).collect();
        let mut next = self.sessions.clone();
        let (sessions, solves) = next.add_imported(parsed.sessions);
        if sessions > 0 {
            self.db.save_all(&next, now_ms()).map_err(db_err)?;
            self.sessions = next;
            self.undo = UndoStack::new();
            self.reset_scrambles();
            self.refresh_idle_text();
            self.timer.take_events();
        }
        Ok(CsImported { sessions, solves, skipped, boot: self.boot() })
    }

    /// Non chiedere più dei dati dell'app Python.
    pub fn dismiss_legacy(&mut self) -> CoreResult<()> {
        self.db.set_meta("legacy_imported", "no").map_err(db_err)
    }

    pub fn shutdown(&self) {
        // la scorta generata da quando si è salvata l'ultima volta
        self.save_scrambles();
        self.scrambles.stop();
    }
}

#[cfg(test)]
mod test_next_averages {
    use super::*;
    use serde_json::json;

    #[test]
    fn single_e_mo3_e_session_only_in_next_averages() {
        let mut core = Core::with_db(Db::open_in_memory().unwrap(), None).unwrap();
        let kinds = vec!["single".to_owned(), "mo3".to_owned(), "ao5".to_owned()];

        // Senza solve non c'è ancora nessun record da battere
        assert_eq!(core.next_averages(&kinds), vec![None, None, None]);

        // Dopo 1 solve (12.00): single PB raggiungibile (< 12.00), mo3/ao5 ancora no
        core.manual_entry("1200").unwrap();
        let out = core.next_averages(&kinds);
        let s = out[0].as_ref().expect("single PB raggiungibile");
        assert_eq!((s.kind.as_str(), s.bpa.as_str(), s.wpa.as_str()), ("single", "", ""));
        assert!(s.pb_possible && !s.pb_guaranteed && !s.pb_session_only);
        assert_eq!(s.pb_needed.as_deref(), Some("12.00"));
        assert!(out[1].is_none() && out[2].is_none());

        // Con 2 solve (12.00, 10.00): mo3 ha BPA/WPA ma nessun PB mo3 precedente
        core.manual_entry("1000").unwrap();
        let out = core.next_averages(&kinds);
        assert_eq!(out[0].as_ref().unwrap().pb_needed.as_deref(), Some("10.00"));
        let mo3 = out[1].as_ref().expect("mo3 BPA/WPA con 2 solve");
        assert_eq!((mo3.kind.as_str(), mo3.bpa.as_str(), mo3.wpa.as_str()), ("mo3", "7.33", "DNF"));
        assert!(!mo3.pb_possible);

        // 3ª solve (11.00) -> mo3 PB = 11.00; ultime 2 = [10.00, 11.00], serve < 11.99 per battere 11.00
        // (10.00 + 11.00 + 11.98 = 32.98 -> /3 = 10.993 -> 10.99; con 11.99 -> 32.99 / 3 = 10.9967 -> 11.00)
        core.manual_entry("1100").unwrap();
        let out = core.next_averages(&kinds);
        let mo3 = out[1].as_ref().unwrap();
        assert!(mo3.pb_possible && !mo3.pb_guaranteed && !mo3.pb_session_only);
        assert_eq!(mo3.pb_needed.as_deref(), Some("11.99"));

        // Seconda sessione più lenta con "solo record della sessione": PB di sessione segnalato come session_only
        core.set_setting("notify_session_only", json!(true)).unwrap();
        core.new_session(Some("333"), Some("Altra")).unwrap();
        core.manual_entry("1500").unwrap();
        let out = core.next_averages(&kinds);
        let s = out[0].as_ref().unwrap();
        assert!(s.pb_possible && s.pb_session_only);
        assert_eq!(s.pb_needed.as_deref(), Some("15.00"));
    }
}
