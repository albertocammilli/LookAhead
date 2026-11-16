//! Look Ahead con l'interfaccia nativa (Slint, disegnatore software): piano, punto 11 G, passo 6.
//!
//! Lo stato dell'app è quello di `la-app` ([`Core`]), chiamato direttamente sul thread
//! dell'interfaccia: niente IPC, niente serializzazione. Il core si apre in un thread mentre
//! nasce la finestra; il lavoro che non serve al primo disegno (scorta degli scramble, tabelle
//! dei risolutori, Stackmat) parte dopo il primo giro del ciclo degli eventi.
//!
//! Variabili d'ambiente:
//! - `LOOKAHEAD_DATA_DIR`: cartella dei dati (prove: una COPIA), altrimenti quella dell'app;
//! - `LOOKAHEAD_LEGACY_DIR`: cartella dell'app Python (si legge soltanto);
//! - `LOOKAHEAD_AVVIO=<file>`: tappe dell'avvio (le legge `tools/misure/misura_avvio.ps1`);
//! - `LOOKAHEAD_FOTO=<png>`: schermata senza finestra, poi esce (vedi `foto.rs`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod foto;
mod sfondo;
mod tema;
mod testi;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use la_app::audio::{self, AudioConfig, AudioEvent};
use la_app::avvio;
use la_app::core::{Core, KeyOut, Patch, Row, ScrambleInfo, SessionState, StatRow, Summary, TimerOut};
use la_core::model::Lang;
use la_core::timer::TimerState;
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, TimerMode, VecModel};

use tema::Colori;

// -- dati ----------------------------------------------------------------------------------------

/// La cartella dei dati: `LOOKAHEAD_DATA_DIR`, oppure la stessa dell'app Tauri
/// (`%APPDATA%\it.lookahead.app`), così le due app leggono lo stesso database.
fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("LOOKAHEAD_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("it.lookahead.app")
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

// -- lista dei tempi -----------------------------------------------------------------------------

/// Le righe della sessione aperta, dalla più vecchia; la lista le mostra dalla più recente e le
/// costruisce solo quando la ListView le chiede (quelle visibili).
struct Righe {
    righe: RefCell<Vec<Row>>,
    scelta: RefCell<Option<String>>,
    notify: ModelNotify,
}

impl Righe {
    /// La posizione nella sessione della riga `row` della lista.
    fn indice(&self, row: usize) -> Option<usize> {
        self.righe.borrow().len().checked_sub(row + 1)
    }
}

impl Model for Righe {
    type Data = Riga;

    fn row_count(&self) -> usize {
        self.righe.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<Riga> {
        let i = self.indice(row)?;
        let righe = self.righe.borrow();
        let r = righe.get(i)?;
        Some(Riga {
            n: i as i32 + 1,
            tempo: r.time.as_str().into(),
            ao5: r.ao5.as_str().into(),
            ao12: r.ao12.as_str().into(),
            pb: r.pb,
            pb5: r.pb5,
            pb12: r.pb12,
            dnf: r.pen == -1,
            scelta: self.scelta.borrow().as_deref() == Some(r.id.as_str()),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

// -- app -----------------------------------------------------------------------------------------

struct App {
    ui: slint::Weak<AppWindow>,
    me: Weak<App>,
    core: RefCell<Core>,
    /// L'orologio del timer: secondi da qui (il core lo riceve con ogni tasto).
    epoca: Instant,
    tick: slint::Timer,
    righe: Rc<Righe>,
    evento: RefCell<String>,
    eventi: Vec<(String, String, bool)>,
    colori: RefCell<Colori>,
    lang: Cell<Lang>,
    dati: PathBuf,
    /// L'ascolto dello Stackmat in corso, con la configurazione con cui è partito.
    orecchie: RefCell<Option<(AudioConfig, audio::Listener)>>,
}

thread_local! {
    static APP: RefCell<Weak<App>> = const { RefCell::new(Weak::new()) };
}

/// Canali il cui primo scramble è pronto (dal thread degli scramble): li raccoglie il thread
/// dell'interfaccia. Il primo può arrivare prima che esista il ciclo degli eventi.
static SCRAMBLE_PRONTI: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Esegue `f` sull'app, nel thread dell'interfaccia.
fn sull_app(f: impl FnOnce(&App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with(|a| a.borrow().upgrade()) {
            f(&app);
        }
    });
}

fn tono(colori: &Colori, tone: &str) -> slint::Color {
    colori.get(tone)
}

fn data(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms).single().map(|d| d.format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default()
}

impl App {
    fn adesso(&self) -> f64 {
        self.epoca.elapsed().as_secs_f64()
    }

    fn errore(&self, errore: String) {
        eprintln!("Look Ahead: {errore}");
    }

    // -- sessione, righe, statistiche -----------------------------------------------------------

    fn sessione(&self, s: SessionState) {
        let Some(ui) = self.ui.upgrade() else { return };
        *self.evento.borrow_mut() = s.info.event.clone();
        ui.set_sessione_nome(s.info.name.as_str().into());
        let nome = self.eventi.iter().find(|(id, _, _)| *id == s.info.event).map_or(s.info.event.clone(), |(_, n, _)| n.clone());
        ui.set_evento_nome(nome.into());
        self.aggiorna_eventi();
        let ultimo = s.rows.last().map(|r| r.time.clone());
        *self.righe.righe.borrow_mut() = s.rows;
        *self.righe.scelta.borrow_mut() = None;
        self.righe.notify.reset();
        self.numeri(s.stats, &s.summary, s.can_undo, s.can_redo);
        self.scramble(&s.scramble);
        let zero = if self.core.borrow().settings().bool("millis") { "0.000" } else { "0.00" };
        ui.set_tempo(ultimo.unwrap_or_else(|| zero.to_owned()).into());
        ui.set_colore_tempo(tono(&self.colori.borrow(), "timer_idle"));
        self.dettaglio();
    }

    fn patch(&self, p: Patch) {
        let Some(ui) = self.ui.upgrade() else { return };
        {
            let mut righe = self.righe.righe.borrow_mut();
            let da = p.from.min(righe.len());
            righe.splice(da.., p.rows);
            let mut scelta = self.righe.scelta.borrow_mut();
            if scelta.as_ref().is_some_and(|id| !righe.iter().any(|r| r.id == *id)) {
                *scelta = None;
            }
        }
        self.righe.notify.reset();
        self.numeri(p.stats, &p.summary, p.can_undo, p.can_redo);
        self.scramble(&p.scramble);
        ui.set_tempo(p.display.text.into());
        ui.set_colore_tempo(tono(&self.colori.borrow(), p.display.tone));
        self.dettaglio();
    }

    fn numeri(&self, stats: Vec<StatRow>, summary: &Summary, can_undo: bool, can_redo: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let righe: Vec<Stat> = stats
            .iter()
            .map(|s| Stat { nome: testi::statistica(lang, &s.kind).into(), attuale: s.current.as_str().into(), migliore: s.best.as_str().into() })
            .collect();
        ui.set_stats(ModelRc::new(VecModel::from(righe)));
        let media = |kind: &str| stats.iter().find(|s| s.kind == kind).map(|s| s.current.clone()).filter(|v| !v.is_empty() && v != "-");
        let medie: Vec<String> = ["ao5", "ao12"].iter().filter_map(|k| media(k).map(|v| format!("{k}  {v}"))).collect();
        ui.set_medie(medie.join("      ").into());
        ui.set_riepilogo(if summary.count == 0 { String::new() } else { testi::riepilogo(lang, summary.solved, summary.count, &summary.mean) }.into());
        ui.set_puo_annullare(can_undo);
        ui.set_puo_ripetere(can_redo);
    }

    fn scramble(&self, s: &ScrambleInfo) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_scramble(s.text.as_str().into());
        ui.set_scramble_precedente(s.has_previous);
    }

    fn aggiorna_eventi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let scelto = self.evento.borrow();
        let eventi: Vec<Evento> = self.eventi.iter().map(|(id, nome, wca)| Evento { id: id.as_str().into(), nome: nome.as_str().into(), wca: *wca, scelto: *id == *scelto }).collect();
        ui.set_eventi(ModelRc::new(VecModel::from(eventi)));
    }

    /// Il dettaglio a destra: la solve scelta nella lista, altrimenti l'ultima. Sotto il tempo,
    /// il tempo del timer dell'ultima solve se ha una penalità.
    fn dettaglio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let righe = self.righe.righe.borrow();
        let scelta = self.righe.scelta.borrow();
        let i = scelta.as_ref().and_then(|id| righe.iter().position(|r| r.id == *id)).or(righe.len().checked_sub(1));
        let d = match i.map(|i| (i, &righe[i])) {
            Some((i, r)) => Dettaglio {
                c: true,
                n: i as i32 + 1,
                tempo: r.time.as_str().into(),
                grezzo: if r.pen != 0 && !r.raw.is_empty() { r.raw.as_str().into() } else { Default::default() },
                data: data(r.date).into(),
                scramble: r.scramble.as_str().into(),
                commento: r.comment.as_str().into(),
                pen: r.pen as i32,
                senza_tempo: r.raw.is_empty(),
                pb: r.pb,
            },
            None => Dettaglio::default(),
        };
        ui.set_dettaglio(d);
        let sotto = match righe.last() {
            Some(r) if r.pen != 0 && !r.raw.is_empty() => format!("{} {}", if self.lang.get() == Lang::It { "Tempo del timer" } else { "Timer time" }, r.raw),
            _ => String::new(),
        };
        ui.set_sotto_tempo(sotto.into());
    }

    /// La solve del dettaglio (id e penalità).
    fn solve_del_dettaglio(&self) -> Option<(String, i64)> {
        let righe = self.righe.righe.borrow();
        let scelta = self.righe.scelta.borrow();
        let r = match scelta.as_ref() {
            Some(id) => righe.iter().find(|r| r.id == *id),
            None => righe.last(),
        }?;
        Some((r.id.clone(), r.pen))
    }

    fn scegli(&self, row: usize) {
        let Some(i) = self.righe.indice(row) else { return };
        let id = self.righe.righe.borrow()[i].id.clone();
        {
            let mut scelta = self.righe.scelta.borrow_mut();
            *scelta = if scelta.as_deref() == Some(id.as_str()) { None } else { Some(id) };
        }
        self.righe.notify.reset();
        self.dettaglio();
    }

    fn deseleziona(&self) {
        if self.righe.scelta.borrow_mut().take().is_some() {
            self.righe.notify.reset();
            self.dettaglio();
        }
    }

    // -- timer ----------------------------------------------------------------------------------

    fn occupato(&self) -> bool {
        self.core.borrow().timer_state() != TimerState::Idle
    }

    /// Un tasto dalla finestra; `true` se l'app l'ha usato. Le regole sono quelle di
    /// `+page.svelte` (`onKeyDown` / `onKeyUp`).
    fn tasto(&self, giu: bool, testo: &str, ripetuto: bool, ctrl: bool) -> bool {
        let t = self.adesso();
        let spazio = testo == " ";
        let occupato = self.occupato();
        if testo == "\u{1b}" {
            if giu {
                if occupato {
                    let out = self.core.borrow_mut().cancel();
                    self.tasto_fatto(out);
                } else {
                    self.deseleziona();
                }
            }
            return true;
        }
        if giu && !occupato && ctrl {
            match testo.to_lowercase().as_str() {
                "z" | "\u{1a}" => self.annulla(),
                "y" | "\u{19}" => self.ripeti(),
                _ => return false,
            }
            return true;
        }
        if giu {
            // a riposo conta solo la barra; durante la solve qualsiasi tasto può fermare il timer
            if !spazio && self.core.borrow().timer_state() != TimerState::Running {
                return false;
            }
            if ripetuto {
                return true;
            }
        } else if !spazio && !occupato {
            return false;
        }
        let codice = if spazio { 32 } else { testo.chars().next().map_or(0, |c| c.to_ascii_uppercase() as u32) };
        let out = self.core.borrow_mut().key(giu, codice, spazio, t);
        self.tasto_fatto(out);
        true
    }

    fn tasto_fatto(&self, out: KeyOut) {
        self.timer(out.events);
        if let Some(patch) = out.patch {
            *self.righe.scelta.borrow_mut() = None;
            self.patch(patch);
        }
        self.segui_timer();
    }

    fn timer(&self, eventi: Vec<TimerOut>) {
        let Some(ui) = self.ui.upgrade() else { return };
        for evento in eventi {
            match evento {
                TimerOut::Display { text, tone } => {
                    ui.set_tempo(text.into());
                    ui.set_colore_tempo(tono(&self.colori.borrow(), tone));
                }
                TimerOut::State { state } => ui.set_occupato(state != "idle"),
                // avvisi dell'ispezione e dello Stackmat: arriveranno con gli avvisi a schermo
                _ => {}
            }
        }
    }

    /// Mentre il tempo scorre (o l'ispezione conta) le cifre si aggiornano ogni 8 ms.
    fn segui_timer(&self) {
        let serve = self.core.borrow().timer_state().needs_tick();
        if serve && !self.tick.running() {
            let me = self.me.clone();
            self.tick.start(TimerMode::Repeated, Duration::from_millis(8), move || {
                if let Some(app) = me.upgrade() {
                    let eventi = app.core.borrow_mut().tick();
                    match eventi {
                        Some(eventi) => app.timer(eventi),
                        None => app.segui_timer(),
                    }
                }
            });
        } else if !serve && self.tick.running() {
            self.tick.stop();
        }
    }

    fn tastiera_persa(&self) {
        if self.occupato() {
            let out = self.core.borrow_mut().blur();
            self.tasto_fatto(out);
        }
    }

    // -- azioni ---------------------------------------------------------------------------------

    fn penalita(&self, codice: i64) {
        let Some((id, pen)) = self.solve_del_dettaglio() else { return };
        let esito = self.core.borrow_mut().set_penalty(&id, if pen == codice { 0 } else { codice });
        match esito {
            Ok(p) => self.patch(p),
            Err(e) => self.errore(e),
        }
    }

    fn elimina(&self) {
        let Some((id, _)) = self.solve_del_dettaglio() else { return };
        let esito = self.core.borrow_mut().delete_solve(&id);
        match esito {
            Ok(p) => self.patch(p),
            Err(e) => self.errore(e),
        }
    }

    fn annulla(&self) {
        let esito = self.core.borrow_mut().undo_delete();
        match esito {
            Ok(Some(s)) => self.sessione(s),
            Ok(None) => {}
            Err(e) => self.errore(e),
        }
    }

    fn ripeti(&self) {
        let esito = self.core.borrow_mut().redo_delete();
        match esito {
            Ok(Some(s)) => self.sessione(s),
            Ok(None) => {}
            Err(e) => self.errore(e),
        }
    }

    fn scramble_prima(&self) {
        let esito = self.core.borrow_mut().previous_scramble();
        match esito {
            Ok(s) => self.scramble(&s),
            Err(e) => self.errore(e),
        }
    }

    fn scramble_dopo(&self) {
        let esito = self.core.borrow_mut().next_scramble();
        match esito {
            Ok(s) => self.scramble(&s),
            Err(e) => self.errore(e),
        }
    }

    fn scegli_evento(&self, id: &str) {
        if self.occupato() {
            return;
        }
        let esito = self.core.borrow_mut().select_event(id);
        match esito {
            Ok(s) => self.sessione(s),
            Err(e) => self.errore(e),
        }
    }

    /// Lo scramble che mancava all'avvio è pronto.
    fn scramble_pronti(&self) {
        let canali: Vec<String> = std::mem::take(&mut *SCRAMBLE_PRONTI.lock().unwrap_or_else(|p| p.into_inner()));
        for canale in canali {
            let info = self.core.borrow_mut().scramble_ready(&canale);
            if let Some(info) = info {
                self.scramble(&info);
            }
        }
    }

    // -- Stackmat -------------------------------------------------------------------------------

    /// Avvia, ferma o riavvia l'ascolto secondo le impostazioni.
    fn ascolto(&self) {
        let voluto = self.core.borrow().audio_config();
        let mut orecchie = self.orecchie.borrow_mut();
        if orecchie.as_ref().map(|(c, _)| c) == voluto.as_ref() {
            return;
        }
        // lasciar cadere l'ascolto di prima lo ferma
        *orecchie = None;
        let Some(config) = voluto else { return };
        let epoca = self.epoca;
        let ascolto = audio::Listener::start(config.clone(), move |evento, ora_ascolto| {
            if let AudioEvent::State(stato) = evento {
                // l'istante della chiamata, sull'orologio del timer: il ritardo della coda fino al
                // thread dell'interfaccia non deve finire nel tempo
                let qui = epoca.elapsed().as_secs_f64();
                sull_app(move |app| {
                    let ritardo = app.adesso() - qui;
                    let out = {
                        let mut core = app.core.borrow_mut();
                        core.sync_clock(app.adesso());
                        core.stackmat_packet(stato, ora_ascolto + ritardo)
                    };
                    if !out.events.is_empty() || out.patch.is_some() {
                        app.tasto_fatto(out);
                    }
                });
            }
        });
        *orecchie = Some((config, ascolto));
    }

    /// Il lavoro che non serve al primo disegno, una volta sola.
    fn dopo_il_primo_disegno(&self) {
        self.core.borrow_mut().startup_done();
        self.ascolto();
        // la foto si legge solo adesso: il primo disegno ha i bagliori del tema
        if let Some(foto) = self.foto() {
            // con la foto i pannelli sono sempre traslucidi
            if let Some(ui) = self.ui.upgrade() {
                tema::applica(&ui, self.core.borrow().settings(), &self.colori.borrow(), true);
            }
            sfondo::carica(foto, self.ui.clone());
        }
    }

    /// Il file dell'immagine di sfondo, se c'è.
    fn foto(&self) -> Option<PathBuf> {
        let nome = self.core.borrow().settings().str("bg_image").to_owned();
        (!nome.is_empty()).then(|| self.dati.join(&nome)).filter(|p| p.is_file())
    }
}

fn main() -> Result<(), slint::PlatformError> {
    avvio::mark("main");
    let foto = foto::chiesta();
    let dati = data_dir();
    // il core si apre mentre nasce la finestra
    let percorso = dati.join("lookahead.db");
    let apertura = std::thread::Builder::new()
        .name("apertura".to_owned())
        .spawn(move || {
            avvio::mark("core_inizio");
            let pronto: la_app::scrambles::Listener = Arc::new(|canale: &str| {
                SCRAMBLE_PRONTI.lock().unwrap_or_else(|p| p.into_inner()).push(canale.to_owned());
                sull_app(App::scramble_pronti);
            });
            let core = Core::open_with(&percorso, legacy_dir(), Some(pronto));
            avvio::mark("core_fine");
            core
        })
        .expect("thread di apertura");

    let ui = AppWindow::new()?;
    avvio::mark("setup");
    let mut core = match apertura.join().expect("apertura dei dati") {
        Ok(core) => core,
        Err(errore) => {
            eprintln!("errore durante l'avvio di Look Ahead: {errore}");
            std::process::exit(1);
        }
    };
    let epoca = Instant::now();
    core.sync_clock(0.0);
    let boot = core.boot();
    let lang = core.settings().lang();
    let colori = Colori::da(core.settings());
    tema::applica(&ui, core.settings(), &colori, false);
    testi::applica(&ui, lang);
    ui.set_nascondi_occupato(core.settings().bool("hide_while_timing"));
    let eventi = boot.events.iter().map(|e| (e.id.to_owned(), e.name.to_owned(), e.wca)).collect();

    let righe = Rc::new(Righe { righe: RefCell::new(Vec::new()), scelta: RefCell::new(None), notify: ModelNotify::default() });
    ui.set_righe(ModelRc::from(righe.clone()));
    let app = Rc::new_cyclic(|me| App {
        ui: ui.as_weak(),
        me: me.clone(),
        core: RefCell::new(core),
        epoca,
        tick: slint::Timer::default(),
        righe,
        evento: RefCell::new(String::new()),
        eventi,
        colori: RefCell::new(colori),
        lang: Cell::new(lang),
        dati,
        orecchie: RefCell::new(None),
    });
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(&app));
    app.sessione(boot.session);
    ui.set_tempo(boot.display.text.as_str().into());
    ui.set_colore_tempo(tono(&app.colori.borrow(), boot.display.tone));
    // uno scramble arrivato prima che ci fosse l'app
    app.scramble_pronti();

    macro_rules! collega {
        ($metodo:ident, |$app:ident $(, $arg:ident)*| $corpo:expr) => {{
            let $app = app.clone();
            ui.$metodo(move |$($arg),*| $corpo);
        }};
    }
    collega!(on_tasto, |app, giu, testo, ripetuto, ctrl| app.tasto(giu, &testo, ripetuto, ctrl));
    collega!(on_tastiera_persa, |app| app.tastiera_persa());
    collega!(on_scegli, |app, riga| app.scegli(riga.max(0) as usize));
    collega!(on_scegli_evento, |app, id| app.scegli_evento(&id));
    collega!(on_penalita, |app, codice| app.penalita(codice as i64));
    collega!(on_elimina, |app| app.elimina());
    collega!(on_annulla, |app| app.annulla());
    collega!(on_ripeti, |app| app.ripeti());
    collega!(on_scramble_prima, |app| app.scramble_prima());
    collega!(on_scramble_dopo, |app| app.scramble_dopo());

    if let Some(foto) = foto {
        if let Some(immagini) = app.foto().and_then(|p| sfondo::prepara(&p)) {
            tema::applica(&ui, app.core.borrow().settings(), &app.colori.borrow(), true);
            sfondo::mostra(&ui, immagini);
        }
        foto.scatta(&ui)?;
        app.core.borrow().shutdown();
        return Ok(());
    }

    // il disegnatore software non avvisa dei fotogrammi: il primo giro del ciclo degli eventi
    // viene subito dopo il primo disegno
    {
        let app = app.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            avvio::mark("contenuto");
            slint::Timer::single_shot(Duration::from_millis(50), move || app.dopo_il_primo_disegno());
        });
    }

    ui.run()?;
    // chiusura: scramble e scorta salvati, ascolto fermato
    app.orecchie.borrow_mut().take();
    app.core.borrow().shutdown();
    Ok(())
}
