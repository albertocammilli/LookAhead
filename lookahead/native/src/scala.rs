//! La scala dell'interfaccia (`ui_scale`, 50-200%): il fattore di scala della finestra è quello
//! del monitor moltiplicato per la scelta dell'utente, come `QT_SCALE_FACTOR` nell'app Python.
//! Qui però vale subito, senza riavvio.
//!
//! Slint prende il fattore del monitor da winit alla creazione della finestra e a ogni cambio di
//! monitor. Un filtro sugli eventi di winit (`on_winit_window_event`) impara quel fattore e lo
//! sostituisce con il prodotto prima che Slint disegni: al primo evento della finestra nuova
//! (prima del primo disegno, che arriva anche lui come evento), a ogni cambio di monitor e a ogni
//! cambio dell'impostazione (`imposta`). Le misure del layout restano in pixel logici: cambia solo
//! quanti pixel veri vale ciascuno.
//!
//! Il Profilo (scelta dell'utente del 21 novembre) ha lo stesso aspetto con ogni schermo e ogni
//! scala: finché è aperto, il fattore è quello che lo fa grande come la sua misura di riferimento
//! (il Profilo sullo schermo principale dell'utente), come un'immagine ingrandita o rimpicciolita,
//! qualunque siano il monitor e `ui_scale`. In una finestra più piccola del riferimento non scende
//! sotto il fattore dello schermo principale (né sotto quello di sempre, se è già più piccolo):
//! lì il layout si stringe invece di rimpicciolire i testi.

use std::cell::{Cell, RefCell};

use slint::winit_030::{EventResult, WinitWindowAccessor, winit::{dpi::PhysicalPosition, event::WindowEvent as EventoWinit}};
use slint::{PhysicalSize, platform::WindowEvent};

thread_local! {
    /// La scelta dell'utente, come fattore (1,25 = 125%).
    static SCELTA: Cell<f32> = const { Cell::new(1.0) };
    /// Il fattore del monitor secondo winit; `None` finché la finestra non esiste.
    static MONITOR: Cell<Option<f32>> = const { Cell::new(None) };
    /// Chi ridisegna le immagini (grafici, cubo, tempo) quando cambia il fattore.
    static AL_CAMBIO: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
    /// Il Profilo è aperto: il fattore segue la misura della finestra (`fattore_profilo`).
    static PROFILO: Cell<bool> = const { Cell::new(false) };
}

/// La misura del Profilo in pixel logici sullo schermo principale dell'utente: 1920 × 1080 al
/// 125% con la scala dell'interfaccia al 70% (fattore 0,875), finestra ingrandita.
pub const PROFILO_LARGO: f32 = 2194.0;
pub const PROFILO_ALTO: f32 = 1120.0;
/// Il fattore di quello schermo: in una finestra più piccola del riferimento i testi non calano
/// oltre.
pub const PROFILO_FATTORE: f32 = 0.875;

/// Il fattore del Profilo in una finestra di `larghezza` × `altezza` pixel veri, con `base` il
/// fattore di sempre (monitor × `ui_scale`): la direzione più stretta della finestra è grande come
/// il riferimento e l'altra ha in più solo quello che la forma diversa dello schermo dà. In una
/// finestra più piccola del riferimento resta `PROFILO_FATTORE`, o `base` se è più piccolo.
pub fn fattore_profilo(base: f32, larghezza: u32, altezza: u32) -> f32 {
    let adatto = (larghezza as f32 / PROFILO_LARGO).min(altezza as f32 / PROFILO_ALTO);
    adatto.max(base.min(PROFILO_FATTORE))
}

/// Il Profilo si apre (`true`) o si chiude: il fattore vale subito.
pub fn profilo(finestra: &slint::Window, aperto: bool) {
    PROFILO.set(aperto);
    applica(finestra, false);
}

/// Il fattore voluto per una finestra di `misura` pixel veri; `None` finché non si sa il monitor.
fn voluto(misura: PhysicalSize) -> Option<f32> {
    let base = fattore(MONITOR.get()?, SCELTA.get());
    Some(if PROFILO.get() { fattore_profilo(base, misura.width, misura.height) } else { base })
}

/// Fa ridisegnare le immagini in pixel veri, subito dopo l'evento in corso.
fn ridisegna_dopo() {
    slint::Timer::single_shot(std::time::Duration::ZERO, || AL_CAMBIO.with(|c| {
        if let Some(f) = c.borrow().as_ref() {
            f();
        }
    }));
}

/// Le immagini disegnate in pixel veri vanno rifatte a ogni cambio di fattore (scala, monitor):
/// altrimenti restano sgranate o troppo grandi. `f` gira subito dopo, fuori dall'evento.
pub fn al_cambio(f: impl Fn() + 'static) {
    AL_CAMBIO.with(|c| *c.borrow_mut() = Some(Box::new(f)));
}

/// `ui_scale` in percento, entro 50-200.
pub fn da_percento(percento: f64) -> f32 {
    if percento.is_finite() { (percento.clamp(50.0, 200.0) / 100.0) as f32 } else { 1.0 }
}

/// Cambia la scala (all'avvio e da Impostazioni → Scala): vale subito se la finestra esiste già.
pub fn imposta(finestra: &slint::Window, percento: f64) {
    SCELTA.set(da_percento(percento));
    applica(finestra, false);
}

/// Porta la finestra all'80% del monitor attuale (o primario) e la centra, rispettando
/// la misura minima dell'interfaccia (1000 × 640 logici al fattore voluto).
pub fn misura_avvio(finestra: &slint::Window) {
    let mut target: Option<(u32, u32, i32, i32)> = None;
    let _ = finestra.with_winit_window(|w| {
        let Some(mon) = w.current_monitor().or_else(|| w.primary_monitor()) else { return };
        let ms = mon.size();
        let mp = mon.position();
        let scala = MONITOR.get().map(|m| fattore(m, SCELTA.get())).unwrap_or_else(|| fattore(finestra.scale_factor(), SCELTA.get()));
        let min_w = (1000.0 * scala).ceil().max(1.0) as u32;
        let min_h = (640.0 * scala).ceil().max(1.0) as u32;
        let w_px = ((ms.width as f32 * 0.80).round() as u32).clamp(min_w.min(ms.width), ms.width);
        let h_px = ((ms.height as f32 * 0.80).round() as u32).clamp(min_h.min(ms.height), ms.height);
        let x = mp.x + ((ms.width as i32 - w_px as i32) / 2).max(0);
        let y = mp.y + ((ms.height as i32 - h_px as i32) / 2).max(0);
        target = Some((w_px, h_px, x, y));
    });
    if let Some((w_px, h_px, x, y)) = target {
        finestra.set_size(PhysicalSize::new(w_px, h_px));
        let _ = finestra.with_winit_window(|w| {
            w.set_outer_position(PhysicalPosition::new(x, y));
        });
    }
}

/// Installa il filtro sugli eventi di winit (nessun effetto senza winit, per esempio nelle
/// schermate senza finestra).
pub fn collega(finestra: &slint::Window) {
    finestra.on_winit_window_event(|finestra, evento| {
        // l'unico filtro che Slint permette: passa di qui anche chi rimette i tasti al loro posto
        crate::fuoco::evento(finestra, evento);
        if let EventoWinit::ScaleFactorChanged { scale_factor, .. } = evento {
            // un altro monitor: Slint metterebbe il suo fattore, senza la scelta dell'utente
            MONITOR.set(Some(*scale_factor as f32));
            applica(finestra, false);
            return EventResult::PreventDefault;
        }
        if MONITOR.get().is_none() {
            // primo evento della finestra appena creata: Slint ha già il fattore del monitor
            MONITOR.set(Some(finestra.scale_factor()));
            misura_avvio(finestra);
            applica(finestra, true);
        }
        if let EventoWinit::Resized(misura) = evento
            && PROFILO.get()
            && let Some(v) = voluto(PhysicalSize::new(misura.width, misura.height))
            && (v - finestra.scale_factor()).abs() >= 1e-4
        {
            // il Profilo in una finestra che cambia misura: prima il fattore nuovo, poi Slint
            // legge la misura nuova a quel fattore
            finestra.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: v });
            ridisegna_dopo();
        }
        EventResult::Propagate
    });
}

/// Le schermate senza finestra non hanno winit: il loro "monitor" è `LOOKAHEAD_FOTO_SCALA`.
pub fn monitor(finestra: &slint::Window, fattore: f32) {
    MONITOR.set(Some(fattore));
    applica(finestra, false);
}

/// Il fattore da usare: monitor × scelta.
pub fn fattore(monitor: f32, scelta: f32) -> f32 {
    monitor * scelta
}

/// Porta la finestra al fattore voluto, se è diverso. Con `nuova` la dimensione fisica è già
/// stata fissata da [`misura_avvio`] all'80% del monitor al fattore voluto, quindi non si riscala.
fn applica(finestra: &slint::Window, _nuova: bool) {
    let misura = finestra.size();
    let Some(voluto) = voluto(misura) else { return };
    let attuale = finestra.scale_factor();
    if (voluto - attuale).abs() < 1e-4 {
        return;
    }
    finestra.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: voluto });
    // il layout si rifà con la stessa misura in pixel veri, letta al nuovo fattore
    finestra.dispatch_event(WindowEvent::Resized { size: misura.to_logical(voluto) });
    ridisegna_dopo();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percento_entro_i_limiti() {
        assert_eq!(da_percento(125.0), 1.25);
        assert_eq!(da_percento(10.0), 0.5);
        assert_eq!(da_percento(500.0), 2.0);
        assert_eq!(da_percento(f64::NAN), 1.0);
        assert_eq!(fattore(1.5, 1.25), 1.875);
    }

    #[test]
    fn profilo_come_sullo_schermo_principale() {
        let vicino = |a: f32, b: f32| (a - b).abs() < 1e-3;
        // schermo principale, 1920 × 1080 al 125% con la scala al 70%: resta com'è
        let base = fattore(1.25, 0.7);
        assert_eq!(fattore_profilo(base, 1920, 980), base);
        assert_eq!(fattore_profilo(base, 1600, 900), base, "una finestra piccola non rimpicciolisce i testi");
        // lo stesso schermo con un'altra scala dell'interfaccia: lo stesso Profilo
        assert!(vicino(fattore_profilo(fattore(1.25, 1.0), 1920, 980), base));
        assert!(vicino(fattore_profilo(fattore(1.25, 2.0), 1920, 980), base));
        assert!(vicino(fattore_profilo(fattore(1.25, 0.5), 1920, 980), base));
        // in una finestra piccola una scala già più piccola resta
        assert_eq!(fattore_profilo(fattore(1.25, 0.5), 1200, 800), 0.625);
        // 2560 × 1440 al 100%, scala al 70%: la stessa larghezza in pixel logici del principale
        let f = fattore_profilo(fattore(1.0, 0.7), 2560, 1392);
        assert!(vicino(2560.0 / f, PROFILO_LARGO), "{f}");
        // uno schermo più alto (16:10): la larghezza del principale, un po' più di altezza
        let f = fattore_profilo(fattore(1.0, 0.7), 2560, 1600);
        assert!(vicino(2560.0 / f, PROFILO_LARGO) && 1600.0 / f > PROFILO_ALTO, "{f}");
        // uno schermo largo (21:9): l'altezza del principale, un po' più di larghezza
        let f = fattore_profilo(fattore(1.0, 0.7), 3440, 1440);
        assert!(vicino(1440.0 / f, PROFILO_ALTO) && 3440.0 / f > PROFILO_LARGO, "{f}");
        // 4K al 150%: come un'immagine ingrandita, con qualunque scala dell'interfaccia
        let f = fattore_profilo(fattore(1.5, 2.0), 3840, 2088);
        assert!(vicino(3840.0 / f, PROFILO_LARGO), "{f}");
    }
}
