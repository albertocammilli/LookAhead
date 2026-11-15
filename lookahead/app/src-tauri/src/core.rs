//! Lo stato dell'app e le sue operazioni, senza nulla di Tauri: sessioni, impostazioni, timer,
//! scramble e database. I comandi dell'interfaccia (`lib.rs`) sono involucri sottili attorno a
//! questo, così tutto si prova con dei test normali.
//!
//! L'interfaccia non fa conti: riceve righe già pronte (tempo, medie, etichette) e, dopo ogni
//! modifica, solo la parte della lista che è cambiata ([`Patch`]).

use std::path::Path;
use std::time::Instant;

use la_core::events::{self, Event};
use la_core::model::{Lang, Session, SessionId, SessionKind, Sessions, Solve, Training};
use la_core::settings::Settings;
use la_core::stats::Kind;
use la_core::timefmt::{IntUnit, format_ms, format_solve, format_value, parse_manual, truncate};
use la_core::timer::{Timer, TimerEvent, TimerState};
use la_core::undo::{DeletedSolve, UndoStack};
use la_core::{Penalty, Val};
use la_puzzles::cases::{self, Extraction};
use la_scramble::SystemRng;
use la_store::db::{Db, DbError};
use la_store::legacy;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::scrambles::Scrambles;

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
    pub hint: &'static str,
    pub training: &'static [&'static str],
}

impl EventInfo {
    fn of(e: &'static Event) -> EventInfo {
        EventInfo { id: e.id, name: e.name, short: e.short_name(), puzzle: e.puzzle, wca: e.wca, blind: e.blind, hint: e.hint, training: e.training }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub event: String,
    pub kind: &'static str,
    pub count: usize,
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
    pub recon: String,
    /// Record progressivo della sessione.
    pub pb: bool,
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
}

/// La sessione aperta, per intero.
#[derive(Clone, Debug, Serialize)]
pub struct SessionState {
    pub info: SessionInfo,
    pub rows: Vec<Row>,
    pub stats: Vec<StatRow>,
    pub summary: Summary,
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
    pub scramble: ScrambleInfo,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Testo e colore del tempo a riposo.
    pub display: Display,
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
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct KeyOut {
    pub handled: bool,
    pub events: Vec<TimerOut>,
    /// Presente quando il tasto ha chiuso una solve.
    pub patch: Option<Patch>,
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
    pub boot: Boot,
}

// -- stato ---------------------------------------------------------------------------------------

/// Lo scramble mostrato e quelli di prima.
#[derive(Default)]
struct Shown {
    channel: String,
    text: String,
    case: String,
    /// Scramble già passati, dal più vecchio: "Precedente" torna indietro di uno.
    history: Vec<(String, String)>,
    /// Quelli da cui si è tornati indietro: "Prossimo" li riprende prima di chiederne di nuovi.
    ahead: Vec<(String, String)>,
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
    /// Penalità dell'ispezione da applicare al prossimo tempo scritto a mano.
    manual_penalty: Penalty,
    /// L'orologio dell'interfaccia (secondi) all'ultimo evento, e quando è arrivato.
    clock: Option<(f64, Instant)>,
    /// Cartella dei dati dell'app Python, se c'è.
    legacy_dir: Option<std::path::PathBuf>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Core {
    /// Apre il database (creandolo al primo avvio) e prepara il primo scramble.
    pub fn open(db_path: &Path, legacy_dir: Option<std::path::PathBuf>) -> CoreResult<Core> {
        if let Some(dir) = db_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        Core::with_db(Db::open(db_path).map_err(db_err)?, legacy_dir)
    }

    pub fn with_db(db: Db, legacy_dir: Option<std::path::PathBuf>) -> CoreResult<Core> {
        let settings = Settings::from_saved(&db.settings().map_err(db_err)?);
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
            manual_penalty: Penalty::Ok,
            clock: None,
            legacy_dir,
        };
        core.new_scramble(false);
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
        SessionInfo { id: s.id.to_string(), name: s.name.clone(), event: s.event.clone(), kind: s.kind.as_str(), count: s.solves().len() }
    }

    pub fn session_list(&self) -> Vec<SessionInfo> {
        self.sessions.all().iter().map(Self::session_info).collect()
    }

    fn rows_from(&mut self, from: usize) -> Vec<Row> {
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let session = self.sessions.current_mut();
        let ao5 = session.series(Kind::Ao(5)).to_vec();
        let ao12 = session.series(Kind::Ao(12)).to_vec();
        let pbs = la_core::stats::pb_indices(session.stats().vals());
        let text = |v: Val| if v.is_none() { String::new() } else { format_value(v, millis, &sep) };
        session.solves()[from.min(session.solves().len())..]
            .iter()
            .enumerate()
            .map(|(k, s)| {
                let i = from + k;
                Row {
                    id: s.id.to_string(),
                    time: format_solve(s.raw, s.penalty, millis, &sep),
                    raw: if s.raw > 0 { format_ms(truncate(s.raw, millis), millis, &sep, false) } else { String::new() },
                    pen: s.penalty.code(),
                    date: s.date,
                    ao5: text(ao5[i]),
                    ao12: text(ao12[i]),
                    scramble: s.scramble.clone(),
                    comment: s.comment.clone(),
                    case: s.case.clone(),
                    recon: s.recon.clone(),
                    pb: pbs.binary_search(&i).is_ok(),
                }
            })
            .collect()
    }

    fn stat_rows(&mut self) -> Vec<StatRow> {
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let mut kinds = vec![Kind::Single, Kind::Mo(3)];
        kinds.extend(self.settings.averages().into_iter().map(Kind::Ao));
        let session = self.sessions.current_mut();
        kinds
            .into_iter()
            .map(|kind| {
                let series = session.series(kind);
                let current = series.last().copied().unwrap_or(Val::NONE);
                // il migliore: il primo dei valori più bassi, tra quelli che esistono
                let best = series.iter().enumerate().filter(|(_, v)| !v.is_none()).min_by_key(|(i, v)| (**v, *i));
                StatRow {
                    kind: kind.to_string(),
                    current: format_value(current, millis, &sep),
                    best: best.map_or_else(|| "-".to_owned(), |(_, v)| format_value(*v, millis, &sep)),
                    best_at: best.map(|(i, _)| i),
                }
            })
            .collect()
    }

    fn summary(&self) -> Summary {
        let stats = self.session().stats();
        Summary { count: stats.len(), solved: stats.count_ok(), mean: format_value(stats.mean(), self.millis(), self.sep()) }
    }

    fn scramble_info(&self) -> ScrambleInfo {
        let name = cases::find_case(&self.shown.case).map(|c| c.name_text(self.settings.lang() == Lang::It).to_owned()).unwrap_or_default();
        ScrambleInfo { text: self.shown.text.clone(), case: self.shown.case.clone(), case_name: name, has_previous: !self.shown.history.is_empty() }
    }

    pub fn session_state(&mut self) -> SessionState {
        SessionState {
            info: Self::session_info(self.session()),
            rows: self.rows_from(0),
            stats: self.stat_rows(),
            summary: self.summary(),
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
            scramble: self.scramble_info(),
            can_undo: self.undo.can_undo(),
            can_redo: self.undo.can_redo(),
            display: self.idle_display(),
        }
    }

    /// Il testo del tempo a riposo: l'ultima solve, o lo zero.
    fn idle_display(&self) -> Display {
        let text = match self.session().solves().last() {
            Some(s) => format_solve(s.raw, s.penalty, self.millis(), self.sep()),
            None => format_ms(0, self.millis(), self.sep(), false),
        };
        Display { text, tone: "timer_idle" }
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
            return;
        }
        let (channel, case) = self.pick_channel();
        self.scrambles.want(std::slice::from_ref(&channel));
        self.shown.text = self.scrambles.take(&channel).unwrap_or_default();
        self.shown.case = case;
        self.shown.channel = channel;
    }

    /// Cambio di sessione o di evento: gli scramble di prima non valgono più.
    fn reset_scrambles(&mut self) {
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
        }
        Ok(self.scramble_info())
    }

    // -- solve ------------------------------------------------------------------------------------

    /// Le modifiche si fanno a timer fermo: durante ispezione e solve l'interfaccia non deve
    /// poter cambiare nulla sotto le mani.
    fn idle(&self) -> CoreResult<()> {
        if self.timer.state() == TimerState::Idle { Ok(()) } else { Err("timer in uso".to_owned()) }
    }

    fn index_of(&self, id: &str) -> CoreResult<usize> {
        let id = Uuid::parse_str(id).map_err(|_| "solve sconosciuta".to_owned())?;
        self.session().solves().iter().position(|s| s.id == id).ok_or_else(|| "solve sconosciuta".to_owned())
    }

    /// Registra una solve nella sessione aperta, con lo scramble mostrato, e passa al prossimo.
    fn add_solve(&mut self, raw: i64, penalty: Penalty) -> CoreResult<Patch> {
        let mut solve = Solve::new(raw, penalty, self.shown.text.clone(), now_ms());
        solve.case = self.shown.case.clone();
        let sid = self.sessions.current_id();
        let first = self.session().solves().is_empty();
        self.sessions.current_mut().add_solve(solve.clone());
        if first {
            // la sessione nata vuota si scrive con la sua prima solve
            let position = self.sessions.all().iter().position(|s| s.id == sid).unwrap_or(0);
            self.db.save_session(self.sessions.current(), position, solve.date).map_err(db_err)?;
            self.db.set_current_session(sid).map_err(db_err)?;
        }
        self.db.append_solve(sid, &solve, solve.date).map_err(db_err)?;
        self.shown.ahead.clear();
        self.new_scramble(true);
        self.refresh_idle_text();
        self.timer.take_events();
        let n = self.session().solves().len();
        Ok(self.patch(n - 1))
    }

    /// Tempo scritto a mano (`1234` = 12.34, `16.48+`, `dnf`...).
    pub fn manual_entry(&mut self, text: &str) -> CoreResult<Patch> {
        self.idle()?;
        let unit = match self.settings.str("int_unit") {
            "s" => IntUnit::Seconds,
            "ms" => IntUnit::Millis,
            _ => IntUnit::Centis,
        };
        let (raw, penalty) = parse_manual(text, unit).ok_or_else(|| "tempo non valido".to_owned())?;
        // la penalità dell'ispezione vale se il tempo scritto non ne porta già una più grave
        let penalty = match (penalty, std::mem::take(&mut self.manual_penalty)) {
            (Penalty::Dnf, _) | (_, Penalty::Dnf) => Penalty::Dnf,
            (Penalty::Plus2, _) | (_, Penalty::Plus2) => Penalty::Plus2,
            _ => Penalty::Ok,
        };
        self.add_solve(raw, penalty)
    }

    /// Cambia la penalità di una solve (codice 0, 2000 o -1).
    pub fn set_penalty(&mut self, id: &str, code: i64) -> CoreResult<Patch> {
        self.idle()?;
        let i = self.index_of(id)?;
        self.sessions.current_mut().set_penalty(i, Penalty::from_code(code)).map_err(|e| e.to_string())?;
        self.db.update_solve(&self.session().solves()[i], now_ms()).map_err(db_err)?;
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.patch(i))
    }

    pub fn set_comment(&mut self, id: &str, comment: &str) -> CoreResult<Patch> {
        let i = self.index_of(id)?;
        self.sessions.current_mut().set_comment(i, comment.trim());
        self.db.update_solve(&self.session().solves()[i], now_ms()).map_err(db_err)?;
        Ok(self.patch(i))
    }

    pub fn delete_solve(&mut self, id: &str) -> CoreResult<Patch> {
        self.idle()?;
        let i = self.index_of(id)?;
        let sid = self.sessions.current_id();
        let solve = self.sessions.current_mut().delete_solve(i);
        self.db.delete_solve(solve.id, now_ms()).map_err(db_err)?;
        self.undo.push(DeletedSolve { session_id: sid, index: i, solve });
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.patch(i))
    }

    /// Rimette l'ultima solve eliminata (nella sua sessione, che diventa quella aperta).
    pub fn undo_delete(&mut self) -> CoreResult<Option<SessionState>> {
        self.idle()?;
        let sessions = &self.sessions;
        let Some(action) = self.undo.undo(|id| sessions.find(id).is_some()) else { return Ok(None) };
        let Some(session) = self.sessions.find_mut(action.session_id) else { return Ok(None) };
        session.insert_solve(action.index, action.solve.clone());
        self.db.restore_solve(action.solve.id, now_ms()).map_err(db_err)?;
        self.open_session(action.session_id)?;
        Ok(Some(self.session_state()))
    }

    /// Rifà l'ultima eliminazione annullata.
    pub fn redo_delete(&mut self) -> CoreResult<Option<SessionState>> {
        self.idle()?;
        let Some(action) = self.undo.redo() else { return Ok(None) };
        let Some(session) = self.sessions.find_mut(action.session_id) else { return Ok(None) };
        if let Some(i) = session.solves().iter().position(|s| s.id == action.solve.id) {
            session.delete_solve(i);
            self.db.delete_solve(action.solve.id, now_ms()).map_err(db_err)?;
        }
        self.open_session(action.session_id)?;
        Ok(Some(self.session_state()))
    }

    // -- sessioni ---------------------------------------------------------------------------------

    fn open_session(&mut self, id: SessionId) -> CoreResult<()> {
        if self.sessions.current_id() != id {
            if !self.sessions.set_current(id) {
                return Err("sessione sconosciuta".to_owned());
            }
            self.db.set_current_session(id).map_err(db_err)?;
            self.reset_scrambles();
        }
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(())
    }

    pub fn select_session(&mut self, id: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let id = Uuid::parse_str(id).map_err(|_| "sessione sconosciuta".to_owned())?;
        self.open_session(id)?;
        Ok(self.session_state())
    }

    /// Cambia evento: si apre la sessione normale di quell'evento usata più di recente, o ne
    /// nasce una.
    pub fn select_event(&mut self, event: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let event = events::find_event(event).ok_or_else(|| "evento sconosciuto".to_owned())?.id;
        match self.sessions.session_for_event(event, SessionKind::Normal, None).map(|s| s.id) {
            Some(id) => self.open_session(id)?,
            None => self.create_session(event, None, SessionKind::Normal, Training::default())?,
        }
        Ok(self.session_state())
    }

    fn create_session(&mut self, event: &str, name: Option<&str>, kind: SessionKind, training: Training) -> CoreResult<()> {
        let now = now_ms();
        self.sessions.new_session(event, name, kind, training, now);
        self.db.save_session_list(&self.sessions, now).map_err(db_err)?;
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(())
    }

    /// Sessione nuova dell'evento dato (o di quello della sessione aperta).
    pub fn new_session(&mut self, event: Option<&str>, name: Option<&str>) -> CoreResult<SessionState> {
        self.idle()?;
        let event = event.map_or_else(|| self.session().event.clone(), str::to_owned);
        let event = events::find_event(&event).ok_or_else(|| "evento sconosciuto".to_owned())?.id;
        self.create_session(event, name, SessionKind::Normal, Training::default())?;
        Ok(self.session_state())
    }

    /// Sessione di Algorithm trainer per un gruppo di casi: quella usata più di recente, o una
    /// nuova con tutti i casi del gruppo.
    pub fn open_training(&mut self, set: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let case_set = cases::CaseSet::from_name(set).ok_or_else(|| "gruppo di casi sconosciuto".to_owned())?;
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
        let id = Uuid::parse_str(id).map_err(|_| "sessione sconosciuta".to_owned())?;
        let name = name.trim();
        if name.is_empty() {
            return Err("nome vuoto".to_owned());
        }
        self.sessions.find_mut(id).ok_or_else(|| "sessione sconosciuta".to_owned())?.name = name.to_owned();
        self.db.save_session_list(&self.sessions, now_ms()).map_err(db_err)?;
        Ok(self.session_list())
    }

    pub fn delete_session(&mut self, id: &str) -> CoreResult<SessionState> {
        self.idle()?;
        let id = Uuid::parse_str(id).map_err(|_| "sessione sconosciuta".to_owned())?;
        let now = now_ms();
        self.sessions.delete_session(id, now);
        self.db.save_session_list(&self.sessions, now).map_err(db_err)?;
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.session_state())
    }

    // -- impostazioni -----------------------------------------------------------------------------

    /// Cambia un'impostazione; restituisce tutte le impostazioni e la sessione aperta (formati
    /// e tabella possono essere cambiati).
    pub fn set_setting(&mut self, key: &str, value: Value) -> CoreResult<(serde_json::Map<String, Value>, SessionState)> {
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
        // il timer si riconfigura solo da fermo: una solve in corso non si tocca
        if self.timer.state() == TimerState::Idle {
            self.timer.configure(self.settings.timer_config(false));
        }
        self.refresh_idle_text();
        self.timer.take_events();
        Ok((self.settings.values().clone(), self.session_state()))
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
                        let config = self.settings.timer_config(false);
                        if *self.timer.config() != config {
                            self.timer.configure(config);
                        }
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
                TimerEvent::Finished { raw, penalty } => match self.add_solve(raw, penalty) {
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

    /// Un tasto premuto o rilasciato all'istante `t` (secondi dell'orologio dell'interfaccia).
    pub fn key(&mut self, down: bool, key: u32, space: bool, t: f64) -> KeyOut {
        self.sync_clock(t);
        let handled = if down { self.timer.key_press(key, space, t) } else { self.timer.key_release(key, space, t) };
        let (events, patch) = self.timer_out();
        KeyOut { handled, events, patch }
    }

    /// Esc.
    pub fn cancel(&mut self) -> KeyOut {
        let handled = self.timer.cancel();
        let (events, patch) = self.timer_out();
        KeyOut { handled, events, patch }
    }

    /// La finestra ha perso la tastiera.
    pub fn blur(&mut self) -> KeyOut {
        let now = self.now();
        self.timer.release_keys(now);
        let (events, patch) = self.timer_out();
        KeyOut { handled: true, events, patch }
    }

    /// Aggiorna le cifre mentre il tempo scorre; `None` se il timer non ne ha bisogno.
    pub fn tick(&mut self) -> Option<Vec<TimerOut>> {
        if !self.timer.state().needs_tick() {
            return None;
        }
        let now = self.now();
        self.timer.tick(now);
        Some(self.timer_out().0)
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
        let text = self.legacy_text("sessions.json").or_else(|| self.legacy_text("sessions.json.bak")).ok_or("nessun dato da importare")?;
        let now = now_ms();
        if let Some(saved) = self.legacy_text("settings.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            self.settings = Settings::from_legacy(&saved);
            for (k, v) in self.settings.values() {
                if Settings::default_of(k) != Some(v) {
                    self.db.set_setting(k, v, now).map_err(db_err)?;
                }
            }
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
        self.db.set_meta("legacy_imported", &now.to_string()).map_err(db_err)?;
        self.undo = UndoStack::new();
        self.timer.configure(self.settings.timer_config(false));
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(Imported { sessions, solves, boot: self.boot() })
    }

    /// Non chiedere più dei dati dell'app Python.
    pub fn dismiss_legacy(&mut self) -> CoreResult<()> {
        self.db.set_meta("legacy_imported", "no").map_err(db_err)
    }

    pub fn shutdown(&self) {
        self.scrambles.stop();
    }
}
