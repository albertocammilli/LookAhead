//! Il tempo grande: misure per la disposizione (in `app.slint`, come `TimerStage.relayout`) e
//! disegno ([`crate::tempo`]) ogni volta che cambiano testo, colori, alone, tempo del timer o
//! grandezza. Un disegno uguale al precedente non si rifà.

use slint::{ComponentHandle, Image};

use super::App;
use crate::tempo::{Carattere, Richiesta};
use crate::{Dati, Stile};

/// Il carattere letto e ciò che serve per non rileggerlo.
#[derive(Default)]
pub struct StatoTempo {
    carattere: Option<Carattere>,
    famiglia: String,
    peso: f32,
    /// Grandezza chiesta dalla disposizione (pixel logici).
    px: f32,
    ultimo: String,
}

impl App {
    /// La disposizione ha deciso la grandezza del carattere.
    pub fn tempo_misura(&self, px: f32) {
        self.tempo_stato.borrow_mut().px = px;
        self.tempo();
    }

    /// Ridisegna il tempo se qualcosa è cambiato; aggiorna le misure per la disposizione.
    pub(super) fn tempo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let stile = ui.global::<Stile>();
        let (sette, famiglia, peso, mostra_grezzo) = {
            let core = self.core.borrow();
            let s = core.settings();
            (
                s.bool("timer_seven_segment"),
                s.str("timer_font_family").to_owned(),
                s.f64("timer_font_weight") as f32,
                s.bool("timer_show_raw"),
            )
        };
        let famiglia = if famiglia.trim().is_empty() { "Segoe UI Variable Display".to_owned() } else { famiglia };
        let peso = if peso.is_finite() && peso > 0.0 { peso.clamp(100.0, 900.0) } else { 600.0 };
        let mut stato = self.tempo_stato.borrow_mut();
        if stato.carattere.is_none() || stato.famiglia != famiglia || stato.peso != peso {
            stato.carattere = Carattere::trova(&famiglia, peso);
            stato.famiglia = famiglia;
            stato.peso = peso;
            stato.ultimo.clear();
        }
        let Some(car) = stato.carattere.as_ref() else { return };
        let testo = d.get_tempo();
        // il tempo senza penalità accanto (a destra, stile csTimer) solo se abilitato nelle
        // impostazioni e a timer fermo fuori dalla gara
        let grezzo_testo = d.get_grezzo();
        let grezzo = if mostra_grezzo
            && !d.get_occupato()
            && !ui.global::<crate::Gara>().get_attiva()
            && !grezzo_testo.is_empty()
        {
            grezzo_testo.as_str()
        } else {
            ""
        };
        let misure = car.misure(&testo, grezzo, sette);
        d.set_tempo_k_testo(misure.testo);
        d.set_tempo_k_rif(misure.rif);
        d.set_tempo_k_grezzo(misure.grezzo);
        d.set_tempo_sette(sette);
        let px = stato.px;
        if px <= 0.0 {
            return;
        }
        let colore = d.get_colore_tempo();
        let alone = d.get_alone();
        let alone = (alone.alpha() > 0).then_some(alone);
        let colore_grezzo = stile.get_attenuato();
        let dpr = ui.window().scale_factor();
        let chiave = format!("{testo}|{grezzo}|{colore:?}|{alone:?}|{colore_grezzo:?}|{sette}|{px}|{dpr}");
        if chiave == stato.ultimo {
            return;
        }
        let r = Richiesta { testo: &testo, colore, grezzo, colore_grezzo, alone, sette, px, dpr };
        let Some(disegno) = car.disegna(&r) else { return };
        stato.ultimo = chiave;
        d.set_tempo_immagine(Image::from_rgba8_premultiplied(disegno.immagine));
        d.set_tempo_ax(disegno.ax);
        d.set_tempo_ay(disegno.ay);
        d.set_tempo_largo(disegno.largo);
        d.set_tempo_alto(disegno.alto);
        d.set_tempo_px_disegno(px);
    }
}
