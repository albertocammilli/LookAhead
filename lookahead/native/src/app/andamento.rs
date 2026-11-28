//! Il grafico piccolo sotto la lista (`SessionChart.svelte` compatto): dati della sessione
//! aperta, disegno in [`crate::compatto`] e la solve sotto il mouse.

use slint::{ComponentHandle, ModelRc, VecModel};

use super::App;
use crate::compatto::{self, Geometria, Serie};
use crate::{Dati, Etichetta, PuntoGrafico, Stile, VocePunto, testi};

/// Quello che serve al riquadro sotto il mouse dopo il disegno.
#[derive(Default)]
pub(super) struct Andamento {
    serie: Vec<(String, Vec<Option<i64>>)>,
    dnf: Vec<bool>,
    date: Vec<i64>,
    geometria: Geometria,
    sep: String,
    mosse: bool,
}

impl App {
    /// Le serie del grafico piccolo (`chart_metrics`, altrimenti tempi, ao5 e ao12).
    fn serie_grafico(&self) -> Vec<String> {
        let core = self.core.borrow();
        let scelte: Vec<String> =
            core.settings().get("chart_metrics").as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        if scelte.is_empty() { vec!["single".into(), "ao5".into(), "ao12".into()] } else { scelte }
    }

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
        let tipi = self.serie_grafico();
        let (dati, tendenza, sep) = {
            let mut core = self.core.borrow_mut();
            let dati = core.chart_data(&tipi);
            let s = core.settings();
            (dati, s.get("chart_trend").as_bool() != Some(false), s.str("decimal_sep").to_owned())
        };
        let mut serie: Vec<(String, Vec<Option<i64>>)> = Vec::new();
        for k in &tipi {
            if k == "single" {
                serie.push((k.clone(), dati.single.clone()));
            } else if let Some((_, v)) = dati.averages.iter().find(|(n, _)| n == k) {
                serie.push((k.clone(), v.clone()));
            }
        }
        let stile = ui.global::<Stile>();
        let colori = compatto::Colori {
            linea: stile.get_linea(),
            attenuato: stile.get_attenuato(),
            testo: stile.get_testo(),
            record: stile.get_pb(),
            pericolo: stile.get_pericolo(),
        };
        let mosse = self.fmc_attivo();
        let viste: Vec<Serie> = serie.iter().map(|(k, v)| Serie { kind: k, valori: v }).collect();
        let disegno = compatto::disegna_con(&viste, &dati.pb, &dati.dnf, tendenza, w, h, ui.window().scale_factor() as f64, &colori, &sep, mosse);
        d.set_grafico(slint::Image::from_rgba8_premultiplied(disegno.immagine));
        let etichette = |v: Vec<(f64, String)>| -> ModelRc<Etichetta> {
            ModelRc::new(VecModel::from(v.into_iter().map(|(p, testo)| Etichetta { y: p as f32, testo: testo.into() }).collect::<Vec<_>>()))
        };
        d.set_etichette(etichette(disegno.etichette_y));
        d.set_etichette_x(etichette(disegno.etichette_x));
        let g = disegno.geometria;
        d.set_grafico_sx(g.x as f32);
        d.set_grafico_sopra(g.y as f32);
        d.set_grafico_aw(g.w as f32);
        d.set_grafico_ah(g.h as f32);
        d.set_grafico_x0(g.x0 as f32);
        d.set_grafico_x1(g.x1 as f32);
        d.set_grafico_n(dati.single.len() as i32);
        let mut dnf = vec![false; dati.single.len()];
        for &i in &dati.dnf {
            if let Some(x) = dnf.get_mut(i) {
                *x = true;
            }
        }
        *self.andamento.borrow_mut() = Andamento { serie, dnf, date: dati.dates, geometria: g, sep, mosse };
    }

    /// La solve `i` sotto il mouse (`tip`): "#12 · 21/09/2026, 18:05", poi una riga per serie
    /// con il pallino all'altezza del valore.
    pub fn grafico_punto(&self, i: i32) -> PuntoGrafico {
        let Some(ui) = self.ui.upgrade() else { return PuntoGrafico::default() };
        let stile = ui.global::<Stile>();
        let a = self.andamento.borrow();
        let i = i.max(0) as usize;
        let g = a.geometria;
        let lang = self.lang.get();
        let mut voci = Vec::new();
        for (kind, valori) in &a.serie {
            let singolo = kind == "single";
            let etichetta = if singolo {
                if a.mosse { testi::t(lang, "mosse", "moves") } else { testi::t(lang, "tempo", "time") }
            } else {
                kind.clone()
            };
            let colore = compatto::colore_serie(kind, stile.get_testo());
            match valori.get(i).copied().flatten() {
                Some(v) => {
                    let valore = if singolo {
                        self.righe.righe.borrow().get(i).map(|r| r.time.clone()).unwrap_or_else(|| compatto::testo_valore(v as f64, 2, &a.sep, a.mosse))
                    } else {
                        compatto::testo_valore(v as f64, 2, &a.sep, a.mosse)
                    };
                    let v = v as f64;
                    let dentro = v >= g.basso && v <= g.alto;
                    voci.push(VocePunto { etichetta: etichetta.into(), valore: valore.into(), colore, y: g.py(v) as f32, segno: dentro });
                }
                None if singolo && a.dnf.get(i).copied().unwrap_or(false) => {
                    voci.push(VocePunto { etichetta: etichetta.into(), valore: "DNF".into(), colore: stile.get_pericolo(), y: 0.0, segno: false });
                }
                None => {}
            }
        }
        let mut titolo = format!("#{}", i + 1);
        if let Some(ms) = a.date.get(i) {
            titolo += &format!(" · {}", testi::data_breve(*ms));
        }
        PuntoGrafico { titolo: titolo.into(), voci: ModelRc::new(VecModel::from(voci)) }
    }
}
