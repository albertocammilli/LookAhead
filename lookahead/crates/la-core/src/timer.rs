//! Macchina a stati del timer: barra spaziatrice, ispezione WCA e Stackmat.
//!
//! Non legge l'orologio e non disegna: ogni chiamata riceve l'istante dell'evento (secondi di
//! un orologio monotono, lo stesso per tasti, tick e pacchetti dello Stackmat) e lascia in
//! coda ciò che l'interfaccia deve fare ([`TimerEvent`]: testo da mostrare, solve finita,
//! avvisi). Il tempo di una solve è la differenza tra gli istanti dei due eventi: un disegno
//! lento non lo allunga.
//!
//! Con l'inserimento manuale e l'ispezione, SPAZIO avvia i 15 secondi e SPAZIO di nuovo segna
//! la partenza: [`TimerEvent::InspectionDone`] porta la penalità da applicare al tempo scritto.
//!
//! Stackmat: ogni pacchetto porta l'istante in cui è finito. La partenza vale con un tempo
//! piccolo o con due pacchetti in corsa che crescono, così un tempo fermo riletto quando il
//! segnale torna non avvia una solve fantasma. Il riferimento `sm_ref` è l'istante in cui lo
//! Stackmat segnava zero (il minimo tra i pacchetti: i ritardi lo alzano soltanto); lo stop si
//! registra solo se è coerente con quel riferimento e con l'ultimo tempo in corsa. Se il
//! segnale si perde durante ispezione o solve il timer continua per [`STACKMAT_GRACE_S`]: se
//! torna si prosegue, altrimenti si torna a riposo senza registrare nulla.

use la_stackmat::StackmatState;

use crate::timefmt::{format_ms, truncate};
use crate::value::{Ms, Penalty};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimerState {
    Idle,
    /// Tasto premuto, non ancora pronto.
    Hold,
    /// Pronto: al rilascio parte.
    Ready,
    Running,
    /// Appena fermato: si aspetta il rilascio del tasto.
    Stopped,
    /// Tasto premuto a riposo con l'ispezione attiva.
    InspectPending,
    Inspect,
    InspectHold,
    InspectReady,
}

impl TimerState {
    pub fn as_str(self) -> &'static str {
        match self {
            TimerState::Idle => "idle",
            TimerState::Hold => "hold",
            TimerState::Ready => "ready",
            TimerState::Running => "running",
            TimerState::Stopped => "stopped",
            TimerState::InspectPending => "insp_pending",
            TimerState::Inspect => "inspect",
            TimerState::InspectHold => "insp_hold",
            TimerState::InspectReady => "insp_ready",
        }
    }

    /// Ispezione o solve in corso: il tempo scorre.
    pub fn is_timing(self) -> bool {
        matches!(self, TimerState::Running | TimerState::Inspect | TimerState::InspectHold | TimerState::InspectReady)
    }

    fn inspecting(self) -> bool {
        matches!(self, TimerState::Inspect | TimerState::InspectHold | TimerState::InspectReady)
    }

    /// Stati in cui l'interfaccia deve chiamare [`Timer::tick`] a ogni fotogramma.
    pub fn needs_tick(self) -> bool {
        matches!(self, TimerState::Running | TimerState::Hold) || self.inspecting()
    }
}

pub const INSPECTION_S: f64 = 15.0;
pub const INSPECTION_DNF_S: f64 = 17.0;
/// Segnale perso durante ispezione o solve: attesa prima di annullare.
pub const STACKMAT_GRACE_S: f64 = 5.0;
/// Un solo pacchetto in corsa basta per partire sotto questo tempo.
pub const SM_START_MS: Ms = 1000;
/// Tolleranza tra il tempo dello Stackmat e l'orologio.
pub const SM_SLACK_MS: Ms = 150;
/// Lo stop può stare al massimo così sotto l'ultimo tempo in corsa.
pub const SM_BACK_MS: Ms = 50;

/// Come si fa partire e fermare il timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Barra spaziatrice.
    Space,
    /// Tempo scritto a mano.
    Manual,
    Stackmat,
}

impl Method {
    pub fn from_name(name: &str) -> Method {
        match name {
            "manual" => Method::Manual,
            "stackmat" => Method::Stackmat,
            _ => Method::Space,
        }
    }
}

/// Cosa si vede mentre il tempo scorre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateMode {
    Realtime,
    /// Decimi di secondo.
    Tenths,
    Seconds,
    /// La scritta "solve": il tempo resta nascosto fino allo stop.
    Solve,
    /// Niente.
    Hidden,
}

impl UpdateMode {
    pub fn from_name(name: &str) -> UpdateMode {
        match name {
            "0.1" => UpdateMode::Tenths,
            "seconds" => UpdateMode::Seconds,
            "solve" => UpdateMode::Solve,
            "none" => UpdateMode::Hidden,
            _ => UpdateMode::Realtime,
        }
    }
}

/// Colore del tempo: la chiave del tema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Idle,
    Hold,
    Ready,
    Running,
    Inspect,
    InspectLate,
}

impl Tone {
    pub fn as_str(self) -> &'static str {
        match self {
            Tone::Idle => "timer_idle",
            Tone::Hold => "timer_hold",
            Tone::Ready => "timer_ready",
            Tone::Running => "timer_running",
            Tone::Inspect => "timer_inspect",
            Tone::InspectLate => "timer_inspect_late",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimerConfig {
    pub method: Method,
    /// Secondi per cui va tenuta la barra prima di partire (0 = subito).
    pub hold_time: f64,
    /// Qualsiasi tasto ferma il timer (altrimenti solo la barra).
    pub stop_any_key: bool,
    pub update_mode: UpdateMode,
    pub millis: bool,
    pub inspection: bool,
    /// Separatore dei decimali.
    pub sep: String,
}

impl Default for TimerConfig {
    fn default() -> Self {
        TimerConfig {
            method: Method::Space,
            hold_time: 0.3,
            stop_any_key: true,
            update_mode: UpdateMode::Realtime,
            millis: false,
            inspection: false,
            sep: ".".to_owned(),
        }
    }
}

/// Quello che l'interfaccia deve fare dopo una chiamata.
#[derive(Clone, Debug, PartialEq)]
pub enum TimerEvent {
    /// Testo e colore del tempo.
    Display { text: String, tone: Tone },
    /// Solve finita: tempo del timer e penalità dell'ispezione.
    Finished { raw: Ms, penalty: Penalty },
    Started,
    State(TimerState),
    /// 8 o 12 secondi di ispezione.
    Alert(u8),
    /// Inserimento manuale con ispezione: penalità alla partenza.
    InspectionDone(Penalty),
    /// Segnale perso durante ispezione o solve: annullata.
    StackmatLost,
    /// Stop incoerente con la corsa: tempo non registrato.
    StackmatRejected(Ms),
}

/// Millisecondi interi di una durata in secondi (troncati, come `int()` di Python).
fn to_ms(seconds: f64) -> Ms {
    (seconds * 1000.0) as Ms
}

pub struct Timer {
    config: TimerConfig,
    state: TimerState,
    t_press: f64,
    t_start: f64,
    t_insp: f64,
    insp_penalty: Penalty,
    alerts_done: [bool; 2],
    stop_key: Option<u32>,
    idle_text: String,
    sm: StackmatState,
    /// Istante in cui lo Stackmat segnava zero.
    sm_ref: f64,
    /// Riferimento molto più basso, da confermare.
    sm_ref_jump: Option<f64>,
    /// Ultimo tempo in corsa accettato.
    sm_last_run: Ms,
    sm_bad_stops: u32,
    /// Segnale perso a timer in uso (margine).
    sm_lost_at: Option<f64>,
    sm_shown_result: bool,
    /// Solve dello Stackmat annullata: si aspetta che si fermi.
    sm_ignore: bool,
    out: Vec<TimerEvent>,
}

impl Default for Timer {
    fn default() -> Self {
        Timer::new(TimerConfig::default())
    }
}

impl Timer {
    pub fn new(config: TimerConfig) -> Timer {
        Timer {
            config,
            state: TimerState::Idle,
            t_press: 0.0,
            t_start: 0.0,
            t_insp: 0.0,
            insp_penalty: Penalty::Ok,
            alerts_done: [false; 2],
            stop_key: None,
            idle_text: "0.00".to_owned(),
            sm: StackmatState::default(),
            sm_ref: 0.0,
            sm_ref_jump: None,
            sm_last_run: 0,
            sm_bad_stops: 0,
            sm_lost_at: None,
            sm_shown_result: false,
            sm_ignore: false,
            out: Vec::new(),
        }
    }

    pub fn state(&self) -> TimerState {
        self.state
    }

    pub fn config(&self) -> &TimerConfig {
        &self.config
    }

    pub fn method(&self) -> Method {
        self.config.method
    }

    /// Solve dello Stackmat annullata: si aspetta che il timer si fermi.
    pub fn ignoring_stackmat(&self) -> bool {
        self.sm_ignore
    }

    /// Gli eventi prodotti dall'ultima chiamata, nell'ordine.
    pub fn take_events(&mut self) -> Vec<TimerEvent> {
        std::mem::take(&mut self.out)
    }

    fn show(&mut self, text: impl Into<String>, tone: Tone) {
        self.out.push(TimerEvent::Display { text: text.into(), tone });
    }

    // -- configurazione ------------------------------------------------------------------------

    /// Cambia le impostazioni; preparazione e ispezione in corso si annullano, la solve no.
    pub fn configure(&mut self, config: TimerConfig) {
        self.config = config;
        if !matches!(self.state, TimerState::Running | TimerState::Idle) {
            self.reset();
        }
    }

    /// Il testo mostrato a riposo (l'ultimo tempo, o lo zero).
    pub fn set_idle_text(&mut self, text: &str) {
        self.idle_text = text.to_owned();
        if self.state == TimerState::Idle && !(self.config.method == Method::Stackmat && self.sm.on) {
            self.show(text, Tone::Idle);
        }
    }

    fn set_state(&mut self, st: TimerState) {
        if st != self.state {
            self.state = st;
            self.out.push(TimerEvent::State(st));
        }
        if !st.is_timing() {
            self.sm_lost_at = None;
        }
    }

    pub fn reset(&mut self) {
        self.set_state(TimerState::Idle);
        let text = self.idle_text.clone();
        self.show(text, Tone::Idle);
    }

    // -- formattazione -------------------------------------------------------------------------

    fn fmt_running(&self, ms: Ms) -> String {
        let sep = self.config.sep.as_str();
        match self.config.update_mode {
            UpdateMode::Tenths => {
                let mut s = format_ms((ms / 100) * 100, false, sep, false);
                s.pop();
                s
            }
            UpdateMode::Seconds => {
                let s = format_ms((ms / 1000) * 1000, false, sep, false);
                s.split(sep).next().unwrap_or_default().to_owned()
            }
            UpdateMode::Solve => "solve".to_owned(),
            UpdateMode::Hidden => String::new(),
            UpdateMode::Realtime => format_ms(truncate(ms, self.config.millis), self.config.millis, sep, false),
        }
    }

    fn insp_text(elapsed: f64) -> (String, Tone) {
        if elapsed < INSPECTION_S {
            ((INSPECTION_S - elapsed).ceil().to_string(), Tone::Inspect)
        } else if elapsed < INSPECTION_DNF_S {
            ("+2".to_owned(), Tone::InspectLate)
        } else {
            ("DNF".to_owned(), Tone::InspectLate)
        }
    }

    // -- tastiera ------------------------------------------------------------------------------

    /// Tasto premuto all'istante `now`; `true` se il timer lo ha gestito.
    pub fn key_press(&mut self, key: u32, is_space: bool, now: f64) -> bool {
        let method = self.config.method;
        if self.state == TimerState::Running {
            if method == Method::Stackmat {
                return is_space;
            }
            if self.config.stop_any_key || is_space {
                self.stop(now);
                self.stop_key = Some(key);
                return true;
            }
            return false;
        }
        if method == Method::Manual {
            if !(self.config.inspection && is_space) {
                return false;
            }
            if self.state == TimerState::Idle {
                self.start_inspection(now);
            } else if self.state == TimerState::Inspect {
                self.insp_penalty = self.inspection_penalty(now);
                self.reset();
                self.out.push(TimerEvent::InspectionDone(self.insp_penalty));
            }
            return true;
        }
        if method == Method::Stackmat {
            if is_space && self.config.inspection && self.state == TimerState::Idle && self.sm.on && self.sm.time_ms == 0 {
                self.start_inspection(now);
                return true;
            }
            return is_space;
        }
        if !is_space {
            return false;
        }
        if self.state == TimerState::Idle {
            self.t_press = now;
            if self.config.inspection {
                self.set_state(TimerState::InspectPending);
                let text = self.idle_text.clone();
                self.show(text, Tone::Ready);
            } else {
                self.set_state(TimerState::Hold);
                self.refresh_hold(now);
            }
            return true;
        }
        if self.state == TimerState::Inspect {
            self.t_press = now;
            self.set_state(TimerState::InspectHold);
            self.refresh_inspection(now);
        }
        true
    }

    /// Tasto rilasciato all'istante `now`; `true` se il timer lo ha gestito.
    pub fn key_release(&mut self, key: u32, is_space: bool, now: f64) -> bool {
        if self.state == TimerState::Stopped {
            if Some(key) == self.stop_key || is_space {
                self.set_state(TimerState::Idle);
            }
            return true;
        }
        if self.config.method != Method::Space || !is_space {
            return self.state != TimerState::Idle && is_space;
        }
        match self.state {
            TimerState::Hold | TimerState::Ready => {
                if self.state == TimerState::Ready || self.config.hold_time <= 0.0 {
                    self.start_solve(now);
                } else {
                    self.reset();
                }
                true
            }
            TimerState::InspectPending => {
                self.start_inspection(now);
                true
            }
            TimerState::InspectHold | TimerState::InspectReady => {
                if self.state == TimerState::InspectReady || self.config.hold_time <= 0.0 {
                    self.start_solve(now);
                } else {
                    self.set_state(TimerState::Inspect);
                    self.refresh_inspection(now);
                }
                true
            }
            _ => false,
        }
    }

    /// Esc: annulla ispezione o preparazione; con lo Stackmat anche la solve in corso (il tempo
    /// che il timer mostrerà alla fine non si registra).
    pub fn cancel(&mut self) -> bool {
        if self.state == TimerState::Running && self.config.method == Method::Stackmat {
            self.sm_ignore = true;
            self.reset();
            return true;
        }
        if matches!(self.state, TimerState::Hold | TimerState::Ready | TimerState::InspectPending) || self.state.inspecting() {
            self.reset();
            return true;
        }
        false
    }

    /// La finestra ha perso la tastiera (Alt+Tab): il rilascio del tasto non arriverà. La
    /// preparazione si annulla, l'ispezione continua; la solve in corso resta intatta.
    pub fn release_keys(&mut self, now: f64) {
        match self.state {
            TimerState::Hold | TimerState::Ready | TimerState::InspectPending => self.reset(),
            TimerState::InspectHold | TimerState::InspectReady if self.config.method == Method::Space => {
                self.set_state(TimerState::Inspect);
                self.refresh_inspection(now);
            }
            TimerState::Stopped => self.set_state(TimerState::Idle),
            _ => {}
        }
    }

    // -- transizioni ---------------------------------------------------------------------------

    fn start_inspection(&mut self, now: f64) {
        self.t_insp = now;
        self.alerts_done = [false; 2];
        self.set_state(TimerState::Inspect);
        self.refresh_inspection(now);
    }

    fn inspection_penalty(&self, now: f64) -> Penalty {
        if !self.state.inspecting() {
            return Penalty::Ok;
        }
        let elapsed = now - self.t_insp;
        if elapsed >= INSPECTION_DNF_S {
            Penalty::Dnf
        } else if elapsed > INSPECTION_S {
            Penalty::Plus2
        } else {
            Penalty::Ok
        }
    }

    fn start_solve(&mut self, now: f64) {
        self.insp_penalty = self.inspection_penalty(now);
        self.t_start = now;
        self.set_state(TimerState::Running);
        self.out.push(TimerEvent::Started);
        let text = self.fmt_running(0);
        self.show(text, Tone::Running);
    }

    fn stop(&mut self, now: f64) {
        let raw = to_ms(now - self.t_start);
        self.set_state(TimerState::Stopped);
        self.out.push(TimerEvent::Finished { raw, penalty: self.insp_penalty });
    }

    // -- tick ----------------------------------------------------------------------------------

    fn refresh_hold(&mut self, now: f64) {
        if self.state == TimerState::Hold && self.config.hold_time > 0.0 && now - self.t_press >= self.config.hold_time {
            self.set_state(TimerState::Ready);
        }
        if self.state == TimerState::Ready {
            let text = format_ms(0, self.config.millis, &self.config.sep, false);
            self.show(text, Tone::Ready);
        } else {
            let text = self.idle_text.clone();
            self.show(text, Tone::Hold);
        }
    }

    fn refresh_inspection(&mut self, now: f64) {
        let elapsed = now - self.t_insp;
        for (i, sec) in [8u8, 12].into_iter().enumerate() {
            if elapsed >= f64::from(sec) && !self.alerts_done[i] {
                self.alerts_done[i] = true;
                self.out.push(TimerEvent::Alert(sec));
            }
        }
        let (text, mut tone) = Self::insp_text(elapsed);
        if self.state == TimerState::InspectHold {
            if self.config.method == Method::Space && (self.config.hold_time <= 0.0 || now - self.t_press >= self.config.hold_time) {
                self.set_state(TimerState::InspectReady);
            } else {
                tone = Tone::Hold;
            }
        }
        if self.state == TimerState::InspectReady {
            tone = Tone::Ready;
        }
        self.show(text, tone);
    }

    /// Da chiamare a ogni fotogramma finché [`TimerState::needs_tick`]: aggiorna le cifre,
    /// il conto dell'ispezione e il margine del segnale perso.
    pub fn tick(&mut self, now: f64) {
        if self.sm_lost_at.is_some_and(|lost| now - lost >= STACKMAT_GRACE_S) {
            self.stackmat_expired();
            return;
        }
        match self.state {
            TimerState::Running => {
                let from = if self.config.method == Method::Stackmat { self.sm_ref } else { self.t_start };
                let text = self.fmt_running(to_ms(now - from).max(0));
                self.show(text, Tone::Running);
            }
            TimerState::Hold | TimerState::Ready => self.refresh_hold(now),
            st if st.inspecting() => self.refresh_inspection(now),
            _ => {}
        }
    }

    // -- stackmat ------------------------------------------------------------------------------

    /// Segnale perso o ingresso audio chiuso durante ispezione o solve dello Stackmat: il
    /// timer continua e, se il segnale non torna entro [`STACKMAT_GRACE_S`] (controllato dal
    /// tick), si torna a riposo senza registrare nulla. `true` se ispezione o solve sono in
    /// attesa del segnale.
    pub fn stackmat_gone(&mut self, now: f64) -> bool {
        if self.config.method != Method::Stackmat || !self.state.is_timing() {
            return false;
        }
        self.sm_lost_at.get_or_insert(now);
        true
    }

    fn stackmat_expired(&mut self) {
        // se il segnale torna con lo Stackmat ancora in corsa, quella solve non si riprende
        self.sm_ignore = self.state == TimerState::Running;
        self.reset();
        self.out.push(TimerEvent::StackmatLost);
    }

    /// Partenza: un tempo piccolo, oppure due pacchetti in corsa di fila con il tempo che
    /// cresce quanto l'orologio. Un tempo fermo riletto non fa partire nulla.
    fn sm_may_start(prev: &StackmatState, st: &StackmatState) -> bool {
        let time = Ms::from(st.time_ms);
        if time < SM_START_MS {
            return true;
        }
        let grow = time - Ms::from(prev.time_ms);
        prev.on && prev.running && grow > 0 && grow as f64 <= (st.stamp - prev.stamp) * 1000.0 + SM_SLACK_MS as f64
    }

    /// Pacchetto in corsa: `sm_ref` scende se questo è arrivato con meno ritardo. Un salto
    /// all'indietro oltre la tolleranza vale solo se il pacchetto dopo lo conferma.
    fn sm_track(&mut self, st: &StackmatState) {
        let mut reference = st.stamp - f64::from(st.time_ms) / 1000.0;
        let slack = SM_SLACK_MS as f64 / 1000.0;
        if reference < self.sm_ref - slack {
            let jump = self.sm_ref_jump.replace(reference);
            match jump {
                Some(jump) if (reference - jump).abs() <= slack => reference = reference.max(jump),
                _ => return, // forse un pacchetto rovinato: si aspetta il prossimo
            }
        }
        self.sm_ref_jump = None;
        self.sm_ref = self.sm_ref.min(reference);
        self.sm_last_run = Ms::from(st.time_ms);
    }

    /// Stop coerente: non sotto l'ultimo tempo in corsa e non oltre il tempo passato
    /// dall'istante in cui lo Stackmat segnava zero.
    fn sm_stop_ok(&self, st: &StackmatState) -> bool {
        let elapsed = (st.stamp - self.sm_ref) * 1000.0;
        let time = Ms::from(st.time_ms);
        self.sm_last_run - SM_BACK_MS <= time && time as f64 <= elapsed + SM_SLACK_MS as f64
    }

    /// Un pacchetto dello Stackmat (o "segnale perso"). `now` serve solo quando il segnale
    /// manca, per far partire il margine.
    pub fn stackmat_state(&mut self, st: StackmatState, now: f64) {
        if self.config.method != Method::Stackmat {
            self.sm = st;
            return;
        }
        let prev = std::mem::replace(&mut self.sm, st.clone());
        if !st.on {
            if !self.stackmat_gone(now) && self.state == TimerState::Idle {
                let text = self.idle_text.clone();
                self.show(text, Tone::Idle);
            }
            return;
        }
        self.sm_lost_at = None; // il segnale c'è: ispezione o solve proseguono
        if self.sm_ignore {
            // solve annullata (Esc o segnale perso): si aspetta che lo Stackmat si fermi
            if st.running {
                return;
            }
            self.sm_ignore = false;
            self.sm_shown_result = st.time_ms != 0;
        }
        let time = Ms::from(st.time_ms);
        if st.running {
            if self.state == TimerState::Running {
                self.sm_track(&st);
            } else if Self::sm_may_start(&prev, &st) {
                self.sm_ref = st.stamp - f64::from(st.time_ms) / 1000.0;
                self.sm_ref_jump = None;
                self.sm_last_run = time;
                self.sm_bad_stops = 0;
                // l'ispezione finisce quando lo Stackmat è partito, anche se lo si sa dopo
                self.insp_penalty = self.inspection_penalty(self.sm_ref);
                self.sm_shown_result = false;
                self.set_state(TimerState::Running);
                self.out.push(TimerEvent::Started);
            }
            return;
        }
        if self.state == TimerState::Running {
            if st.time_ms == 0 {
                self.set_state(TimerState::Idle); // azzerato durante la corsa: niente tempo
            } else if self.sm_stop_ok(&st) {
                self.set_state(TimerState::Idle);
                self.sm_shown_result = true;
                self.out.push(TimerEvent::Finished { raw: time, penalty: self.insp_penalty });
                return;
            } else {
                self.sm_bad_stops += 1;
                if self.sm_bad_stops < 2 {
                    return; // si aspetta il pacchetto successivo
                }
                self.set_state(TimerState::Idle); // due stop incoerenti di fila: non si registra
                self.sm_shown_result = false;
                self.out.push(TimerEvent::StackmatRejected(time));
            }
        }
        if self.config.inspection && self.state == TimerState::Idle && st.time_ms == 0 && matches!(st.head, 'L' | 'R') && prev.time_ms == 0 {
            self.start_inspection(st.stamp);
            return;
        }
        if self.state.inspecting() {
            self.set_state(if st.green {
                TimerState::InspectReady
            } else if st.left && st.right {
                TimerState::InspectHold
            } else {
                TimerState::Inspect
            });
            return;
        }
        // a riposo: mostra il tempo del timer (o il risultato appena registrato)
        if st.time_ms == 0 {
            self.sm_shown_result = false;
        }
        let tone = if st.green {
            Tone::Ready
        } else if st.left && st.right {
            Tone::Hold
        } else {
            Tone::Idle
        };
        let text = if self.sm_shown_result {
            self.idle_text.clone()
        } else {
            format_ms(truncate(time, self.config.millis), self.config.millis, &self.config.sep, false)
        };
        self.show(text, tone);
    }
}
