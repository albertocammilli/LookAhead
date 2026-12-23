//! Le Statistiche nella finestra principale (`ui/statistiche.slint`): barra laterale a due
//! sezioni (Panoramica per tutti gli eventi: Riepilogo, Attività, Tutti i record; ed evento
//! scelto: Record, Andamento, Confronto, Analisi).
//!
//! I grafici, per numero:
//! 0 storico del record, 1 progressione per periodo, 2 progressi solve dopo solve,
//! 3 distribuzione per anno, 4 distribuzione del confronto, 5 calendario dell'attività,
//! 6 solve per giorno della settimana, 7 solve per ora, 8 rendimento per giorno,
//! 9 rendimento per ora, 10 attività nel periodo del Riepilogo.

use std::rc::Rc;

use chrono::{Datelike, Local, NaiveDate};
use la_app::core::profile::TimePoint;
use la_app::core::{
    ActivityView, Bars, CompareView, HistView, InsightsView, PeriodPoint, ProfileHead, RangeSpec, RangeView, RecordsView, SummaryView, TrendView,
};
use la_core::analysis::{months, months_short, weekday_short};
use la_core::model::Lang;
use la_core::timefmt::format_value;
use la_core::value::Val;
use serde_json::json;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::App;
use super::grafico_grande::{modello, scritte, testi};
use crate::grafici::{self, DisegnoB, DisegnoP, DisegnoT, GeoCalendario, SerieT};
use crate::grafico::{self, Colori};
use crate::grafico_grande::{self as gg, GruppoIsto, Mappa, Scritta, SegnoIsto, Serie, Testo};
use crate::tempo::Carattere;
use crate::{
    CellaP, ConfrontoS, Dati, Fumetto, GiornoC, GraficoP, GruppoAnalisi, MetricaS, PuntoSopra, RigaAnalisi, RigaFumetto, RigaP, RiquadroP, Statistiche, SubXS, TabellaP, Voce,
};

pub const GRAFICI: usize = 11;
const STORICO: usize = 0;
const PROGRESSIONE: usize = 1;
const PROGRESSI: usize = 2;
const ISTO_ANNI: usize = 3;
const CONFRONTO: usize = 4;
const CALENDARIO: usize = 5;
const SETTIMANA: usize = 6;
const ORE: usize = 7;
const REND_SETTIMANA: usize = 8;
const REND_ORE: usize = 9;
const SUM_ATTIVITA: usize = 10;

/// Le statistiche dei record (`PB_KINDS`), nell'ordine dei riquadri.
const RECORD: [&str; 7] = ["single", "mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"];

/// Quello che serve al mouse per ogni grafico disegnato.
#[derive(Default)]
enum Geo {
    #[default]
    Niente,
    Tempo(DisegnoT, Vec<(Color, String, Vec<TimePoint>)>),
    Progressione(DisegnoP, Vec<PeriodPoint>),
    Barre(DisegnoB, Bars, bool),
    Isto((f64, f64, f64, f64, usize), HistView, Vec<Color>),
    Rotolo(Mappa),
    Calendario(GeoCalendario),
}

/// Le solve dell'evento in fila per il grafico "solve dopo solve".
#[derive(Default)]
struct Rotolo {
    vals: Vec<Val>,
    lines: Vec<(String, Vec<Val>)>,
    pb: Vec<(String, Vec<usize>)>,
    dates: Vec<i64>,
    nome: String,
    /// Le solve dell'evento prima del periodo dell'Andamento (per i numeri veri).
    primo: usize,
}

/// Lo stato della vista aperta.
#[derive(Default)]
pub(super) struct StatoStatistiche {
    pagina: String,
    evento: String,
    // riepilogo
    sum_periodo: String,
    sum_inizio: String,
    summary: Option<SummaryView>,
    // record
    record: String,
    records: Option<RecordsView>,
    // andamento
    gruppo: String,
    /// I giorni dell'Andamento (scelta rapida o date), come i periodi del Confronto.
    periodo: RangeSpec,
    mediana: bool,
    tendenza: bool,
    /// Serie mostrate nel grafico "solve dopo solve" (tempi, ao5, ao12, ao50, ao100).
    mostra: [bool; 5],
    trend: Option<TrendView>,
    rotolo: Rotolo,
    // attività
    anno: i32,
    activity: Option<ActivityView>,
    // confronto
    cmp_modo: String,
    cmp_sessioni: [String; 2],
    periodi: [RangeSpec; 2],
    confronto: Option<CompareView>,
    cal_per: String,
    cal_mese: (i32, u32),
    // analisi (insights)
    insights: Option<InsightsView>,
    // grafici e finestra
    misure: [(f64, f64); GRAFICI],
    geo: Vec<Geo>,
    head: Option<ProfileHead>,
    grafici: Option<Rc<VecModel<GraficoP>>>,
    era_intero: bool,
    carattere: Option<(String, Option<Carattere>)>,
}

/// `ResponsiveRow._reflow`: quante colonne per `n` riquadri larghi almeno `minimo`.
pub fn colonne(n: i32, massimo: i32, minimo: f32, largo: f32) -> i32 {
    let mut count = massimo.min((((largo.max(1.0) + 12.0) / (minimo + 12.0)) as i32).max(1));
    if n > count && count > 2 && n % count == 1 {
        count -= 1;
    }
    if n > count {
        if let Some(c) = (((count - 2).max(1) + 1)..=count).rev().find(|c| n % c == 0) {
            if c > 1 {
                count = c;
            }
        }
    }
    count.max(1)
}

fn tr(lang: Lang, it: &str, en: &str) -> String {
    if lang == Lang::It { it } else { en }.to_owned()
}

/// I colori dei periodi A e B nel Confronto.
fn colori_confronto(colori: &Colori) -> [Color; 2] {
    [colori.accento, colori.tavolozza[1]]
}

fn cella(testo: &str, colore: Color, forte: bool) -> CellaP {
    CellaP { testo: testo.into(), colore, forte }
}

/// Scorcia uno scarto del core ("−1.16  (9% meglio)" -> "−1.16 · −9%"): il colore conferma già
/// il verso, senza parole in più.
fn scarto_breve(delta: &str) -> String {
    let trimmed = delta.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some((tempo, resto)) = trimmed.split_once("  (") {
        let pct = resto.split_whitespace().next().unwrap_or("").trim_end_matches(')');
        if !pct.is_empty() {
            return format!("{tempo} ({pct})");
        }
        return tempo.to_owned();
    }
    trimmed.to_owned()
}

impl App {
    pub(super) fn statistiche_aperte(&self) -> bool {
        self.ui.upgrade().is_some_and(|ui| ui.global::<Dati>().get_vista() == "statistiche")
    }

    /// Apre le Statistiche al posto delle colonne, solo a timer fermo.
    pub fn apri_statistiche(&self) {
        self.apri_statistiche_su(None);
    }

    /// Come [`apri_statistiche`](Self::apri_statistiche), ma su una pagina scelta.
    pub fn apri_statistiche_su(&self, pagina: Option<&str>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        if self.occupato() || d.get_vista() != "timer" {
            return;
        }
        let inizio = std::time::Instant::now();
        let (tendenza, intero) = {
            let core = self.core.borrow();
            let s = core.settings();
            (s.bool("chart_trend"), s.bool("large_view_fullscreen"))
        };
        let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_default();
        {
            let mut p = self.statistiche.borrow_mut();
            if p.pagina.is_empty() {
                p.pagina = "summary".to_owned();
                p.sum_periodo = "month".to_owned();
                p.sum_inizio.clear();
                p.record = "single".to_owned();
                p.gruppo = "month".to_owned();
                p.periodo = RangeSpec { preset: "all".into(), ..Default::default() };
                p.mediana = false;
                p.mostra = [false, false, false, true, true];
                if p.cmp_modo.is_empty() {
                    p.cmp_modo = "period".to_owned();
                }
                p.periodi = [
                    RangeSpec { preset: "month".into(), ..Default::default() },
                    RangeSpec { preset: "prevmonth".into(), ..Default::default() },
                ];
            }
            if let Some(pagina) = pagina {
                p.pagina = pagina.to_owned();
            }
            p.evento = evento;
            p.tendenza = tendenza;
            p.era_intero = ui.window().is_fullscreen();
            p.geo = (0..GRAFICI).map(|_| Geo::Niente).collect();
            let m = Rc::new(VecModel::from(vec![GraficoP::default(); GRAFICI]));
            ui.global::<Statistiche>().set_grafici(ModelRc::from(m.clone()));
            ui.global::<Statistiche>().set_cmp_aperto(SharedString::new());
            ui.global::<Statistiche>().set_cal_per(SharedString::new());
            p.grafici = Some(m);
        }
        self.grande_testi();
        self.stat_testi();
        self.stat_intestazione();
        self.stat_carica();
        d.set_vista("statistiche".into());
        if intero && !ui.window().is_fullscreen() {
            ui.window().set_fullscreen(true);
        }
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("statistiche aperte: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
    }

    /// Torna al timer: la finestra torna com'era prima.
    pub fn chiudi_statistiche(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.statistiche_aperte() {
            return;
        }
        let era = {
            let mut p = self.statistiche.borrow_mut();
            p.summary = None;
            p.records = None;
            p.trend = None;
            p.activity = None;
            p.confronto = None;
            p.insights = None;
            p.rotolo = Rotolo::default();
            p.geo.clear();
            p.grafici = None;
            p.era_intero
        };
        if ui.window().is_fullscreen() != era {
            ui.window().set_fullscreen(era);
        }
        let s = ui.global::<Statistiche>();
        s.set_cmp_aperto(SharedString::new());
        s.set_cal_per(SharedString::new());
        s.set_grafici(modello(Vec::new()));
        ui.global::<Dati>().set_vista("timer".into());
        self.grafico();
        ui.invoke_riprendi_tasti();
    }

    pub fn stat_schermo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let on = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(on);
    }

    /// Esc chiude prima il riquadro del Confronto (se aperto), altrimenti torna al timer; F11
    /// schermo intero.
    pub(super) fn stat_tasto(&self, giu: bool, testo: &str, schermo: bool) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        if !self.statistiche_aperte() {
            return false;
        }
        if giu && testo == "\u{1b}" {
            let s = ui.global::<Statistiche>();
            if !s.get_cmp_aperto().is_empty() {
                s.set_cmp_aperto(SharedString::new());
                s.set_cal_per(SharedString::new());
            } else {
                self.chiudi_statistiche();
            }
        } else if giu && schermo {
            self.stat_schermo();
        }
        true
    }

    pub fn stat_pagina(&self, id: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_cmp_aperto(SharedString::new());
            ui.global::<Statistiche>().set_cal_per(SharedString::new());
        }
        if self.statistiche.borrow().pagina == id {
            return;
        }
        self.statistiche.borrow_mut().pagina = id.to_owned();
        self.stat_carica();
    }

    /// Apre le Statistiche direttamente su Confronto → Per sessione, partendo dalla sessione
    /// indicata (es. dal pulsante "Confronta" del grafico grande).
    pub fn apri_confronto_sessioni(&self, evento: &str, sessione_a: &str) {
        if self.grande_aperto() {
            self.chiudi_grafico();
        }
        {
            let mut p = self.statistiche.borrow_mut();
            p.cmp_modo = "session".to_owned();
            p.cmp_sessioni[0] = sessione_a.to_owned();
            p.cmp_sessioni[1].clear();
        }
        self.apri_statistiche_su(Some("compare"));
        if !evento.is_empty() && self.statistiche.borrow().evento != evento {
            self.stat_evento(evento);
        }
    }

    pub fn stat_evento(&self, id: &str) {
        if self.statistiche.borrow().evento == id {
            return;
        }
        {
            let mut st = self.statistiche.borrow_mut();
            st.evento = id.to_owned();
            st.cmp_sessioni = [String::new(), String::new()];
            // se siamo su una pagina di Panoramica, scegliere un evento porta subito ai suoi Record
            if matches!(st.pagina.as_str(), "summary" | "activity" | "all_records") {
                st.pagina = "records".to_owned();
            }
        }
        self.stat_intestazione();
        self.stat_carica();
    }

    /// Un clic su una riga di "Per evento" o "Tutti i record": seleziona l'evento e apre i suoi
    /// Record.
    pub fn stat_apri_evento_record(&self, id: &str) {
        if id.is_empty() {
            return;
        }
        {
            let mut st = self.statistiche.borrow_mut();
            st.evento = id.to_owned();
            st.pagina = "records".to_owned();
        }
        self.stat_intestazione();
        self.stat_carica();
    }

    // -- controlli del Riepilogo ------------------------------------------------------------------

    pub fn stat_sum_periodo(&self, id: &str) {
        {
            let mut st = self.statistiche.borrow_mut();
            if st.sum_periodo == id {
                return;
            }
            let era_corrente = st.summary.as_ref().is_none_or(|s| s.is_current);
            st.sum_periodo = id.to_owned();
            if era_corrente {
                st.sum_inizio.clear();
            }
        }
        self.stat_carica();
    }

    pub fn stat_sum_sposta(&self, verso: i32) {
        {
            let mut st = self.statistiche.borrow_mut();
            let Some(s) = st.summary.as_ref() else { return };
            if verso > 0 && !s.can_next {
                return;
            }
            st.sum_inizio = if verso < 0 { s.prev_start.clone() } else { s.next_start.clone() };
        }
        self.stat_carica();
    }

    pub fn stat_sum_oggi(&self) {
        self.statistiche.borrow_mut().sum_inizio.clear();
        self.stat_carica();
    }

    // -- controlli di Record, Andamento, Attività -------------------------------------------------

    pub fn stat_record(&self, kind: &str) {
        if !RECORD.contains(&kind) {
            return;
        }
        self.statistiche.borrow_mut().record = kind.to_owned();
        self.stat_record_scelto();
    }

    pub fn stat_gruppo(&self, id: &str) {
        self.statistiche.borrow_mut().gruppo = id.to_owned();
        self.stat_carica();
    }

    pub fn stat_anno(&self, id: &str) {
        self.statistiche.borrow_mut().anno = id.parse().unwrap_or(0);
        self.stat_carica();
    }

    pub fn stat_mediana(&self) {
        let on = {
            let mut p = self.statistiche.borrow_mut();
            p.mediana = !p.mediana;
            p.mediana
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_mediana(on);
        }
        self.stat_disegna(PROGRESSIONE);
    }

    pub fn stat_tendenza(&self) {
        let on = {
            let mut p = self.statistiche.borrow_mut();
            p.tendenza = !p.tendenza;
            p.tendenza
        };
        let _ = self.core.borrow_mut().set_setting("chart_trend", json!(on));
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_tendenza(on);
        }
        self.stat_disegna(PROGRESSIONE);
        self.stat_disegna(PROGRESSI);
    }

    pub fn stat_metrica(&self, m: i32) {
        let mostra = {
            let mut p = self.statistiche.borrow_mut();
            let Some(v) = p.mostra.get_mut(m.max(0) as usize) else { return };
            *v = !*v;
            p.mostra
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_and_mostra(modello(mostra.to_vec()));
        }
        self.stat_disegna(PROGRESSI);
    }

    // -- testi e intestazione ---------------------------------------------------------------------

    fn stat_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let p = ui.global::<Statistiche>();
        let lang = self.lang.get();
        p.set_t_titolo(testi(lang, "Statistiche", "Statistics"));
        p.set_t_torna(testi(lang, "Torna al timer", "Back to timer"));
        p.set_t_panoramica(testi(lang, "PANORAMICA", "OVERVIEW"));
        p.set_t_riepilogo(testi(lang, "Riepilogo", "Summary"));
        p.set_t_attivita(testi(lang, "Attività", "Activity"));
        p.set_t_tutti_record(testi(lang, "Tutti i record", "All Records"));
        p.set_t_record(testi(lang, "Record", "Records"));
        p.set_t_andamento(testi(lang, "Andamento", "Trends"));
        p.set_t_confronto(testi(lang, "Confronto", "Comparison"));
        p.set_t_analisi(testi(lang, "Analisi", "Insights"));
        p.set_t_evento(testi(lang, "Evento", "Event"));
        p.set_t_oggi(testi(lang, "Oggi", "Today"));
        p.set_t_nessun_dato(testi(lang, "Nessun dato", "No data"));
        p.set_t_media(testi(lang, "media", "mean"));
        p.set_t_singolo(testi(lang, "singolo", "best"));
        p.set_t_mediana(testi(lang, "mediana", "median"));
        p.set_t_tendenza(gg::parola(lang, "tendenza").into());
        p.set_and_progressione(testi(lang, "PROGRESSIONE PER PERIODO", "PROGRESSION BY PERIOD"));
        p.set_and_progressi(testi(lang, "PROGRESSI SOLVE DOPO SOLVE", "PROGRESS SOLVE BY SOLVE"));
        p.set_and_isto(testi(lang, "DISTRIBUZIONE PER ANNO", "DISTRIBUTION BY YEAR"));
        p.set_sum_att_titolo(testi(lang, "ATTIVITÀ NEL PERIODO", "ACTIVITY IN PERIOD"));
        p.set_t_settimana(testi(lang, "PER GIORNO DELLA SETTIMANA", "BY DAY OF WEEK"));
        p.set_t_ore(testi(lang, "PER ORA DEL GIORNO", "BY HOUR OF DAY"));
        p.set_t_dal(testi(lang, "dal", "from"));
        p.set_t_al(testi(lang, "al", "to"));
        p.set_t_scambia(testi(lang, "Scambia A e B", "Swap A and B"));
        p.set_t_subx(testi(lang, "SOGLIE SUB-X", "SUB-X THRESHOLDS"));
        p.set_ins_aiuto(testi(
            lang,
            "Confronto percentuale rispetto alla tua ao100 del momento (verde = più veloce, rosso = più lento). Minimo 15 solve.",
            "Percentage vs your rolling ao100 at that time (green = faster, red = slower). Minimum 15 solves.",
        ));
        let st = self.statistiche.borrow();
        p.set_mediana(st.mediana);
        p.set_tendenza(st.tendenza);
        p.set_and_mostra(modello(st.mostra.to_vec()));
    }

    /// Elenco eventi e anni disponibili.
    fn stat_intestazione(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let evento = self.statistiche.borrow().evento.clone();
        let head = self.core.borrow().profile_head(&evento);
        let p = ui.global::<Statistiche>();
        let voci: Vec<Voce> = head
            .events
            .iter()
            .map(|e| Voce {
                id: e.id.as_str().into(),
                testo: e.name.into(),
                nota: format!("{}", e.count).into(),
                evento: e.id.as_str().into(),
                attiva: true,
                scelta: e.id == head.event,
                ..Default::default()
            })
            .collect();
        p.set_eventi(modello(voci));
        p.set_evento(head.event.as_str().into());
        p.set_evento_nome(head.events.iter().find(|e| e.id == head.event).map_or("", |e| e.name).into());
        let mut anni = vec![Voce { id: "0".into(), testo: tr(lang, "Ultimi 12 mesi", "Last 12 months").into(), attiva: true, ..Default::default() }];
        anni.extend(head.years.iter().map(|y| Voce { id: y.to_string().into(), testo: y.to_string().into(), attiva: true, ..Default::default() }));
        p.set_att_anni(modello(anni));
        let mut st = self.statistiche.borrow_mut();
        st.evento = head.event.clone();
        st.head = Some(head);
    }

    fn titolo_pagina(&self, pagina: &str) -> SharedString {
        let lang = self.lang.get();
        match pagina {
            "summary" => testi(lang, "Riepilogo", "Summary"),
            "activity" => testi(lang, "Attività", "Activity"),
            "all_records" => testi(lang, "Tutti i record", "All Records"),
            "records" => testi(lang, "Record", "Records"),
            "trend" => testi(lang, "Andamento", "Trends"),
            "compare" => testi(lang, "Confronto", "Comparison"),
            "insights" => testi(lang, "Analisi", "Insights"),
            _ => SharedString::new(),
        }
    }

    // -- caricamento pagine -----------------------------------------------------------------------

    pub(super) fn stat_carica(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let (pagina, evento, sum_periodo, sum_inizio, gruppo, anno) = {
            let p = self.statistiche.borrow();
            (p.pagina.clone(), p.evento.clone(), p.sum_periodo.clone(), p.sum_inizio.clone(), p.gruppo.clone(), p.anno)
        };
        let p = ui.global::<Statistiche>();
        p.set_pagina(pagina.as_str().into());
        p.set_titolo_pagina(self.titolo_pagina(&pagina));
        let inizio = std::time::Instant::now();
        match pagina.as_str() {
            "summary" => {
                let v = self.core.borrow().profile_summary(&evento, &sum_periodo, &sum_inizio);
                self.stat_riepilogo(v);
            }
            "activity" => {
                let v = self.core.borrow().profile_activity(&evento, anno);
                self.stat_attivita(v);
            }
            "all_records" => {
                let v = self.core.borrow().profile_records(&evento);
                self.statistiche.borrow_mut().records = Some(v);
                self.stat_tutti();
            }
            "records" => {
                let v = self.core.borrow().profile_records(&evento);
                self.statistiche.borrow_mut().records = Some(v);
                self.stat_record_scelto();
            }
            "trend" => {
                let periodo = self.statistiche.borrow().periodo.clone();
                let v = self.core.borrow().profile_trend_in(&evento, &gruppo, &periodo);
                match v {
                    Ok(v) => self.stat_andamento(v),
                    Err(e) => self.avviso(e, None),
                }
            }
            "compare" => {
                let (modo, a, b, sa, sb) = {
                    let mut p = self.statistiche.borrow_mut();
                    if p.cmp_modo.is_empty() {
                        p.cmp_modo = "period".to_owned();
                    }
                    (p.cmp_modo.clone(), p.periodi[0].clone(), p.periodi[1].clone(), p.cmp_sessioni[0].clone(), p.cmp_sessioni[1].clone())
                };
                if modo == "session" {
                    match self.core.borrow().profile_compare_sessions(&evento, &sa, &sb) {
                        Ok(v) => {
                            {
                                let mut p = self.statistiche.borrow_mut();
                                p.cmp_sessioni = [v.a.preset.clone(), v.b.preset.clone()];
                            }
                            self.stat_confronto(v, true);
                        }
                        Err(e) => self.avviso(e, None),
                    }
                } else {
                    match self.core.borrow().profile_compare(&evento, &a, &b) {
                        Ok(v) => self.stat_confronto(v, false),
                        Err(e) => self.avviso(e, None),
                    }
                }
            }
            "insights" => {
                let v = self.core.borrow().profile_insights(&evento);
                self.stat_analisi(v);
            }
            _ => {}
        }
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("statistiche {pagina}: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
        let p = ui.global::<Statistiche>();
        p.set_giro(p.get_giro().wrapping_add(1));
    }

    fn tabella(&self, titolo: String, colonne: Vec<String>, righe: Vec<(String, Vec<CellaP>)>, visibili: i32) -> TabellaP {
        let px = self.stat_px();
        let prima = {
            let mut st = self.statistiche.borrow_mut();
            let car = self.stat_carattere(&mut st);
            let testo = Testo { carattere: car, px };
            let larga = righe
                .iter()
                .filter_map(|(_, r)| r.first())
                .map(|c| testo.w(c.testo.as_str()))
                .chain(colonne.first().map(|c| testo.w(c)))
                .fold(0.0, f64::max);
            (larga + 16.0).max(64.0)
        };
        TabellaP {
            titolo: titolo.into(),
            colonne: modello(colonne.into_iter().map(Into::into).collect()),
            righe: modello(righe.into_iter().map(|(id, celle)| RigaP { id: id.into(), celle: modello(celle) }).collect()),
            prima: prima as f32,
            visibili,
        }
    }

    fn stat_px(&self) -> f32 {
        self.ui.upgrade().map_or(13.0, |ui| ui.global::<crate::Stile>().get_fs_sm())
    }

    fn stat_carattere<'a>(&self, st: &'a mut StatoStatistiche) -> Option<&'a Carattere> {
        let famiglia = self.ui.upgrade().map(|ui| ui.global::<crate::Stile>().get_font().to_string()).unwrap_or_default();
        if st.carattere.as_ref().is_none_or(|(f, _)| *f != famiglia) {
            st.carattere = Some((famiglia.clone(), Carattere::trova(&famiglia, 400.0)));
        }
        st.carattere.as_ref().and_then(|c| c.1.as_ref())
    }

    // -- 1. Riepilogo -----------------------------------------------------------------------------

    fn stat_riepilogo(&self, v: SummaryView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Statistiche>();
        let periodi = [("day", "Giorno", "Day"), ("week", "Settimana", "Week"), ("month", "Mese", "Month"), ("year", "Anno", "Year")];
        let indice = periodi.iter().position(|(id, _, _)| *id == v.kind).unwrap_or(2) as i32;
        p.set_sum_periodi(modello(
            periodi
                .iter()
                .map(|(id, it, en)| Voce { id: (*id).into(), testo: tr(lang, it, en).into(), attiva: true, scelta: *id == v.kind, ..Default::default() })
                .collect(),
        ));
        p.set_sum_periodo_i(indice);
        p.set_sum_etichetta(v.label.as_str().into());
        p.set_sum_puo_dopo(v.can_next);
        p.set_sum_oggi(v.is_current);

        // solo due metriche discrete inline: Solve e Tempo di cubo
        let mut metriche = Vec::new();
        if let Some(t) = v.tiles.iter().find(|t| t.key == "solves") {
            let delta = t.delta.split_whitespace().next().unwrap_or("").to_owned();
            metriche.push(MetricaS {
                etichetta: tr(lang, "SOLVE", "SOLVES").into(),
                valore: t.value.as_str().into(),
                delta: delta.into(),
                colore_delta: match t.good {
                    Some(true) => grafici::colore_buono(&colori),
                    Some(false) => grafici::colore_cattivo(&colori),
                    None => colori.attenuato,
                },
                nota: t.sub.as_str().into(),
                suggerimento: SharedString::new(),
            });
        }
        if let Some(t) = v.tiles.iter().find(|t| t.key == "time") {
            metriche.push(MetricaS {
                etichetta: tr(lang, "TEMPO DI CUBO", "CUBING TIME").into(),
                valore: t.value.as_str().into(),
                delta: SharedString::new(),
                colore_delta: colori.attenuato,
                nota: t.sub.as_str().into(),
                suggerimento: SharedString::new(),
            });
        }
        p.set_sum_metriche(modello(metriche));

        // tabella per evento (clic su una riga apre i record di quell'evento)
        let colonne = [
            ("Evento", "Event"),
            ("Solve", "Solves"),
            ("Media", "Mean"),
            ("Mediana", "Median"),
            ("\u{3c3}", "\u{3c3}"),
            ("Singolo", "Single"),
            ("ao5", "ao5"),
            ("ao12", "ao12"),
            ("vs solito", "vs usual"),
            ("PB", "PB"),
        ]
        .iter()
        .map(|(it, en)| tr(lang, it, en))
        .collect();
        let mut righe: Vec<(String, Vec<CellaP>)> = v
            .events
            .iter()
            .map(|e| {
                let mut celle = vec![cella(e.name, colori.testo, true)];
                for (i, c) in e.cells.iter().enumerate() {
                    let col = if i == 4 && e.single_pb { colori.record } else { colori.testo };
                    celle.push(cella(c, col, i == 1 || (i == 4 && e.single_pb)));
                }
                let col_vs = match e.vs_good {
                    Some(true) => grafici::colore_buono(&colori),
                    Some(false) => grafici::colore_cattivo(&colori),
                    None => colori.attenuato,
                };
                celle.push(cella(&e.vs, col_vs, false));
                celle.push(cella(&e.pbs, if e.pbs != "-" { colori.record } else { colori.attenuato }, false));
                (e.id.clone(), celle)
            })
            .collect();
        if righe.is_empty() {
            righe.push((
                String::new(),
                std::iter::once(cella(&tr(lang, "Nessuna solve", "No solves"), colori.attenuato, false))
                    .chain(std::iter::repeat_n(cella("", colori.attenuato, false), 9))
                    .collect(),
            ));
        }
        p.set_sum_eventi(self.tabella(tr(lang, "PER EVENTO", "BY EVENT"), colonne, righe, 8));

        // record battuti nel periodo
        let pb_colonne = [
            ("Evento", "Event"),
            ("Categoria", "Category"),
            ("Record", "Record"),
            ("Prima", "Before"),
            ("Guadagno", "Gain"),
            ("Volte", "Times"),
            ("Ultimo", "Last"),
        ]
        .iter()
        .map(|(it, en)| tr(lang, it, en))
        .collect();
        let pb_righe: Vec<(String, Vec<CellaP>)> = v
            .pbs
            .iter()
            .map(|r| {
                (
                    String::new(),
                    vec![
                        cella(r.event, colori.testo, false),
                        cella(&r.kind, colori.attenuato, false),
                        cella(&r.value, colori.record, true),
                        cella(&r.before, colori.attenuato, false),
                        cella(&r.gain, grafici::colore_buono(&colori), false),
                        cella(&r.times.to_string(), colori.testo, false),
                        cella(&r.last, colori.attenuato, false),
                    ],
                )
            })
            .collect();
        let ha_pb = !pb_righe.is_empty();
        p.set_sum_ha_pb(ha_pb);
        p.set_sum_pb_vuoto(if ha_pb { SharedString::new() } else { testi(lang, "Nessun record battuto in questo periodo.", "No records broken in this period.") });
        if ha_pb {
            p.set_sum_pb(self.tabella(tr(lang, "RECORD BATTUTI", "RECORDS BROKEN"), pb_colonne, pb_righe, 8));
        }
        self.statistiche.borrow_mut().summary = Some(v);
        self.stat_disegna(SUM_ATTIVITA);
    }

    // -- 2. Attività (senza serie, metriche discrete nel pannello del calendario) ------------------

    fn stat_attivita(&self, v: ActivityView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Statistiche>();
        let anno = self.statistiche.borrow().anno;
        p.set_att_anno(if anno == 0 { tr(lang, "Ultimi 12 mesi", "Last 12 months") } else { anno.to_string() }.into());
        p.set_att_titolo(tr(lang, "CALENDARIO", "CALENDAR").into());
        // metriche discrete: solve, giorni attivi, media/giorno, giorno record (niente serie)
        let metriche: Vec<MetricaS> = v
            .tiles
            .iter()
            .filter(|t| t.key != "long")
            .map(|t| {
                let etichetta = match t.key {
                    "n" => tr(lang, "solve", "solves"),
                    "days" => tr(lang, "giorni attivi", "active days"),
                    "avg" => tr(lang, "/ giorno", "/ day"),
                    "top" => tr(lang, "picco", "peak"),
                    _ => t.key.to_owned(),
                };
                MetricaS {
                    etichetta: etichetta.into(),
                    valore: t.value.as_str().into(),
                    delta: SharedString::new(),
                    colore_delta: colori.attenuato,
                    nota: SharedString::new(),
                    suggerimento: t.sub.as_str().into(),
                }
            })
            .collect();
        p.set_att_metriche(modello(metriche));
        self.statistiche.borrow_mut().activity = Some(v);
        for id in [CALENDARIO, SETTIMANA, ORE] {
            self.stat_disegna(id);
        }
    }

    // -- 3. Tutti i record (Panoramica) -----------------------------------------------------------

    fn stat_tutti(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let (colonne, righe) = {
            let p = self.statistiche.borrow();
            let Some(v) = p.records.as_ref() else { return };
            let mut colonne = vec![tr(lang, "Evento", "Event"), tr(lang, "Singolo", "Single")];
            colonne.extend(v.kinds.iter().skip(1).cloned());
            colonne.push(tr(lang, "Solve", "Solves"));
            let righe = v
                .all
                .iter()
                .map(|r| {
                    let mut celle = vec![cella(r.event, colori.testo, true)];
                    celle.extend(r.cells.iter().enumerate().map(|(i, t)| cella(t, if i == 0 && t != "-" { colori.record } else { colori.testo }, i == 0)));
                    celle.push(cella(&r.solves, colori.attenuato, false));
                    (r.id.clone(), celle)
                })
                .collect();
            (colonne, righe)
        };
        let t = self.tabella(String::new(), colonne, righe, 0);
        ui.global::<Statistiche>().set_rec_tutti(t);
    }

    // -- 4. Record (per evento) -------------------------------------------------------------------

    fn stat_record_scelto(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let (riquadri, tipi, scelto, titolo, tabella, classifica, classifica_vuoto) = {
            let p = self.statistiche.borrow();
            let Some(v) = p.records.as_ref() else { return };
            let mut riquadri: Vec<RiquadroP> = v
                .cards
                .iter()
                .map(|c| RiquadroP {
                    id: c.kind.as_str().into(),
                    titolo: c.label.to_uppercase().into(),
                    valore: c.value.as_str().into(),
                    colore: if c.value == "-" { colori.attenuato } else { colori.record },
                    delta: c.when.as_str().into(),
                    colore_delta: colori.attenuato,
                    sotto: c.sub.as_str().into(),
                    scelto: c.kind == p.record,
                })
                .collect();
            riquadri.push(RiquadroP {
                id: "total".into(),
                titolo: tr(lang, "SOLVE TOTALI", "TOTAL SOLVES").into(),
                valore: v.total.value.as_str().into(),
                colore: colori.testo,
                delta: v.total.delta.as_str().into(),
                colore_delta: colori.attenuato,
                sotto: v.total.sub.as_str().into(),
                scelto: false,
            });
            let tipi: Vec<Voce> = v
                .cards
                .iter()
                .map(|c| Voce { id: c.kind.as_str().into(), testo: c.label.as_str().into(), attiva: true, scelta: c.kind == p.record, ..Default::default() })
                .collect();
            let storia = v.histories.iter().find(|h| h.kind == p.record);
            let etichetta = storia.map_or_else(|| p.record.clone(), |h| h.label.clone()).to_uppercase();
            let titolo = tr(lang, "STORICO", "HISTORY");
            let n = storia.map_or(0, |h| h.points.len());
            let titolo_tab = if lang == Lang::It { format!("{etichetta} \u{b7} {n} RECORD") } else { format!("{etichetta} \u{b7} {n} RECORDS") };
            let mut righe: Vec<(String, Vec<CellaP>)> = storia
                .map(|h| {
                    h.rows
                        .iter()
                        .map(|r| (String::new(), r.iter().enumerate().map(|(i, t)| cella(t, if i == 1 { colori.record } else { colori.testo }, i == 1)).collect()))
                        .collect()
                })
                .unwrap_or_default();
            if righe.is_empty() {
                righe.push((String::new(), ["-", "", "", "", ""].iter().map(|t| cella(t, colori.attenuato, false)).collect()));
            }
            let colonne = [("Data", "Date"), ("Tempo", "Time"), ("Miglioramento", "Improvement"), ("Sessione", "Session"), ("Solve", "Solve")]
                .iter()
                .map(|(it, en)| tr(lang, it, en))
                .collect();

            let titolo_top = if lang == Lang::It { format!("CLASSIFICA \u{b7} {etichetta}") } else { format!("TOP RECORDS \u{b7} {etichetta}") };
            let top_colonne = [("#", "#"), ("Tempo", "Time"), ("vs PB", "vs PB"), ("Data", "Date"), ("Sessione", "Session"), ("Solve", "Solve")]
                .iter()
                .map(|(it, en)| tr(lang, it, en))
                .collect();
            let top_righe: Vec<(String, Vec<CellaP>)> = storia
                .map(|h| {
                    h.top
                        .iter()
                        .enumerate()
                        .map(|(k, r)| {
                            let primo = k == 0;
                            let celle = vec![
                                cella(&r[0], if primo { colori.record } else { colori.attenuato }, true),
                                cella(&r[1], if primo { colori.record } else { colori.testo }, true),
                                cella(&r[2], colori.attenuato, false),
                                cella(&r[3], colori.testo, false),
                                cella(&r[4], colori.testo, false),
                                cella(&r[5], colori.testo, false),
                            ];
                            (String::new(), celle)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let top_vuoto = if top_righe.is_empty() {
                let nota = v.cards.iter().find(|c| c.kind == p.record).map(|c| c.sub.as_str()).unwrap_or("");
                if nota.is_empty() {
                    tr(lang, "Nessuna solve registrata.", "No solves recorded yet.")
                } else {
                    let mut chars = nota.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                }
            } else {
                String::new()
            };
            (riquadri, tipi, p.record.clone(), titolo, (titolo_tab, colonne, righe), (titolo_top, top_colonne, top_righe), top_vuoto)
        };
        let tabella = self.tabella(tabella.0, tabella.1, tabella.2, 9);
        let classifica = self.tabella(classifica.0, classifica.1, classifica.2, 0);
        let rec_indice = tipi.iter().position(|t| t.id == scelto.as_str()).map_or(-1, |i| i as i32);
        let p = ui.global::<Statistiche>();
        p.set_rec_riquadri(modello(riquadri));
        p.set_rec_tipi(modello(tipi));
        p.set_rec_scelto(scelto.into());
        p.set_rec_indice(rec_indice);
        p.set_rec_grafico(titolo.into());
        p.set_rec_storico(tabella);
        p.set_rec_classifica(classifica);
        p.set_rec_classifica_vuoto(classifica_vuoto.into());
        self.stat_disegna(STORICO);
    }

    // -- 5. Andamento (per evento) ----------------------------------------------------------------

    fn stat_andamento(&self, v: TrendView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Statistiche>();
        let gruppo = self.statistiche.borrow().gruppo.clone();
        let gruppi = [("day", "Giorno", "Day"), ("week", "Settimana", "Week"), ("month", "Mese", "Month"), ("year", "Anno", "Year")];
        let indice = gruppi.iter().position(|(id, _, _)| *id == gruppo).unwrap_or(2) as i32;
        p.set_and_gruppi(modello(
            gruppi
                .iter()
                .map(|(id, it, en)| Voce { id: (*id).into(), testo: tr(lang, it, en).into(), attiva: true, scelta: gruppo == *id, ..Default::default() })
                .collect(),
        ));
        p.set_and_gruppo_i(indice);

        // periodo: le scelte rapide per nome, le date scelte a mano come intervallo
        let voci = self.scelte_periodo(2, &v.range.preset);
        let testo: SharedString = match voci.iter().find(|x| x.scelta) {
            Some(x) if v.range.preset != "custom" => x.testo.clone(),
            _ => v.range.label.as_str().into(),
        };
        p.set_and_periodi(modello(voci));
        p.set_and_periodo(testo);
        p.set_and_dal(self.giorno_breve(&v.range.from).into());
        p.set_and_al(self.giorno_breve(&v.range.to).into());

        // striscia discreta senza testi superflui né ripetizioni del periodo scelto
        let mut metriche = Vec::new();
        for t in &v.tiles {
            if t.value == "-" {
                continue;
            }
            match t.key {
                "recent" => {
                    let pct = t.delta.split_whitespace().next().unwrap_or("").to_owned();
                    let delta = if pct.is_empty() {
                        String::new()
                    } else {
                        let segno = if t.good == Some(true) { "\u{2212}" } else { "+" };
                        format!("{segno}{pct}")
                    };
                    metriche.push(MetricaS {
                        etichetta: tr(lang, "ULTIMI 30 GIORNI", "LAST 30 DAYS").into(),
                        valore: t.value.as_str().into(),
                        delta: delta.into(),
                        colore_delta: match t.good {
                            Some(true) => grafici::colore_buono(&colori),
                            Some(false) => grafici::colore_cattivo(&colori),
                            None => colori.attenuato,
                        },
                        nota: SharedString::new(),
                        suggerimento: t.sub.as_str().into(),
                    });
                }
                "slope" => {
                    metriche.push(MetricaS {
                        etichetta: tr(lang, "RITMO 6 MESI", "6-MONTH PACE").into(),
                        valore: t.value.as_str().into(),
                        delta: SharedString::new(),
                        colore_delta: match t.good {
                            Some(true) => grafici::colore_buono(&colori),
                            Some(false) => grafici::colore_cattivo(&colori),
                            None => colori.attenuato,
                        },
                        nota: SharedString::new(),
                        suggerimento: SharedString::new(),
                    });
                }
                "best" => {
                    metriche.push(MetricaS {
                        etichetta: tr(lang, "MIGLIORE", "BEST").into(),
                        valore: t.value.as_str().into(),
                        delta: SharedString::new(),
                        colore_delta: colori.attenuato,
                        nota: t.delta.as_str().into(),
                        suggerimento: t.sub.as_str().into(),
                    });
                }
                _ => {}
            }
        }
        p.set_and_metriche(modello(metriche));

        // distribuzione per anno: nascosta se gli anni con dati sono <= 1
        let ha_isto = v.hist.as_ref().is_some_and(|h| h.groups.len() > 1);
        p.set_and_ha_isto(ha_isto);

        let colonne = [
            ("Periodo", "Period"),
            ("Solve", "Solves"),
            ("Media", "Mean"),
            ("\u{394}", "\u{394}"),
            ("Mediana", "Median"),
            ("\u{3c3}", "\u{3c3}"),
            ("Singolo", "Single"),
            ("ao5", "ao5"),
            ("ao12", "ao12"),
            ("ao100", "ao100"),
            ("Tempo", "Time"),
        ]
        .iter()
        .map(|(it, en)| tr(lang, it, en))
        .collect();
        let righe: Vec<(String, Vec<CellaP>)> = v
            .rows
            .iter()
            .map(|r| {
                (
                    String::new(),
                    r.cells
                        .iter()
                        .enumerate()
                        .map(|(i, t)| {
                            let colore = match (i, r.good) {
                                (3, Some(true)) => grafici::colore_buono(&colori),
                                (3, Some(false)) => grafici::colore_cattivo(&colori),
                                _ => colori.testo,
                            };
                            cella(t, colore, i == 2)
                        })
                        .collect(),
                )
            })
            .collect();
        let tabella = self.tabella(tr(lang, "DETTAGLIO PER PERIODO", "DETAILS BY PERIOD"), colonne, righe, 14);
        p.set_and_tabella(tabella);

        let rotolo = {
            let c = &v.chart;
            let val = |o: Option<i64>| o.map_or(Val::NONE, Val::time);
            let mut vals: Vec<Val> = c.single.iter().map(|o| val(*o)).collect();
            for &i in &c.dnf {
                if let Some(v) = vals.get_mut(i) {
                    *v = Val::DNF;
                }
            }
            let nome = self.eventi.iter().find(|e| e.id == v.event).map_or(v.event.clone(), |e| e.nome.clone());
            Rotolo {
                vals,
                lines: c.averages.iter().map(|(k, s)| (k.clone(), s.iter().map(|o| val(*o)).collect())).collect(),
                pb: vec![("single".to_owned(), c.pb.clone())],
                dates: c.dates.clone(),
                nome,
                primo: v.first_solve,
            }
        };
        {
            let mut st = self.statistiche.borrow_mut();
            st.rotolo = rotolo;
            st.trend = Some(v);
        }
        for id in [PROGRESSIONE, PROGRESSI, ISTO_ANNI] {
            self.stat_disegna(id);
        }
    }

    // -- 6. Confronto (ridisegnato) ---------------------------------------------------------------

    /// Le scelte rapide di un periodo: `lato` 0 e 1 sono A e B del Confronto, 2 l'Andamento.
    fn scelte_periodo(&self, lato: usize, scelta: &str) -> Vec<Voce> {
        let lang = self.lang.get();
        let mut voci = Vec::new();
        if lato == 1 {
            voci.push(("prev", "Periodo prima di A", "Period before A"));
        }
        voci.extend([
            ("last7", "Ultimi 7 giorni", "Last 7 days"),
            ("last30", "Ultimi 30 giorni", "Last 30 days"),
            ("last90", "Ultimi 90 giorni", "Last 90 days"),
        ]);
        if lato == 2 {
            voci.push(("last365", "Ultimi 12 mesi", "Last 12 months"));
        }
        voci.extend([
            ("week", "Questa settimana", "This week"),
            ("prevweek", "Settimana scorsa", "Last week"),
            ("month", "Questo mese", "This month"),
            ("prevmonth", "Mese scorso", "Last month"),
            ("year", "Quest'anno", "This year"),
            ("prevyear", "Anno scorso", "Last year"),
            ("all", "Tutto lo storico", "All history"),
            ("custom", "Date personalizzate", "Custom dates"),
        ]);
        voci.into_iter().map(|(id, it, en)| Voce { id: id.into(), testo: tr(lang, it, en).into(), attiva: true, scelta: id == scelta, ..Default::default() }).collect()
    }

    fn giorno_breve(&self, data: &str) -> String {
        let lang = self.lang.get();
        NaiveDate::parse_from_str(data, "%Y-%m-%d").map_or_else(|_| data.to_owned(), |d| format!("{} {} {}", d.day(), months_short(lang)[d.month0() as usize], d.year()))
    }

    fn stat_confronto(&self, v: CompareView, per_sessione: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Statistiche>();
        let [ca, cb] = colori_confronto(&colori);
        p.set_colore_a(ca);
        p.set_colore_b(cb);
        let modo = if per_sessione { "session" } else { "period" };
        let modi = [("period", "Per periodo", "By period of time"), ("session", "Per sessione", "By session")];
        p.set_cmp_modo(modo.into());
        p.set_cmp_modo_i(i32::from(per_sessione));
        p.set_cmp_modi(modello(
            modi.iter()
                .map(|(id, it, en)| Voce { id: (*id).into(), testo: tr(lang, it, en).into(), attiva: true, scelta: *id == modo, ..Default::default() })
                .collect(),
        ));
        if per_sessione {
            let sessioni = self.core.borrow().compare_sessions_list(&v.event);
            let parola_solve = |n: usize| if lang == Lang::En && n != 1 { format!("{n} solves") } else { format!("{n} solve") };
            let voci_per = |scelta: &str| -> Vec<Voce> {
                sessioni
                    .iter()
                    .map(|s| Voce {
                        id: s.id.as_str().into(),
                        testo: s.name.as_str().into(),
                        nota: parola_solve(s.solves).into(),
                        attiva: true,
                        scelta: s.id == scelta,
                        ..Default::default()
                    })
                    .collect()
            };
            let info_di = |id: &str| -> String { sessioni.iter().find(|s| s.id == id).map_or_else(String::new, |s| parola_solve(s.solves)) };
            p.set_cmp_sess_a(modello(voci_per(&v.a.preset)));
            p.set_cmp_sess_b(modello(voci_per(&v.b.preset)));
            p.set_cmp_sess_nome_a(v.a.label.as_str().into());
            p.set_cmp_sess_nome_b(v.b.label.as_str().into());
            p.set_cmp_sess_info_a(info_di(&v.a.preset).into());
            p.set_cmp_sess_info_b(info_di(&v.b.preset).into());
        } else {
            for (lato, r) in [&v.a, &v.b].into_iter().enumerate() {
                let voci = self.scelte_periodo(lato, &r.preset);
                let testo: SharedString = voci.iter().find(|x| x.scelta).map_or_else(|| r.preset.as_str().into(), |x| x.testo.clone());
                let (dal, al) = (self.giorno_breve(&r.from), self.giorno_breve(&r.to));
                if lato == 0 {
                    p.set_cmp_voci_a(modello(voci));
                    p.set_cmp_testo_a(testo);
                    p.set_cmp_etichetta_a(r.label.as_str().into());
                    p.set_cmp_dal_a(dal.into());
                    p.set_cmp_al_a(al.into());
                } else {
                    p.set_cmp_voci_b(modello(voci));
                    p.set_cmp_testo_b(testo);
                    p.set_cmp_etichetta_b(r.label.as_str().into());
                    p.set_cmp_dal_b(dal.into());
                    p.set_cmp_al_b(al.into());
                }
            }
        }
        // striscia discreta delle 4 metriche principali (Media, Singolo, ao5, ao12)
        let testa: Vec<ConfrontoS> = ["mean", "best", "ao5", "ao12"]
            .iter()
            .filter_map(|key| v.tiles.iter().find(|t| t.key == *key))
            .map(|t| {
                let titolo = match t.key {
                    "mean" => tr(lang, "MEDIA", "MEAN"),
                    "best" => tr(lang, "SINGOLO", "BEST"),
                    "ao5" => "AO5".to_owned(),
                    _ => "AO12".to_owned(),
                };
                ConfrontoS {
                    titolo: titolo.into(),
                    a: t.value.as_str().into(),
                    b: t.sub.strip_prefix("B: ").unwrap_or(&t.sub).into(),
                    delta: scarto_breve(&t.delta).into(),
                    colore_delta: match t.good {
                        Some(true) => grafici::colore_buono(&colori),
                        Some(false) => grafici::colore_cattivo(&colori),
                        None => colori.attenuato,
                    },
                }
            })
            .collect();
        p.set_cmp_testa(modello(testa));

        // tabella essenziale (niente Q1, Q3, CV, Costanza ±10%, né righe sub-X che stanno nelle barre)
        let escludi_it = ["1° quartile", "3° quartile", "Coeff. di variazione", "Costanza (±10% mediana)", "Media", "Miglior singolo", "Miglior ao5", "Miglior ao12"];
        let escludi_en = ["1st quartile", "3rd quartile", "Coefficient of variation", "Consistency (±10% of median)", "Mean", "Best single", "Best ao5", "Best ao12"];
        let righe: Vec<(String, Vec<CellaP>)> = v
            .rows
            .iter()
            .filter(|r| !r.label.starts_with("sub-") && !escludi_it.contains(&r.label.as_str()) && !escludi_en.contains(&r.label.as_str()))
            .map(|r| {
                let diff = match r.good {
                    Some(true) => grafici::colore_buono(&colori),
                    Some(false) => grafici::colore_cattivo(&colori),
                    None => colori.attenuato,
                };
                let label = if lang == Lang::En && r.label == "Solve" { "Solves" } else { r.label.as_str() };
                (
                    String::new(),
                    vec![
                        cella(label, colori.attenuato, false),
                        cella(&r.a, colori.testo, true),
                        cella(&r.b, colori.attenuato, false),
                        cella(&scarto_breve(&r.diff), diff, false),
                    ],
                )
            })
            .collect();
        let colonne = vec![String::new(), "A".to_owned(), "B".to_owned(), "\u{394}".to_owned()];
        p.set_cmp_tabella(self.tabella(tr(lang, "DETTAGLIO", "BREAKDOWN"), colonne, righe, 0));

        // barre visive sub-X
        let subx: Vec<SubXS> = v
            .subx
            .iter()
            .map(|s| SubXS {
                etichetta: s.label.as_str().into(),
                a_frazione: s.a_pct,
                b_frazione: s.b_pct,
                a_testo: s.a_text.as_str().into(),
                b_testo: s.b_text.as_str().into(),
                diff: s.diff.split_whitespace().next().unwrap_or("").into(),
                colore_diff: match s.good {
                    Some(true) => grafici::colore_buono(&colori),
                    Some(false) => grafici::colore_cattivo(&colori),
                    None => colori.attenuato,
                },
            })
            .collect();
        p.set_cmp_subx(modello(subx));
        p.set_cmp_vuoto(v.empty.as_str().into());
        p.set_cmp_isto(tr(lang, "DISTRIBUZIONE (% DELLE SOLVE)", "DISTRIBUTION (% OF SOLVES)").into());
        self.statistiche.borrow_mut().confronto = Some(v);
        self.stat_disegna(CONFRONTO);
    }

    /// Cambia la modalità del Confronto: "period" (per periodo di tempo) o "session" (per sessione).
    pub fn stat_cmp_modo(&self, id: &str) {
        let modo = if id == "session" { "session" } else { "period" };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_cmp_aperto(SharedString::new());
            ui.global::<Statistiche>().set_cal_per(SharedString::new());
        }
        {
            let mut p = self.statistiche.borrow_mut();
            if p.cmp_modo == modo {
                return;
            }
            p.cmp_modo = modo.to_owned();
        }
        self.stat_carica();
    }

    /// Sceglie una sessione per il lato A o B nel Confronto per sessione.
    pub fn stat_cmp_sessione(&self, lato: &str, id: &str) {
        let k = usize::from(lato == "b");
        {
            let mut p = self.statistiche.borrow_mut();
            if p.cmp_sessioni[k] == id {
                return;
            }
            p.cmp_sessioni[k] = id.to_owned();
        }
        self.stat_carica();
    }

    /// Una scelta rapida dal riquadro del periodo: `lato` è `a` o `b` del Confronto, `t`
    /// l'Andamento. "Date personalizzate" parte dai giorni di adesso.
    pub fn stat_cmp_preset(&self, lato: &str, id: &str) {
        let k = usize::from(lato == "b");
        {
            let mut p = self.statistiche.borrow_mut();
            let p = &mut *p;
            let (attuale, spec) = if lato == "t" {
                (p.trend.as_ref().map(|v| v.range.clone()), &mut p.periodo)
            } else {
                (p.confronto.as_ref().map(|v| if k == 0 { v.a.clone() } else { v.b.clone() }), &mut p.periodi[k])
            };
            spec.preset = id.to_owned();
            if let Some(r) = attuale.filter(|_| id == "custom") {
                spec.from = r.from;
                spec.to = r.to;
            }
        }
        self.stat_carica();
    }

    /// Scambia i periodi o le sessioni A e B (se B era "periodo prima di A", conserva le date risolte).
    pub fn stat_cmp_scambia(&self) {
        {
            let mut p = self.statistiche.borrow_mut();
            if p.cmp_modo == "session" {
                p.cmp_sessioni.swap(0, 1);
            } else {
                let resolved = p.confronto.as_ref().map(|v| (v.a.clone(), v.b.clone()));
                let mut a = p.periodi[0].clone();
                let mut b = p.periodi[1].clone();
                if b.preset == "prev" {
                    if let Some((_, rb)) = resolved {
                        b = RangeSpec { preset: "custom".into(), from: rb.from, to: rb.to };
                    }
                }
                std::mem::swap(&mut a, &mut b);
                p.periodi = [a, b];
            }
        }
        self.stat_carica();
    }

    pub fn stat_cal_apri(&self, per: &str) {
        let giorno = self.giorno_del_calendario(per);
        {
            let mut p = self.statistiche.borrow_mut();
            p.cal_per = per.to_owned();
            p.cal_mese = (giorno.year(), giorno.month());
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_cal_per(per.into());
        }
        self.stat_calendario();
    }

    /// L'intervallo che il calendario sta cambiando: `a0`, `a1`, `b0`, `b1` del Confronto, `t0`,
    /// `t1` dell'Andamento (0 = dal, 1 = al).
    fn periodo_del_calendario(&self, per: &str) -> Option<RangeView> {
        let p = self.statistiche.borrow();
        if per.starts_with('t') {
            p.trend.as_ref().map(|v| v.range.clone())
        } else {
            p.confronto.as_ref().map(|v| if per.starts_with('b') { v.b.clone() } else { v.a.clone() })
        }
    }

    fn giorno_del_calendario(&self, per: &str) -> NaiveDate {
        let data = self.periodo_del_calendario(per).map(|r| if per.ends_with('1') { r.to } else { r.from });
        data.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()).unwrap_or_else(|| Local::now().date_naive())
    }

    pub fn stat_cal_mese(&self, verso: i32) {
        {
            let mut p = self.statistiche.borrow_mut();
            let (a, m) = p.cal_mese;
            let n = a * 12 + m as i32 - 1 + verso.signum();
            p.cal_mese = (n.div_euclid(12), n.rem_euclid(12) as u32 + 1);
        }
        self.stat_calendario();
    }

    fn stat_calendario(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let (per, (anno, mese)) = {
            let p = self.statistiche.borrow();
            (p.cal_per.clone(), p.cal_mese)
        };
        let scelto = self.giorno_del_calendario(&per);
        let oggi = Local::now().date_naive();
        let Some(primo) = NaiveDate::from_ymd_opt(anno, mese, 1) else { return };
        let inizio = primo - chrono::Days::new(u64::from(primo.weekday().num_days_from_monday()));
        let giorni: Vec<GiornoC> = (0..42)
            .map(|i| {
                let d = inizio + chrono::Days::new(i);
                GiornoC { testo: d.day().to_string().into(), data: d.format("%Y-%m-%d").to_string().into(), fuori: d.month() != mese, scelto: d == scelto, oggi: d == oggi }
            })
            .collect();
        let p = ui.global::<Statistiche>();
        p.set_cal_titolo(format!("{} {anno}", months(lang)[mese as usize - 1]).into());
        p.set_cal_intestazione(modello((0..7).map(|g| SharedString::from(weekday_short(g, lang))).collect()));
        p.set_cal_giorni(modello(giorni));
    }

    pub fn stat_cal_scegli(&self, data: &str) {
        let per = self.statistiche.borrow().cal_per.clone();
        let k = usize::from(per.starts_with('b'));
        let Some(r) = self.periodo_del_calendario(&per) else { return };
        {
            let mut p = self.statistiche.borrow_mut();
            let (mut dal, mut al) = (r.from, r.to);
            if per.ends_with('1') {
                al = data.to_owned();
                if dal > al {
                    dal = al.clone();
                }
            } else {
                dal = data.to_owned();
                if dal > al {
                    al = dal.clone();
                }
            }
            let spec = RangeSpec { preset: "custom".into(), from: dal, to: al };
            if per.starts_with('t') {
                p.periodo = spec;
            } else {
                p.periodi[k] = spec;
            }
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Statistiche>().set_cal_per(SharedString::new());
        }
        self.stat_carica();
    }

    // -- 7. Analisi (Insights, per evento) --------------------------------------------------------

    fn stat_analisi(&self, v: InsightsView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Statistiche>();
        p.set_ins_rend_settimana(tr(lang, "RENDIMENTO PER GIORNO", "PERFORMANCE BY DAY").into());
        p.set_ins_rend_ore(tr(lang, "RENDIMENTO PER ORA", "PERFORMANCE BY HOUR").into());
        p.set_ins_ha_grafici(v.perf_weekdays.is_some());
        let gruppi: Vec<GruppoAnalisi> = v
            .groups
            .iter()
            .map(|g| GruppoAnalisi {
                titolo: g.title.into(),
                righe: modello(
                    g.items
                        .iter()
                        .map(|i| RigaAnalisi {
                            etichetta: i.label.as_str().into(),
                            valore: i.value.as_str().into(),
                            colore: match i.tone {
                                "good" => grafici::colore_buono(&colori),
                                "bad" => grafici::colore_cattivo(&colori),
                                _ => colori.accento,
                            },
                        })
                        .collect(),
                ),
            })
            .collect();
        let vuoto = if gruppi.is_empty() {
            if v.needed > 0 {
                if lang == Lang::It {
                    format!("Servono circa {} solve in più per rilevare abitudini affidabili.", v.needed)
                } else {
                    format!("About {} more solves needed to detect reliable patterns.", v.needed)
                }
            } else {
                tr(lang, "Nessuna differenza netta rilevata per ora.", "No clear patterns detected yet.")
            }
        } else {
            String::new()
        };
        p.set_ins_gruppi(modello(gruppi));
        p.set_ins_vuoto(vuoto.into());
        self.statistiche.borrow_mut().insights = Some(v);
        for id in [REND_SETTIMANA, REND_ORE] {
            self.stat_disegna(id);
        }
    }

    // -- grafici ----------------------------------------------------------------------------------

    pub fn stat_misura(&self, id: i32, w: f32, h: f32) {
        let id = id.max(0) as usize;
        {
            let mut st = self.statistiche.borrow_mut();
            let Some(m) = st.misure.get_mut(id) else { return };
            if *m == (w as f64, h as f64) {
                return;
            }
            *m = (w as f64, h as f64);
        }
        self.stat_disegna(id);
    }

    pub fn stat_alto_calendario(&self, w: f32) -> f32 {
        let mut st = self.statistiche.borrow_mut();
        let Some(v) = st.activity.as_ref() else { return 190.0 };
        let (settimane, giorni) = (v.weeks, v.weekday_labels.clone());
        let px = self.stat_px();
        let car = self.stat_carattere(&mut st);
        grafici::geo_calendario(settimane, w as f64, &giorni, &Testo { carattere: car, px }).alto as f32
    }

    fn stat_disegna(&self, id: usize) {
        let inizio = std::time::Instant::now();
        self.stat_disegna_ora(id);
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("statistiche grafico {id}: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
    }

    fn stat_disegna_ora(&self, id: usize) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.statistiche_aperte() && ui.global::<Dati>().get_vista() != "timer" {
            return;
        }
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let scala = ui.window().scale_factor() as f64;
        let px = self.stat_px();
        let nessun = tr(lang, "Nessun dato", "No data");
        let mut st = self.statistiche.borrow_mut();
        let (w, h) = st.misure.get(id).copied().unwrap_or_default();
        if w < 20.0 || h < 20.0 || st.grafici.is_none() {
            return;
        }
        st.carattere.get_or_insert_with(|| (String::new(), None));
        let _ = self.stat_carattere(&mut st);
        let st = &mut *st;
        let car = st.carattere.as_ref().and_then(|c| c.1.as_ref());
        let testo = Testo { carattere: car, px };
        let mut geo = Geo::Niente;
        let mut out: Option<(slint::Image, Vec<Scritta>)> = None;
        match id {
            STORICO => {
                if let Some(v) = st.records.as_ref() {
                    if let Some(h_rec) = v.histories.iter().find(|h| h.kind == st.record).filter(|h| !h.points.is_empty()) {
                        let s = [SerieT { etichetta: &h_rec.label, colore: colori.record, stile: "step", gap: 0, spessore: 2.0, punti: &h_rec.points }];
                        if let Some(d) = grafici::tempo(&s, Some(v.now), false, w, h, scala, &colori, &testo, lang) {
                            out = Some((crate::grafico::immagine(d.immagine.clone()), d.scritte.clone()));
                            geo = Geo::Tempo(d, vec![(colori.record, h_rec.label.clone(), h_rec.points.clone())]);
                        }
                    }
                }
            }
            PROGRESSIONE => {
                if let Some(v) = st.trend.as_ref().filter(|v| !v.periods.is_empty()) {
                    if let Some(d) = grafici::progressione(&v.periods, st.mediana, st.tendenza, w, h, scala, &colori, &testo, lang) {
                        out = Some((crate::grafico::immagine(d.immagine.clone()), d.scritte.clone()));
                        geo = Geo::Progressione(d, v.periods.clone());
                    }
                }
            }
            PROGRESSI => {
                let r = &st.rotolo;
                if !r.vals.is_empty() {
                    let serie = [Serie { nome: &r.nome, vals: &r.vals, lines: &r.lines, pb: &r.pb, mostra: st.mostra, stile: 0, media: Val::NONE }];
                    let (millis, sep) = {
                        let core = self.core.borrow();
                        (core.settings().bool("millis"), core.settings().str("decimal_sep").to_owned())
                    };
                    let fmt = move |v: f64| format_value(Val::time(v.round() as i64), millis, &sep);
                    let d = gg::disegna(&serie, gg::vista_intera(r.vals.len()), w, h, scala, gg::Opzioni { primo: r.primo, ..gg::Opzioni::profilo(st.tendenza) }, &colori, &testo, lang, &fmt);
                    geo = Geo::Rotolo(d.mappa);
                    out = Some((crate::grafico::immagine(d.immagine), d.scritte));
                }
            }
            SETTIMANA | ORE | REND_SETTIMANA | REND_ORE | SUM_ATTIVITA => {
                let (dati, divergente) = match id {
                    SETTIMANA => (st.activity.as_ref().map(|v| v.weekdays.clone()), false),
                    ORE => (st.activity.as_ref().map(|v| v.hours.clone()), false),
                    REND_SETTIMANA => (st.insights.as_ref().and_then(|v| v.perf_weekdays.clone()), true),
                    REND_ORE => (st.insights.as_ref().and_then(|v| v.perf_hours.clone()), true),
                    _ => (st.summary.as_ref().map(|v| v.activity.clone()), false),
                };
                if let Some(b) = dati {
                    if let Some(d) = grafici::barre(&b, colori.accento, divergente, if divergente { "%" } else { "" }, w, h, scala, &colori, &testo, lang) {
                        out = Some((crate::grafico::immagine(d.immagine.clone()), d.scritte.clone()));
                        geo = Geo::Barre(d, b, divergente);
                    }
                }
            }
            ISTO_ANNI | CONFRONTO => {
                let hv = if id == ISTO_ANNI { st.trend.as_ref().and_then(|v| v.hist.clone()) } else { st.confronto.as_ref().map(|v| v.hist.clone()) };
                if let Some(hv) = hv {
                    let colori_g: Vec<Color> = if id == CONFRONTO {
                        colori_confronto(&colori).to_vec()
                    } else {
                        hv.groups
                            .iter()
                            .map(|g| if g.color == "muted" { gg::alfa(colori.attenuato, 0.8) } else { grafici::colore_nome(&colori, g.color) })
                            .collect()
                    };
                    let gruppi: Vec<GruppoIsto> = hv.groups.iter().zip(&colori_g).map(|(g, c)| GruppoIsto { nome: g.label.clone(), colore: *c, valori: g.shares.clone() }).collect();
                    let segni: Vec<SegnoIsto> = if id == CONFRONTO {
                        hv.markers
                            .iter()
                            .enumerate()
                            .map(|(i, m)| SegnoIsto {
                                at: m.at,
                                colore: colori_g.get(i).copied().unwrap_or(colori.testo),
                                testo: String::new(),
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let d = gg::istogramma_gruppi(&gruppi, &hv.ticks, true, &segni, w, h, scala, &colori, &testo, lang);
                    if d.classi > 0 {
                        out = Some((crate::grafico::immagine(d.immagine), d.scritte));
                        geo = Geo::Isto((d.x, d.y, d.w, d.h, d.classi), hv, colori_g);
                    }
                }
            }
            CALENDARIO => {
                if let Some(v) = st.activity.as_ref() {
                    let g = grafici::geo_calendario(v.weeks, w, &v.weekday_labels, &testo);
                    let caselle: Vec<(u8, bool)> = v.cells.iter().map(|c| (c.level, c.outside)).collect();
                    let (img, sc) = grafici::calendario(&caselle, &v.months, &v.weekday_labels, &tr(lang, "meno", "less"), &tr(lang, "più", "more"), &g, w, scala, &colori, &testo);
                    out = Some((crate::grafico::immagine(img), sc));
                    geo = Geo::Calendario(g);
                }
            }
            _ => {}
        }
        if let Some(g) = st.geo.get_mut(id) {
            *g = geo;
        }
        let Some(m) = st.grafici.clone() else { return };
        drop(testo);
        let riga = match out {
            Some((immagine, sc)) => GraficoP { immagine, scritte: scritte(sc), vuoto: "".into() },
            None => GraficoP { vuoto: nessun.into(), ..Default::default() },
        };
        if id < m.row_count() {
            m.set_row_data(id, riga);
        }
    }

    // -- tooltip sotto il mouse -------------------------------------------------------------------

    pub fn stat_sopra(&self, id: i32, mx: f32, my: f32) -> Fumetto {
        let (mx, my) = (mx as f64, my as f64);
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let st = self.statistiche.borrow();
        let Some(geo) = st.geo.get(id.max(0) as usize) else { return Fumetto::default() };
        let riga = |colore: Color, etichetta: &str, valore: &str, segno: bool| RigaFumetto { colore, segno, etichetta: etichetta.into(), valore: valore.into(), testata: false };
        match geo {
            Geo::Tempo(d, serie) => {
                let Some(pt) = grafici::vicino(d, mx, my) else { return Fumetto::default() };
                let Some((colore, etichetta, punti)) = serie.get(pt.serie) else { return Fumetto::default() };
                let Some(punto) = punti.get(pt.k) else { return Fumetto::default() };
                let mut righe = vec![riga(*colore, etichetta, &punto.text, true)];
                righe.extend(punto.note.lines().filter(|l| !l.is_empty()).map(|l| riga(colori.testo, l, "", false)));
                let (_, ry, _, rh) = d.area;
                Fumetto {
                    visibile: true,
                    x: pt.x as f32,
                    y: pt.y as f32,
                    fascia_x: (pt.x - 0.5) as f32,
                    fascia_y: ry as f32,
                    fascia_w: 1.0,
                    fascia_h: rh as f32,
                    fascia: colori.testo.with_alpha(0.25),
                    titolo: grafici::data_breve(punto.t, lang).into(),
                    righe: modello(righe),
                    punti: modello(vec![PuntoSopra { x: pt.x as f32, y: pt.y as f32, r: 5.0, colore: *colore }]),
                    ..Default::default()
                }
            }
            Geo::Progressione(d, periodi) => {
                let Some(k) = grafici::periodo_sotto(d, mx, my) else { return Fumetto::default() };
                let Some(p) = periodi.get(k) else { return Fumetto::default() };
                let x = d.xs[k];
                let (_, ry, _, rh) = d.area;
                let mut righe = vec![
                    riga(colori.accento, &tr(lang, "media", "mean"), &p.mean_text, true),
                    riga(colori.tavolozza[2], &tr(lang, "mediana", "median"), &p.median_text, true),
                    riga(colori.record, &tr(lang, "singolo", "best"), &p.best_text, true),
                    riga(colori.attenuato, &tr(lang, "solve", "solves"), &grafico::scritta_conto(p.solves as f64, lang), false),
                ];
                if p.mean_text == "-" {
                    righe.remove(0);
                }
                let mut punti = Vec::new();
                if let Some(y) = d.mean_ys[k] {
                    punti.push(PuntoSopra { x: x as f32, y: y as f32, r: 4.8, colore: colori.accento });
                }
                if let Some(y) = d.best_ys[k] {
                    punti.push(PuntoSopra { x: x as f32, y: y as f32, r: 4.0, colore: colori.record });
                }
                if st.mediana {
                    if let Some(y) = d.median_ys[k] {
                        punti.push(PuntoSopra { x: x as f32, y: y as f32, r: 4.0, colore: colori.tavolozza[2] });
                    }
                }
                Fumetto {
                    visibile: true,
                    x: x as f32,
                    y: d.mean_ys[k].unwrap_or(my) as f32,
                    fascia_x: (x - 0.5) as f32,
                    fascia_y: ry as f32,
                    fascia_w: 1.0,
                    fascia_h: rh as f32,
                    fascia: colori.testo.with_alpha(0.22),
                    titolo: p.label.as_str().into(),
                    righe: modello(righe),
                    punti: modello(punti),
                    ..Default::default()
                }
            }
            Geo::Barre(d, b, divergente) => {
                let Some((k, cx)) = grafici::barra_sotto(d, mx, my) else { return Fumetto::default() };
                let (rx, ry, rw, rh) = d.area;
                let slot = rw / d.n as f64;
                let titolo = b.titles.get(k).filter(|t| !t.is_empty()).or(b.labels.get(k)).cloned().unwrap_or_default();
                let valore = match b.values.get(k).copied().flatten() {
                    None => tr(lang, "poche solve", "too few solves"),
                    Some(v) => b.texts.get(k).cloned().filter(|t| !t.is_empty()).unwrap_or_else(|| format!("{}{}", if *divergente && v > 0.0 { "+" } else { "" }, gg::conto(v, lang))),
                };
                let etichetta = if b.titles.is_empty() { tr(lang, "valore", "value") } else { String::new() };
                let mut righe = vec![riga(colori.testo, &etichetta, &valore, false)];
                if let Some(e) = b.extra.get(k).filter(|e| !e.is_empty()) {
                    righe.push(riga(colori.testo, e, "", false));
                }
                Fumetto {
                    visibile: true,
                    x: cx as f32,
                    y: my as f32,
                    fascia_x: (rx + slot * k as f64) as f32,
                    fascia_y: ry as f32,
                    fascia_w: slot as f32,
                    fascia_h: rh as f32,
                    fascia: colori.testo.with_alpha(0.05),
                    titolo: titolo.into(),
                    righe: modello(righe),
                    punti: modello(Vec::new()),
                    ..Default::default()
                }
            }
            Geo::Isto((x, y, w, h, nb), hv, colori_g) => {
                if *nb == 0 || mx < *x || mx > x + w || my < y - 10.0 || my > y + h + 10.0 {
                    return Fumetto::default();
                }
                let slot = w / *nb as f64;
                let k = (((mx - x) / slot) as usize).min(nb - 1);
                let righe = hv
                    .groups
                    .iter()
                    .zip(colori_g)
                    .map(|(g, c)| {
                        let n = g.counts.get(k).copied().unwrap_or(0);
                        riga(*c, &g.label, &format!("{}  ({})", g.texts.get(k).cloned().unwrap_or_default(), grafico::scritta_conto(n as f64, lang)), true)
                    })
                    .collect();
                Fumetto {
                    visibile: true,
                    x: (x + slot * (k as f64 + 0.5)) as f32,
                    y: my as f32,
                    fascia_x: (x + slot * k as f64) as f32,
                    fascia_y: *y as f32,
                    fascia_w: slot as f32,
                    fascia_h: *h as f32,
                    fascia: colori.testo.with_alpha(0.05),
                    titolo: hv.bins.get(k).cloned().unwrap_or_default().into(),
                    righe: modello(righe),
                    punti: modello(Vec::new()),
                    ..Default::default()
                }
            }
            Geo::Calendario(g) => {
                let Some(v) = st.activity.as_ref() else { return Fumetto::default() };
                let Some((i, (cx, cy, cw, ch))) = grafici::casella_sotto(g, v.cells.len(), mx, my) else { return Fumetto::default() };
                let Some(c) = v.cells.get(i).filter(|c| !c.outside) else { return Fumetto::default() };
                let mut righe = vec![riga(colori.testo, &tr(lang, "solve", "solves"), &grafico::scritta_conto(c.count as f64, lang), false)];
                righe.extend(c.detail.iter().map(|(nome, n)| riga(colori.testo, nome, n, false)));
                Fumetto {
                    visibile: true,
                    x: (cx + cw / 2.0) as f32,
                    y: (cy + ch / 2.0) as f32,
                    fascia_x: (cx - 1.0) as f32,
                    fascia_y: (cy - 1.0) as f32,
                    fascia_w: (cw + 2.0) as f32,
                    fascia_h: (ch + 2.0) as f32,
                    fascia: Color::from_argb_u8(0, 0, 0, 0),
                    contorno: colori.testo,
                    raggio: ((g.cella * 0.18).max(1.5)) as f32,
                    titolo: c.title.as_str().into(),
                    righe: modello(righe),
                    punti: modello(Vec::new()),
                }
            }
            Geo::Rotolo(m) => {
                let Some(i) = m.indice(mx, my) else { return Fumetto::default() };
                let r = &st.rotolo;
                let x = m.x_di(i as f64);
                let (millis, sep) = {
                    let core = self.core.borrow();
                    (core.settings().bool("millis"), core.settings().str("decimal_sep").to_owned())
                };
                let valore = |v: Val| format_value(v, millis, &sep);
                let mut righe = Vec::new();
                let mut punti = Vec::new();
                if let Some(v) = r.vals.get(i).copied() {
                    righe.push(riga(gg::colore_metrica(&colori, 0), &gg::parola(lang, "tempo"), &valore(v), true));
                    if let Some(ms) = v.ms().filter(|ms| (*ms as f64) <= m.alto) {
                        punti.push(PuntoSopra { x: x as f32, y: m.y_di(ms as f64) as f32, r: 4.5, colore: colori.testo });
                    }
                }
                for k in 1..5 {
                    let Some(a) = r.lines.iter().find(|(n, _)| n == gg::METRICHE[k]).and_then(|(_, l)| l.get(i).copied()) else { continue };
                    if a.is_none() {
                        continue;
                    }
                    righe.push(riga(gg::colore_metrica(&colori, k), gg::METRICHE[k], &valore(a), true));
                    if st.mostra[k] {
                        if let Some(ms) = a.ms() {
                            punti.push(PuntoSopra { x: x as f32, y: m.y_di((ms as f64).min(m.alto)) as f32, r: 3.6, colore: gg::colore_metrica(&colori, k) });
                        }
                    }
                }
                let data = r.dates.get(i).map(|t| grafici::data_breve(*t, lang)).unwrap_or_default();
                Fumetto {
                    visibile: true,
                    x: x as f32,
                    y: my as f32,
                    fascia_x: (x - 0.5) as f32,
                    fascia_y: m.y as f32,
                    fascia_w: 1.0,
                    fascia_h: m.h as f32,
                    fascia: colori.testo.with_alpha(0.25),
                    titolo: format!("Solve {}  \u{b7}  {data}", r.primo + i + 1).into(),
                    righe: modello(righe),
                    punti: modello(punti),
                    ..Default::default()
                }
            }
            Geo::Niente => Fumetto::default(),
        }
    }

    #[allow(dead_code)]
    pub fn stat_rinfresca(&self) {
        if self.statistiche_aperte() {
            self.stat_testi();
            self.stat_intestazione();
            self.stat_carica();
        }
    }
}

#[cfg(test)]
mod test {
    use super::colonne;

    #[test]
    fn colonne_come_responsive_row() {
        assert_eq!(colonne(8, 4, 205.0, 1000.0), 4);
        assert_eq!(colonne(8, 4, 205.0, 700.0), 2);
        assert_eq!(colonne(5, 4, 150.0, 2000.0), 3);
        assert_eq!(colonne(2, 2, 425.0, 900.0), 2);
        assert_eq!(colonne(2, 2, 425.0, 800.0), 1);
        assert_eq!(colonne(4, 4, 125.0, 300.0), 2);
    }
}
