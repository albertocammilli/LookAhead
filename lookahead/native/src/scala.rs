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

use std::cell::{Cell, RefCell};

use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent as EventoWinit};
use slint::{PhysicalSize, platform::WindowEvent};

thread_local! {
    /// La scelta dell'utente, come fattore (1,25 = 125%).
    static SCELTA: Cell<f32> = const { Cell::new(1.0) };
    /// Il fattore del monitor secondo winit; `None` finché la finestra non esiste.
    static MONITOR: Cell<Option<f32>> = const { Cell::new(None) };
    /// Chi ridisegna le immagini (grafici, cubo, tempo) quando cambia il fattore.
    static AL_CAMBIO: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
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

/// Installa il filtro sugli eventi di winit (nessun effetto senza winit, per esempio nelle
/// schermate senza finestra).
pub fn collega(finestra: &slint::Window) {
    finestra.on_winit_window_event(|finestra, evento| {
        if let EventoWinit::ScaleFactorChanged { scale_factor, .. } = evento {
            // un altro monitor: Slint metterebbe il suo fattore, senza la scelta dell'utente
            MONITOR.set(Some(*scale_factor as f32));
            applica(finestra, false);
            return EventResult::PreventDefault;
        }
        if MONITOR.get().is_none() {
            // primo evento della finestra appena creata: Slint ha già il fattore del monitor
            MONITOR.set(Some(finestra.scale_factor()));
            applica(finestra, true);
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

/// Porta la finestra al fattore voluto, se è diverso. `nuova`: la finestra appena creata è
/// grande quanto la misura preferita al fattore del monitor, quindi cresce (o cala) con la scala.
fn applica(finestra: &slint::Window, nuova: bool) {
    let Some(monitor) = MONITOR.get() else { return };
    let voluto = fattore(monitor, SCELTA.get());
    let attuale = finestra.scale_factor();
    if (voluto - attuale).abs() < 1e-4 {
        return;
    }
    finestra.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: voluto });
    let misura = finestra.size();
    if nuova && !finestra.is_maximized() && !finestra.is_fullscreen() {
        let r = voluto / attuale;
        finestra.set_size(PhysicalSize::new((misura.width as f32 * r).round() as u32, (misura.height as f32 * r).round() as u32));
    }
    // il layout si rifà con la stessa misura in pixel veri, letta al nuovo fattore
    finestra.dispatch_event(WindowEvent::Resized { size: misura.to_logical(voluto) });
    slint::Timer::single_shot(std::time::Duration::ZERO, || AL_CAMBIO.with(|c| {
        if let Some(f) = c.borrow().as_ref() {
            f();
        }
    }));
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
}
