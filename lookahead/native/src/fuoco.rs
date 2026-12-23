//! I tasti a chi spettano: un posto solo per il fuoco della tastiera.
//!
//! Slint consegna i tasti all'elemento che ha il fuoco e, se non ce l'ha nessuno, li butta. Il
//! fuoco si perde senza che nessuno avvisi: un campo di testo che sparisce o si nasconde (cambio
//! di vista, modalità concentrazione, metodo di inserimento, un `if` che si spegne), un menu
//! aperto. Oppure resta in un campo dopo che si è cliccato altrove, e il campo si mangia le
//! scorciatoie. Invece di rincorrere ogni caso si guarda qui, un attimo prima che Slint riceva un
//! tasto o un clic; il posto giusto lo sa `riprendi-tasti` di `app.slint` (la finestra aperta più
//! in alto, altrimenti il timer).
//!
//! Durante la solve non si fa niente: il thread dell'interfaccia resta libero.
//!
//! Slint non ha un'interfaccia pubblica per sapere chi ha il fuoco: si usa la stessa che usa il
//! codice generato dai `.slint`.

use std::cell::Cell;

use slint::ComponentHandle;
use slint::platform::WindowEvent;
use slint::private_unstable_api::re_exports::{KeyboardModifiers, WindowInner};
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent as EventoWinit};
use slint::winit_030::winit::keyboard::ModifiersState;

use crate::app::APP;
use crate::{AppWindow, Dati};

thread_local! {
    /// Dov'è il mouse, in pixel fisici: il clic di winit non lo dice.
    static MOUSE: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
    /// Ctrl, Alt e Maiusc secondo Windows, che winit rilegge a ogni tasto.
    static MODIFICATORI: Cell<ModifiersState> = const { Cell::new(ModifiersState::empty()) };
}

/// Quanto si può cliccare fuori dal testo restando nel suo campo (il margine e la lente della
/// ricerca), in pixel logici.
const MARGINE: f32 = 40.0;

/// Un evento della finestra vera, prima che lo riceva Slint (dal filtro di `scala::collega`).
pub fn evento(finestra: &slint::Window, evento: &EventoWinit) {
    match evento {
        EventoWinit::CursorMoved { position, .. } => MOUSE.set((position.x, position.y)),
        EventoWinit::ModifiersChanged(m) => MODIFICATORI.set(m.state()),
        EventoWinit::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed && !event.repeat => {
            con_la_finestra(|ui| {
                if !ui.global::<Dati>().get_occupato() {
                    modificatori_veri(ui.window(), MODIFICATORI.get());
                    prima_del_tasto(ui);
                }
            });
        }
        EventoWinit::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
            let (x, y) = MOUSE.get();
            let scala = f64::from(finestra.scale_factor());
            con_la_finestra(|ui| prima_del_clic(ui, (x / scala) as f32, (y / scala) as f32));
        }
        _ => {}
    }
}

fn con_la_finestra(f: impl FnOnce(&AppWindow)) {
    if let Some(ui) = APP.with(|a| a.borrow().upgrade()).and_then(|a| a.ui.upgrade()) {
        f(&ui);
    }
}

/// Slint conta Ctrl, Alt e Maiusc dai loro eventi: se ne perde un rilascio (la finestra che torna
/// attiva mentre si lascia Alt+Tab) crede il tasto ancora giù, e F diventa Alt+F. Qui si lasciano
/// giù solo quelli che lo sono davvero.
fn modificatori_veri(finestra: &slint::Window, giu: ModifiersState) {
    let mut veri = KeyboardModifiers::default();
    veri.control = giu.control_key();
    veri.alt = giu.alt_key();
    veri.shift = giu.shift_key();
    veri.meta = giu.super_key();
    WindowInner::from_pub(finestra).release_modifiers_not_held(veri);
}

/// Un menu a comparsa è aperto?
pub fn menu_aperto(finestra: &slint::Window) -> bool {
    !WindowInner::from_pub(finestra).active_popups().is_empty()
}

/// Chiude i menu a comparsa: il fuoco torna a chi l'aveva.
pub fn chiudi_menu(finestra: &slint::Window) {
    WindowInner::from_pub(finestra).close_all_popups();
}

/// Un tasto sta per arrivare: se non ha nessuno che lo riceva, i tasti tornano a chi spetta.
pub fn prima_del_tasto(ui: &AppWindow) {
    if ui.global::<Dati>().get_occupato() {
        return;
    }
    // con un menu aperto il fuoco è di nessuno: sulla schermata del timer i tasti arrivano lo
    // stesso (`App::tasto` chiude il menu), altrove il menu si tiene i suoi (Esc lo chiude)
    if menu_aperto(ui.window()) && !ui.get_solo_timer() {
        return;
    }
    if !qualcuno_ascolta(ui.window()) {
        ui.invoke_riprendi_tasti();
    }
}

fn qualcuno_ascolta(finestra: &slint::Window) -> bool {
    let interno = WindowInner::from_pub(finestra);
    let chi = interno.focus_item.borrow().upgrade();
    match chi {
        None => false,
        Some(chi) if chi.is_visible() => true,
        // Nascosto, o soltanto scorso fuori dalla vista (e allora il fuoco è suo): lo decide
        // Slint, che a ogni tasto toglie il fuoco a chi è nascosto. Il rilascio di un tasto senza
        // testo non fa altro.
        Some(_) => {
            finestra.dispatch_event(WindowEvent::KeyReleased { text: Default::default() });
            interno.focus_item.borrow().upgrade().is_some()
        }
    }
}

/// Un clic sta per arrivare in (`x`, `y`), pixel logici: se si scriveva in un campo della
/// schermata del timer e il clic cade fuori, il campo lascia i tasti al timer (un clic su un
/// altro campo li prende subito dopo). La soluzione FMC e il tempo scritto a mano restano a fuoco:
/// lì si scrive e basta.
pub fn prima_del_clic(ui: &AppWindow, x: f32, y: f32) {
    let interno = WindowInner::from_pub(ui.window());
    if !interno.text_input_focused() || menu_aperto(ui.window()) || !ui.get_solo_timer() || ui.get_scrive_nel_palco() {
        return;
    }
    let Some(campo) = interno.focus_item.borrow().upgrade() else { return };
    let misura = campo.geometry();
    let angolo = campo.map_to_window(misura.origin);
    let dentro = |v: f32, da: f32, quanto: f32, margine: f32| v >= da - margine && v <= da + quanto + margine;
    if !(dentro(x, angolo.x, misura.size.width, MARGINE) && dentro(y, angolo.y, misura.size.height, 12.0)) {
        ui.invoke_riprendi_tasti();
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use slint::platform::PointerEventButton;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, WindowAdapter};
    use slint::{LogicalPosition, PhysicalSize, PlatformError};

    use super::*;
    use crate::app::App;
    use crate::{Gara, Imp, Trainer};

    const CTRL: &str = "\u{11}";
    const ALT: &str = "\u{12}";
    const ESC: &str = "\u{1b}";

    struct Piattaforma(Rc<MinimalSoftwareWindow>, Instant);

    impl Platform for Piattaforma {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }

        fn duration_since_start(&self) -> Duration {
            self.1.elapsed()
        }
    }

    struct Prova {
        ui: AppWindow,
        app: Rc<App>,
    }

    impl Prova {
        fn aspetta(&self, ms: u64) {
            let fine = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < fine {
                slint::platform::update_timers_and_animations();
                std::thread::sleep(Duration::from_millis(4));
            }
        }

        fn giu(&self, testo: &str) {
            prima_del_tasto(&self.ui);
            self.ui.window().dispatch_event(WindowEvent::KeyPressed { text: testo.into() });
        }

        fn su(&self, testo: &str) {
            self.ui.window().dispatch_event(WindowEvent::KeyReleased { text: testo.into() });
        }

        fn tasto(&self, testo: &str) {
            self.giu(testo);
            self.su(testo);
            self.aspetta(30);
        }

        fn con(&self, modificatore: &str, testo: &str) {
            self.giu(modificatore);
            self.tasto(testo);
            self.su(modificatore);
            self.aspetta(30);
        }

        fn clic(&self, x: f32, y: f32) {
            let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
            self.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            prima_del_clic(&self.ui, x, y);
            self.ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
            self.ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
            self.aspetta(30);
        }

        /// F (modalità concentrazione) funziona alla prima pressione? Poi torna com'era.
        fn arriva(&self, quando: &str) {
            let concentrazione = || self.ui.global::<Dati>().get_concentrazione();
            let prima = concentrazione();
            self.tasto("f");
            assert_ne!(concentrazione(), prima, "scorciatoia persa: {quando}");
            self.app.concentrati();
            self.aspetta(30);
        }

        fn evento(&self) -> String {
            self.ui.global::<Dati>().get_evento().to_string()
        }

        fn vista(&self) -> String {
            self.ui.global::<Dati>().get_vista().to_string()
        }

        fn scrive(&self) -> bool {
            WindowInner::from_pub(self.ui.window()).text_input_focused()
        }
    }

    /// L'app intera su una cartella temporanea, senza finestra, 1280×800 con una solve. In un
    /// thread con lo stack grande: quello dei test non basta alla finestra compilata in debug.
    fn con_app(nome: &'static str, f: fn(&Prova)) {
        let esito = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || {
                let finestra = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
                slint::platform::set_platform(Box::new(Piattaforma(finestra.clone(), Instant::now()))).expect("piattaforma");
                let dati = std::env::temp_dir().join(format!("lookahead-fuoco-{nome}-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dati);
                let mut core = la_app::core::Core::open_with(&dati.join("lookahead.db"), None, None).expect("dati");
                core.sync_clock(0.0);
                let ui = AppWindow::new().expect("finestra");
                let boot = core.boot();
                let app = App::new(&ui, core, Instant::now(), Vec::new(), dati.clone());
                app.impostazioni();
                app.sessione(boot.session);
                crate::collega(&ui, &app);
                ui.show().expect("finestra");
                finestra.set_size(PhysicalSize::new(1280, 800));
                let p = Prova { ui, app };
                p.aspetta(50);
                p.app.metodo("manual");
                p.app.manuale("12.34");
                p.app.metodo("space");
                p.aspetta(50);
                f(&p);
                p.app.chiudi();
                drop(p);
                let _ = std::fs::remove_dir_all(&dati);
            })
            .expect("thread")
            .join();
        if let Err(errore) = esito {
            std::panic::resume_unwind(errore);
        }
    }

    #[test]
    fn il_fuoco_perso_torna_al_timer() {
        con_app("perso", |p| {
            p.arriva("all'avvio");
            // la casella del tempo a mano sparisce con il fuoco dentro
            p.app.metodo("manual");
            p.clic(640.0, 400.0);
            assert!(p.scrive());
            p.app.metodo("space");
            p.aspetta(30);
            p.arriva("dal tempo scritto a mano al timer");
            // il commento si nasconde con le colonne
            p.con(CTRL, "k");
            assert!(p.scrive());
            p.app.concentrati();
            p.aspetta(700);
            p.arriva("nella concentrazione aperta dal commento");
            p.app.concentrati();
            // le colonne rientrano: prima, su un PC lento, il commento non si vede ancora
            p.aspetta(700);
            // le Statistiche aperte da un campo: Esc le chiude subito
            p.con(CTRL, "k");
            assert!(p.scrive());
            p.con(CTRL, "s");
            assert_eq!(p.vista(), "statistiche");
            p.aspetta(400);
            p.con(CTRL, "g");
            assert_eq!(p.vista(), "grafico", "da una vista all'altra");
            p.tasto(ESC);
            assert_eq!(p.vista(), "timer");
            p.arriva("dopo le viste");
            // la finestra persa e ritrovata, con Ctrl tenuto
            p.giu(CTRL);
            p.ui.window().dispatch_event(WindowEvent::WindowActiveChanged(false));
            p.ui.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
            p.arriva("finestra riattivata");
            // un Alt il cui rilascio non è mai arrivato
            p.giu(ALT);
            modificatori_veri(p.ui.window(), ModifiersState::empty());
            p.arriva("Alt rimasto segnato");
        });
    }

    #[test]
    fn un_clic_fuori_dal_campo_lascia_i_tasti_al_timer() {
        con_app("clic", |p| {
            p.con(CTRL, "f");
            assert!(p.scrive());
            // +2 nella scheda della solve: un pulsante, che da solo non prende il fuoco
            p.clic(1178.0, 134.0);
            p.arriva("clic su un pulsante dalla ricerca");
            // la soluzione FMC e il tempo a mano restano a fuoco
            p.app.metodo("manual");
            p.clic(640.0, 400.0);
            p.clic(1178.0, 134.0);
            assert!(p.scrive(), "la casella del tempo ha perso il fuoco");
        });
    }

    #[test]
    fn un_menu_aperto_non_ferma_le_scorciatoie() {
        con_app("menu", |p| {
            let menu = || menu_aperto(p.ui.window());
            p.con(ALT, "e");
            assert!(menu());
            p.tasto(ESC);
            assert!(!menu());
            p.con(ALT, "e");
            p.arriva("con il menu degli eventi aperto");
            assert!(!menu());
            p.con(ALT, "e");
            p.con(ALT, "2");
            assert_eq!(p.evento(), "222");
            // la barra con un menu aperto non fa partire il timer
            p.con(ALT, "e");
            p.tasto(" ");
            assert!(!p.ui.global::<Dati>().get_occupato() && menu());
        });
    }

    #[test]
    fn le_finestre_tengono_i_loro_tasti() {
        con_app("finestre", |p| {
            let imp = || p.ui.global::<Imp>().get_aperta();
            p.con(CTRL, ",");
            assert!(imp());
            p.aspetta(300);
            p.giu(" ");
            assert!(!p.ui.global::<Dati>().get_occupato());
            p.su(" ");
            // F dentro la finestra non cambia la schermata sotto
            p.tasto("f");
            assert!(!p.ui.global::<Dati>().get_concentrazione());
            p.tasto(ESC);
            assert!(!imp());
            p.arriva("impostazioni chiuse con Esc");
            // la domanda con il cursore nel campo si chiude al primo clic fuori
            p.con(CTRL, "e");
            p.aspetta(300);
            assert!(p.ui.global::<Dati>().get_domanda().aperta && p.scrive());
            p.clic(5.0, 400.0);
            assert!(!p.ui.global::<Dati>().get_domanda().aperta);
            p.arriva("domanda chiusa con un clic fuori");
            p.app.gara_apri();
            p.aspetta(300);
            p.tasto(ESC);
            assert!(!p.ui.global::<Gara>().get_aperta() && !p.ui.global::<Trainer>().get_aperta());
            p.arriva("gara chiusa con Esc");
        });
    }

    #[test]
    fn dopo_lo_stop_le_scorciatoie_tornano_anche_se_il_tasto_si_rilascia_diverso() {
        con_app("stop", |p| {
            p.giu(" ");
            p.aspetta(450);
            p.su(" ");
            p.aspetta(200);
            assert!(p.ui.global::<Dati>().get_occupato());
            // la mano batte su "<" e su Maiusc: "<" si rilascia come ">"
            p.giu("<");
            p.giu("\u{10}");
            p.su(">");
            p.su("\u{10}");
            p.aspetta(350);
            assert!(!p.ui.global::<Dati>().get_occupato());
            p.arriva("dopo lo stop");
        });
    }
}
