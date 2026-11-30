//! L'anteprima del puzzle accanto al tempo (`PuzzleView` nella finestra principale dell'app
//! Python): colori dalle impostazioni, stato dallo scramble, rotazione automatica, frecce,
//! trascinamento, ritorno alla vista iniziale dopo la solve. Il disegno è in [`crate::puzzle`].

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, TimerMode};

use super::App;
use crate::puzzle::Rgb;
use crate::{Dati, tema};

const URFDLB: [&str; 6] = ["U", "R", "F", "D", "L", "B"];
const MINX: [&str; 12] = ["U", "BL", "BR", "R", "F", "L", "D", "DR", "DBR", "B", "DBL", "DL"];
const FTO: [&str; 8] = ["U", "F", "R", "L", "D", "B", "BR", "BL"];
/// Stati in cui la rotazione automatica si ferma: si sta per partire (`NO_SPIN_STATES`).
const FERMO: [&str; 3] = ["hold", "ready", "insp_pending"];
/// Un passo della rotazione automatica e uno del giro delle frecce (`TURN_FRAME_MS`).
const PASSO_GIRA: Duration = Duration::from_millis(33);
const PASSO_GIRO: Duration = Duration::from_millis(15);

impl App {
    /// Colori delle facce nell'ordine del modello e colore del corpo (`preview_colors`): con le
    /// lettere dell'allenamento (o di LSLL, giallo sopra) i colori del cubo in quell'ordine.
    pub(super) fn colori_puzzle(&self, puzzle: &str, evento: &str, lettere: &str) -> (Vec<Rgb>, Rgb) {
        let core = self.core.borrow();
        let tavola = core.settings().get("puzzle_colors");
        let colore = |nome: &str, base: &str| Rgb::hex(tavola.get(nome).and_then(Value::as_str).unwrap_or(base));
        let serie = |prefisso: &str, nomi: &[&str]| nomi.iter().map(|f| colore(&format!("{prefisso}_{f}"), "#888888")).collect::<Vec<_>>();
        let corpo = colore("puzzle_body", "#111111");
        let facce = match puzzle {
            "pyraminx" => serie("pyra", &["F", "L", "R", "D"]),
            "megaminx" => serie("minx", &MINX),
            "fto" => serie("fto", &FTO),
            "clock" => serie("clock", &["front", "back"]),
            // Square-1 con i suoi colori (predefiniti: come TNoodle, il cubo girato con x2 y)
            "sq1" => serie("sq1", &URFDLB),
            "skewb" => serie("skewb", &URFDLB),
            _ if !lettere.is_empty() || evento == "333lsls" => {
                let ordine = if lettere.is_empty() { "DLFURB" } else { lettere };
                ordine.chars().map(|l| colore(&format!("cube_{l}"), "#888888")).collect()
            }
            _ => serie("cube", &URFDLB),
        };
        (facce, corpo)
    }

    /// Puzzle e colori dell'evento della sessione aperta (in gara, di quello del turno).
    fn cubo_colori(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some(evento) = self.gara_evento().or_else(|| self.info.borrow().as_ref().map(|i| i.event.clone())) else { return };
        let Some(e) = la_core::events::find_event(&evento) else { return };
        let (facce, corpo) = self.colori_puzzle(e.puzzle, &evento, &self.cubo_lettere.borrow());
        let mut a = self.anteprima.borrow_mut();
        a.puzzle(e.puzzle);
        a.colori(facce, corpo);
        ui.global::<Dati>().set_cubo_ha_3d(a.ha_3d());
    }

    /// Impostazioni dell'anteprima: visibile, 2D / 3D, grandezza, colori, ombra.
    pub(super) fn cubo_impostazioni(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let (mostra, tre, scala) = {
            let core = self.core.borrow();
            let s = core.settings();
            (s.bool("preview_show"), s.str("preview_mode") != "2d", s.f64("preview_size") / 100.0)
        };
        d.set_cubo_attivo(mostra);
        d.set_cubo_3d(tre);
        d.set_cubo_scala(scala as f32);
        {
            let mut a = self.anteprima.borrow_mut();
            a.piatto = !tre;
            a.ombra = if tema::scuro(self.colori.borrow().get("bg")) { 110 } else { 45 };
        }
        self.cubo_colori();
        self.cubo_disegna();
        self.cubo_gira();
    }

    /// Lo scramble mostrato (vuoto = puzzle risolto) e le lettere delle facce dell'allenamento.
    pub(super) fn cubo_scramble(&self, testo: &str, lettere: &str) {
        *self.cubo_lettere.borrow_mut() = lettere.to_owned();
        self.cubo_colori();
        self.anteprima.borrow_mut().scramble(testo);
        self.cubo_disegna();
        self.cubo_gira();
    }

    /// Lo stato del timer: il cubo si ferma mentre si tiene premuto (e l'interfaccia lo nasconde
    /// in ispezione e solve).
    pub(super) fn cubo_stato(&self, stato: &str) {
        if FERMO.contains(&stato) {
            self.anteprima.borrow_mut().fine_giro(); // niente animazioni mentre si prepara la solve
        }
        *self.stato_timer.borrow_mut() = stato.to_owned();
        self.cubo_gira();
    }

    /// Dopo ogni solve, se richiesto, torna alla vista iniziale (verde davanti, bianco sopra).
    pub(super) fn cubo_dopo_solve(&self) {
        let (torna, ms) = {
            let core = self.core.borrow();
            let s = core.settings();
            (s.bool("preview_reset_after_solve"), s.f64("preview_arrow_ms").max(0.0))
        };
        if torna {
            self.anteprima.borrow_mut().vista_iniziale(Some(Duration::from_millis(ms as u64)));
            self.cubo_disegna();
            self.cubo_gira();
        }
    }

    /// Il lato del riquadro del cubo, in pixel logici (0 = nascosto).
    pub fn cubo_misura(&self, lato: f32) {
        self.cubo_lato.set(lato.max(0.0));
        self.cubo_disegna();
        self.cubo_gira();
    }

    /// Tasto del mouse sul cubo: un giro in corso arriva subito in fondo; mentre si trascina
    /// non gira da solo.
    pub fn cubo_premuto(&self, giu: bool) {
        self.cubo_trascinato.set(giu && self.anteprima.borrow().in_3d());
        let mut a = self.anteprima.borrow_mut();
        if giu && a.in_giro() {
            a.fine_giro();
            drop(a);
            self.cubo_disegna();
        }
    }

    pub fn cubo_trascina(&self, dx: f32, dy: f32) {
        if !self.anteprima.borrow().in_3d() {
            return;
        }
        self.anteprima.borrow_mut().trascina(dx as f64, dy as f64);
        self.cubo_disegna();
    }

    pub fn cubo_doppio(&self) {
        if !self.anteprima.borrow().in_3d() {
            return;
        }
        self.anteprima.borrow_mut().vista_iniziale(None);
        self.cubo_disegna();
        self.cubo_gira();
    }

    pub fn cubo_modo(&self, modo: &str) {
        if self.occupato() {
            return;
        }
        self.imposta("preview_mode", json!(modo));
    }

    /// Frecce senza modificatori a timer fermo: la faccia successiva davanti (`_arrow_turn`).
    pub(super) fn cubo_freccia(&self, tasto: &str) -> bool {
        let direzione = match tasto {
            "\u{F702}" => "left",
            "\u{F703}" => "right",
            "\u{F700}" => "up",
            "\u{F701}" => "down",
            _ => return false,
        };
        let (attive, ms, pausa) = {
            let core = self.core.borrow();
            let s = core.settings();
            (s.bool("preview_arrows"), s.f64("preview_arrow_ms").max(0.0), s.f64("preview_arrow_pause").max(0.0))
        };
        if !attive || self.occupato() || self.cubo_lato.get() <= 0.0 {
            return false;
        }
        let girato = self.anteprima.borrow_mut().freccia(direzione, Duration::from_millis(ms as u64), Duration::from_secs_f64(pausa));
        if girato {
            self.cubo_disegna();
            self.cubo_gira();
        }
        girato
    }

    pub(super) fn cubo_disegna(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lato = self.cubo_lato.get() as f64;
        if lato <= 0.0 {
            return;
        }
        let dpr = ui.window().scale_factor() as f64;
        let immagine = match self.anteprima.borrow().disegna(lato, lato, dpr) {
            Some(pm) => {
                let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height());
                slint::Image::from_rgba8_premultiplied(buf)
            }
            None => slint::Image::default(),
        };
        ui.global::<Dati>().set_cubo(immagine);
    }

    /// Il passo che serve adesso: giro delle frecce, rotazione automatica o nessuno.
    fn cubo_passo_serve(&self) -> Option<Duration> {
        let a = self.anteprima.borrow();
        if self.cubo_lato.get() <= 0.0 || !a.in_3d() {
            return None;
        }
        if a.in_giro() {
            return Some(PASSO_GIRO);
        }
        let gira = self.core.borrow().settings().bool("preview_spin") && !FERMO.contains(&self.stato_timer.borrow().as_str());
        gira.then_some(PASSO_GIRA)
    }

    /// Avvia, cambia o ferma il timer dell'animazione.
    fn cubo_gira(&self) {
        match self.cubo_passo_serve() {
            Some(passo) if !self.cubo_timer.running() || self.cubo_intervallo.get() != passo => {
                self.cubo_ultimo.set(Instant::now());
                self.cubo_intervallo.set(passo);
                let me = self.me.clone();
                self.cubo_timer.start(TimerMode::Repeated, passo, move || {
                    if let Some(app) = me.upgrade() {
                        app.cubo_passo();
                    }
                });
            }
            Some(_) => {}
            None => self.cubo_timer.stop(),
        }
    }

    fn cubo_passo(&self) {
        let ora = Instant::now();
        let secondi = ora.duration_since(self.cubo_ultimo.get()).as_secs_f64().min(0.1);
        self.cubo_ultimo.set(ora);
        let velocita = self.core.borrow().settings().f64("preview_spin_speed").clamp(1.0, 30.0);
        let mosso = {
            let mut a = self.anteprima.borrow_mut();
            if a.in_giro() {
                a.passo_giro();
                true
            } else {
                self.cubo_intervallo.get() == PASSO_GIRA && !self.cubo_trascinato.get() && a.gira(secondi, velocita)
            }
        };
        if mosso {
            self.cubo_disegna();
        }
        self.cubo_gira();
    }
}
