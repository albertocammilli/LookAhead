//! Lo stato dell'interfaccia nativa e le risposte ai gesti: tutto passa da [`Core`] (in
//! `la-app`), chiamato direttamente sul thread dell'interfaccia. Le regole sono quelle di
//! `app/src/lib/app.svelte.ts` e `routes/+page.svelte`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use la_app::audio::{self, AudioConfig, AudioEvent, AudioStatus};
use la_app::core::{Core, KeyOut, Patch, Ranks, Row, ScrambleInfo, SessionInfo, SessionState, StatRow, Summary, TimerOut};
use la_core::model::Lang;
use la_core::timer::TimerState;
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, TimerMode, VecModel};

use crate::tema::{self, Colori};
use crate::testi::{self, Frasi};
use crate::puzzle::Anteprima;
use crate::{AppWindow, Dati, Dettaglio, Domanda, PillolaRecord, Riga, RigaMedia, RigaPillole, Stat, Voce, sfondo, sistema};

mod account;
mod aggiornamenti;
mod andamento;
mod benvenuto;
mod cubo;
mod fmc;
mod gara;
mod obiettivi;
mod grafico_grande;
mod impostazioni;
mod intro;
mod legali;
mod profilo;
mod statistiche;
mod riproduzione;
mod scorciatoie;
pub use statistiche::colonne;
mod spazio;
mod tempo;
mod trainer;

// -- lista dei tempi -----------------------------------------------------------------------------

/// Le righe della sessione aperta, dalla più vecchia; la lista le mostra dalla più recente (solo
/// quelle della ricerca, se c'è) e le costruisce solo quando la ListView le chiede.
pub struct Righe {
    pub righe: RefCell<Vec<Row>>,
    /// Posizioni delle solve trovate dalla ricerca, in ordine; `None` = tutte.
    filtro: RefCell<Option<Vec<usize>>>,
    scelta: RefCell<Option<String>>,
    /// Classifica dei record di singolo, ao5 e ao12: posizione della solve → posto.
    posti: RefCell<[HashMap<usize, u32>; 3]>,
    /// Classifica generale tra tutte le sessioni normali dell'evento.
    posti_globali: RefCell<[HashMap<usize, u32>; 3]>,
    /// Le solve con il record di sempre dell'evento (singolo, ao5, ao12) e se i posti sono
    /// della sola sessione.
    sempre: RefCell<([Option<usize>; 3], bool)>,
    notify: ModelNotify,
}

impl Righe {
    pub fn new() -> Righe {
        Righe {
            righe: RefCell::new(Vec::new()),
            filtro: RefCell::new(None),
            scelta: RefCell::new(None),
            posti: RefCell::new(Default::default()),
            posti_globali: RefCell::new(Default::default()),
            sempre: RefCell::new(Default::default()),
            notify: ModelNotify::default(),
        }
    }

    fn metti_posti(&self, ranks: &Ranks) {
        let mappa = |v: &Vec<(usize, u32)>| v.iter().copied().collect::<HashMap<usize, u32>>();
        *self.posti.borrow_mut() = [mappa(&ranks.single), mappa(&ranks.ao5), mappa(&ranks.ao12)];
        *self.posti_globali.borrow_mut() = [mappa(&ranks.global_single), mappa(&ranks.global_ao5), mappa(&ranks.global_ao12)];
        *self.sempre.borrow_mut() = (ranks.ever, ranks.session_only);
    }

    /// La solve `i` ha il record di sempre dell'evento per singolo (0), ao5 (1) o ao12 (2).
    pub fn di_sempre(&self, k: usize, i: usize) -> bool {
        self.sempre.borrow().0[k] == Some(i)
    }

    /// I posti in classifica sono della sola sessione ("solo i record della sessione").
    pub fn della_sessione(&self) -> bool {
        self.sempre.borrow().1
    }

    /// Il posto in classifica della solve `i` per singolo (0), ao5 (1) o ao12 (2).
    pub fn posto(&self, k: usize, i: usize) -> Option<u32> {
        self.posti.borrow()[k].get(&i).copied()
    }

    /// Il posto nella classifica generale dell'evento della solve `i` per singolo (0), ao5 (1) o ao12 (2).
    pub fn posto_globale(&self, k: usize, i: usize) -> Option<u32> {
        self.posti_globali.borrow()[k].get(&i).copied()
    }

    /// La solve del dettaglio: quella scelta, altrimenti l'ultima (come l'app Python, che la
    /// evidenzia anche nella lista).
    fn del_dettaglio(&self) -> Option<usize> {
        let righe = self.righe.borrow();
        match self.scelta.borrow().as_ref() {
            Some(id) => righe.iter().position(|r| r.id == *id),
            None => righe.len().checked_sub(1),
        }
    }

    /// La posizione nella sessione della riga `row` della lista.
    fn indice(&self, row: usize) -> Option<usize> {
        match &*self.filtro.borrow() {
            Some(f) => f.len().checked_sub(row + 1).map(|k| f[k]),
            None => self.righe.borrow().len().checked_sub(row + 1),
        }
    }
}

impl Model for Righe {
    type Data = Riga;

    fn row_count(&self) -> usize {
        match &*self.filtro.borrow() {
            Some(f) => f.len(),
            None => self.righe.borrow().len(),
        }
    }

    fn row_data(&self, row: usize) -> Option<Riga> {
        let i = self.indice(row)?;
        // si accende la solve scelta; senza una scelta l'ultima, che è quella del dettaglio
        let scelta = {
            let righe = self.righe.borrow();
            match self.scelta.borrow().as_ref() {
                Some(id) => righe.get(i).is_some_and(|r| r.id == *id),
                None => i + 1 == righe.len(),
            }
        };
        let righe = self.righe.borrow();
        let r = righe.get(i)?;
        let tag = |k: usize| self.posto(k, i).map(testi::posto).unwrap_or_default().into();
        Some(Riga {
            n: i as i32 + 1,
            // il "+" del +2 diventa una targhetta a parte
            tempo: if r.pen == 2000 { r.time.trim_end_matches('+') } else { r.time.as_str() }.into(),
            piu2: r.pen == 2000,
            // l'asterisco segna le solve con qualcosa scritto: commento o ricostruzione
            nota: !r.comment.is_empty() || !r.recon.is_empty(),
            dnf: r.pen == -1,
            // le medie che non ci sono: "-" come `format_value`
            ao5: if r.ao5.is_empty() { "-".into() } else { r.ao5.as_str().into() },
            ao12: if r.ao12.is_empty() { "-".into() } else { r.ao12.as_str().into() },
            pb: r.pb,
            pb5: r.pb5,
            pb12: r.pb12,
            tag: tag(0),
            tag5: tag(1),
            tag12: tag(2),
            oro: !self.della_sessione() || self.di_sempre(0, i),
            oro5: !self.della_sessione() || self.di_sempre(1, i),
            oro12: !self.della_sessione() || self.di_sempre(2, i),
            scelta,
            caso: r.case_label.as_str().into(),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

// -- app -----------------------------------------------------------------------------------------

/// Cosa aspetta la risposta della finestra di domanda.
enum Attesa {
    Rinomina(String),
    EliminaSessione(String),
    AggiungiMedia,
    RipristinaTutto,
    RipristinaBackup(String),
    Scramble,
    GaraRiserva,
    GaraAbbandona,
    GaraElimina(String),
    EliminaObiettivo(String),
    AccountAccesso,
    AccountEsci,
    AccountElimina,
}

/// Un evento nel menu: id, nome, nome corto, WCA.
pub struct EventoInfo {
    pub id: String,
    pub nome: String,
    pub corto: String,
    pub wca: bool,
}

pub struct App {
    pub ui: slint::Weak<AppWindow>,
    pub me: Weak<App>,
    pub core: RefCell<Core>,
    /// L'orologio del timer: secondi da qui (il core lo riceve con ogni tasto).
    pub epoca: Instant,
    tick: slint::Timer,
    pub righe: Rc<Righe>,
    pub eventi: Vec<EventoInfo>,
    info: RefCell<Option<SessionInfo>>,
    sessioni: RefCell<Vec<SessionInfo>>,
    ricerca: RefCell<String>,
    /// Tempo passato a risolvere nella sessione (`format_span`), per il conto sopra la lista.
    durata: RefCell<String>,
    /// Il testo da copiare della media aperta nella sua finestra.
    media_testo: RefCell<String>,
    /// Lo stato dell'ascolto dello Stackmat, per la riga di stato.
    ascolto_testo: RefCell<String>,
    pub colori: RefCell<Colori>,
    lang: Cell<Lang>,
    pub dati: PathBuf,
    con_foto: Cell<bool>,
    /// La chiave del colore del tempo grande (`timer_idle`, `timer_ready`...): un cambio di tema
    /// ricolora anche il tempo fermo (prima restava del colore del tema di prima).
    tono_tempo: RefCell<String>,
    /// Il lavoro di dopo il primo disegno è partito (scorta, Stackmat).
    avviato: Cell<bool>,
    /// L'ascolto dello Stackmat in corso, con la configurazione con cui è partito.
    orecchie: RefCell<Option<(AudioConfig, audio::Listener)>>,
    record_timer: slint::Timer,
    avviso_timer: slint::Timer,
    attesa: RefCell<Option<Attesa>>,
    /// Anteprima del puzzle accanto al tempo (`app/cubo.rs`).
    anteprima: RefCell<Anteprima>,
    cubo_lato: Cell<f32>,
    cubo_lettere: RefCell<String>,
    cubo_timer: slint::Timer,
    cubo_intervallo: Cell<Duration>,
    cubo_ultimo: Cell<Instant>,
    cubo_trascinato: Cell<bool>,
    stato_timer: RefCell<String>,
    /// "Il tuo spazio" (`app/spazio.rs`): conto alla rovescia, solve di oggi, obiettivo scelto.
    spazio_timer: slint::Timer,
    spazio_oggi: Cell<(usize, i32)>,
    spazio_righe: Rc<VecModel<crate::Obiettivo>>,
    fiamma_timer: slint::Timer,
    // la fiamma della streak in "Il tuo spazio" (sempre in movimento con la streak accesa)
    fiamma_spazio: slint::Timer,
    fiamma_inizio: Cell<Instant>,
    fiamma_attiva: Cell<bool>,
    fiamma_colore: Cell<slint::Color>,
    fiamma_dipinta: Cell<Option<slint::Color>>,
    fiamma_carica: Cell<bool>,
    /// Il grafico piccolo (`app/andamento.rs`): i dati del tooltip.
    andamento: RefCell<andamento::Andamento>,
    /// Il grafico grande nella finestra (`app/grafico_grande.rs`).
    grande: RefCell<grafico_grande::GraficoGrande>,
    tempo_stato: RefCell<tempo::StatoTempo>,
    /// Le Statistiche nella finestra (`app/statistiche.rs`).
    statistiche: RefCell<statistiche::StatoStatistiche>,
    /// Il Profilo della persona (`app/profilo.rs`).
    profilo: RefCell<profilo::StatoProfilo>,
    /// La finestra delle impostazioni.
    imp: RefCell<impostazioni::Impostazioni>,
    trainer: RefCell<trainer::StatoTrainer>,
    /// La finestra degli obiettivi e la frase di uno nuovo (`app/obiettivi.rs`).
    obiettivi: RefCell<obiettivi::StatoObiettivi>,
    /// La gara (`app/gara.rs`): preparazione, turno in corso, foglio, storico.
    gara: RefCell<gara::StatoGara>,
    /// Modalità FMC (`app/fmc.rs`): bozza della soluzione e conto alla rovescia da 60 minuti.
    fmc: RefCell<fmc::StatoFmc>,
    fmc_timer: slint::Timer,
    /// La riproduzione di una ricostruzione (`app/riproduzione.rs`) e i fotogrammi dei suoi giri.
    riproduzione: RefCell<riproduzione::StatoRiproduzione>,
    ripro_timer: slint::Timer,
    /// L'ultimo stato dell'ascolto dello Stackmat: codice e dettaglio.
    ascolto_stato: RefCell<(String, String)>,
    /// Account Supabase e sincronizzazione in background (`app/account.rs`).
    account: RefCell<account::StatoAccount>,
    sync_timer: slint::Timer,
    /// Controllo aggiornamenti da GitHub Releases (`app/aggiornamenti.rs`).
    aggiornamenti: RefCell<aggiornamenti::StatoAggiornamenti>,
    /// Animazione d'avvio (`app/intro.rs`).
    intro: RefCell<intro::StatoIntro>,
    /// Benvenuto del primo avvio con domanda sul backup (`app/benvenuto.rs`).
    benvenuto: RefCell<benvenuto::StatoBenvenuto>,
}

thread_local! {
    pub static APP: RefCell<Weak<App>> = const { RefCell::new(Weak::new()) };
}

/// Canali il cui primo scramble è pronto (dal thread degli scramble): li raccoglie il thread
/// dell'interfaccia. Il primo può arrivare prima che esista il ciclo degli eventi.
pub static SCRAMBLE_PRONTI: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Esegue `f` sull'app, nel thread dell'interfaccia.
pub fn sull_app(f: impl FnOnce(&App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with(|a| a.borrow().upgrade()) {
            f(&app);
        }
    });
}


fn modello<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

/// Quanti caratteri deve contenere una riga dello scramble (`scrambleFit` di `Stage.svelte`):
/// gli scramble lunghi (5x5, 6x6, 7x7) scalano fino a 6 righe, quelli già divisi in righe
/// (Megaminx) tengono le loro.
fn adatta_scramble(testo: &str) -> i32 {
    let n = |s: &str| s.chars().count();
    if testo.contains('\n') {
        let righe = testo.lines().map(|r| n(r) + ((r.split(' ').count() - 1) as f64 * 0.3).ceil() as usize);
        righe.max().unwrap_or(0).max(26) as i32
    } else {
        let l = n(testo);
        let parti = if l > 320 {
            6
        } else if l > 250 {
            5
        } else if l > 180 {
            4
        } else if l > 110 {
            3
        } else if l > 30 {
            2
        } else {
            1
        };
        (l.div_ceil(parti) + 2).max(22) as i32
    }
}

fn voce(id: &str, testo: &str) -> Voce {
    Voce { id: id.into(), testo: testo.into(), attiva: true, ..Default::default() }
}

fn raggruppa_pillole(pillole: Vec<(String, bool)>) -> Vec<RigaPillole> {
    let mut righe = Vec::new();
    let mut corrente: Vec<PillolaRecord> = Vec::new();
    let mut largh = 0usize;
    for (testo, oro) in pillole {
        let w = testo.chars().count();
        if !corrente.is_empty() && largh + 3 + w > 28 {
            righe.push(RigaPillole { voci: modello(std::mem::take(&mut corrente)) });
            largh = 0;
        }
        if !corrente.is_empty() {
            largh += 3;
        }
        largh += w;
        corrente.push(PillolaRecord { testo: testo.into(), oro });
    }
    if !corrente.is_empty() {
        righe.push(RigaPillole { voci: modello(corrente) });
    }
    righe
}

impl App {
    pub fn new(ui: &AppWindow, core: Core, epoca: Instant, eventi: Vec<EventoInfo>, dati: PathBuf) -> Rc<App> {
        let lang = core.settings().lang();
        let colori = Colori::da(core.settings());
        let righe = Rc::new(Righe::new());
        ui.global::<Dati>().set_righe(ModelRc::from(righe.clone()));
        Rc::new_cyclic(|me| App {
            ui: ui.as_weak(),
            me: me.clone(),
            core: RefCell::new(core),
            epoca,
            tick: slint::Timer::default(),
            righe,
            eventi,
            info: RefCell::new(None),
            sessioni: RefCell::new(Vec::new()),
            ricerca: RefCell::new(String::new()),
            durata: RefCell::new(String::new()),
            media_testo: RefCell::new(String::new()),
            ascolto_testo: RefCell::new(String::new()),
            colori: RefCell::new(colori),
            lang: Cell::new(lang),
            dati,
            con_foto: Cell::new(false),
            tono_tempo: RefCell::new("timer_idle".to_owned()),
            avviato: Cell::new(false),
            orecchie: RefCell::new(None),
            record_timer: slint::Timer::default(),
            avviso_timer: slint::Timer::default(),
            attesa: RefCell::new(None),
            anteprima: RefCell::new(Anteprima::default()),
            cubo_lato: Cell::new(0.0),
            cubo_lettere: RefCell::new(String::new()),
            cubo_timer: slint::Timer::default(),
            cubo_intervallo: Cell::new(Duration::ZERO),
            cubo_ultimo: Cell::new(Instant::now()),
            cubo_trascinato: Cell::new(false),
            stato_timer: RefCell::new("idle".to_owned()),
            spazio_timer: slint::Timer::default(),
            spazio_oggi: Cell::new((0, 0)),
            spazio_righe: spazio::righe_obiettivi(),
            fiamma_timer: slint::Timer::default(),
            fiamma_spazio: slint::Timer::default(),
            fiamma_inizio: Cell::new(Instant::now()),
            fiamma_attiva: Cell::new(false),
            fiamma_colore: Cell::new(slint::Color::default()),
            fiamma_dipinta: Cell::new(None),
            fiamma_carica: Cell::new(false),
            andamento: RefCell::new(Default::default()),
            grande: RefCell::new(Default::default()),
            tempo_stato: RefCell::new(Default::default()),
            statistiche: RefCell::new(Default::default()),
            profilo: RefCell::new(Default::default()),
            imp: RefCell::new(Default::default()),
            trainer: RefCell::new(Default::default()),
            obiettivi: RefCell::new(Default::default()),
            gara: RefCell::new(Default::default()),
            fmc: RefCell::new(Default::default()),
            fmc_timer: slint::Timer::default(),
            riproduzione: RefCell::new(Default::default()),
            ripro_timer: slint::Timer::default(),
            ascolto_stato: RefCell::new(("off".to_owned(), String::new())),
            account: RefCell::new(Default::default()),
            sync_timer: slint::Timer::default(),
            aggiornamenti: RefCell::new(Default::default()),
            intro: RefCell::new(Default::default()),
            benvenuto: RefCell::new(Default::default()),
        })
    }

    pub fn adesso(&self) -> f64 {
        self.epoca.elapsed().as_secs_f64()
    }

    fn frasi(&self) -> Frasi {
        Frasi(self.lang.get())
    }

    /// Il fattore di scala è cambiato (scala dell'interfaccia, altro monitor): le immagini
    /// disegnate in pixel veri si rifanno, altrimenti restano sgranate.
    pub fn ridisegna_scala(&self) {
        self.grafico();
        self.cubo_disegna();
        self.riproduzione_disegna();
        self.gara_disegna_foglio();
        self.tempo();
        if self.grande_aperto() {
            self.grande_disegna();
            self.grande_isto_disegna();
        }
        if self.statistiche_aperte() {
            self.stat_carica();
        }
        if self.profilo_aperto() {
            self.profilo_disegna_puzzle();
        }
    }

    fn errore(&self, errore: String) {
        eprintln!("LookAhead: {errore}");
        self.avviso(errore, None);
    }

    /// Esegue un'azione del core che può fallire: l'errore diventa un avviso.
    fn prova<T>(&self, esito: Result<T, String>, poi: impl FnOnce(T)) {
        match esito {
            Ok(v) => poi(v),
            Err(e) => self.errore(e),
        }
    }

    // -- impostazioni ---------------------------------------------------------------------------

    /// Applica le impostazioni: aspetto, metodo, concentrazione, grafico, ascolto dello Stackmat.
    pub fn impostazioni(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let core = self.core.borrow();
        let s = core.settings();
        let lang = s.lang();
        self.lang.set(lang);
        crate::scala::imposta(ui.window(), s.get("ui_scale").as_f64().unwrap_or(100.0));
        *self.colori.borrow_mut() = Colori::da(s);
        d.set_colore_tempo(self.colori.borrow().get(&self.tono_tempo.borrow()));
        tema::applica(&ui, s, &self.colori.borrow(), self.con_foto.get());
        testi::casa(&ui, lang);
        self.scorciatoie_testi();
        self.obiettivi_testi();
        self.trainer_testi();
        self.riproduzione_testi();
        self.gara_testi();
        self.benvenuto_testi();
        self.account_testi();
        self.aggiornamenti_testi();
        self.legali_testi();
        d.set_evidenzia_pb(s.bool("highlight_pb"));
        let manuale = s.str("input_method") == "manual";
        d.set_manuale(manuale);
        d.set_metodi(modello(vec![
            Voce { icona: "keyboard".into(), scelta: !manuale, ..voce("space", &testi::metodo(lang, false)) },
            Voce { icona: "manual".into(), scelta: manuale, ..voce("manual", &testi::metodo(lang, true)) },
        ]));
        d.set_nascondi_occupato(s.bool("hide_while_timing"));
        d.set_concentrazione(s.bool("focus_mode"));
        d.set_mostra_grafico(s.bool("chart_show"));
        d.set_spazio_in_fondo(s.str("dashboard_position") == "bottom");
        d.set_larghezza_sx(s.f64("left_column_width").max(0.0) as f32);
        d.set_larghezza_dx(s.f64("right_column_width").max(0.0) as f32);
        d.set_solve_bloccate(core.solve_blocked());
        drop(core);
        self.riga_stato();
        self.ascolto();
        self.cubo_impostazioni();
        self.fiamma_dipinta.set(None);
        self.aggiorna_medie_basso();
        self.spazio();
        self.tempo();
        self.imp_aggiorna();
        self.profilo_rinfresca();
    }

    /// Le larghezze delle colonne laterali dopo un trascinamento (0 = automatiche): si salvano e
    /// basta, sono già nell'interfaccia. Stanno tra le chiavi dello stato della finestra, che
    /// "Ripristina tutto" non tocca.
    pub fn salva_larghezze(&self, sx: f32, dx: f32) {
        let mut core = self.core.borrow_mut();
        let _ = core.set_setting("left_column_width", Value::from(sx.max(0.0).round() as i64));
        let _ = core.set_setting("right_column_width", Value::from(dx.max(0.0).round() as i64));
    }

    /// Cambia un'impostazione e applica quello che ne segue.
    pub fn imposta(&self, chiave: &str, valore: Value) {
        let esito = self.core.borrow_mut().set_setting(chiave, valore);
        self.prova(esito, |(_, sessione)| {
            self.impostazioni();
            if let Some(s) = sessione {
                let scelta = self.righe.scelta.borrow().clone();
                self.sessione(s);
                *self.righe.scelta.borrow_mut() = scelta;
                self.dettaglio();
            }
        });
    }

    // -- sessione, righe, statistiche -----------------------------------------------------------

    pub fn sessione(&self, s: SessionState) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let evento = self.eventi.iter().find(|e| e.id == s.info.event);
        d.set_evento(s.info.event.as_str().into());
        d.set_evento_nome(evento.map_or(s.info.event.clone(), |e| e.nome.clone()).into());
        d.set_sessione_nome(s.info.name.as_str().into());
        d.set_solve_bloccate(self.core.borrow().solve_blocked());
        *self.info.borrow_mut() = Some(s.info.clone());
        let ultimo = s.rows.last().map(|r| r.time.clone());
        *self.righe.righe.borrow_mut() = s.rows;
        *self.righe.scelta.borrow_mut() = None;
        self.righe.metti_posti(&s.ranks);
        self.numeri(s.stats, &s.summary);
        d.set_puo_annullare(s.can_undo);
        d.set_puo_ripetere(s.can_redo);
        self.filtra();
        self.scramble(&s.scramble);
        self.fmc_sincronizza();
        let zero = if self.fmc_attivo() { "-" } else if self.core.borrow().settings().bool("millis") { "0.000" } else { "0.00" };
        d.set_tempo(ultimo.unwrap_or_else(|| zero.to_owned()).into());
        self.colora_tempo("timer_idle");
        self.svuota_record();
        self.dettaglio();
        self.elenco_sessioni();
        self.trainer();
        self.grafico();
        self.spazio();
    }

    fn patch(&self, p: Patch) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        {
            let mut righe = self.righe.righe.borrow_mut();
            let da = p.from.min(righe.len());
            righe.splice(da.., p.rows);
            let mut scelta = self.righe.scelta.borrow_mut();
            if scelta.as_ref().is_some_and(|id| !righe.iter().any(|r| r.id == *id)) {
                *scelta = None;
            }
        }
        self.righe.metti_posti(&p.ranks);
        if let Some(info) = self.info.borrow_mut().as_mut() {
            info.count = p.count;
        }
        if let Some(s) = self.sessioni.borrow_mut().iter_mut().find(|s| Some(&s.id) == self.info.borrow().as_ref().map(|i| &i.id)) {
            s.count = p.count;
        }
        self.numeri(p.stats, &p.summary);
        d.set_puo_annullare(p.can_undo);
        d.set_puo_ripetere(p.can_redo);
        self.filtra();
        self.scramble(&p.scramble);
        d.set_tempo(p.display.text.into());
        self.colora_tempo(p.display.tone);
        self.mostra_record(p.records);
        self.dettaglio();
        self.trainer();
        self.grafico();
        self.spazio();
    }

    /// Riapplica la ricerca alle righe di adesso, avvisa la lista e aggiorna il conto.
    fn filtra(&self) {
        let testo = self.ricerca.borrow().clone();
        *self.righe.filtro.borrow_mut() = if testo.trim().is_empty() { None } else { self.core.borrow().search(&testo) };
        self.righe.notify.reset();
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let totale = self.righe.righe.borrow().len();
        let trovate = self.righe.filtro.borrow().as_ref().map(Vec::len);
        d.set_solve_totali(totale as i32);
        d.set_ricerca_attiva(trovate.is_some());
        d.set_conto(testi::conto(self.lang.get(), totale, trovate, &self.durata.borrow()).into());
        d.set_trovate(trovate.map(|n| testi::trovate(self.lang.get(), n, totale)).unwrap_or_default().into());
    }

    pub fn cerca(&self, testo: &str) {
        *self.ricerca.borrow_mut() = testo.to_owned();
        self.filtra();
    }

    fn numeri(&self, stats: Vec<StatRow>, summary: &Summary) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let lang = self.lang.get();
        let righe: Vec<Stat> = stats
            .iter()
            .filter(|s| (!s.current.is_empty() && s.current != "-") || (!s.best.is_empty() && s.best != "-"))
            .map(|s| Stat {
                nome: testi::tipo(lang, &s.kind).into(),
                tipo: s.kind.as_str().into(),
                attuale: s.current.as_str().into(),
                migliore: s.best.as_str().into(),
                attuale_pb: s.current_pb,
                rimovibile: s.kind.starts_with("ao"),
                fine_attuale: if s.current.is_empty() || s.current == "-" { -1 } else { summary.count as i32 - 1 },
                fine_migliore: s.best_at.map_or(-1, |i| i as i32),
            })
            .collect();
        d.set_stats(modello(righe));
        let mo3 = stats.iter().find(|s| s.kind == "mo3").map(|s| s.current.as_str()).filter(|v| *v != "-").unwrap_or("");
        d.set_mo3(mo3.into());
        self.aggiorna_medie_basso();
        let mostra = self.core.borrow().settings().bool("show_summary");
        let media = if mostra { testi::media(lang, &summary.mean, summary.count - summary.solved) } else { String::new() };
        d.set_media(media.into());
        // "5/6 · media 12.34" sopra la lista (`TimesList.svelte`)
        let riepilogo = if mostra && summary.count > 0 { testi::riepilogo(lang, summary.solved, summary.count) } else { String::new() };
        d.set_riepilogo(riepilogo.into());
        d.set_riepilogo_media(testi::media_breve(lang, &summary.mean).into());
        *self.durata.borrow_mut() = summary.span.clone();
    }

    /// Aggiorna le pillole delle medie in basso, i loro suggerimenti hover BPA/WPA, la riga BPA/WPA
    /// e la riga con i tempi necessari per i record delle medie scelte nelle impostazioni.
    fn aggiorna_medie_basso(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let lang = self.lang.get();
        let (tipi, record_tipi, modo): (Vec<String>, Vec<String>, String) = {
            let core = self.core.borrow();
            let s = core.settings();
            let lista = |chiave: &str| -> Vec<String> {
                s.get(chiave).as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
            };
            (lista("timer_averages"), lista("timer_bpa_records"), s.str("timer_bpa_wpa").to_owned())
        };
        let valori = self.core.borrow_mut().current_values(&tipi);
        let infos = if modo == "off" { vec![None; tipi.len()] } else { self.core.borrow().next_averages(&tipi) };
        let pillole: Vec<Voce> = tipi
            .iter()
            .zip(valori)
            .zip(infos.iter())
            .map(|((k, v), info)| {
                let nota = info.as_ref().map_or_else(String::new, |i| {
                    let mut s = format!("BPA {} · WPA {}", i.bpa, i.wpa);
                    if i.pb_possible {
                        let pb_lbl = if i.pb_session_only { testi::t(lang, "PB sessione", "session PB") } else { "PB".to_owned() };
                        if i.pb_guaranteed {
                            s.push_str(&format!(" · {pb_lbl} {}", testi::t(lang, "garantito", "guaranteed")));
                        } else if let Some(ref soglia) = i.pb_needed {
                            s.push_str(&format!(" · < {soglia} {pb_lbl}"));
                        }
                    }
                    s
                });
                Voce { id: k.as_str().into(), testo: v.into(), nota: nota.into(), ..Default::default() }
            })
            .collect();
        d.set_medie_basso(modello(pillole));

        let record_infos = if modo == "off" || record_tipi.is_empty() {
            Vec::new()
        } else {
            self.core.borrow().next_averages(&record_tipi)
        };
        let mut parti_record: Vec<String> = Vec::new();
        for i in record_infos.iter().flatten().filter(|i| i.pb_possible) {
            let nome = testi::tipo(lang, &i.kind);
            let pb_lbl = if i.pb_session_only { testi::t(lang, "PB sess.", "sess. PB") } else { "PB".to_owned() };
            if i.pb_guaranteed {
                parti_record.push(format!("{nome} {pb_lbl} {}", testi::t(lang, "garantito", "guaranteed")));
            } else if let Some(ref soglia) = i.pb_needed {
                parti_record.push(format!("{nome} {pb_lbl} < {soglia}"));
            }
        }
        let bpa_record_riga = parti_record.join("  ·  ");

        let bpa_cand = match modo.as_str() {
            "off" => None,
            "always" => infos
                .iter()
                .flatten()
                .find(|i| i.kind.starts_with("ao"))
                .or_else(|| infos.iter().flatten().next())
                .cloned()
                .or_else(|| self.core.borrow().next_averages(&["ao5".to_owned()]).into_iter().next().flatten()),
            // zona PB: solo una media, delle pillole o dei record scelti, che può diventare PB
            _ => infos.iter().chain(&record_infos).flatten().find(|i| i.pb_possible).cloned(),
        };
        let bpa_riga = bpa_cand.map_or_else(String::new, |i| format!("{} · BPA {} · WPA {}", i.kind, i.bpa, i.wpa));
        d.set_bpa_riga(bpa_riga.into());
        d.set_bpa_record_riga(bpa_record_riga.into());
        d.set_bpa_pb(!parti_record.is_empty());
    }

    fn scramble(&self, s: &ScrambleInfo) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let cambiato = d.get_scramble().as_str() != s.text;
        d.set_scramble(s.text.as_str().into());
        d.set_scramble_righe(adatta_scramble(&s.text));
        d.set_scramble_precedente(s.has_previous);
        if cambiato && self.fmc_attivo() {
            self.fmc_nuovo_scramble();
        }
        self.cubo_scramble(&s.text, &s.faces);
        self.trainer_caso(s);
    }

    /// I menu di evento e sessione, e le azioni sulla sessione.
    fn elenco_sessioni(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let info = self.info.borrow().clone();
        let evento = info.as_ref().map(|i| i.event.clone()).unwrap_or_default();
        let lang = self.lang.get();
        let mut eventi = Vec::new();
        let mut gruppo_dato = false;
        for e in &self.eventi {
            let gruppo = if !e.wca && !gruppo_dato {
                gruppo_dato = true;
                testi::non_wca(lang)
            } else {
                String::new()
            };
            eventi.push(Voce { gruppo: gruppo.into(), evento: e.id.as_str().into(), scelta: e.id == evento, ..voce(&e.id, &e.nome) });
        }
        d.set_eventi(modello(eventi));

        // come `Controls.svelte`: prima le sessioni dell'evento, poi le altre (senza il filtro)
        // sotto "Altri eventi"; accanto al nome il numero di solve
        let sessioni = self.core.borrow().session_list();
        let filtro = self.core.borrow().settings().bool("sessions_filter_event");
        let scelta = info.as_ref().map(|i| i.id.clone()).unwrap_or_default();
        let opzione = |s: &SessionInfo, gruppo: &str| Voce {
            scelta: s.id == scelta,
            nota: s.count.to_string().into(),
            gruppo: gruppo.into(),
            ..voce(&s.id, &s.name)
        };
        let mut voci: Vec<Voce> = sessioni.iter().filter(|s| s.event == evento).map(|s| opzione(s, "")).collect();
        if !filtro {
            let altri = testi::t(lang, "Altri eventi", "Other events");
            let mut primo = true;
            for s in sessioni.iter().filter(|s| s.event != evento) {
                voci.push(opzione(s, if primo { &altri } else { "" }));
                primo = false;
            }
        }
        d.set_sessioni(modello(voci));
        d.set_azioni_sessione(modello(vec![
            Voce { icona: "plus".into(), ..voce("nuova", &testi::t(lang, "Nuova sessione", "New session")) },
            Voce { icona: "pencil".into(), ..voce("rinomina", &testi::t(lang, "Rinomina", "Rename")) },
            Voce { icona: "list".into(), ..voce("gestisci", &testi::t(lang, "Gestisci le sessioni", "Manage sessions")) },
            Voce { separatore: true, ..voce("", "") },
            Voce { icona: "trash".into(), pericolo: true, attiva: sessioni.len() > 1, ..voce("elimina", &testi::t(lang, "Elimina sessione", "Delete session")) },
        ]));
        *self.sessioni.borrow_mut() = sessioni;
    }

    /// La riga sotto le medie: come partire, l'ispezione, come fermare il timer.
    fn riga_stato(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let core = self.core.borrow();
        let s = core.settings();
        let stato = core.timer_state().as_str();
        let ascolto = self.ascolto_testo.borrow();
        let stackmat = (d.get_stackmat_vivo() && !d.get_manuale()).then_some(ascolto.as_str());
        let testo = testi::riga_stato(
            self.lang.get(),
            stato,
            s.str("input_method") == "manual",
            stackmat,
            s.bool("inspection"),
            s.f64("hold_time"),
            s.str("stop_key") != "space",
        );
        d.set_riga_stato(testo.into());
    }

    /// Il dettaglio a destra: la solve scelta nella lista, altrimenti l'ultima. Accanto al tempo
    /// grande, il tempo del timer dell'ultima solve; sotto, ao5 e ao12.
    fn dettaglio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let dati = ui.global::<Dati>();
        let lang = self.lang.get();
        let i = self.righe.del_dettaglio();
        let righe = self.righe.righe.borrow();
        let scelta = self.righe.scelta.borrow().is_some();
        let d = match i.map(|i| (i, &righe[i])) {
            Some((i, r)) => {
                // classifica sotto il tempo: "PB4", "PB ao5", "sess. PB2"; in parità solo il
                // generale, altrimenti il generale (sempre oro pieno) e quello di sessione (oro tenue)
                let sessione = self.righe.della_sessione();
                let mut pillole: Vec<(String, bool)> = Vec::new();
                for (k, kind) in ["single", "ao5", "ao12"].iter().enumerate() {
                    let g = self.righe.posto_globale(k, i);
                    let s = if sessione { self.righe.posto(k, i) } else { None };
                    if !sessione {
                        if let Some(rg) = g {
                            pillole.push((testi::pastiglia(rg, kind, false), true));
                        }
                    } else {
                        match (s, g) {
                            (Some(rs), Some(rg)) if rs == rg => {
                                pillole.push((testi::pastiglia(rg, kind, false), true));
                            }
                            (Some(rs), Some(rg)) if rs < rg => {
                                pillole.push((testi::pastiglia(rs, kind, true), false));
                                pillole.push((testi::pastiglia(rg, kind, false), true));
                            }
                            (Some(rs), None) => {
                                pillole.push((testi::pastiglia(rs, kind, true), false));
                            }
                            (None, Some(rg)) | (Some(_), Some(rg)) => {
                                pillole.push((testi::pastiglia(rg, kind, false), true));
                            }
                            (None, None) => {}
                        }
                    }
                }
                let righe_pillole = raggruppa_pillole(pillole);
                let recon = self.core.borrow().recon_info(&r.id).unwrap_or_default();
                let mosse = recon.error.is_empty() && !recon.moves.is_empty();
                let nomi: String = recon.lines.iter().filter(|(nome, _)| !nome.is_empty()).map(|(nome, n)| format!(" · {nome} {n}")).collect();
                let fmc = self.fmc_attivo();
                let grezzo = if fmc && r.pen != -1 {
                    if r.time == "1" { testi::t(lang, "mossa", "move") } else { testi::t(lang, "mosse", "moves") }.into()
                } else if r.pen != 0 && !r.raw.is_empty() {
                    testi::tempo_del_timer(lang, &r.raw).into()
                } else {
                    Default::default()
                };
                Dettaglio {
                    c: true,
                    id: r.id.as_str().into(),
                    titolo: testi::titolo_solve(lang, scelta).into(),
                    numero: format!("#{}", i + 1).into(),
                    scelta,
                    tempo: r.time.as_str().into(),
                    pb: self.righe.posto(0, i) == Some(1),
                    dnf: r.pen == -1,
                    grezzo,
                    righe_pillole: modello(righe_pillole),
                    data: testi::data_breve(r.date).into(),
                    caso: r.case_label.as_str().into(),
                    scramble: r.scramble.as_str().into(),
                    commento: r.comment.as_str().into(),
                    pen: r.pen as i32,
                    senza_tempo: r.raw.is_empty(),
                    ricostruzione: recon.available,
                    recon: r.recon.as_str().into(),
                    recon_mosse: if mosse { recon.stm.to_string().into() } else { Default::default() },
                    recon_tps: recon.tps.as_str().into(),
                    recon_errore: recon.error.as_str().into(),
                    recon_non_risolve: mosse && !recon.solved,
                    recon_info: if mosse { testi::ricostruzione_info(lang, recon.stm, &recon.tps).into() } else { Default::default() },
                    recon_esito: if mosse { testi::ricostruzione_esito(lang, recon.solved).into() } else { Default::default() },
                    recon_ok: recon.solved,
                    recon_nomi: if mosse { nomi.into() } else { Default::default() },
                    riproducibile: mosse,
                    ..Default::default()
                }
            }
            None => Dettaglio::default(),
        };
        dati.set_dettaglio(d);
        let ultima = righe.last();
        dati.set_grezzo(ultima.filter(|r| r.pen != 0 && !r.raw.is_empty()).map(|r| r.raw.as_str()).unwrap_or("").into());
        // sotto il tempo: le medie (vuote = "–")
        let media = |v: Option<&str>| v.unwrap_or("").into();
        dati.set_ao5(media(ultima.map(|r| r.ao5.as_str())));
        dati.set_ao12(media(ultima.map(|r| r.ao12.as_str())));
        dati.set_ultima_c(ultima.is_some());
        dati.set_ultima_pen(ultima.map_or(0, |r| r.pen as i32));
        dati.set_ultima_tempo(ultima.is_some_and(|r| !r.raw.is_empty()));
        drop(righe);
        self.tempo();
    }

    /// La solve del dettaglio: quella scelta o l'ultima.
    fn riga_del_dettaglio(&self) -> Option<Row> {
        let i = self.righe.del_dettaglio()?;
        self.righe.righe.borrow().get(i).cloned()
    }

    pub fn scegli(&self, row: usize) {
        let Some(i) = self.righe.indice(row) else { return };
        let id = self.righe.righe.borrow()[i].id.clone();
        {
            let mut scelta = self.righe.scelta.borrow_mut();
            *scelta = if scelta.as_deref() == Some(id.as_str()) { None } else { Some(id) };
        }
        self.righe.notify.reset();
        self.dettaglio();
    }

    /// Mostra nel dettaglio la solve `i` della sessione aperta (clic sul grafico grande).
    pub fn mostra_solve(&self, i: usize) {
        let Some(id) = self.righe.righe.borrow().get(i).map(|r| r.id.clone()) else { return };
        *self.righe.scelta.borrow_mut() = Some(id);
        self.righe.notify.reset();
        self.dettaglio();
    }

    fn deseleziona(&self) {
        if self.righe.scelta.borrow_mut().take().is_some() {
            self.righe.notify.reset();
            self.dettaglio();
        }
    }

    pub fn ricostruzione(&self, id: &str, testo: &str) {
        let uguale = self.righe.righe.borrow().iter().find(|r| r.id == id).is_none_or(|r| r.recon == testo.trim());
        if uguale {
            return;
        }
        let esito = self.core.borrow_mut().set_recon(id, testo);
        self.prova(esito, |(p, _)| self.patch(p));
    }

    pub fn non_ancora(&self, _cosa: &str) {
        self.avviso(self.frasi().non_ancora(), None);
    }

    // -- avvisi ---------------------------------------------------------------------------------

    /// Le notifiche generiche in basso restano spente; gli errori vanno comunque su `eprintln!` in
    /// `App::errore`. Gli eventi dello Stackmat usano [`App::avviso_stackmat`].
    fn avviso(&self, _testo: String, _azione: Option<String>) {}

    /// Mostra una notifica temporanea per lo Stackmat (collegato, scollegato, segnale perso o
    /// tempo rifiutato) posizionata sopra le medie in basso. Si chiude dopo 4 s o con un clic.
    fn avviso_stackmat(&self, testo: String, tono: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        d.set_avviso_testo(testo.into());
        d.set_avviso_tono(tono);
        d.set_avviso_visibile(true);
        let debole = self.me.clone();
        self.avviso_timer.start(TimerMode::SingleShot, Duration::from_millis(4000), move || {
            if let Some(app) = debole.upgrade() {
                app.chiudi_avviso();
            }
        });
    }

    fn chiudi_avviso(&self) {
        self.avviso_timer.stop();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Dati>().set_avviso_visibile(false);
        }
    }

    /// I record appena fatti sotto lo scramble, per `notification_seconds`.
    fn mostra_record(&self, righe: Vec<String>) {
        let Some(ui) = self.ui.upgrade() else { return };
        if righe.is_empty() {
            self.svuota_record();
            return;
        }
        // gli avvisi entrano a mezzo secondo l'uno dall'altro: l'ultimo resta il tempo intero
        let secondi = self.core.borrow().settings().f64("notification_seconds").max(1.0) + 0.5 * (righe.len() - 1) as f64;
        ui.global::<Dati>().set_record_esce(false);
        ui.global::<Dati>().set_record(modello(righe.into_iter().map(Into::into).collect()));
        let debole = self.me.clone();
        self.record_timer.start(TimerMode::SingleShot, Duration::from_secs_f64(secondi), move || {
            if let Some(app) = debole.upgrade() {
                app.togli_record();
            }
        });
    }

    /// Gli avvisi dei record escono sfumando (dopo il loro tempo o con un clic), poi si tolgono.
    pub fn togli_record(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        if d.get_record().row_count() == 0 || d.get_record_esce() {
            return;
        }
        d.set_record_esce(true);
        let debole = self.me.clone();
        self.record_timer.start(TimerMode::SingleShot, Duration::from_millis(200), move || {
            if let Some(app) = debole.upgrade() {
                app.svuota_record();
            }
        });
    }

    /// Toglie subito gli avvisi dei record (parte il timer, cambia la sessione).
    fn svuota_record(&self) {
        self.record_timer.stop();
        if let Some(ui) = self.ui.upgrade() {
            let d = ui.global::<Dati>();
            d.set_record(modello(Vec::new()));
            d.set_record_esce(false);
        }
    }

    // -- domande --------------------------------------------------------------------------------

    fn chiedi(&self, domanda: Domanda, attesa: Attesa) {
        let Some(ui) = self.ui.upgrade() else { return };
        *self.attesa.borrow_mut() = Some(attesa);
        ui.global::<Dati>().set_domanda(Domanda { aperta: true, annulla: self.frasi().annulla().into(), ..domanda });
        ui.invoke_apri_domanda();
        let finestra = self.ui.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            if let Some(ui) = finestra.upgrade()
                && ui.global::<Dati>().get_domanda().aperta
            {
                ui.invoke_apri_domanda();
            }
        });
    }

    pub fn risposta(&self, ok: bool, valore: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.global::<Dati>().set_domanda(Domanda::default());
        ui.invoke_riprendi_tasti();
        let Some(attesa) = self.attesa.borrow_mut().take() else { return };
        if !ok {
            if matches!(attesa, Attesa::AccountAccesso) {
                self.account_annulla_attesa();
            }
            return;
        }
        let secondaria = valore == "__secondaria__";
        match attesa {
            Attesa::Rinomina(id) => {
                let nome = valore.trim();
                if nome.is_empty() {
                    return;
                }
                let esito = self.core.borrow_mut().rename_session(&id, nome);
                self.prova(esito, |_| {
                    if let Some(info) = self.info.borrow_mut().as_mut().filter(|i| i.id == id) {
                        info.name = nome.to_owned();
                        ui.global::<Dati>().set_sessione_nome(nome.into());
                    }
                    self.elenco_sessioni();
                });
            }
            Attesa::EliminaSessione(id) => {
                let esito = self.core.borrow_mut().delete_session(&id);
                self.prova(esito, |s| self.sessione(s));
            }
            Attesa::AggiungiMedia => match valore.trim().parse::<usize>() {
                Ok(n) if n >= 3 => {
                    let mut medie = self.core.borrow().settings().averages();
                    if !medie.contains(&n) {
                        medie.push(n);
                        medie.sort_unstable();
                        self.imposta("stats_averages", Value::from(medie));
                    }
                }
                _ => {
                    let lang = self.lang.get();
                    self.avviso(testi::t(lang, "Serve un numero intero da 3 in su", "A whole number from 3 up is needed"), None);
                }
            },
            Attesa::Scramble => {
                let esito = self.core.borrow_mut().set_custom_scramble(valore);
                self.prova(esito, |s| self.scramble(&s));
            }
            Attesa::RipristinaTutto => self.imp_ripristina_tutto_ok(),
            Attesa::RipristinaBackup(testo) => self.ripristina_backup(&testo),
            Attesa::GaraRiserva => self.gara_riserva_ok(),
            Attesa::GaraAbbandona => self.gara_abbandona_ok(),
            Attesa::GaraElimina(id) => self.gara_elimina_ok(&id),
            Attesa::EliminaObiettivo(id) => self.obiettivi_elimina_ok(&id),
            Attesa::AccountAccesso => {
                if secondaria {
                    self.account_solo_account_ok();
                } else {
                    self.account_unisci_ok();
                }
            }
            Attesa::AccountEsci => self.account_esci_ok(secondaria),
            Attesa::AccountElimina => self.account_elimina_ok(secondaria),
        }
    }

    // -- timer ----------------------------------------------------------------------------------

    fn occupato(&self) -> bool {
        self.core.borrow().timer_state() != TimerState::Idle
    }

    /// Un tasto dalla finestra; `true` se l'app l'ha usato. Le regole sono quelle di
    /// `+page.svelte` (`onKeyDown` / `onKeyUp`); a timer fermo prima le scorciatoie
    /// (`app/scorciatoie.rs`).
    pub fn tasto(&self, giu: bool, testo: &str, ripetuto: bool, ctrl: bool, alt: bool, shift: bool) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        if ui.get_finestra_aperta() {
            return false;
        }
        if giu && self.intro_attiva() {
            self.intro_finisci(false);
        }
        // con il grafico grande, le statistiche o il profilo aperti i tasti non arrivano al timer
        let combinazione = crate::scorciatoie::da_tasto(testo, ctrl, alt, shift);
        let schermo = combinazione.as_deref().is_some_and(|c| self.scorciatoia_di("fullscreen", c));
        // con un menu aperto (evento, sessione, trainer...) una scorciatoia lo chiude e fa subito il
        // suo lavoro, Esc lo chiude e basta; gli altri tasti non arrivano al timer
        if crate::fuoco::menu_aperto(ui.window()) && ui.get_solo_timer() && !self.occupato() {
            let sua = combinazione.as_deref().is_some_and(|c| self.e_scorciatoia(c));
            if giu && (sua || testo == "\u{1b}") {
                crate::fuoco::chiudi_menu(ui.window());
            }
            if !sua {
                return testo == "\u{1b}";
            }
        }
        if giu && !ripetuto && combinazione.as_deref().is_some_and(|c| self.scorciatoia_tra_viste(c)) {
            return true;
        }
        if self.grafico_tasto(giu, testo, schermo) || self.stat_tasto(giu, testo, schermo) || self.profilo_tasto(giu, testo, schermo) {
            return true;
        }
        let t = self.adesso();
        let spazio = testo == " ";
        let occupato = self.occupato();
        // in gara niente scorciatoie: Esc a riposo abbandona il turno (come la ×)
        let gara = self.gara_attiva();
        if testo == "\u{1b}" {
            if giu {
                if occupato {
                    let out = self.core.borrow_mut().cancel();
                    self.tasto_fatto(out);
                } else if gara {
                    self.gara_abbandona();
                } else {
                    self.deseleziona();
                }
            }
            return true;
        }
        if giu && !occupato && !gara {
            if let Some(combinazione) = &combinazione
                && self.scorciatoia(combinazione, ripetuto)
            {
                return true;
            }
            // con Ctrl o Alt nessun altro uso: la barra non fa partire il timer
            if ctrl || alt {
                return false;
            }
        }
        if giu && !occupato && !ctrl && !alt && self.cubo_freccia(testo) {
            return true;
        }
        if self.fmc_attivo() && !gara {
            return false;
        }
        if giu {
            // a riposo conta solo la barra; durante la solve qualsiasi tasto può fermare il timer
            if !spazio && self.core.borrow().timer_state() != TimerState::Running {
                return false;
            }
            if !occupato && !gara && spazio && self.core.borrow().solve_blocked() {
                return true;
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
        if !giu && self.core.borrow().timer_state() == TimerState::Stopped {
            self.sblocca_dopo_lo_stop();
        }
        true
    }

    /// A solve ferma il timer torna a riposo quando si rilascia il tasto che l'ha fermata, e fino
    /// ad allora le scorciatoie non valgono. Quel rilascio può non farsi riconoscere: con Maiusc
    /// premuto a metà "<" si rilascia come ">" (la mano che batte su più tasti insieme). Se dopo
    /// il rilascio di un altro tasto non arriva, a riposo si torna lo stesso.
    fn sblocca_dopo_lo_stop(&self) {
        let me = self.me.clone();
        slint::Timer::single_shot(Duration::from_millis(250), move || {
            if let Some(app) = me.upgrade()
                && app.core.borrow().timer_state() == TimerState::Stopped
            {
                app.tastiera_persa();
            }
        });
    }

    fn tasto_fatto(&self, out: KeyOut) {
        self.timer(out.events);
        if let Some(patch) = out.patch {
            *self.righe.scelta.borrow_mut() = None;
            self.patch(patch);
            self.cubo_dopo_solve();
        }
        self.segui_timer();
    }

    fn timer(&self, eventi: Vec<TimerOut>) {
        let Some(ui) = self.ui.upgrade() else { return };
        for evento in eventi {
            match evento {
                TimerOut::Display { text, tone } => {
                    let d = ui.global::<Dati>();
                    d.set_tempo(text.into());
                    self.colora_tempo(tone);
                    let colore = d.get_colore_tempo();
                    // alone del tempo: tasto premuto, pronto, ispezione (`GLOW_KEYS`)
                    let alone = self.core.borrow().settings().bool("timer_glow")
                        && matches!(tone, "timer_hold" | "timer_ready" | "timer_inspect" | "timer_inspect_late");
                    d.set_alone(if alone { colore.with_alpha(0.55) } else { slint::Color::default() });
                }
                TimerOut::State { state } => {
                    ui.global::<Dati>().set_occupato(state != "idle");
                    ui.global::<Dati>().set_stato_timer(state.into());
                    self.cubo_stato(state);
                    if state != "idle" {
                        self.intro_finisci(false);
                        self.svuota_record();
                        self.chiudi_avviso();
                    }
                    self.riga_stato();
                    // in gara il tempo appena fatto si conferma a timer fermo (tasto rilasciato)
                    if state == "idle" {
                        self.gara_dopo_timer();
                        self.aggiornamenti_apri_popup_se_libero();
                    }
                }
                TimerOut::Alert { seconds } => self.avviso_ispezione(seconds),
                TimerOut::StackmatLive { live } => {
                    ui.global::<Dati>().set_stackmat_vivo(live);
                    self.avviso_stackmat(self.frasi().stackmat_vivo(live), if live { 1 } else { 0 });
                }
                TimerOut::StackmatLost => self.avviso_stackmat(self.frasi().stackmat_perso(), 2),
                TimerOut::StackmatRejected { time } => self.avviso_stackmat(self.frasi().stackmat_rifiutato(&time), 2),
                // la penalità dell'ispezione con l'inserimento manuale la tiene il core
                TimerOut::Started | TimerOut::InspectionDone { .. } => {}
            }
        }
        self.tempo();
    }

    /// Avviso degli 8 e dei 12 secondi dell'ispezione: a schermo e con un suono. La voce
    /// dell'app Tauri qui è un beep (manca ancora la sintesi vocale).
    fn avviso_ispezione(&self, secondi: u8) {
        let modo = self.core.borrow().settings().str("inspection_alert").to_owned();
        if modo == "none" {
            return;
        }
        self.avviso(self.frasi().secondi(secondi), None);
        if modo == "beep" || modo == "voice" {
            sistema::beep(secondi >= 12);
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

    pub fn tastiera_persa(&self) {
        if self.occupato() {
            let out = self.core.borrow_mut().blur();
            self.tasto_fatto(out);
        }
    }

    // -- azioni ---------------------------------------------------------------------------------

    pub fn penalita(&self, codice: i64) {
        let Some(r) = self.riga_del_dettaglio() else { return };
        let esito = self.core.borrow_mut().set_penalty(&r.id, if r.pen == codice { 0 } else { codice });
        self.prova(esito, |p| self.patch(p));
    }

    pub fn elimina(&self) {
        let Some(r) = self.riga_del_dettaglio() else { return };
        let esito = self.core.borrow_mut().delete_solve(&r.id);
        self.prova(esito, |p| {
            self.patch(p);
            let f = self.frasi();
            self.avviso(f.solve_eliminata(&r.time), Some(f.annulla_breve()));
        });
    }

    pub fn annulla(&self) {
        let esito = self.core.borrow_mut().undo_delete();
        self.prova(esito, |s| {
            if let Some(s) = s {
                self.sessione(s);
            }
        });
    }

    pub fn ripeti(&self) {
        let esito = self.core.borrow_mut().redo_delete();
        self.prova(esito, |s| {
            if let Some(s) = s {
                self.sessione(s);
            }
        });
    }

    /// I pulsanti della modalità concentrazione: penalità ed eliminazione dell'ultima solve.
    pub fn ultima_penalita(&self, codice: i64) {
        let Some(r) = self.righe.righe.borrow().last().cloned() else { return };
        let esito = self.core.borrow_mut().set_penalty(&r.id, if r.pen == codice { 0 } else { codice });
        self.prova(esito, |p| self.patch(p));
    }

    pub fn ultima_elimina(&self) {
        let Some(r) = self.righe.righe.borrow().last().cloned() else { return };
        let esito = self.core.borrow_mut().delete_solve(&r.id);
        self.prova(esito, |p| {
            self.patch(p);
            let f = self.frasi();
            self.avviso(f.solve_eliminata(&r.time), Some(f.annulla_breve()));
        });
    }

    /// "Ultima solve" del dettaglio: lascia la solve scelta.
    pub fn torna_ultima(&self) {
        self.deseleziona();
    }

    pub fn copia_scramble(&self, testo: &str) {
        if !testo.is_empty() && sistema::copia(testo) {
            self.avviso(self.frasi().copiato(), None);
        }
    }

    /// Il + della tabella delle statistiche: chiede quante solve (`addAverage`).
    pub fn aggiungi_media(&self) {
        let lang = self.lang.get();
        let domanda = Domanda {
            titolo: testi::t(lang, "Aggiungi una media", "Add an average").into(),
            testo: testi::t(lang, "Quante solve? Per esempio 25 per la ao25.", "How many solves? For example 25 for the ao25.").into(),
            campo: true,
            conferma: testi::t(lang, "Aggiungi", "Add").into(),
            ..Default::default()
        };
        self.chiedi(domanda, Attesa::AggiungiMedia);
    }

    /// I tempi della media `tipo` che finisce alla solve `fine` (`openAverage`): il singolo
    /// apre la solve, le medie la loro finestra.
    pub fn apri_media(&self, tipo: &str, fine: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        if fine < 0 || self.occupato() {
            return;
        }
        if tipo == "single" {
            self.mostra_solve(fine as usize);
            return;
        }
        let esito = self.core.borrow_mut().average_at(tipo, fine as usize);
        let lang = self.lang.get();
        self.prova(esito, |m| {
            let d = ui.global::<Dati>();
            let esclusi = match m.trimmed {
                0 => testi::t(lang, "nessun tempo escluso", "no times excluded"),
                1 => testi::t(lang, "il migliore e il peggiore esclusi", "best and worst excluded"),
                n => format!("{n} {}", testi::t(lang, "esclusi per parte", "excluded on each side")),
            };
            d.set_media_titolo(m.kind.as_str().into());
            d.set_media_sotto(format!("{} {}–{} · {esclusi}", testi::t(lang, "Solve", "Solves"), m.first + 1, m.last + 1).into());
            d.set_media_valore(m.value.as_str().into());
            d.set_media_migliore(m.best.as_str().into());
            d.set_media_peggiore(m.worst.as_str().into());
            d.set_media_sigma(m.sigma.as_str().into());
            let righe: Vec<RigaMedia> = m
                .rows
                .iter()
                .map(|r| RigaMedia {
                    n: r.index as i32 + 1,
                    id: r.id.as_str().into(),
                    tempo: r.time.as_str().into(),
                    scramble: r.scramble.as_str().into(),
                    escluso: r.excluded,
                    tag: match r.tag {
                        "best" => testi::t(lang, "migliore", "best"),
                        "worst" => testi::t(lang, "peggiore", "worst"),
                        _ if r.excluded => testi::t(lang, "escluso", "excluded"),
                        _ => String::new(),
                    }
                    .into(),
                    migliore: r.tag == "best",
                })
                .collect();
            d.set_media_righe(modello(righe));
            *self.media_testo.borrow_mut() = m.text.clone();
            d.set_media_aperta(true);
        });
    }

    /// Un tempo della finestra della media: la chiude e apre quella solve.
    pub fn media_solve(&self, id: &str) {
        self.media_chiudi();
        let i = self.righe.righe.borrow().iter().position(|r| r.id == id);
        if let Some(i) = i {
            self.mostra_solve(i);
        }
    }

    pub fn media_copia(&self) {
        let testo = self.media_testo.borrow().clone();
        if !testo.is_empty() && sistema::copia(&testo) {
            self.avviso(self.frasi().copiato(), None);
        }
    }

    pub fn media_chiudi(&self) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Dati>().set_media_aperta(false);
            ui.invoke_riprendi_tasti();
        }
    }

    /// La matita sotto lo scramble: chiede lo scramble da usare.
    pub fn scrivi_scramble(&self) {
        if self.occupato() || self.gara_attiva() {
            return;
        }
        let lang = self.lang.get();
        let domanda = Domanda {
            titolo: testi::t(lang, "Scrivi uno scramble", "Enter a scramble").into(),
            testo: testi::t(lang, "La prossima solve userà questo scramble.", "The next solve will use this scramble.").into(),
            campo: true,
            conferma: testi::t(lang, "Usa", "Use").into(),
            ..Default::default()
        };
        self.chiedi(domanda, Attesa::Scramble);
    }

    /// La × di una riga della tabella: toglie la aoN dalle medie mostrate.
    pub fn togli_media(&self, tipo: &str) {
        let Some(n) = tipo.strip_prefix("ao").and_then(|n| n.parse::<usize>().ok()) else { return };
        let medie: Vec<usize> = self.core.borrow().settings().averages().into_iter().filter(|&m| m != n).collect();
        self.imposta("stats_averages", Value::from(medie));
    }

    pub fn commento(&self, id: &str, testo: &str) {
        let uguale = self.righe.righe.borrow().iter().find(|r| r.id == id).is_none_or(|r| r.comment == testo.trim());
        if uguale {
            return;
        }
        let esito = self.core.borrow_mut().set_comment(id, testo);
        self.prova(esito, |p| self.patch(p));
    }

    pub fn dnf_senza_tempo(&self) {
        if self.gara_attiva() {
            let esito = self.core.borrow_mut().round_dnf();
            self.prova(esito, |v| self.gara_tentativo(v));
            return;
        }
        let esito = self.core.borrow_mut().add_dnf();
        self.prova(esito, |p| {
            self.patch(p);
            self.cubo_dopo_solve();
        });
    }

    pub fn manuale(&self, testo: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if testo.trim().is_empty() {
            return;
        }
        if self.gara_attiva() {
            let esito = self.core.borrow_mut().round_manual(testo);
            match esito {
                Ok(v) => {
                    ui.invoke_svuota_manuale();
                    ui.global::<Dati>().set_manuale_errore(false);
                    self.gara_tentativo(v);
                }
                Err(_) => ui.global::<Dati>().set_manuale_errore(true),
            }
            return;
        }
        let esito = self.core.borrow_mut().manual_entry(testo);
        match esito {
            Ok(p) => {
                self.patch(p);
                self.cubo_dopo_solve();
                ui.invoke_svuota_manuale();
                ui.global::<Dati>().set_manuale_errore(false);
            }
            Err(_) => ui.global::<Dati>().set_manuale_errore(true),
        }
    }

    pub fn scramble_prima(&self) {
        if self.gara_attiva() {
            return;
        }
        let esito = self.core.borrow_mut().previous_scramble();
        self.prova(esito, |s| self.scramble(&s));
    }

    pub fn scramble_dopo(&self) {
        if self.gara_attiva() {
            return;
        }
        let esito = self.core.borrow_mut().next_scramble();
        self.prova(esito, |s| self.scramble(&s));
    }

    /// Clic sullo scramble: copia, passa al prossimo o niente, secondo le impostazioni (in gara
    /// lo scramble non cambia: al posto del prossimo si copia).
    pub fn scramble_cliccato(&self) {
        let azione = self.core.borrow().settings().str("scramble_click").to_owned();
        match azione.as_str() {
            "next" if !self.gara_attiva() => self.scramble_dopo(),
            "none" => {}
            _ => {
                let testo = self.ui.upgrade().map(|ui| ui.global::<Dati>().get_scramble().to_string()).unwrap_or_default();
                if !testo.is_empty() && sistema::copia(&testo) {
                    self.avviso(self.frasi().copiato(), None);
                }
            }
        }
    }

    pub fn concentrati(&self) {
        if self.occupato() || self.gara_attiva() {
            return;
        }
        let acceso = !self.core.borrow().settings().bool("focus_mode");
        self.imposta("focus_mode", Value::Bool(acceso));
        if acceso {
            self.avviso(self.frasi().concentrazione_attiva(), None);
        }
    }

    pub fn metodo(&self, id: &str) {
        if self.occupato() || self.core.borrow().settings().str("input_method") == id {
            return;
        }
        self.imposta("input_method", Value::String(id.to_owned()));
    }

    pub fn scegli_evento(&self, id: &str) {
        if self.occupato() {
            return;
        }
        let esito = self.core.borrow_mut().select_event(id);
        self.prova(esito, |s| self.sessione(s));
    }

    pub fn scegli_sessione(&self, id: &str) {
        if self.occupato() {
            return;
        }
        let esito = self.core.borrow_mut().select_session(id);
        self.prova(esito, |s| self.sessione(s));
    }

    /// Passa alla sessione PC dell'evento corrente (o ne crea una) quando la sessione aperta è
    /// bloccata in sola lettura perché creata sul telefono.
    pub fn apri_sessione_pc(&self) {
        if self.occupato() {
            return;
        }
        let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_else(|| "333".to_owned());
        let esito = self.core.borrow_mut().select_origin_session(&evento, None);
        self.prova(esito, |s| self.sessione(s));
    }

    pub fn azione_sessione(&self, azione: &str) {
        if self.occupato() {
            return;
        }
        let Some(info) = self.info.borrow().clone() else { return };
        let f = self.frasi();
        match azione {
            "nuova" => {
                let esito = self.core.borrow_mut().new_session(None, None);
                self.prova(esito, |s| self.sessione(s));
            }
            "rinomina" => self.chiedi(
                Domanda { titolo: f.rinomina_sessione().into(), campo: true, valore: info.name.as_str().into(), conferma: f.rinomina().into(), ..Default::default() },
                Attesa::Rinomina(info.id),
            ),
            "gestisci" | "storico" => self.non_ancora(azione),
            "elimina" => self.chiedi(
                Domanda {
                    titolo: f.elimina_sessione().into(),
                    testo: f.elimina_sessione_chiedi(&info.name, info.count).into(),
                    conferma: f.elimina().into(),
                    pericolo: true,
                    ..Default::default()
                },
                Attesa::EliminaSessione(info.id),
            ),
            _ => {}
        }
    }

    /// Lo scramble che mancava all'avvio è pronto.
    pub fn scramble_pronti(&self) {
        let canali: Vec<String> = std::mem::take(&mut *SCRAMBLE_PRONTI.lock().unwrap_or_else(|p| p.into_inner()));
        for canale in canali {
            let info = self.core.borrow_mut().scramble_ready(&canale);
            if let Some(info) = info {
                self.scramble(&info);
            }
        }
    }

    // -- Stackmat -------------------------------------------------------------------------------

    /// Avvia, ferma o riavvia l'ascolto secondo le impostazioni (solo dopo l'avvio).
    fn ascolto(&self) {
        if !self.avviato.get() {
            return;
        }
        let voluto = self.core.borrow().audio_config();
        let mut orecchie = self.orecchie.borrow_mut();
        if orecchie.as_ref().map(|(c, _)| c) == voluto.as_ref() {
            return;
        }
        // lasciar cadere l'ascolto di prima lo ferma
        *orecchie = None;
        let Some(config) = voluto else {
            self.stato_ascolto(AudioStatus::off());
            return;
        };
        let epoca = self.epoca;
        let ascolto = audio::Listener::start(config.clone(), move |evento, ora_ascolto| match evento {
            AudioEvent::State(stato) => {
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
            AudioEvent::Status(stato) => sull_app(move |app| app.stato_ascolto(stato)),
            AudioEvent::Level(livello) => sull_app(move |app| app.imp_livello(livello)),
        });
        *orecchie = Some((config, ascolto));
    }

    fn stato_ascolto(&self, stato: AudioStatus) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let testo = self.frasi().ascolto(stato.code, &stato.detail).unwrap_or_default();
        d.set_stackmat_ascolto(stato.code != "off");
        *self.ascolto_stato.borrow_mut() = (stato.code.to_owned(), stato.detail.clone());
        self.imp_stato_audio();
        d.set_stackmat_stato(testo.as_str().into());
        // la riga sotto il metodo (`Controls.svelte`): solo collegato o con un problema
        let lang = self.lang.get();
        let nota = match stato.code {
            "ok" => format!("{} “{}”", testi::t(lang, "Timer collegato su", "Timer connected on"), stato.detail),
            "nodevice" => testi::t(lang, "Nessun dispositivo di ingresso audio", "No audio input device"),
            "error" => testi::t(lang, "Ingresso audio: {0}. Controlla i permessi di Windows (Privacy > Microfono) e il dispositivo scelto", "Audio input: {0}. Check the Windows permissions (Privacy > Microphone) and the chosen device").replace("{0}", &stato.detail),
            _ => String::new(),
        };
        d.set_stackmat_nota(nota.into());
        let stile = ui.global::<crate::Stile>();
        d.set_stackmat_colore(if stato.code == "ok" { stile.get_ok() } else { stile.get_pericolo() });
        *self.ascolto_testo.borrow_mut() = testo;
        self.riga_stato();
    }

    /// Il lavoro che non serve al primo disegno, una volta sola.
    pub fn dopo_il_primo_disegno(&self) {
        self.core.borrow_mut().startup_done();
        self.avviato.set(true);
        self.ascolto();
        self.account_avvia();
        self.aggiornamenti_avvia();
        if !self.intro_attiva() {
            self.benvenuto_programma(false);
        }
        // la foto si legge solo adesso: il primo disegno ha i bagliori del tema
        if let Some(foto) = self.foto() {
            self.con_foto.set(true);
            if let Some(ui) = self.ui.upgrade() {
                tema::applica(&ui, self.core.borrow().settings(), &self.colori.borrow(), true);
            }
            sfondo::carica(foto);
        }
    }

    /// Il colore del tempo grande dalla sua chiave del tema (`timer_idle`, `timer_ready`...).
    pub fn colora_tempo(&self, tono: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if *self.tono_tempo.borrow() != tono {
            *self.tono_tempo.borrow_mut() = tono.to_owned();
        }
        ui.global::<Dati>().set_colore_tempo(self.colori.borrow().get(tono));
    }

    /// La foto pronta: si mostra con l'opacità scelta.
    pub fn foto_pronta(&self, (foto, vetro): sfondo::Immagini) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.con_foto.set(true);
        tema::applica(&ui, self.core.borrow().settings(), &self.colori.borrow(), true);
        sfondo::mostra(&ui, foto, vetro);
    }

    /// Il file dell'immagine di sfondo, se c'è.
    pub fn foto(&self) -> Option<PathBuf> {
        let nome = self.core.borrow().settings().str("bg_image").to_owned();
        (!nome.is_empty()).then(|| self.dati.join(&nome)).filter(|p| p.is_file())
    }

    /// Chiusura: ascolto fermato, scramble e scorta salvati.
    pub fn chiudi(&self) {
        self.orecchie.borrow_mut().take();
        self.core.borrow().shutdown();
    }
}
