//! Schermate senza finestra (`LOOKAHEAD_FOTO=<png>`): l'app si disegna con il disegnatore
//! software in un'immagine e si chiude. Non apre niente sullo schermo e non usa mouse e
//! tastiera del PC, quindi si può guardare l'interfaccia mentre il PC è in uso.
//!
//! - `LOOKAHEAD_FOTO_MISURA=<larghezza>x<altezza>` (predefinita 1280x800);
//! - `LOOKAHEAD_FOTO_SOLVE=<ms>`: prima della schermata fa una solve con la barra (tasti mandati
//!   alla finestra come quelli veri) lunga circa tanto.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel};

use crate::AppWindow;

struct Piattaforma {
    finestra: Rc<MinimalSoftwareWindow>,
    inizio: Instant,
}

impl Platform for Piattaforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.finestra.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.inizio.elapsed()
    }
}

pub struct Foto {
    finestra: Rc<MinimalSoftwareWindow>,
    misura: PhysicalSize,
    percorso: String,
}

/// Se è chiesta una schermata, prepara la finestra invisibile (prima di creare `AppWindow`).
pub fn chiesta() -> Option<Foto> {
    let percorso = std::env::var("LOOKAHEAD_FOTO").ok().filter(|p| !p.is_empty())?;
    let misura = std::env::var("LOOKAHEAD_FOTO_MISURA")
        .ok()
        .and_then(|m| {
            let (w, h) = m.split_once('x')?;
            Some(PhysicalSize::new(w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or(PhysicalSize::new(1280, 800));
    let finestra = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Piattaforma { finestra: finestra.clone(), inizio: Instant::now() })).ok()?;
    Some(Foto { finestra, misura, percorso })
}

impl Foto {
    /// Lascia scorrere il tempo: timer e animazioni dell'interfaccia girano come nel ciclo vero.
    fn aspetta(&self, ms: u64) {
        let fine = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < fine {
            slint::platform::update_timers_and_animations();
            std::thread::sleep(Duration::from_millis(4));
        }
        slint::platform::update_timers_and_animations();
    }

    fn barra(&self, ui: &AppWindow, giu: bool) {
        let text = " ".into();
        ui.window().dispatch_event(if giu { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } });
    }

    /// Disegna la finestra (dopo la solve chiesta, se c'è) e salva il PNG.
    pub fn scatta(self, ui: &AppWindow) -> Result<(), PlatformError> {
        ui.show()?;
        self.finestra.set_size(self.misura);
        self.aspetta(50);
        if let Some(ms) = std::env::var("LOOKAHEAD_FOTO_SOLVE").ok().and_then(|v| v.parse::<u64>().ok()) {
            self.barra(ui, true);
            self.aspetta(700);
            self.barra(ui, false);
            self.aspetta(ms);
            self.barra(ui, true);
            self.aspetta(30);
            self.barra(ui, false);
            self.aspetta(300);
        }
        let (w, h) = (self.misura.width as usize, self.misura.height as usize);
        let mut pixel = vec![Rgb8Pixel::new(0, 0, 0); w * h];
        self.finestra.request_redraw();
        self.finestra.draw_if_needed(|r| {
            r.render(&mut pixel, w);
        });
        let byte: Vec<u8> = pixel.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(&self.percorso, &byte, w as u32, h as u32, image::ColorType::Rgb8).map_err(|e| PlatformError::Other(e.to_string()))?;
        ui.hide()
    }
}
