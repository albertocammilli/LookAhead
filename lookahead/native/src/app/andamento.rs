//! Il grafico piccolo sotto la lista (`ChartPanel`): dati della sessione aperta, misure del
//! carattere prese da Slint, disegno in [`crate::grafico`] e la solve sotto il mouse.

use chrono::{Datelike, Local, TimeZone};
use la_core::analysis::months_short;
use la_core::model::Lang;
use la_core::timefmt::format_value;
use la_core::value::Val;
use slint::{ComponentHandle, ModelRc, VecModel};

use super::App;
use crate::grafico::{self, Mappa, Misure, Serie};
use crate::{Dati, Etichetta, PuntoGrafico};

/// Quello che serve al tooltip dopo il disegno.
#[derive(Default)]
pub(super) struct Andamento {
    valori: Vec<Option<i64>>,
    grezzi: Vec<i64>,
    piu2: Vec<bool>,
    record: Vec<bool>,
    date: Vec<i64>,
    mappa: Mappa,
}

impl App {
    /// Ridisegna il grafico piccolo (sessione cambiata, solve, misura, impostazioni).
    pub fn grafico(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        if !d.get_mostra_grafico() {
            return;
        }
        let (w, h) = (d.get_grafico_w() as f64, d.get_grafico_h() as f64);
        if w < 4.0 || h < 4.0 {
            return;
        }
        let lang = self.lang.get();
        let (dati, (grezzi, piu2), tendenza) = {
            let mut core = self.core.borrow_mut();
            let dati = core.chart_data(&["ao5".to_owned(), "ao12".to_owned()]);
            let extra = core.chart_raws();
            let s = core.settings();
            (dati, extra, s.bool("chart_trend"))
        };
        let media = |nome: &str| dati.averages.iter().find(|(n, _)| n == nome).map(|(_, v)| v.as_slice()).unwrap_or(&[]);
        let colori = grafico::Colori::da(&self.colori.borrow());
        // il margine sinistro dipende dalla scritta più larga dell'asse y: Slint la misura
        let sy = grafico::scala_y(&dati.single);
        d.set_grafico_largo(sy.piu_lunga().into());
        let misure = Misure { sinistra: ui.get_grafico_sinistra() as f64, riga: ui.get_grafico_riga() as f64, quattro: ui.get_grafico_quattro() as f64 };
        let serie = Serie { valori: &dati.single, ao5: media("ao5"), ao12: media("ao12"), grezzi: &grezzi, record: &dati.pb };
        let scala = ui.window().scale_factor() as f64;
        let disegno = grafico::disegna(&serie, &sy, &misure, w, h, scala, tendenza, &colori, lang);
        d.set_grafico(slint::Image::from_rgba8(disegno.immagine));
        let etichette = |v: Vec<(f64, String)>| -> ModelRc<Etichetta> {
            ModelRc::new(VecModel::from(v.into_iter().map(|(p, testo)| Etichetta { y: p as f32, testo: testo.into() }).collect::<Vec<_>>()))
        };
        d.set_etichette(etichette(disegno.etichette_y));
        d.set_etichette_x(etichette(disegno.etichette_x));
        let m = disegno.mappa;
        d.set_grafico_sx(m.x as f32);
        d.set_grafico_sopra(m.y as f32);
        d.set_grafico_aw(m.w as f32);
        d.set_grafico_ah(m.h as f32);
        d.set_grafico_n(m.n as i32);
        d.set_grafico_vuoto(if lang == Lang::It { "Il grafico compare dalla prima solve" } else { "The chart appears after your first solve" }.into());
        {
            let c = self.colori.borrow();
            let (bg, scuro) = (c.get("bg"), crate::tema::scuro(c.get("bg")));
            d.set_grafico_superficie(colori.superficie);
            d.set_grafico_tooltip(grafico::mescola(bg, c.get("panel"), 0.9));
            d.set_grafico_ombra(slint::Color::from_argb_u8(if scuro { 70 } else { 30 }, 0, 0, 0));
        }
        let mut record = vec![false; dati.single.len()];
        for &i in &dati.pb {
            if let Some(r) = record.get_mut(i) {
                *r = true;
            }
        }
        *self.andamento.borrow_mut() = Andamento { valori: dati.single, grezzi, piu2, record, date: dati.dates, mappa: m };
    }

    /// La solve `i` sotto il mouse: "Solve 12 · 3 set 2026", il tempo (DNF con il tempo del
    /// timer, +2, PB) e il colore del pallino.
    pub fn grafico_punto(&self, i: i32) -> PuntoGrafico {
        let a = self.andamento.borrow();
        let i = i.max(0) as usize;
        let Some(v) = a.valori.get(i).copied() else { return PuntoGrafico::default() };
        let (millis, sep) = {
            let core = self.core.borrow();
            (core.settings().bool("millis"), core.settings().str("decimal_sep").to_owned())
        };
        let lang = self.lang.get();
        let colori = grafico::Colori::da(&self.colori.borrow());
        let tempo = |ms: i64| format_value(Val::time(ms), millis, &sep);
        let (valore, colore, y) = match v {
            None => {
                let r = a.grezzi.get(i).copied().unwrap_or(0);
                let testo = if r > 0 { format!("DNF ({})", tempo(r)) } else { "DNF".to_owned() };
                (testo, colori.dnf, if r > 0 { a.mappa.y_di(r as f64) } else { a.mappa.y })
            }
            Some(ms) => {
                let pb = a.record.get(i).copied().unwrap_or(false);
                let piu = if a.piu2.get(i).copied().unwrap_or(false) { "+" } else { "" };
                let testo = format!("{}{piu}{}", tempo(ms), if pb { "  PB" } else { "" });
                (testo, if pb { colori.record } else { colori.accento }, a.mappa.y_di(ms as f64))
            }
        };
        let mut titolo = format!("Solve {}", i + 1);
        if let Some(data) = a.date.get(i).and_then(|ms| Local.timestamp_millis_opt(*ms).single()) {
            titolo += &format!("  ·  {} {} {}", data.day(), months_short(lang)[data.month0() as usize], data.year());
        }
        PuntoGrafico {
            y: y as f32,
            titolo: titolo.into(),
            etichetta: if lang == Lang::It { "tempo" } else { "time" }.into(),
            valore: valore.into(),
            colore,
        }
    }
}
