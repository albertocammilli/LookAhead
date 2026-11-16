//! Prototipo dell'interfaccia nativa con Slint (piano, punto 11 G, passo 4).
//!
//! Variabili d'ambiente:
//! - `LOOKAHEAD_DATA_DIR`: cartella con `lookahead.db` (una COPIA dei dati), altrimenti solve finte;
//! - `LOOKAHEAD_PROTO_SOLVE=<n>`: n solve finte anche con la cartella;
//! - `LOOKAHEAD_AVVIO=<file>`: tappe dell'avvio e misure (le legge `tools/misure/misura_avvio.ps1`);
//! - `LOOKAHEAD_PROTO_PAN=1`: dopo l'avvio sposta e ingrandisce il grafico da solo e misura i fotogrammi;
//! - `LOOKAHEAD_PROTO_SONDA=<giri>`: preme la barra da solo e misura il ritardo dei tasti (Windows);
//! - `LOOKAHEAD_PROTO_ESCI=1`: chiude l'app dopo le misure;
//! - `SLINT_BACKEND=winit-femtovg | winit-software | winit-skia`: il disegnatore.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod avvio;
mod dati;
mod grafico;
#[cfg(windows)]
mod sonda;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use la_core::timefmt::format_solve;
use la_core::timer::{Timer, TimerConfig, TimerEvent, Tone};
use la_core::{Penalty, Val};
use slint::{Color, ComponentHandle, Image, Model, ModelNotify, ModelRc, ModelTracker, RenderingState, Rgba8Pixel, SharedPixelBuffer, TimerMode, VecModel};

use dati::Dati;
use grafico::Vista;

const TITOLO: &str = "Look Ahead (prototipo Slint)";

/// La lista dei tempi: le righe si fanno solo quando la ListView le chiede (quelle visibili).
struct Righe {
    dati: Rc<RefCell<Dati>>,
    notify: ModelNotify,
}

impl Model for Righe {
    type Data = Riga;

    fn row_count(&self) -> usize {
        self.dati.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<Riga> {
        self.dati.borrow().riga(row)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

struct App {
    ui: slint::Weak<AppWindow>,
    me: Weak<App>,
    epoca: Instant,
    timer: RefCell<Timer>,
    tick: slint::Timer,
    dati: Rc<RefCell<Dati>>,
    righe: Rc<Righe>,
    ao12: RefCell<Vec<Val>>,
    scramble: RefCell<String>,
    vista: Cell<Vista>,
    vista_premuta: Cell<Vista>,
    /// Durata dell'ultimo disegno del grafico, in ms.
    disegno_ms: Cell<f64>,
    /// Misura dei fotogrammi: inizio dell'ultimo disegno, durate e istanti di fine.
    fotogramma: Cell<Option<Instant>>,
    durate: RefCell<Vec<f64>>,
    fine: RefCell<Vec<Instant>>,
    disegni: RefCell<Vec<f64>>,
    /// Istanti dei passi della misura del grafico: se il disegno è lento, i passi da 16 ms si
    /// allungano (vale anche per il disegnatore software, che non avvisa dei fotogrammi).
    passi: RefCell<Vec<Instant>>,
    misurando: Cell<bool>,
}

fn colore(tone: Tone) -> Color {
    match tone {
        Tone::Idle | Tone::Running => Color::from_rgb_u8(0xf4, 0xf6, 0xfb),
        Tone::Hold | Tone::InspectLate => Color::from_rgb_u8(0xff, 0x54, 0x70),
        Tone::Ready => Color::from_rgb_u8(0x34, 0xe8, 0x9e),
        Tone::Inspect => Color::from_rgb_u8(0xff, 0xb5, 0x47),
    }
}

fn mediana(v: &[f64]) -> f64 {
    centile(v, 0.5)
}

fn centile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

impl App {
    fn adesso(&self) -> f64 {
        self.epoca.elapsed().as_secs_f64()
    }

    fn tasto(&self, giu: bool, testo: &str, ripetuto: bool) -> bool {
        let quando = Instant::now();
        let spazio = testo == " ";
        #[cfg(windows)]
        if spazio && !ripetuto {
            sonda::gestito(giu, quando, self.timer.borrow().state().as_str());
        }
        if ripetuto {
            return spazio;
        }
        let key = if spazio { 32 } else { testo.chars().next().map_or(0, |c| c as u32) };
        let t = self.adesso();
        let usato = {
            let mut timer = self.timer.borrow_mut();
            if giu { timer.key_press(key, spazio, t) } else { timer.key_release(key, spazio, t) }
        };
        self.applica();
        usato
    }

    fn applica(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let eventi = self.timer.borrow_mut().take_events();
        for evento in eventi {
            match evento {
                TimerEvent::Display { text, tone } => {
                    ui.set_tempo(text.into());
                    ui.set_colore_tempo(colore(tone));
                }
                TimerEvent::Finished { raw, penalty } => self.solve(raw, penalty),
                _ => {}
            }
        }
        let serve = self.timer.borrow().state().needs_tick();
        if serve && !self.tick.running() {
            let me = self.me.clone();
            self.tick.start(TimerMode::Repeated, Duration::from_millis(8), move || {
                if let Some(app) = me.upgrade() {
                    let t = app.adesso();
                    app.timer.borrow_mut().tick(t);
                    app.applica();
                }
            });
        } else if !serve && self.tick.running() {
            self.tick.stop();
        }
    }

    fn solve(&self, raw: i64, penalty: Penalty) {
        let scramble = self.scramble.borrow().clone();
        self.dati.borrow_mut().aggiungi(raw, penalty, &scramble);
        *self.ao12.borrow_mut() = self.dati.borrow().ao12();
        self.righe.notify.row_added(0, 1);
        let n = self.dati.borrow().len();
        // il grafico segue la solve nuova se si stava guardando la fine
        let vista = self.vista.get();
        if vista.a >= (n - 1) as f64 {
            self.vista.set(Vista { da: vista.da + 1.0, a: n as f64 });
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.set_riepilogo(self.dati.borrow().riepilogo().into());
        }
        self.ridisegna();
        self.nuovo_scramble();
        let tempo = format_solve(raw, penalty, false, ".");
        self.timer.borrow_mut().set_idle_text(&tempo);
    }

    fn nuovo_scramble(&self) {
        let ui = self.ui.clone();
        std::thread::spawn(move || {
            let testo = la_scramble::generate("333", &mut la_scramble::SystemRng::new()).unwrap_or_default();
            let _ = ui.upgrade_in_event_loop(move |ui| {
                ui.set_scramble(testo.clone().into());
                if let Some(app) = APP.with(|a| a.borrow().upgrade()) {
                    *app.scramble.borrow_mut() = testo;
                }
            });
        });
    }

    fn ridisegna(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let s = ui.window().scale_factor();
        let (w, h) = ((ui.get_grafico_w() * s) as u32, (ui.get_grafico_h() * s) as u32);
        if w < 2 || h < 2 {
            return;
        }
        let t = Instant::now();
        let disegno = {
            let dati = self.dati.borrow();
            grafico::disegna(dati.valori(), &self.ao12.borrow(), dati.pb(), self.vista.get(), w, h)
        };
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        self.disegno_ms.set(ms);
        if self.misurando.get() {
            self.disegni.borrow_mut().push(ms);
        }
        ui.set_grafico(Image::from_rgba8(disegno.immagine));
        let etichette: Vec<Etichetta> = disegno.etichette.into_iter().map(|(y, testo)| Etichetta { y: y / s, testo: testo.into() }).collect();
        ui.set_etichette(ModelRc::new(VecModel::from(etichette)));
    }

    /// Fotogrammi durante le misure: durata del disegno e istante di fine.
    fn fotogramma(&self, stato: &RenderingState) {
        match stato {
            RenderingState::BeforeRendering => self.fotogramma.set(Some(Instant::now())),
            RenderingState::AfterRendering => {
                if let Some(inizio) = self.fotogramma.take()
                    && self.misurando.get()
                {
                    self.durate.borrow_mut().push(inizio.elapsed().as_secs_f64() * 1000.0);
                    self.fine.borrow_mut().push(Instant::now());
                }
            }
            _ => {}
        }
    }
}

thread_local! {
    static APP: RefCell<Weak<App>> = const { RefCell::new(Weak::new()) };
}

/// Lo sfondo: letto, ridotto e sfocato in un thread (un JPEG 4K costa decine di millisecondi),
/// poi passato alla finestra. Il primo disegno non lo aspetta.
fn carica_sfondo(percorso: std::path::PathBuf, ui: slint::Weak<AppWindow>) {
    std::thread::spawn(move || {
        let Ok(img) = image::open(&percorso) else { return };
        let img = img.to_rgba8();
        let largo = 1920u32.min(img.width());
        let alto = (img.height() as u64 * largo as u64 / img.width().max(1) as u64) as u32;
        let ridotto = image::imageops::resize(&img, largo, alto, image::imageops::FilterType::Triangle);
        // il vetro: piccolo e sfocato, la finestra lo ingrandisce (sembra una sfocatura di 18 px)
        let piccolo = image::imageops::resize(&ridotto, 240, (alto as u64 * 240 / largo as u64) as u32, image::imageops::FilterType::Triangle);
        let vetro = image::imageops::blur(&piccolo, 3.0);
        let buffer = |i: &image::RgbaImage| SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(i.as_raw(), i.width(), i.height());
        let (a, b) = (buffer(&ridotto), buffer(&vetro));
        let _ = ui.upgrade_in_event_loop(move |ui| {
            ui.set_sfondo_img(Image::from_rgba8(a));
            ui.set_vetro_img(Image::from_rgba8(b));
            avvio::mark("sfondo");
        });
    });
}

fn scrivi_misure(app: &App) {
    let durate = app.durate.borrow();
    let fine = app.fine.borrow();
    let intervalli: Vec<f64> = fine.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
    let disegni = app.disegni.borrow();
    let passi: Vec<f64> = app.passi.borrow().windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
    avvio::valore("pan_passi", passi.len() as f64);
    avvio::valore("pan_passo_mediana_ms", mediana(&passi));
    avvio::valore("pan_passo_p95_ms", centile(&passi, 0.95));
    avvio::valore("pan_passo_max_ms", centile(&passi, 1.0));
    let soglia = mediana(&passi) * 1.5;
    let lenti: Vec<String> = passi.iter().enumerate().filter(|(_, d)| **d > soglia).map(|(k, d)| format!("{k}:{d:.0}")).collect();
    avvio::valore(&format!("pan_passi_lenti[{}]", lenti.join(",")), lenti.len() as f64);
    avvio::valore("pan_fotogrammi", durate.len() as f64);
    avvio::valore("pan_disegno_grafico_mediana_ms", mediana(&disegni));
    avvio::valore("pan_disegno_grafico_p95_ms", centile(&disegni, 0.95));
    avvio::valore("pan_fotogramma_mediana_ms", mediana(&durate));
    avvio::valore("pan_fotogramma_p95_ms", centile(&durate, 0.95));
    avvio::valore("pan_intervallo_mediana_ms", mediana(&intervalli));
    avvio::valore("pan_intervallo_p95_ms", centile(&intervalli, 0.95));
}

/// Misura automatica del grafico: ingrandisce, poi scorre avanti e indietro un fotogramma alla volta.
fn misura_pan(app: Rc<App>, dopo: impl FnOnce() + 'static) {
    app.misurando.set(true);
    let passi = Rc::new(Cell::new(0usize));
    let verso = Rc::new(Cell::new(1.0f64));
    let timer = Rc::new(slint::Timer::default());
    let tenuto = timer.clone();
    let mut dopo = Some(dopo);
    let tutto = std::env::var_os("LOOKAHEAD_PROTO_TUTTO").is_some();
    let passo = std::env::var("LOOKAHEAD_PROTO_PASSO_MS").ok().and_then(|n| n.parse().ok()).unwrap_or(16);
    timer.start(TimerMode::Repeated, Duration::from_millis(passo), move || {
        let k = passi.get();
        passi.set(k + 1);
        app.passi.borrow_mut().push(Instant::now());
        let n = app.dati.borrow().len();
        let vista = app.vista.get();
        let nuova = if k < 15 {
            vista.zoom(0.85, 0.5, n)
        } else {
            let mossa = vista.spostata(vista.ampiezza() * 0.02 * verso.get(), n);
            if (mossa.da - vista.da).abs() < 1e-9 {
                verso.set(-verso.get());
            }
            mossa
        };
        app.vista.set(nuova);
        app.ridisegna();
        // con LOOKAHEAD_PROTO_TUTTO cambia a ogni passo qualcosa che copre tutta la finestra
        if tutto && let Some(ui) = app.ui.upgrade() {
            ui.set_opacita_sfondo(if k % 2 == 0 { 0.6 } else { 0.58 });
        }
        if k >= 300 {
            tenuto.stop();
            app.misurando.set(false);
            scrivi_misure(&app);
            if let Some(dopo) = dopo.take() {
                dopo();
            }
        }
    });
}

#[cfg(windows)]
fn misura_tasti(giri: usize, dopo: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        sonda::premi_da_solo(giri);
        let _ = slint::invoke_from_event_loop(dopo);
    });
}


fn main() -> Result<(), slint::PlatformError> {
    avvio::mark("main");
    // i dati si leggono mentre nasce la finestra
    let carica = std::thread::spawn(dati::carica);
    let ui = AppWindow::new()?;
    if std::env::var_os("LOOKAHEAD_PROTO_MASSIMA").is_some() {
        ui.window().set_maximized(true);
    }
    avvio::mark("setup");
    let dati = carica.join().expect("caricamento dei dati");
    avvio::mark("core_fine");
    if let Some(percorso) = dati.sfondo.clone() {
        carica_sfondo(percorso, ui.as_weak());
    }
    let scramble = dati.scramble.clone();
    let ultimo = dati.session.solves().last().map(|s| format_solve(s.raw, s.penalty, false, "."));
    let n = dati.len();
    ui.set_riepilogo(dati.riepilogo().into());
    let ao12 = dati.ao12();
    let dati = Rc::new(RefCell::new(dati));
    let righe = Rc::new(Righe { dati: dati.clone(), notify: ModelNotify::default() });
    ui.set_righe(ModelRc::from(righe.clone()));

    let mut timer = Timer::new(TimerConfig::default());
    if let Some(ultimo) = &ultimo {
        timer.set_idle_text(ultimo);
    }
    let app = Rc::new_cyclic(|me| App {
        ui: ui.as_weak(),
        me: me.clone(),
        epoca: Instant::now(),
        timer: RefCell::new(timer),
        tick: slint::Timer::default(),
        dati,
        righe,
        ao12: RefCell::new(ao12),
        scramble: RefCell::new(scramble.clone().unwrap_or_default()),
        vista: Cell::new(Vista { da: n.saturating_sub(1000) as f64, a: n.max(1) as f64 }),
        vista_premuta: Cell::new(Vista::tutto(n)),
        disegno_ms: Cell::new(0.0),
        fotogramma: Cell::new(None),
        durate: RefCell::new(Vec::new()),
        fine: RefCell::new(Vec::new()),
        disegni: RefCell::new(Vec::new()),
        passi: RefCell::new(Vec::new()),
        misurando: Cell::new(false),
    });
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(&app));
    app.applica();
    match scramble {
        Some(testo) => ui.set_scramble(testo.into()),
        None => app.nuovo_scramble(),
    }

    {
        let app = app.clone();
        ui.on_tasto(move |giu, testo, ripetuto| app.tasto(giu, &testo, ripetuto));
    }
    {
        let app = app.clone();
        ui.on_grafico_misura(move || app.ridisegna());
    }
    {
        let app = app.clone();
        ui.on_grafico_premuto(move || app.vista_premuta.set(app.vista.get()));
    }
    {
        let app = app.clone();
        ui.on_grafico_trascina(move |dx| {
            let Some(ui) = app.ui.upgrade() else { return };
            let base = app.vista_premuta.get();
            let n = app.dati.borrow().len();
            app.vista.set(base.spostata(-(dx as f64) / ui.get_grafico_w().max(1.0) as f64 * base.ampiezza(), n));
            app.ridisegna();
        });
    }
    {
        let app = app.clone();
        ui.on_grafico_rotella(move |x, delta| {
            let Some(ui) = app.ui.upgrade() else { return };
            let n = app.dati.borrow().len();
            let fattore = if delta > 0.0 { 0.85 } else { 1.0 / 0.85 };
            app.vista.set(app.vista.get().zoom(fattore, (x / ui.get_grafico_w().max(1.0)) as f64, n));
            app.ridisegna();
        });
    }
    {
        let app = app.clone();
        ui.on_grafico_sopra(move |x| {
            let Some(ui) = app.ui.upgrade() else { return Default::default() };
            grafico::sopra(app.dati.borrow().valori(), app.vista.get(), (x / ui.get_grafico_w().max(1.0)) as f64).into()
        });
    }

    // primo fotogramma a schermo = primo contenuto; poi le misure automatiche, se chieste
    let primo = Cell::new(true);
    let per_notifier = app.clone();
    let esito = ui.window().set_rendering_notifier(move |stato, _| {
        per_notifier.fotogramma(&stato);
        if matches!(stato, RenderingState::AfterRendering) && primo.replace(false) {
            avvio::mark("contenuto");
            avvia_misure(per_notifier.clone());
        }
    });
    if esito.is_err() {
        // il disegnatore software non avvisa: si conta il primo giro del ciclo degli eventi
        let app = app.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            avvio::mark("contenuto");
            avvia_misure(app);
        });
    }
    slint::Timer::single_shot(Duration::ZERO, {
        let app = app.clone();
        move || app.ridisegna()
    });

    ui.run()
}

fn avvia_misure(app: Rc<App>) {
    let pan = std::env::var_os("LOOKAHEAD_PROTO_PAN").is_some();
    let giri: usize = std::env::var("LOOKAHEAD_PROTO_SONDA").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let esci = std::env::var_os("LOOKAHEAD_PROTO_ESCI").is_some();
    if !pan && giri == 0 && !esci {
        return;
    }
    slint::Timer::single_shot(Duration::from_millis(1000), move || {
        let tasti = move || {
            let fine = move || {
                if esci {
                    let _ = slint::quit_event_loop();
                }
            };
            #[cfg(windows)]
            if giri > 0 {
                misura_tasti(giri, fine);
                return;
            }
            fine();
        };
        if pan { misura_pan(app, tasti) } else { tasti() }
    });
}
