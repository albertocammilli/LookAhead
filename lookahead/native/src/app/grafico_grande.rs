//! Il grafico grande nella finestra (`ChartWindow` incorporata e `MainWindow.open_chart` /
//! `_return_to_timer` / `set_view_fullscreen` dell'app Python): apertura, serie e sessioni a
//! confronto, zoom con la rotellina, trascinamento, clic su una solve, statistiche
//! dell'intervallo visibile e distribuzione, schermo intero (F11) e ritorno al timer (Esc).
//!
//! Novità rispetto all'app Python (richiesta dell'utente): `large_view_fullscreen` apre la vista
//! già a schermo intero. Ridisegno del 18 novembre 2026: la legenda accende e spegne le serie di
//! tutte le sessioni insieme (anche record e DNF), l'intervallo è una scelta sola (ultime 100,
//! ultime 1000, tutte) e la scritta delle solve visibili compare solo con lo zoom.

use chrono::{Datelike, Local, TimeZone, Timelike};
use la_app::core::{FullSeries, Histogram};
use la_core::analysis::months_short;
use la_core::model::Lang;
use la_core::timefmt::{format_pct, format_value};
use la_core::value::Val;
use serde_json::json;
use slint::{ComponentHandle, ModelRc, VecModel};

use super::App;
use crate::grafico::{self, Colori};
use crate::grafico_grande::{self as gg, Mappa, METRICHE, Scritta, Serie, Testo};
use crate::tempo::Carattere;
use crate::{Dati, Fumetto, Grande, PuntoSopra, RigaFumetto, RigaSerie, RigaStat, Tema, Voce};

/// Al massimo tre sessioni a confronto (`COMPARE_MAX`).
const CONFRONTI: usize = 3;

struct RigaG {
    id: String,
    stile: usize,
    metriche: [bool; 5],
}

/// Lo stato della vista aperta.
#[derive(Default)]
pub(super) struct GraficoGrande {
    righe: Vec<RigaG>,
    /// I dati di ogni riga, nello stesso ordine.
    serie: Vec<FullSeries>,
    vista: Option<(f64, f64)>,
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
    stat_timer: slint::Timer,
}

pub(super) fn modello<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub(super) fn scritte(v: Vec<Scritta>) -> ModelRc<crate::Scritta> {
    modello(
        v.into_iter()
            .map(|s| crate::Scritta {
                x: s.x as f32,
                y: s.y as f32,
                w: s.w as f32,
                h: s.h as f32,
                testo: s.testo.into(),
                colore: s.colore,
                fondo: s.fondo,
                allinea: s.allinea,
            })
            .collect(),
    )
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
        gr.set_schermo_intero(ui.window().is_fullscreen());
        gr.set_pb(true);
        gr.set_dnf(true);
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
            g.serie.clear();
            g.isto = None;
            g.era_intero
        };
        if ui.window().is_fullscreen() != era {
            ui.window().set_fullscreen(era);
        }
        let gr = ui.global::<Grande>();
        gr.set_immagine(slint::Image::default());
        gr.set_isto(slint::Image::default());
        ui.global::<Dati>().set_vista("timer".into());
        // la tendenza può essere cambiata: il grafico piccolo la usa
        self.grafico();
        ui.invoke_riprendi_tasti();
    }

    /// Schermo intero sì / no (F11 e il pulsante).
    pub fn grafico_schermo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let on = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(on);
        ui.global::<Grande>().set_schermo_intero(on);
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
        gr.set_t_schermo(testi(lang, "Schermo intero (F11)", "Full screen (F11)"));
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
        let famiglia = ui.global::<Tema>().get_font().to_string();
        let mut g = self.grande.borrow_mut();
        if g.carattere.as_ref().is_none_or(|(f, _)| *f != famiglia) {
            g.carattere = Some((famiglia.clone(), Carattere::trova(&famiglia, 400.0)));
        }
        (ui.global::<Tema>().get_testo_size(), g.carattere.as_ref().is_some_and(|c| c.1.is_some()))
    }

    fn formato(&self) -> impl Fn(f64) -> String + use<> {
        let (millis, sep) = {
            let core = self.core.borrow();
            (core.settings().bool("millis"), core.settings().str("decimal_sep").to_owned())
        };
        move |v: f64| format_value(Val::time(v.round() as i64), millis, &sep)
    }

    /// Disegna il grafico con la vista attuale (`_paint_full`).
    pub fn grande_disegna(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.grande_aperto() {
            return;
        }
        let gr = ui.global::<Grande>();
        let (w, h) = (gr.get_area_w() as f64, gr.get_area_h() as f64);
        if w < 20.0 || h < 20.0 {
            return;
        }
        let (testo_px, _) = self.grande_carattere(&ui);
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let scala = ui.window().scale_factor() as f64;
        let fmt = self.formato();
        let mut g = self.grande.borrow_mut();
        let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
        let vista = g.vista.unwrap_or_else(|| gg::vista_intera(n));
        let scelta = scelta_intervallo(g.vista, n);
        let opz = gg::Opzioni::grande(g.tendenza, g.pb, g.dnf);
        let disegno = {
            let serie: Vec<Serie> = g
                .righe
                .iter()
                .zip(&g.serie)
                .map(|(r, s)| Serie { nome: &s.name, vals: &s.vals, lines: &s.lines, pb: &s.pb, mostra: r.metriche, stile: r.stile, media: s.mean })
                .collect();
            let car = g.carattere.as_ref().and_then(|c| c.1.as_ref());
            let testo = Testo { carattere: car, px: testo_px - 0.67 };
            gg::disegna(&serie, vista, w, h, scala, opz, &colori, &testo, lang, &fmt)
        };
        g.mappa = disegno.mappa;
        drop(g);
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("grafico grande: {:.1} ms", disegno.ms);
        }
        gr.set_scelta_intervallo(scelta);
        gr.set_immagine(slint::Image::from_rgba8(disegno.immagine));
        gr.set_scritte(scritte(disegno.scritte));
        gr.set_vuoto(if n == 0 { testi(lang, "Nessun tempo da mostrare", "No times to display") } else { "".into() });
        gr.set_giro(gr.get_giro().wrapping_add(1));
    }

    /// Statistiche e istogramma dopo `ms` millisecondi (60 durante zoom e trascinamento: la
    /// tabella non lampeggia e non rallenta il movimento).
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
        let (ids, n, vista) = {
            let g = self.grande.borrow();
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            (g.righe.iter().skip(1).map(|r| r.id.clone()).collect::<Vec<_>>(), n, g.vista.unwrap_or_else(|| gg::vista_intera(n)))
        };
        let (i0, i1) = gg::visibili(vista, n);
        let (from, to) = (i0.max(0) as usize, i1.max(0) as usize);
        let (stat, isto) = {
            let core = self.core.borrow();
            (core.chart_stats(&ids, from, to), core.chart_histogram(&ids, from, to))
        };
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
        gr.set_isto(slint::Image::from_rgba8(d.immagine));
        gr.set_isto_scritte(scritte(d.scritte));
        gr.set_isto_vuoto(if d.classi == 0 { testi(lang, "Nessun dato", "No data") } else { "".into() });
        gr.set_isto_giro(gr.get_isto_giro().wrapping_add(1));
    }

    // -- gesti -----------------------------------------------------------------------------

    fn grande_vista(&self, nuova: Option<(f64, f64)>) {
        let cambiata = {
            let mut g = self.grande.borrow_mut();
            let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
            let nuova = nuova.and_then(|v| gg::limita(v, n));
            let cambiata = nuova != g.vista;
            g.vista = nuova;
            cambiata
        };
        if cambiata {
            self.grande_disegna();
            self.grande_stat_presto(60);
        }
    }

    fn grande_attuale(&self) -> ((f64, f64), usize) {
        let g = self.grande.borrow();
        let n = g.serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
        (g.vista.unwrap_or_else(|| gg::vista_intera(n)), n)
    }

    /// Rotellina: zoom intorno al mouse (`wheelEvent`; uno scatto = 0,8 della vista).
    pub fn grafico_rotella(&self, mx: f32, delta: f32) {
        let ((x0, x1), n) = self.grande_attuale();
        if n < 2 || delta == 0.0 {
            return;
        }
        let m = self.grande.borrow().mappa;
        let passi = delta as f64 / 60.0;
        let frac = ((mx as f64 - m.x) / m.w.max(1.0)).clamp(0.0, 1.0);
        let centro = x0 + frac * (x1 - x0);
        let span = (x1 - x0) * 0.8f64.powf(passi);
        let nuova = (centro - frac * span, centro - frac * span + span);
        {
            // durante un trascinamento il prossimo movimento parte dalla nuova scala
            let mut g = self.grande.borrow_mut();
            if let Some(p) = g.premuto.as_mut() {
                p.0 = mx as f64;
                p.1 = nuova;
                g.trascina = true;
            }
        }
        self.grande_vista(Some(nuova));
    }

    pub fn grafico_premi(&self, mx: f32) {
        let (v, _) = self.grande_attuale();
        let mut g = self.grande.borrow_mut();
        g.premuto = Some((mx as f64, v));
        g.trascina = false;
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
            (x0 + shift, x1 + shift)
        };
        self.grande_vista(Some(nuova));
    }

    /// Fine del clic: senza trascinamento apre la solve sotto il mouse (della sessione aperta).
    pub fn grafico_rilascia(&self, mx: f32, my: f32) {
        let indice = {
            let mut g = self.grande.borrow_mut();
            let cliccato = g.premuto.take().is_some() && !g.trascina;
            g.trascina = false;
            let n0 = g.serie.first().map_or(0, |s| s.vals.len());
            if cliccato { g.mappa.indice(mx as f64, my as f64).filter(|i| *i < n0) } else { None }
        };
        if let Some(i) = indice {
            self.chiudi_grafico();
            self.mostra_solve(i);
        }
    }

    pub fn grafico_tutto(&self) {
        self.grande_vista(None);
    }

    pub fn grafico_ultime(&self, k: i32) {
        let (_, n) = self.grande_attuale();
        if n > 0 {
            let i0 = n.saturating_sub(k.max(1) as usize);
            self.grande_vista(Some((i0 as f64 - 0.5, n as f64 - 0.5)));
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
            let piu2 = if s.plus2.get(i).copied().unwrap_or(false) && v.is_time() { "+" } else { "" };
            righe.push(RigaFumetto {
                colore: gg::colore_metrica(&colori, 0),
                segno: true,
                etichetta: gg::parola(lang, "tempo").into(),
                valore: format!("{}{piu2}{}", valore(v), if record { "  PB" } else { "" }).into(),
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
                    valore: format!("{}{}", valore(a), if pb(k) { "  PB" } else { "" }).into(),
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
