//! Il grafico grande nella finestra (`ChartWindow` incorporata e `MainWindow.open_chart` /
//! `_return_to_timer` / `set_view_fullscreen` dell'app Python): apertura, serie e sessioni a
//! confronto, zoom con la rotellina, trascinamento, clic su una solve, statistiche
//! dell'intervallo visibile e distribuzione, schermo intero (F11) e ritorno al timer (Esc).
//!
//! Novità rispetto all'app Python (richiesta dell'utente): `large_view_fullscreen` apre la vista
//! già a schermo intero. Ridisegno del 18 novembre 2026: la legenda accende e spegne le serie di
//! tutte le sessioni insieme (anche record e DNF), l'intervallo è una scelta sola (ultime 100,
//! ultime 1000, tutte) e la scritta delle solve visibili compare solo con lo zoom.

use std::time::{Duration, Instant};

use chrono::{Datelike, Local, TimeZone, Timelike};
use la_app::core::{FullSeries, Histogram};
use la_core::analysis::months_short;
use la_core::model::Lang;
use la_core::timefmt::{format_pct, format_value};
use la_core::value::Val;
use serde_json::json;
use slint::{ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use super::App;
use crate::grafico::{self, Colori};
use crate::grafico_grande::{self as gg, Mappa, METRICHE, Scritta, Serie, Tela, Testo};
use crate::tempo::Carattere;
use crate::{Dati, Fumetto, Grande, PuntoSopra, RigaFumetto, RigaSerie, RigaStat, Stile, Voce};

/// Al massimo tre sessioni a confronto (`COMPARE_MAX`).
const CONFRONTI: usize = 3;
/// Ogni quanto gira l'animazione del grafico (circa 100 fotogrammi al secondo al massimo).
const PASSO: Duration = Duration::from_millis(10);
/// Costante di tempo dello zoom e dei pulsanti dell'intervallo (secondi, a velocità 100%): dopo
/// 3 costanti la vista ha fatto il 95% della strada.
const TAU_VISTA: f64 = 0.075;
/// La scala dei tempi segue con un po' più di calma, così non trema mentre si trascina.
const TAU_SCALA: f64 = 0.09;
/// L'inerzia del trascinamento: quanto in fretta si ferma (come lo scorrimento di un telefono).
/// Lasciato andare a velocità `v`, il grafico scivola fino a `v · TAU_SPINTA` più in là con la
/// stessa curva dello zoom: parte alla velocità del mouse e rallenta fino a fermarsi.
const TAU_SPINTA: f64 = 0.3;
/// Sotto questa velocità (pixel al secondo) l'inerzia non parte.
const SPINTA_MINIMA: f64 = 120.0;
/// Le statistiche e la distribuzione si ricalcolano quando il grafico è fermo da tanto.
const STAT_DOPO_MS: u64 = 90;

/// Quanto della strada fare in `dt` secondi con la costante di tempo `tau`.
fn verso(tau: f64, dt: f64) -> f64 {
    if tau <= 0.0 { 1.0 } else { 1.0 - (-dt / tau).exp() }
}

/// Un passo da `da` verso `a`; arriva quando la differenza è sotto `soglia`.
fn avvicina(da: (f64, f64), a: (f64, f64), k: f64, soglia: f64) -> (f64, f64) {
    let p = (da.0 + (a.0 - da.0) * k, da.1 + (a.1 - da.1) * k);
    if (a.0 - p.0).abs() < soglia && (a.1 - p.1).abs() < soglia { a } else { p }
}

#[cfg(test)]
mod test_animazione {
    use super::*;

    #[test]
    fn la_vista_arriva_e_il_mouse_resta_fermo() {
        // zoom intorno al punto al 25% della vista: il punto resta al 25% per tutta la strada
        let (da, a) = ((0.0, 400.0), (75.0, 175.0));
        let mut v = da;
        let mut passi = 0;
        while v != a {
            v = avvicina(v, a, verso(TAU_VISTA, 0.01), 1e-3);
            assert!((v.0 + 0.25 * (v.1 - v.0) - 100.0).abs() < 1e-9, "{v:?}");
            passi += 1;
            assert!(passi < 200, "non arriva");
        }
        // a 100 passi al secondo: il 95% della strada in 3 costanti di tempo (0,23 s), fino al
        // millesimo di solve in meno di un secondo
        assert!((60..110).contains(&passi), "{passi}");
        // animazioni spente: subito
        assert_eq!(avvicina(da, a, verso(0.0, 0.01), 1e-3), a);
    }
}

struct RigaG {
    id: String,
    stile: usize,
    metriche: [bool; 5],
}

/// Chiave dello sfondo di vetro composto dietro `area`: se non cambia, lo sfondo si riusa
/// senza ricalcolarlo (zoom e trascinamento non lo toccano mai).
#[derive(PartialEq, Eq)]
struct ChiaveFondo {
    px0: i32,
    py0: i32,
    pw: u32,
    ph: u32,
    win_pw: u32,
    win_ph: u32,
    bg: u32,
    opacita: u32,
    bagliori: (usize, u32, u32, u32, u32),
    vetro: (usize, u32, u32, u32, u32),
}

struct FondoArea {
    chiave: ChiaveFondo,
    /// RGBA8 opaco (`pw * ph * 4` byte): `bagliori` + `vetro` + `Stile.bg` al 84%, uguale a `Lastra`.
    pixel: Vec<u8>,
}

fn impronta(buf: Option<&SharedPixelBuffer<Rgba8Pixel>>) -> (usize, u32, u32, u32, u32) {
    let Some(b) = buf else { return (0, 0, 0, 0, 0) };
    let sl = b.as_slice();
    if sl.is_empty() {
        return (0, 0, 0, 0, 0);
    }
    let px = |p: Rgba8Pixel| u32::from_le_bytes([p.r, p.g, p.b, p.a]);
    (sl.as_ptr() as usize, b.width(), b.height(), px(sl[0]), px(sl[sl.len() / 2]))
}

/// Indici e peso intero (0..=256) per l'interpolazione lineare lungo un asse.
#[derive(Clone, Copy)]
struct IndiceLin {
    a: usize,
    b: usize,
    f: u32,
}

fn indice_lin(coord: f64, len: usize) -> IndiceLin {
    let c = coord.clamp(0.0, (len - 1) as f64);
    let a = c.floor() as usize;
    let b = (a + 1).min(len - 1);
    let f = ((c - a as f64) * 256.0 + 0.5) as u32;
    IndiceLin { a, b, f }
}

/// Interpolazione bilineare intera (pesi 0..=256) tra due righe già selezionate.
#[inline(always)]
fn campiona_righe(r0: &[Rgba8Pixel], r1: &[Rgba8Pixel], ix: IndiceLin, fy: u32) -> [u32; 3] {
    let p00 = r0[ix.a];
    let p10 = r0[ix.b];
    let p01 = r1[ix.a];
    let p11 = r1[ix.b];
    let inv_x = 256 - ix.f;
    let inv_y = 256 - fy;
    let mix = |a0: u8, b0: u8, a1: u8, b1: u8| {
        let top = a0 as u32 * inv_x + b0 as u32 * ix.f;
        let bot = a1 as u32 * inv_x + b1 as u32 * ix.f;
        (top * inv_y + bot * fy + 32768) >> 16
    };
    [mix(p00.r, p10.r, p01.r, p11.r), mix(p00.g, p10.g, p01.g, p11.g), mix(p00.b, p10.b, p01.b, p11.b)]
}

/// Prepara lo sfondo esatto di `Lastra` dietro `area` (solo al cambio misura, tema o foto).
#[allow(clippy::too_many_arguments)]
fn componi_fondo(
    px0: i32,
    py0: i32,
    pw: u32,
    ph: u32,
    win_pw: u32,
    win_ph: u32,
    bg: slint::Color,
    opacita_foto: f32,
    bagliori: Option<&SharedPixelBuffer<Rgba8Pixel>>,
    vetro: Option<&SharedPixelBuffer<Rgba8Pixel>>,
) -> Vec<u8> {
    let mut out = vec![0u8; (pw as usize) * (ph as usize) * 4];
    let bg_rgb = [bg.red() as u32, bg.green() as u32, bg.blue() as u32];
    let op_v = ((opacita_foto as f64).clamp(0.0, 1.0) * 256.0 + 0.5) as u32;
    let inv_v = 256 - op_v;
    let bag = bagliori.filter(|b| b.width() > 0 && b.height() > 0);
    let vet = vetro.filter(|b| b.width() > 0 && b.height() > 0 && op_v > 0);
    let (ww, wh) = (win_pw.max(1) as f64, win_ph.max(1) as f64);
    let vet_geo = vet.map(|v| {
        let (vw, vh) = (v.width() as f64, v.height() as f64);
        let sc = (ww / vw).max(wh / vh);
        let ox = (ww - vw * sc) * 0.5;
        let oy = (wh - vh * sc) * 0.5;
        (v.as_slice(), v.width() as usize, v.height() as usize, sc, ox, oy)
    });
    let bag_geo = bag.map(|b| (b.as_slice(), b.width() as usize, b.height() as usize));
    let bx_col: Vec<IndiceLin> = bag_geo
        .map(|(_, bw, _)| (0..pw as i32).map(|x| indice_lin(((px0 + x) as f64 + 0.5) * bw as f64 / ww - 0.5, bw)).collect())
        .unwrap_or_default();
    let vx_col: Vec<IndiceLin> = vet_geo
        .map(|(_, vw, _, sc, ox, _)| (0..pw as i32).map(|x| indice_lin(((px0 + x) as f64 + 0.5 - ox) / sc - 0.5, vw)).collect())
        .unwrap_or_default();
    // velo `Stile.bg.with-alpha(0.84)` sopra a `bagliori` + `vetro`: 0.84 × 256 ≈ 215
    const VELO: u32 = 215;
    const RESTO: u32 = 256 - VELO;
    let bg_velo = [bg_rgb[0] * VELO + 128, bg_rgb[1] * VELO + 128, bg_rgb[2] * VELO + 128];
    for y in 0..ph as i32 {
        let wy = (py0 + y) as f64 + 0.5;
        let bag_r = bag_geo.map(|(sl, bw, bh)| {
            let iy = indice_lin(wy * bh as f64 / wh - 0.5, bh);
            (&sl[iy.a * bw..(iy.a + 1) * bw], &sl[iy.b * bw..(iy.b + 1) * bw], iy.f)
        });
        let vet_r = vet_geo.map(|(sl, vw, vh, sc, _, oy)| {
            let iy = indice_lin((wy - oy) / sc - 0.5, vh);
            (&sl[iy.a * vw..(iy.a + 1) * vw], &sl[iy.b * vw..(iy.b + 1) * vw], iy.f)
        });
        let riga = (y as usize) * (pw as usize) * 4;
        for (x, dst) in out[riga..riga + (pw as usize) * 4].chunks_exact_mut(4).enumerate() {
            let mut c = match bag_r {
                Some((r0, r1, fy)) => campiona_righe(r0, r1, bx_col[x], fy),
                None => bg_rgb,
            };
            if let Some((r0, r1, fy)) = vet_r {
                let vc = campiona_righe(r0, r1, vx_col[x], fy);
                c[0] = (c[0] * inv_v + vc[0] * op_v + 128) >> 8;
                c[1] = (c[1] * inv_v + vc[1] * op_v + 128) >> 8;
                c[2] = (c[2] * inv_v + vc[2] * op_v + 128) >> 8;
            }
            dst[0] = ((bg_velo[0] + c[0] * RESTO) >> 8) as u8;
            dst[1] = ((bg_velo[1] + c[1] * RESTO) >> 8) as u8;
            dst[2] = ((bg_velo[2] + c[2] * RESTO) >> 8) as u8;
            dst[3] = 255;
        }
    }
    out
}

/// Lo stato della vista aperta.
#[derive(Default)]
pub(super) struct GraficoGrande {
    righe: Vec<RigaG>,
    /// I dati di ogni riga, nello stesso ordine.
    serie: Vec<FullSeries>,
    /// La vista scelta (il traguardo; `None` = tutte le solve): pulsanti, statistiche e
    /// intervallo seguono questa.
    vista: Option<(f64, f64)>,
    /// La vista disegnata adesso, che scivola verso `vista` (zoom, pulsanti, inerzia); `None` =
    /// ancora nessuna, si parte dal traguardo.
    mostrata: Option<(f64, f64)>,
    /// La scala dei tempi disegnata adesso, che scivola verso quella delle solve visibili.
    y_mostrata: Option<(f64, f64)>,
    /// La costante di tempo del movimento in corso (`TAU_VISTA` o, dopo un trascinamento
    /// lasciato andare, `TAU_SPINTA`); 0 = `TAU_VISTA`.
    tau: f64,
    /// Gli ultimi punti del trascinamento (istante, inizio della vista) per la velocità.
    tracce: Vec<(Instant, f64)>,
    /// Il passo dell'animazione: un disegno al massimo per fotogramma, anche con cento
    /// movimenti del mouse in mezzo.
    passo: slint::Timer,
    ultimo_passo: Option<Instant>,
    /// Qualcosa è cambiato (misura, dati, trascinamento): al prossimo passo si ridisegna.
    sporco: bool,
    /// La vista scelta è cambiata dall'ultimo calcolo delle statistiche.
    stat_vecchie: bool,
    mappa: Mappa,
    tendenza: bool,
    /// Record e DNF mostrati (solo finché la vista è aperta).
    pb: bool,
    dnf: bool,
    premuto: Option<(f64, (f64, f64))>,
    trascina: bool,
    /// La finestra era a schermo intero prima di aprire la vista.
    era_intero: bool,
    isto: Option<Histogram>,
    isto_geo: (f64, f64, f64, f64, usize),
    /// Il carattere dell'interfaccia per misurare le scritte, con nome e grandezza.
    carattere: Option<(String, Option<Carattere>)>,
    /// Tela `Pixmap` riusata tra i fotogrammi.
    tela: Tela,
    /// Sfondo di vetro composto una volta sola dietro `area`.
    fondo: Option<FondoArea>,
    stat_timer: slint::Timer,
}

/// Le serie da disegnare: una per riga, con le sue metriche e il suo tratteggio.
fn serie_di(g: &GraficoGrande) -> Vec<Serie<'_>> {
    g.righe
        .iter()
        .zip(&g.serie)
        .map(|(r, s)| Serie { nome: &s.name, vals: &s.vals, lines: &s.lines, pb: &s.pb, mostra: r.metriche, stile: r.stile, media: s.mean })
        .collect()
}

/// Aggiorna le scritte del grafico nel modello che Slint mostra già, riga per riga: durante zoom
/// e trascinamento cambiano solo testi e posizioni, e le scritte non si rifanno da capo a ogni
/// fotogramma. Restituisce un modello nuovo solo se quello di prima non si può riusare.
pub(super) fn aggiorna_scritte(attuale: &ModelRc<crate::Scritta>, nuove: Vec<Scritta>) -> Option<ModelRc<crate::Scritta>> {
    let nuove: Vec<crate::Scritta> = nuove.into_iter().map(scritta_slint).collect();
    let Some(vm) = attuale.as_any().downcast_ref::<VecModel<crate::Scritta>>() else { return Some(modello(nuove)) };
    let comuni = vm.row_count().min(nuove.len());
    while vm.row_count() > nuove.len() {
        vm.remove(vm.row_count() - 1);
    }
    for (i, s) in nuove.into_iter().enumerate() {
        if i < comuni {
            if vm.row_data(i).as_ref() != Some(&s) {
                vm.set_row_data(i, s);
            }
        } else {
            vm.push(s);
        }
    }
    None
}

fn scritta_slint(s: Scritta) -> crate::Scritta {
    crate::Scritta { x: s.x as f32, y: s.y as f32, w: s.w as f32, h: s.h as f32, testo: s.testo.into(), colore: s.colore, fondo: s.fondo, allinea: s.allinea }
}

pub(super) fn modello<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub(super) fn scritte(v: Vec<Scritta>) -> ModelRc<crate::Scritta> {
    modello(v.into_iter().map(scritta_slint).collect())
}

/// Il riquadro delle statistiche di una sessione sola, come nel bozzetto `Session trends –
/// improved`: i conti in quattro piastrelle, i tempi, le medie migliori in una riga e la tabella
/// delle medie (migliore e attuale), poi gli altri gruppi (progressi, sub-X, tempo) come prima.
/// `ChartStats` ha i gruppi sempre nello stesso ordine: conti, tempi, medie migliori (mo3, ao5,
/// ao12, ao50, ao100, ao1000), medie attuali (ao5, ao12, ao50, ao100), poi gli altri.
struct Riepilogo {
    conti: Vec<crate::Cifra>,
    tempi: Vec<crate::RigaStat>,
    migliori: Vec<crate::Cifra>,
    medie: Vec<crate::MediaStat>,
    altre: Vec<crate::RigaStat>,
    t_tempi: String,
}

const MEDIE: [&str; 6] = ["mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"];
/// Le righe dei tempi del bozzetto: migliore, peggiore, media, media 5%, mediana, σ, CV, costanza.
const RIGHE_TEMPI: usize = 8;

fn riepilogo(stat: &la_app::core::ChartStats, lang: Lang) -> Riepilogo {
    let mut gruppi: Vec<(&str, Vec<&la_app::core::StatsRow>)> = Vec::new();
    for r in &stat.rows {
        if r.head {
            gruppi.push((r.label.as_str(), Vec::new()));
        } else if let Some(g) = gruppi.last_mut() {
            g.1.push(r);
        }
    }
    let cella = |r: Option<&&la_app::core::StatsRow>| r.and_then(|r| r.cells.first()).cloned().unwrap_or_else(|| "-".to_owned());
    let vuoto = Vec::new();
    let gruppo = |i: usize| gruppi.get(i).map_or(&vuoto, |g| &g.1);
    let riga = |r: &la_app::core::StatsRow| crate::RigaStat {
        etichetta: r.label.as_str().into(),
        titolo: r.head,
        forte: r.strong,
        celle: modello(r.cells.iter().map(|c| c.as_str().into()).collect()),
    };
    // conti: "3309  (98%)" diventa 3.309 con "Riuscite · 98%"
    let conti = gruppo(0)
        .iter()
        .map(|r| {
            let c = r.cells.first().map(String::as_str).unwrap_or("-");
            let (numero, resto) = c.split_once("  (").map_or((c, None), |(n, p)| (n, Some(p.trim_end_matches(')'))));
            let valore = numero.trim().parse::<f64>().map_or_else(|_| numero.to_owned(), |v| gg::conto(v, lang));
            // "Solve" è anche l'etichetta inglese della tabella: nella piastrella è un plurale
            let etichetta = if r.label == "Solve" && lang != Lang::It { "Solves" } else { r.label.as_str() };
            let nome = match resto {
                Some(p) => format!("{etichetta} · {p}"),
                None => etichetta.to_owned(),
            };
            crate::Cifra { valore: valore.into(), nome: nome.into() }
        })
        .collect();
    let tempi = gruppo(1).iter().take(RIGHE_TEMPI).map(|r| riga(r)).collect();
    let migliori = [0, 1, 2, 4].iter().map(|&i| crate::Cifra { valore: cella(gruppo(2).get(i)).into(), nome: MEDIE[i].into() }).collect();
    let medie = MEDIE
        .iter()
        .enumerate()
        .map(|(i, nome)| crate::MediaStat {
            nome: (*nome).into(),
            migliore: cella(gruppo(2).get(i)).into(),
            attuale: if (1..=4).contains(&i) { cella(gruppo(3).get(i - 1)) } else { "-".to_owned() }.into(),
        })
        .collect();
    let mut altre = Vec::new();
    for (titolo, righe) in gruppi.iter().skip(4) {
        altre.push(crate::RigaStat { etichetta: (*titolo).into(), titolo: true, forte: false, celle: modello(Vec::new()) });
        altre.extend(righe.iter().map(|r| riga(r)));
    }
    Riepilogo { conti, tempi, migliori, medie, altre, t_tempi: gruppi.get(1).map_or(String::new(), |g| g.0.to_uppercase()) }
}

pub(super) fn testi(lang: Lang, it: &'static str, en: &'static str) -> slint::SharedString {
    if lang == Lang::It { it } else { en }.into()
}

/// L'intervallo scelto per la vista: 0 = tutte, 100 o 1000 = le ultime (come le mette
/// `grafico_ultime`), -1 = uno zoom qualsiasi.
fn scelta_intervallo(vista: Option<(f64, f64)>, n: usize) -> i32 {
    let Some((x0, x1)) = vista else { return 0 };
    for k in [100usize, 1000] {
        if n > k && (x0 - ((n - k) as f64 - 0.5)).abs() < 1e-6 && (x1 - (n as f64 - 0.5)).abs() < 1e-6 {
            return k as i32;
        }
    }
    -1
}

impl App {
    pub(super) fn grande_aperto(&self) -> bool {
        self.ui.upgrade().is_some_and(|ui| ui.global::<Dati>().get_vista() == "grafico")
    }

    /// Apre il grafico grande al posto delle colonne (`open_chart`), solo a timer fermo.
    pub fn apri_grafico(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        if self.occupato() || d.get_vista() != "timer" {
            return;
        }
        let (metriche, tendenza, intero) = {
            let core = self.core.borrow();
            let s = core.settings();
            let scelte: Vec<String> = s.get("chart_metrics").as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            (METRICHE.map(|m| scelte.iter().any(|x| x == m)), s.bool("chart_trend"), s.bool("large_view_fullscreen"))
        };
        let Some(id) = self.info.borrow().as_ref().map(|i| i.id.clone()) else { return };
        {
            let mut g = self.grande.borrow_mut();
            g.righe = vec![RigaG { id, stile: 0, metriche }];
            g.vista = None;
            g.mostrata = None;
            g.y_mostrata = None;
            g.tau = TAU_VISTA;
            g.tendenza = tendenza;
            g.pb = true;
            g.dnf = true;
            g.premuto = None;
            g.trascina = false;
            g.era_intero = ui.window().is_fullscreen();
        }
        self.grande_testi();
        self.grande_carica();
        d.set_vista("grafico".into());
        if intero && !ui.window().is_fullscreen() {
            ui.window().set_fullscreen(true);
        }
        let gr = ui.global::<Grande>();
        gr.set_pb(true);
        gr.set_dnf(true);
        gr.set_in_moto(false);
    }

    /// Torna al timer (`_return_to_timer`): la finestra torna com'era prima.
    pub fn chiudi_grafico(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.grande_aperto() {
            return;
        }
        let era = {
            let mut g = self.grande.borrow_mut();
            g.stat_timer.stop();
            g.passo.stop();
            g.serie.clear();
            g.isto = None;
            g.tela.svuota();
            g.fondo = None;
            g.era_intero
        };
        if ui.window().is_fullscreen() != era {
            ui.window().set_fullscreen(era);
        }
        let gr = ui.global::<Grande>();
        gr.set_in_moto(false);
        gr.set_immagine(slint::Image::default());
        gr.set_isto(slint::Image::default());
        ui.global::<Dati>().set_vista("timer".into());
        // la tendenza può essere cambiata: il grafico piccolo la usa
        self.grafico();
        ui.invoke_riprendi_tasti();
    }

    /// Schermo intero sì / no (F11).
    pub fn grafico_schermo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let on = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(on);
    }

    /// I tasti con la vista aperta: Esc torna al timer, F11 schermo intero; gli altri non
    /// arrivano al timer.
    pub(super) fn grafico_tasto(&self, giu: bool, testo: &str) -> bool {
        if !self.grande_aperto() {
            return false;
        }
        if giu && testo == "\u{1b}" {
            self.chiudi_grafico();
        } else if giu && testo == slint::SharedString::from(slint::platform::Key::F11).as_str() {
            self.grafico_schermo();
        }
        true
    }

    pub(super) fn grande_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let gr = ui.global::<Grande>();
        let lang = self.lang.get();
        gr.set_titolo(testi(lang, "Andamento della sessione", "Session trends"));
        gr.set_t_torna(testi(lang, "Torna al timer (Esc)", "Back to timer (Esc)"));
        gr.set_t_confronta(testi(lang, "Confronta", "Compare"));
        gr.set_t_aggiungi_aiuto(testi(
            lang,
            "Sovrappone un'altra sessione: all'inizio mostra le stesse serie della prima",
            "Overlay another session: initially shows the same series as the first",
        ));
        gr.set_t_togli(testi(lang, "Togli dal confronto", "Remove from comparison"));
        gr.set_t_tutte(testi(lang, "Tutte", "All"));
        gr.set_t_ultime_100(testi(lang, "Ultime 100", "Last 100"));
        gr.set_t_ultime_1000(testi(lang, "Ultime 1000", "Last 1000"));
        gr.set_t_aiuto(testi(
            lang,
            "Rotellina: zoom · trascina: sposta · doppio clic: tutte · clic su un punto: apri la solve",
            "Scroll to zoom · drag to pan · double-click to show all · click a point to open the solve",
        ));
        gr.set_t_tendenza(gg::parola(lang, "tendenza").into());
        gr.set_t_pb(gg::parola(lang, "PB sessione").into());
        gr.set_t_isto(testi(lang, "DISTRIBUZIONE", "DISTRIBUTION"));
        gr.set_t_medie(testi(lang, "MEDIE", "AVERAGES"));
        gr.set_t_migliore(testi(lang, "MIGLIORE", "BEST"));
        gr.set_t_attuale(testi(lang, "ATTUALE", "CURRENT"));
        let nomi: Vec<slint::SharedString> = METRICHE.iter().enumerate().map(|(i, m)| if i == 0 { gg::parola(lang, "tempi").into() } else { (*m).into() }).collect();
        gr.set_metriche(modello(nomi));
        let colori = Colori::da(&self.colori.borrow());
        gr.set_colori_metriche(modello((0..5).map(|m| gg::colore_metrica(&colori, m)).collect()));
        gr.set_colore_tendenza(colori.tendenza);
        gr.set_superficie(colori.superficie);
        gr.set_fumetto_fondo(colori.fumetto);
        let scuro = crate::tema::scuro(self.colori.borrow().get("bg"));
        gr.set_ombra(slint::Color::from_argb_u8(if scuro { 70 } else { 30 }, 0, 0, 0));
    }

    /// Rilegge i dati delle righe (apertura, sessione scelta o tolta) e ridisegna tutto.
    fn grande_carica(&self) {
        let ids: Vec<String> = self.grande.borrow().righe.iter().map(|r| r.id.clone()).collect();
        let (dati, altre) = {
            let core = self.core.borrow();
            (core.chart_full(&ids), core.chart_others())
        };
        {
            let mut g = self.grande.borrow_mut();
            // una riga per sessione, anche se due righe scelgono la stessa
            g.serie = ids.iter().enumerate().filter_map(|(i, id)| if i == 0 { dati.first().cloned() } else { dati.iter().find(|s| &s.id == id).cloned() }).collect();
            let n = g.serie.len();
            g.righe.truncate(n);
            let max = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            g.vista = g.vista.and_then(|v| gg::limita(v, max));
            // la vista mostrata resta dov'è (le serie cambiate scivolano), dentro le solve nuove
            g.mostrata = g.mostrata.map(|v| gg::limita(v, max).unwrap_or_else(|| gg::vista_intera(max)));
        }
        let Some(ui) = self.ui.upgrade() else { return };
        let gr = ui.global::<Grande>();
        let lang = self.lang.get();
        {
            let g = self.grande.borrow();
            if let Some(p) = g.serie.first() {
                let evento = self.eventi.iter().find(|e| e.id == p.event).map_or(p.event.clone(), |e| e.nome.clone());
                let n = p.vals.len();
                let parola = if lang == Lang::En && n != 1 { "solves" } else { "solve" };
                gr.set_sotto(format!("{}  ·  {evento}  ·  {} {parola}", p.name, gg::conto(n as f64, lang)).into());
            }
            let voci: Vec<Voce> = altre
                .iter()
                .map(|s| {
                    let corto = self.eventi.iter().find(|e| e.id == s.event).map_or(s.event.clone(), |e| e.corto.clone());
                    let testo = if lang == Lang::It { format!("{}  ·  {corto}, {} tempi", s.name, s.solves) } else { format!("{}  ·  {corto}, {} times", s.name, s.solves) };
                    Voce { id: s.id.as_str().into(), testo: testo.into(), attiva: true, ..Default::default() }
                })
                .collect();
            let righe: Vec<RigaSerie> = g
                .righe
                .iter()
                .zip(&g.serie)
                .enumerate()
                .map(|(i, (r, s))| RigaSerie {
                    indice: i as i32,
                    stile: r.stile as i32,
                    nome: if i == 0 {
                        s.name.as_str().into()
                    } else {
                        voci.iter().find(|v| v.id.as_str() == r.id).map_or_else(|| s.name.as_str().into(), |v| v.testo.clone())
                    },
                    primaria: i == 0,
                    metriche: modello(r.metriche.to_vec()),
                    scelte: modello(voci.iter().map(|v| Voce { scelta: v.id.as_str() == r.id, ..v.clone() }).collect()),
                })
                .collect();
            gr.set_confronti(modello(righe.iter().skip(1).cloned().collect()));
            gr.set_righe(modello(righe));
            gr.set_puo_aggiungere(g.righe.len() <= CONFRONTI && !altre.is_empty());
            gr.set_tendenza(g.tendenza);
        }
        self.grande_disegna();
        self.grande_stat_presto(0);
    }

    fn grande_carattere(&self, ui: &crate::AppWindow) -> (f32, bool) {
        let famiglia = ui.global::<Stile>().get_font().to_string();
        let mut g = self.grande.borrow_mut();
        if g.carattere.as_ref().is_none_or(|(f, _)| *f != famiglia) {
            g.carattere = Some((famiglia.clone(), Carattere::trova(&famiglia, 400.0)));
        }
        (ui.global::<Stile>().get_fs_md(), g.carattere.as_ref().is_some_and(|c| c.1.is_some()))
    }

    fn formato(&self) -> impl Fn(f64) -> String + use<> {
        let (millis, sep) = {
            let core = self.core.borrow();
            (core.settings().bool("millis"), core.settings().str("decimal_sep").to_owned())
        };
        move |v: f64| format_value(Val::time(v.round() as i64), millis, &sep)
    }

    /// Disegna subito il grafico (`_paint_full`) con la vista e la scala mostrate; se queste non
    /// sono ancora arrivate al traguardo (dati cambiati, serie accese o spente) l'animazione
    /// continua da qui.
    pub fn grande_disegna(&self) {
        if !self.grande_aperto() {
            return;
        }
        let (d, dy, arrivato) = {
            let mut g = self.grande.borrow_mut();
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            let meta = g.vista.unwrap_or_else(|| gg::vista_intera(n));
            let d = g.mostrata.unwrap_or(meta);
            let meta_y = gg::scala_y(&serie_di(&g), d);
            let dy = g.y_mostrata.unwrap_or(meta_y);
            g.mostrata = Some(d);
            g.y_mostrata = Some(dy);
            (d, dy, d == meta && dy == meta_y)
        };
        self.grande_disegna_vista(d, dy, !arrivato);
        if !arrivato {
            self.grande_chiedi();
        }
    }

    /// Chiede un disegno al prossimo passo dell'animazione (misura cambiata, trascinamento,
    /// rotellina): tanti movimenti tra due fotogrammi diventano un disegno solo.
    pub fn grande_chiedi(&self) {
        let me = self.me.clone();
        let mut g = self.grande.borrow_mut();
        g.sporco = true;
        if !g.passo.running() {
            g.ultimo_passo = Some(Instant::now());
            g.passo.start(slint::TimerMode::Repeated, PASSO, move || {
                if let Some(app) = me.upgrade() {
                    app.grande_passo();
                }
            });
        }
    }

    /// Quanto vanno lente le animazioni (1 = velocità 100%, 0 = spente), come `Stile` in `tema.rs`.
    fn grande_lentezza(&self) -> f64 {
        let core = self.core.borrow();
        let s = core.settings();
        if !s.bool("animations") {
            return 0.0;
        }
        let v = s.get("animation_speed").as_f64().unwrap_or(100.0).clamp(25.0, 400.0);
        100.0 / v
    }

    /// Un passo dell'animazione: vista e scala verso il traguardo, poi un disegno solo se qualcosa
    /// si è mosso. Fermo tutto, si spegne.
    fn grande_passo(&self) {
        if !self.grande_aperto() {
            self.grande.borrow().passo.stop();
            return;
        }
        let lento = self.grande_lentezza();
        let (disegno, stat, fermo) = {
            let mut g = self.grande.borrow_mut();
            let adesso = Instant::now();
            let dt = g.ultimo_passo.map_or(0.016, |t| (adesso - t).as_secs_f64()).clamp(0.001, 0.05);
            g.ultimo_passo = Some(adesso);
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            let px = g.mappa.w.max(1.0);
            let meta = g.vista.unwrap_or_else(|| gg::vista_intera(n));
            let prima = g.mostrata.unwrap_or(meta);
            let span = (prima.1 - prima.0).max(1e-9);
            // arrivati quando manca meno di un ventesimo di pixel
            let tau = if g.tau > 0.0 { g.tau } else { TAU_VISTA };
            let d = avvicina(prima, meta, verso(tau * lento, dt), span / px * 0.05);
            let meta_y = gg::scala_y(&serie_di(&g), d);
            let prima_y = g.y_mostrata.unwrap_or(meta_y);
            let soglia_y = (meta_y.1 - meta_y.0).abs().max(1.0) / g.mappa.h.max(1.0) * 0.05;
            let dy = avvicina(prima_y, meta_y, verso(TAU_SCALA * lento, dt), soglia_y);
            let cambiato = g.sporco || Some(d) != g.mostrata || Some(dy) != g.y_mostrata;
            g.sporco = false;
            g.mostrata = Some(d);
            g.y_mostrata = Some(dy);
            let arrivato = d == meta && dy == meta_y && g.premuto.is_none();
            // le statistiche seguono la vista scelta, non quella mostrata: si chiedono appena il
            // traguardo è deciso (non a metà di un trascinamento) e arrivano `STAT_DOPO_MS` dopo
            // l'ultimo cambio, anche mentre il grafico sta ancora scivolando (costano 1-5 ms)
            let stat = g.premuto.is_none() && std::mem::take(&mut g.stat_vecchie);
            if !cambiato || arrivato {
                g.passo.stop();
            }
            (cambiato.then_some((d, dy, !arrivato)), stat, !cambiato && arrivato)
        };
        if let Some((d, dy, in_moto)) = disegno {
            self.grande_disegna_vista(d, dy, in_moto);
        } else if fermo {
            if let Some(ui) = self.ui.upgrade() {
                let gr = ui.global::<Grande>();
                if gr.get_in_moto() {
                    gr.set_in_moto(false);
                    gr.set_giro(gr.get_giro().wrapping_add(1));
                }
            }
        }
        if stat {
            self.grande_stat_presto(STAT_DOPO_MS);
        }
    }

    /// Disegna il grafico con la vista `d` e la scala dei tempi `dy`, composto sopra lo sfondo
    /// del pannello (`Rgb8Pixel` opaco a misura fisica esatta 1:1).
    fn grande_disegna_vista(&self, d: (f64, f64), dy: (f64, f64), in_moto: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        let gr = ui.global::<Grande>();
        let (ax, ay, w, h) = (gr.get_area_x() as f64, gr.get_area_y() as f64, gr.get_area_w() as f64, gr.get_area_h() as f64);
        if w < 20.0 || h < 20.0 {
            return;
        }
        let (testo_px, _) = self.grande_carattere(&ui);
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let scala = ui.window().scale_factor() as f64;
        // stessa formula di `euclid::Rect::round()` usata dal disegnatore software di Slint:
        // garantisce corrispondenza 1:1 dei pixel fisici anche a scale frazionarie (75%, 125%)
        let px0 = (ax * scala).round() as i32;
        let py0 = (ay * scala).round() as i32;
        let px1 = ((ax + w) * scala).round() as i32;
        let py1 = ((ay + h) * scala).round() as i32;
        let (pw, ph) = ((px1 - px0).max(2) as u32, (py1 - py0).max(2) as u32);
        let win = ui.window().size();
        let (win_pw, win_ph) = (win.width.max(1), win.height.max(1));
        let dati = ui.global::<Dati>();
        let bg = ui.global::<Stile>().get_bg();
        let opacita = dati.get_opacita_foto();
        let bag_buf = dati.get_bagliori().to_rgba8();
        let vet_buf = dati.get_vetro().to_rgba8();
        let chiave = ChiaveFondo {
            px0,
            py0,
            pw,
            ph,
            win_pw,
            win_ph,
            bg: bg.as_argb_encoded(),
            opacita: opacita.to_bits(),
            bagliori: impronta(bag_buf.as_ref()),
            vetro: impronta(vet_buf.as_ref()),
        };
        let fmt = self.formato();
        let mut g = self.grande.borrow_mut();
        if g.fondo.as_ref().is_none_or(|f| f.chiave != chiave) {
            let pixel = componi_fondo(px0, py0, pw, ph, win_pw, win_ph, bg, opacita, bag_buf.as_ref(), vet_buf.as_ref());
            g.fondo = Some(FondoArea { chiave, pixel });
        }
        let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
        let scelta = scelta_intervallo(g.vista, n);
        let mut opz = gg::Opzioni::grande(g.tendenza, g.pb, g.dnf);
        opz.scala_y = Some(dy);
        let disegno = {
            let g_ref = &mut *g;
            let serie: Vec<Serie<'_>> = g_ref
                .righe
                .iter()
                .zip(&g_ref.serie)
                .map(|(r, s)| Serie { nome: &s.name, vals: &s.vals, lines: &s.lines, pb: &s.pb, mostra: r.metriche, stile: r.stile, media: s.mean })
                .collect();
            let car = g_ref.carattere.as_ref().and_then(|c| c.1.as_ref());
            let testo = Testo { carattere: car, px: testo_px - 0.67 };
            let sfondo = g_ref.fondo.as_ref().map_or(&[][..], |f| f.pixel.as_slice());
            g_ref.tela.disegna_opaco(&serie, d, w, h, (pw, ph), scala, sfondo, opz, &colori, &testo, lang, &fmt)
        };
        g.mappa = disegno.mappa;
        drop(g);
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("grafico grande: {:.1} ms", disegno.ms);
        }
        gr.set_scelta_intervallo(scelta);
        gr.set_immagine(slint::Image::from_rgb8(disegno.immagine));
        if let Some(nuovo) = aggiorna_scritte(&gr.get_scritte(), disegno.scritte) {
            gr.set_scritte(nuovo);
        }
        gr.set_vuoto(if n == 0 { testi(lang, "Nessun tempo da mostrare", "No times to display") } else { "".into() });
        gr.set_in_moto(in_moto);
        if !in_moto {
            gr.set_giro(gr.get_giro().wrapping_add(1));
        }
    }

    /// Statistiche e istogramma dopo `ms` millisecondi (`STAT_DOPO_MS` quando zoom e
    /// trascinamento finiscono: la tabella non lampeggia e non rallenta il movimento).
    fn grande_stat_presto(&self, ms: u64) {
        let me = self.me.clone();
        let g = self.grande.borrow();
        g.stat_timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(ms), move || {
            if let Some(app) = me.upgrade() {
                app.grande_stat();
            }
        });
    }

    fn grande_stat(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.grande_aperto() {
            return;
        }
        let gr = ui.global::<Grande>();
        {
            // a metà di un trascinamento si aspetta che il mouse lasci il grafico
            let mut g = self.grande.borrow_mut();
            if g.passo.running() && g.premuto.is_some() {
                g.stat_vecchie = true;
                return;
            }
        }
        let (ids, n, vista) = {
            let g = self.grande.borrow();
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            (g.righe.iter().skip(1).map(|r| r.id.clone()).collect::<Vec<_>>(), n, g.vista.unwrap_or_else(|| gg::vista_intera(n)))
        };
        let (i0, i1) = gg::visibili(vista, n);
        let (from, to) = (i0.max(0) as usize, i1.max(0) as usize);
        let inizio = Instant::now();
        let (stat, isto) = {
            let core = self.core.borrow();
            (core.chart_stats(&ids, from, to), core.chart_histogram(&ids, from, to))
        };
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("statistiche del grafico grande: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
        // solo con lo zoom: "Solve 2.365–3.364"
        let lang = self.lang.get();
        let zoom = if stat.whole || stat.range.is_empty() || n == 0 {
            String::new()
        } else {
            let ultima = to.min(n - 1);
            format!("{} {}–{}", if lang == Lang::It { "Solve" } else { "Solves" }, gg::conto((from + 1) as f64, lang), gg::conto((ultima + 1) as f64, lang))
        };
        gr.set_intervallo(zoom.into());
        let sola = stat.columns.len() <= 1;
        gr.set_riepilogo(sola);
        if sola {
            // il riquadro del bozzetto: conti, tempi, medie migliori, medie
            gr.set_stat_titolo(
                match (stat.whole, lang == Lang::It) {
                    (true, true) => "TUTTA LA SESSIONE",
                    (true, false) => "WHOLE SESSION",
                    (false, true) => "INTERVALLO VISIBILE",
                    (false, false) => "VISIBLE RANGE",
                }
                .into(),
            );
            let r = riepilogo(&stat, lang);
            gr.set_conti(modello(r.conti));
            gr.set_tempi(modello(r.tempi));
            gr.set_medie_migliori(modello(r.migliori));
            gr.set_medie(modello(r.medie));
            gr.set_altre(modello(r.altre));
            gr.set_t_tempi(r.t_tempi.into());
        } else {
            gr.set_stat_titolo(stat.title.to_uppercase().into());
        }
        gr.set_stat_colonne(modello(stat.columns.iter().map(|c| c.name.as_str().into()).collect()));
        // la colonna delle etichette è larga quanto la più lunga
        let (px, _) = self.grande_carattere(&ui);
        let larga = {
            let g = self.grande.borrow();
            let t = Testo { carattere: g.carattere.as_ref().and_then(|c| c.1.as_ref()), px: px - 1.33 };
            stat.rows.iter().map(|r| t.w(&r.label)).fold(0.0, f64::max)
        };
        gr.set_stat_etichette_w((larga * 1.08 + 18.0) as f32);
        gr.set_stat_righe(modello(
            stat.rows
                .iter()
                .map(|r| RigaStat {
                    etichetta: r.label.as_str().into(),
                    titolo: r.head,
                    forte: r.strong,
                    celle: modello(r.cells.iter().map(|c| c.as_str().into()).collect()),
                })
                .collect(),
        ));
        self.grande.borrow_mut().isto = Some(isto);
        self.grande_isto_disegna();
    }

    pub fn grande_isto_disegna(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.grande_aperto() {
            return;
        }
        let gr = ui.global::<Grande>();
        let (w, h) = (gr.get_isto_w() as f64, gr.get_isto_h() as f64);
        if w < 20.0 || h < 20.0 {
            return;
        }
        let (px, _) = self.grande_carattere(&ui);
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let scala = ui.window().scale_factor() as f64;
        let mut g = self.grande.borrow_mut();
        let Some(isto) = g.isto.as_ref() else { return };
        let car = g.carattere.as_ref().and_then(|c| c.1.as_ref());
        // con una sessione sola media e mediana stanno nel titolo del riquadro
        let sola = isto.series.len() <= 1;
        let voci: Vec<crate::VoceIsto> = if sola {
            isto.markers
                .iter()
                .map(|m| crate::VoceIsto { testo: m.text.as_str().into(), colore: if m.kind == "mean" { colori.testo.with_alpha(0.85) } else { colori.record } })
                .collect()
        } else {
            Vec::new()
        };
        gr.set_isto_legenda(modello(voci));
        let d = gg::istogramma(isto, w, h, scala, &colori, &Testo { carattere: car, px: px - 1.33 }, lang, !sola);
        g.isto_geo = (d.x, d.y, d.w, d.h, d.classi);
        drop(g);
        gr.set_isto(grafico::immagine(d.immagine));
        gr.set_isto_scritte(scritte(d.scritte));
        gr.set_isto_vuoto(if d.classi == 0 { testi(lang, "Nessun dato", "No data") } else { "".into() });
        gr.set_isto_giro(gr.get_isto_giro().wrapping_add(1));
    }

    // -- gesti -----------------------------------------------------------------------------

    /// Una vista nuova scelta (rotellina, pulsanti, doppio clic): il grafico ci scivola sopra;
    /// con `subito` (trascinamento) la vista mostrata la segue senza ritardo.
    fn grande_vista(&self, nuova: Option<(f64, f64)>, subito: bool) {
        let cambiata = {
            let mut g = self.grande.borrow_mut();
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            let nuova = nuova.and_then(|v| gg::limita(v, n));
            let cambiata = nuova != g.vista;
            g.vista = nuova;
            if subito {
                g.mostrata = Some(nuova.unwrap_or_else(|| gg::vista_intera(n)));
            } else {
                g.tau = TAU_VISTA;
            }
            if cambiata {
                g.stat_vecchie = true;
            }
            cambiata
        };
        if cambiata {
            self.grande_chiedi();
        }
    }

    fn grande_attuale(&self) -> ((f64, f64), usize) {
        let g = self.grande.borrow();
        let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
        (g.vista.unwrap_or_else(|| gg::vista_intera(n)), n)
    }

    /// Rotellina: zoom intorno al mouse (`wheelEvent`; uno scatto = 0,8 della vista). Gli scatti
    /// si sommano sul traguardo e il grafico ci arriva scivolando; il punto sotto il mouse resta
    /// sotto il mouse.
    pub fn grafico_rotella(&self, mx: f32, delta: f32) {
        let ((t0, t1), n) = self.grande_attuale();
        if n < 2 || delta == 0.0 {
            return;
        }
        let (m, (d0, d1)) = {
            let g = self.grande.borrow();
            (g.mappa, g.mostrata.unwrap_or((t0, t1)))
        };
        let passi = delta as f64 / 60.0;
        let frac = ((mx as f64 - m.x) / m.w.max(1.0)).clamp(0.0, 1.0);
        // il punto sotto il mouse in quello che si vede adesso, la misura dal traguardo
        let centro = d0 + frac * (d1 - d0);
        let span = (t1 - t0) * 0.8f64.powf(passi);
        let nuova = (centro - frac * span, centro - frac * span + span);
        let premuto = {
            // durante un trascinamento il prossimo movimento parte dalla nuova scala
            let mut g = self.grande.borrow_mut();
            if let Some(p) = g.premuto.as_mut() {
                p.0 = mx as f64;
                p.1 = nuova;
                g.trascina = true;
            }
            g.premuto.is_some()
        };
        self.grande_vista(Some(nuova), premuto);
    }

    /// Il clic afferra il grafico dov'è: un'animazione o un'inerzia in corso si fermano lì.
    pub fn grafico_premi(&self, mx: f32) {
        let (meta, n) = self.grande_attuale();
        let mut g = self.grande.borrow_mut();
        let v = g.mostrata.unwrap_or(meta);
        let vista = gg::limita(v, n);
        if vista != g.vista {
            g.vista = vista;
            g.stat_vecchie = true;
        }
        g.premuto = Some((mx as f64, v));
        g.trascina = false;
        g.tracce.clear();
    }

    pub fn grafico_muovi(&self, mx: f32) {
        let nuova = {
            let mut g = self.grande.borrow_mut();
            let Some((px, (x0, x1))) = g.premuto else { return };
            let dx = mx as f64 - px;
            if dx.abs() > 4.0 {
                g.trascina = true;
            }
            if !g.trascina {
                return;
            }
            let shift = -dx / g.mappa.w.max(1.0) * (x1 - x0);
            // gli ultimi 100 ms di movimento danno la velocità quando si lascia andare
            let adesso = Instant::now();
            g.tracce.retain(|(t, _)| adesso.duration_since(*t) < Duration::from_millis(100));
            g.tracce.push((adesso, x0 + shift));
            (x0 + shift, x1 + shift)
        };
        self.grande_vista(Some(nuova), true);
    }

    /// Fine del clic: senza trascinamento apre la solve sotto il mouse (della sessione aperta);
    /// dopo un trascinamento veloce il grafico continua a scorrere e rallenta.
    pub fn grafico_rilascia(&self, mx: f32, my: f32) {
        let lento = self.grande_lentezza();
        let (indice, muovi) = {
            let mut g = self.grande.borrow_mut();
            let cliccato = g.premuto.take().is_some() && !g.trascina;
            let trascinato = g.trascina;
            g.trascina = false;
            let n0 = g.serie.first().map_or(0, |s| s.vals.len());
            let adesso = Instant::now();
            // la velocità del trascinamento, se il mouse si muoveva ancora quando è stato lasciato
            let tracce = std::mem::take(&mut g.tracce);
            let velocita = match (tracce.first(), tracce.last()) {
                (Some(a), Some(b)) if trascinato && lento > 0.0 && adesso.duration_since(b.0) < Duration::from_millis(50) => {
                    let dt = b.0.duration_since(a.0).as_secs_f64();
                    if dt > 0.01 { (b.1 - a.1) / dt } else { 0.0 }
                }
                _ => 0.0,
            };
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            if let Some((x0, x1)) = g.vista.filter(|v| (velocita / (v.1 - v.0).max(1e-9) * g.mappa.w).abs() >= SPINTA_MINIMA) {
                // il traguardo dell'inerzia: dove si ferma scivolando con la curva di `TAU_SPINTA`
                let strada = velocita * TAU_SPINTA * lento;
                g.vista = gg::limita((x0 + strada, x1 + strada), n);
                g.tau = TAU_SPINTA;
                g.stat_vecchie = true;
            }
            (if cliccato { g.mappa.indice(mx as f64, my as f64).filter(|i| *i < n0) } else { None }, trascinato)
        };
        // l'ultimo passo (anche senza inerzia) chiede le statistiche della vista raggiunta
        if muovi {
            self.grande_chiedi();
        }
        if let Some(i) = indice {
            self.chiudi_grafico();
            self.mostra_solve(i);
        }
    }

    pub fn grafico_tutto(&self) {
        self.grande_vista(None, false);
    }

    pub fn grafico_ultime(&self, k: i32) {
        let (_, n) = self.grande_attuale();
        if n > 0 {
            let i0 = n.saturating_sub(k.max(1) as usize);
            self.grande_vista(Some((i0 as f64 - 0.5, n as f64 - 0.5)), false);
        }
    }

    pub fn grafico_tendenza(&self) {
        let on = {
            let mut g = self.grande.borrow_mut();
            g.tendenza = !g.tendenza;
            g.tendenza
        };
        let _ = self.core.borrow_mut().set_setting("chart_trend", json!(on));
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Grande>().set_tendenza(on);
        }
        self.grande_disegna();
    }

    /// Accende o spegne una serie: di una riga, o di tutte con `riga` negativa (la legenda del
    /// grafico grande, che segue la prima riga).
    pub fn grafico_metrica(&self, riga: i32, m: i32) {
        let salva = {
            let mut g = self.grande.borrow_mut();
            let m = m.max(0) as usize;
            if m >= METRICHE.len() || g.righe.is_empty() {
                return;
            }
            if riga < 0 {
                let on = !g.righe[0].metriche[m];
                for r in &mut g.righe {
                    r.metriche[m] = on;
                }
            } else {
                let Some(r) = g.righe.get_mut(riga as usize) else { return };
                r.metriche[m] = !r.metriche[m];
            }
            (riga <= 0).then(|| METRICHE.iter().zip(g.righe[0].metriche).filter(|(_, on)| *on).map(|(m, _)| json!(m)).collect::<Vec<_>>())
        };
        if let Some(scelte) = salva {
            let _ = self.core.borrow_mut().set_setting("chart_metrics", json!(scelte));
        }
        self.grande_carica();
    }

    /// Record (`pb`) o DNF mostrati sì / no.
    pub fn grafico_segni(&self, pb: bool) {
        let on = {
            let mut g = self.grande.borrow_mut();
            let v = if pb { &mut g.pb } else { &mut g.dnf };
            *v = !*v;
            *v
        };
        if let Some(ui) = self.ui.upgrade() {
            let gr = ui.global::<Grande>();
            if pb {
                gr.set_pb(on);
            } else {
                gr.set_dnf(on);
            }
        }
        self.grande_disegna();
    }

    pub fn grafico_scegli_sessione(&self, riga: i32, id: &str) {
        {
            let mut g = self.grande.borrow_mut();
            let Some(r) = g.righe.get_mut(riga.max(0) as usize).filter(|_| riga > 0) else { return };
            r.id = id.to_owned();
        }
        self.grande_carica();
    }

    pub fn grafico_togli(&self, riga: i32) {
        {
            let mut g = self.grande.borrow_mut();
            if riga <= 0 || riga as usize >= g.righe.len() {
                return;
            }
            g.righe.remove(riga as usize);
        }
        self.grande_carica();
    }

    /// Una sessione a confronto (`_add_compare`): la più recente dello stesso evento non ancora
    /// mostrata, con le stesse serie della prima riga.
    pub fn grafico_aggiungi(&self) {
        let altre = self.core.borrow().chart_others();
        {
            let mut g = self.grande.borrow_mut();
            if altre.is_empty() || g.righe.len() > CONFRONTI {
                return;
            }
            let usate: Vec<&str> = g.righe.iter().map(|r| r.id.as_str()).collect();
            let evento = g.serie.first().map(|s| s.event.clone()).unwrap_or_default();
            let stesso: Vec<_> = altre.iter().filter(|s| s.event == evento && !usate.contains(&s.id.as_str())).collect();
            let libere: Vec<_> = altre.iter().filter(|s| !usate.contains(&s.id.as_str())).collect();
            let gruppo = if !stesso.is_empty() { stesso } else if !libere.is_empty() { libere } else { altre.iter().collect() };
            let Some(scelta) = gruppo.into_iter().max_by_key(|s| s.used) else { return };
            let stile = (1..=CONFRONTI).find(|k| g.righe.iter().all(|r| r.stile != *k)).unwrap_or(1);
            let metriche = g.righe[0].metriche;
            g.righe.push(RigaG { id: scelta.id.clone(), stile, metriche });
        }
        self.grande_carica();
    }

    // -- mouse sopra --------------------------------------------------------------------------

    /// La solve sotto il mouse (`_draw_hover`): riga verticale, pallini e tooltip con tempo e
    /// medie di ogni sessione.
    pub fn grafico_sopra(&self, mx: f32, my: f32) -> Fumetto {
        let g = self.grande.borrow();
        let m = g.mappa;
        let Some(i) = m.indice(mx as f64, my as f64) else { return Fumetto::default() };
        let colori = Colori::da(&self.colori.borrow());
        let fmt = self.formato();
        let lang = self.lang.get();
        let x = m.x_di(i as f64);
        let mut righe = Vec::new();
        let mut punti = Vec::new();
        let mut data = String::new();
        let piu = g.serie.len() > 1;
        let valore = |v: Val| if v.is_dnf() { "DNF".to_owned() } else { v.ms().map(|ms| fmt(ms as f64)).unwrap_or_default() };
        for (r, s) in g.righe.iter().zip(&g.serie) {
            let Some(v) = s.vals.get(i).copied() else { continue };
            if piu {
                righe.push(RigaFumetto { testata: true, etichetta: s.name.as_str().into(), ..Default::default() });
            }
            if data.is_empty() {
                if let Some(t) = s.dates.get(i).and_then(|ms| Local.timestamp_millis_opt(*ms).single()) {
                    data = format!("{} {} {}, {:02}:{:02}", t.day(), months_short(lang)[t.month0() as usize], t.year(), t.hour(), t.minute());
                }
            }
            let pb = |m: usize| s.pb.iter().find(|(n, _)| n == METRICHE[m]).is_some_and(|(_, v)| v.contains(&i));
            let record = pb(0);
            let pb_sessione = format!("  {}", gg::parola(lang, "PB sessione"));
            let piu2 = if s.plus2.get(i).copied().unwrap_or(false) && v.is_time() { "+" } else { "" };
            righe.push(RigaFumetto {
                colore: gg::colore_metrica(&colori, 0),
                segno: true,
                etichetta: gg::parola(lang, "tempo").into(),
                valore: format!("{}{piu2}{}", valore(v), if record { pb_sessione.as_str() } else { "" }).into(),
                testata: false,
            });
            if r.metriche[0] {
                if let Some(ms) = v.ms().filter(|ms| (*ms as f64) <= m.alto) {
                    punti.push(PuntoSopra { x: x as f32, y: m.y_di(ms as f64) as f32, r: 4.5, colore: if record { colori.record } else { colori.testo } });
                }
            }
            for k in 1..5 {
                let Some(a) = s.lines.iter().find(|(n, _)| n == METRICHE[k]).and_then(|(_, l)| l.get(i).copied()) else { continue };
                if a.is_none() {
                    continue;
                }
                righe.push(RigaFumetto {
                    colore: gg::colore_metrica(&colori, k),
                    segno: true,
                    etichetta: METRICHE[k].into(),
                    valore: format!("{}{}", valore(a), if pb(k) { pb_sessione.as_str() } else { "" }).into(),
                    testata: false,
                });
                if r.metriche[k] {
                    if let Some(ms) = a.ms() {
                        punti.push(PuntoSopra { x: x as f32, y: m.y_di((ms as f64).min(m.alto)) as f32, r: 3.6, colore: gg::colore_metrica(&colori, k) });
                    }
                }
            }
        }
        let titolo = if data.is_empty() { format!("Solve {}", i + 1) } else { format!("Solve {}  ·  {data}", i + 1) };
        Fumetto {
            visibile: true,
            x: x as f32,
            y: my,
            fascia_x: (x - 0.5) as f32,
            fascia_y: m.y as f32,
            fascia_w: 1.0,
            fascia_h: m.h as f32,
            fascia: colori.testo.with_alpha(0.25),
            titolo: titolo.into(),
            righe: modello(righe),
            punti: modello(punti),
            ..Default::default()
        }
    }

    /// La classe dell'istogramma sotto il mouse: fascia chiara e quante solve per sessione.
    pub fn grafico_isto_sopra(&self, mx: f32, my: f32) -> Fumetto {
        let g = self.grande.borrow();
        let (x, y, w, h, nb) = g.isto_geo;
        let Some(isto) = g.isto.as_ref() else { return Fumetto::default() };
        let (mx, myf) = (mx as f64, my as f64);
        if nb == 0 || mx < x || mx > x + w || myf < y - 10.0 || myf > y + h + 10.0 {
            return Fumetto::default();
        }
        let slot = w / nb as f64;
        let k = (((mx - x) / slot) as usize).min(nb - 1);
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let decimali = if self.core.borrow().settings().bool("pct_decimals") { 2 } else { 0 };
        let righe = isto
            .series
            .iter()
            .enumerate()
            .map(|(gi, s)| {
                let c = s.counts.get(k).copied().unwrap_or(0);
                let pct = if s.n > 0 { c as f64 / s.n as f64 * 100.0 } else { 0.0 };
                RigaFumetto {
                    colore: if gi == 0 { colori.accento } else { colori.tavolozza[gi % 5] },
                    segno: true,
                    etichetta: s.name.as_str().into(),
                    valore: format!("{}  ({})", grafico::scritta_conto(c as f64, lang), format_pct(Some(pct), false, true, decimali)).into(),
                    testata: false,
                }
            })
            .collect();
        Fumetto {
            visibile: true,
            x: (x + slot * (k as f64 + 0.5)) as f32,
            y: my,
            fascia_x: (x + slot * k as f64) as f32,
            fascia_y: y as f32,
            fascia_w: slot as f32,
            fascia_h: h as f32,
            fascia: colori.testo.with_alpha(0.05),
            titolo: isto.bins.get(k).cloned().unwrap_or_default().into(),
            righe: modello(righe),
            punti: modello(Vec::new()),
            ..Default::default()
        }
    }
}
