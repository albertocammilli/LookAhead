//! Il Profilo nella finestra (`ProfileWindow` incorporata di `cstimerpro/ui/profile.py`, pagine
//! di `profile_pages.py`): intestazione, pagine, evento, schermo intero (F11, anche il pulsante)
//! e ritorno al timer (Esc). I dati delle pagine li calcola il core (`Core::profile_*`); qui si
//! scrivono i testi delle didascalie, si riempiono le tabelle e si disegnano i grafici quando la
//! loro area ha una misura.
//!
//! Differenze volute rispetto all'app Python (richieste dell'utente): il Riepilogo è vuoto (va
//! ripensato), il pulsante "Schermo intero" e `large_view_fullscreen` (lo apre già a schermo
//! intero), niente invito a cliccare sui giorni del calendario (aprivano il Riepilogo).
//!
//! I grafici, per numero: 0 storico del record, 1 medie per periodo, 2 solve dopo solve, 3 solve
//! per periodo, 4 distribuzione per anno, 5 distribuzione del confronto, 6 calendario, 7 solve
//! per giorno della settimana, 8 per ora, 9 e 10 rendimento per giorno e per ora.

use std::rc::Rc;

use la_app::core::profile::TimePoint;
use chrono::{Datelike, Local, NaiveDate};
use la_app::core::{ActivityView, Bars, CompareView, HistView, ProfileHead, RangeSpec, RecordsView, Tile, TrendView};
use la_core::analysis::{months, months_short, weekday_short};
use la_core::model::Lang;
use la_core::timefmt::format_value;
use la_core::value::Val;
use serde_json::json;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::App;
use super::grafico_grande::{modello, scritte, testi};
use crate::grafici::{self, DisegnoB, DisegnoT, GeoCalendario, SerieT};
use crate::grafico::{self, Colori};
use crate::grafico_grande::{self as gg, GruppoIsto, Mappa, Scritta, Serie, Testo};
use crate::tempo::Carattere;
use crate::{CellaP, Dati, FattoP, Fumetto, GiornoC, GraficoP, Profilo, PuntoSopra, RigaFumetto, RigaP, RiquadroP, TabellaP, Voce};

pub const GRAFICI: usize = 11;
const STORICO: usize = 0;
const MEDIE: usize = 1;
const PROGRESSI: usize = 2;
const CONTI: usize = 3;
const ISTO_ANNI: usize = 4;
const CONFRONTO: usize = 5;
const CALENDARIO: usize = 6;
const SETTIMANA: usize = 7;
const ORE: usize = 8;
const REND_SETTIMANA: usize = 9;
const REND_ORE: usize = 10;

/// Le statistiche dei record (`PB_KINDS`), nell'ordine dei riquadri.
const RECORD: [&str; 7] = ["single", "mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"];

/// Quello che serve al mouse per ogni grafico disegnato.
#[derive(Default)]
enum Geo {
    #[default]
    Niente,
    Tempo(DisegnoT, Vec<(Color, String, Vec<TimePoint>)>),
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
}

/// Lo stato della vista aperta.
#[derive(Default)]
pub(super) struct StatoProfilo {
    pagina: String,
    evento: String,
    record: String,
    gruppo: String,
    anno: i32,
    /// Serie mostrate nel grafico "solve dopo solve" (tempi, ao5, ao12, ao50, ao100).
    mostra: [bool; 5],
    tendenza: bool,
    misure: [(f64, f64); GRAFICI],
    geo: Vec<Geo>,
    head: Option<ProfileHead>,
    records: Option<RecordsView>,
    trend: Option<TrendView>,
    rotolo: Rotolo,
    activity: Option<ActivityView>,
    /// I due periodi del confronto (A, B) e l'ultimo confronto calcolato.
    periodi: [RangeSpec; 2],
    confronto: Option<CompareView>,
    /// Il giorno che il calendario sta scegliendo (`a0` = inizio di A...) e il mese mostrato.
    cal_per: String,
    cal_mese: (i32, u32),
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

/// La didascalia di un riquadro del core (`Tile.key`).
fn didascalia(key: &str, lang: Lang) -> String {
    let (it, en) = match key {
        "total" => ("SOLVE TOTALI", "TOTAL SOLVES"),
        "recent" => ("MEDIA ULTIMI 30 GIORNI", "LAST 30 DAYS' MEAN"),
        "slope" => ("TENDENZA (ULTIMI 6 MESI)", "TREND (LAST 6 MONTHS)"),
        "best" => ("PERIODO MIGLIORE", "BEST PERIOD"),
        "year" => ("ULTIMI 12 MESI", "LAST 12 MONTHS"),
        "n" => ("SOLVE", "SOLVES"),
        "days" => ("GIORNI ATTIVI", "ACTIVE DAYS"),
        "long" => ("SERIE PIÙ LUNGA", "LONGEST STREAK"),
        "avg" => ("SOLVE PER GIORNO ATTIVO", "SOLVES PER ACTIVE DAY"),
        "top" => ("GIORNO RECORD", "RECORD DAY"),
        "solves" => ("SOLVE", "SOLVES"),
        "time" => ("TEMPO DI CUBO", "CUBING TIME"),
        "streak" => ("SERIE ATTUALE", "CURRENT STREAK"),
        _ => (key, key),
    };
    tr(lang, it, en)
}

/// I colori dei periodi A e B (`ComparePage`: l'accento e il secondo colore della tavolozza).
fn colori_confronto(colori: &Colori) -> [Color; 2] {
    [colori.accento, colori.tavolozza[1]]
}

fn cella(testo: &str, colore: Color, forte: bool) -> CellaP {
    CellaP { testo: testo.into(), colore, forte }
}

impl App {
    pub(super) fn profilo_aperto(&self) -> bool {
        self.ui.upgrade().is_some_and(|ui| ui.global::<Dati>().get_vista() == "profilo")
    }

    /// Apre il Profilo al posto delle colonne (`open_profile`), solo a timer fermo.
    pub fn apri_profilo(&self) {
        self.apri_profilo_su(None);
    }

    /// Come [`apri_profilo`](Self::apri_profilo), ma su una pagina scelta (i riquadri di "Il tuo
    /// spazio" aprono Attività).
    pub fn apri_profilo_su(&self, pagina: Option<&str>) {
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
            let mut p = self.profilo.borrow_mut();
            if p.pagina.is_empty() {
                p.pagina = "records".to_owned();
                p.record = "single".to_owned();
                p.gruppo = "month".to_owned();
                p.mostra = [false, false, false, true, true];
                // `ComparePage`: questo mese contro il mese scorso
                p.periodi = [RangeSpec { preset: "month".into(), ..Default::default() }, RangeSpec { preset: "prevmonth".into(), ..Default::default() }];
            }
            if let Some(pagina) = pagina {
                p.pagina = pagina.to_owned();
            }
            p.evento = evento;
            p.tendenza = tendenza;
            p.era_intero = ui.window().is_fullscreen();
            p.geo = (0..GRAFICI).map(|_| Geo::Niente).collect();
            let m = Rc::new(VecModel::from(vec![GraficoP::default(); GRAFICI]));
            ui.global::<Profilo>().set_grafici(ModelRc::from(m.clone()));
            p.grafici = Some(m);
        }
        self.grande_testi();
        self.profilo_testi();
        self.profilo_foto();
        self.profilo_intestazione();
        self.profilo_carica();
        d.set_vista("profilo".into());
        if intero && !ui.window().is_fullscreen() {
            ui.window().set_fullscreen(true);
        }
        ui.global::<Profilo>().set_schermo_intero(ui.window().is_fullscreen());
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("profilo aperto: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
    }

    /// Torna al timer: la finestra torna com'era prima.
    pub fn chiudi_profilo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.profilo_aperto() {
            return;
        }
        let era = {
            let mut p = self.profilo.borrow_mut();
            p.records = None;
            p.trend = None;
            p.activity = None;
            p.confronto = None;
            p.rotolo = Rotolo::default();
            p.geo.clear();
            p.grafici = None;
            p.era_intero
        };
        if ui.window().is_fullscreen() != era {
            ui.window().set_fullscreen(era);
        }
        ui.global::<Profilo>().set_grafici(modello(Vec::new()));
        ui.global::<Dati>().set_vista("timer".into());
        // la tendenza può essere cambiata: il grafico piccolo la usa
        self.grafico();
        ui.invoke_riprendi_tasti();
    }

    pub fn profilo_schermo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let on = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(on);
        ui.global::<Profilo>().set_schermo_intero(on);
    }

    /// I tasti con il Profilo aperto: Esc torna al timer, F11 schermo intero; gli altri non
    /// arrivano al timer.
    pub(super) fn profilo_tasto(&self, giu: bool, testo: &str) -> bool {
        if !self.profilo_aperto() {
            return false;
        }
        if giu && testo == "\u{1b}" {
            self.chiudi_profilo();
        } else if giu && testo == SharedString::from(slint::platform::Key::F11).as_str() {
            self.profilo_schermo();
        }
        true
    }

    pub fn profilo_pagina(&self, id: &str) {
        if self.profilo.borrow().pagina == id {
            return;
        }
        self.profilo.borrow_mut().pagina = id.to_owned();
        self.profilo_carica();
    }

    pub fn profilo_evento(&self, id: &str) {
        if self.profilo.borrow().evento == id {
            return;
        }
        self.profilo.borrow_mut().evento = id.to_owned();
        self.profilo_intestazione();
        self.profilo_carica();
    }

    pub fn profilo_record(&self, kind: &str) {
        if !RECORD.contains(&kind) {
            return;
        }
        self.profilo.borrow_mut().record = kind.to_owned();
        self.profilo_record_scelto();
    }

    pub fn profilo_gruppo(&self, id: &str) {
        self.profilo.borrow_mut().gruppo = id.to_owned();
        self.profilo_carica();
    }

    pub fn profilo_anno(&self, id: &str) {
        self.profilo.borrow_mut().anno = id.parse().unwrap_or(0);
        self.profilo_carica();
    }

    /// La tendenza è una scelta sola per i grafici del Profilo e quelli della sessione.
    pub fn profilo_tendenza(&self) {
        let on = {
            let mut p = self.profilo.borrow_mut();
            p.tendenza = !p.tendenza;
            p.tendenza
        };
        let _ = self.core.borrow_mut().set_setting("chart_trend", json!(on));
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Profilo>().set_tendenza(on);
        }
        self.profilo_disegna(MEDIE);
        self.profilo_disegna(PROGRESSI);
    }

    pub fn profilo_metrica(&self, m: i32) {
        let mostra = {
            let mut p = self.profilo.borrow_mut();
            let Some(v) = p.mostra.get_mut(m.max(0) as usize) else { return };
            *v = !*v;
            p.mostra
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Profilo>().set_and_mostra(modello(mostra.to_vec()));
        }
        self.profilo_disegna(PROGRESSI);
    }

    // -- testi e intestazione ---------------------------------------------------------------------

    fn profilo_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let p = ui.global::<Profilo>();
        let lang = self.lang.get();
        p.set_t_modifica(testi(lang, "Modifica profilo \u{b7} Obiettivi", "Edit profile \u{b7} Goals"));
        p.set_t_schermo(testi(lang, "Schermo intero  (F11)", "Full screen  (F11)"));
        p.set_t_torna(testi(lang, "Torna al timer", "Back to timer"));
        p.set_t_evento(testi(lang, "Evento", "Event"));
        p.set_t_nessun_dato(testi(lang, "Nessun dato", "No data"));
        p.set_t_raggruppa(testi(lang, "Raggruppa per", "Group by"));
        p.set_t_periodo(testi(lang, "Periodo", "Period"));
        p.set_t_tendenza(gg::parola(lang, "tendenza").into());
        p.set_t_tendenza_medie(testi(
            lang,
            "Retta di tendenza della media per periodo (regressione pesata sul numero di solve)",
            "Trend line of the mean per period (regression weighted by solve count)",
        ));
        p.set_and_medie(testi(lang, "MEDIA, MEDIANA E MIGLIOR SINGOLO PER PERIODO", "MEAN, MEDIAN AND BEST SINGLE PER PERIOD"));
        p.set_and_progressi(testi(lang, "PROGRESSI SOLVE DOPO SOLVE", "PROGRESS SOLVE BY SOLVE"));
        p.set_and_isto(testi(lang, "DISTRIBUZIONE DEI TEMPI PER ANNO", "TIME DISTRIBUTION BY YEAR"));
        p.set_t_serie(testi(lang, "SERIE ATTUALE", "CURRENT STREAK"));
        p.set_t_periodo_a(testi(lang, "Periodo A", "Period A"));
        p.set_t_periodo_b(testi(lang, "Periodo B", "Period B"));
        p.set_t_dal(testi(lang, "dal", "from"));
        p.set_t_al(testi(lang, "al", "to"));
        p.set_t_settimana(testi(lang, "SOLVE PER GIORNO DELLA SETTIMANA", "SOLVES BY DAY OF THE WEEK"));
        p.set_t_ore(testi(lang, "SOLVE PER ORA DEL GIORNO", "SOLVES BY HOUR OF THE DAY"));
        p.set_att_nota(testi(
            lang,
            "Rendimento: quanto sei più veloce (verde) o più lento (rosso) rispetto alla tua ao100 del momento, così i progressi nel tempo non falsano il confronto. Le barre mancanti hanno meno di 15 solve.",
            "Performance: how much faster (green) or slower (red) you are than your ao100 at that time, so progress does not distort the comparison. Missing bars have fewer than 15 solves.",
        ));
        let st = self.profilo.borrow();
        p.set_tendenza(st.tendenza);
        p.set_and_mostra(modello(st.mostra.to_vec()));
    }

    /// L'immagine del profilo, ritagliata al quadrato e rimpicciolita una volta sola
    /// (`circle_pixmap`; il cerchio lo fa il riquadro arrotondato).
    fn profilo_foto(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lato = (44.0 * ui.window().scale_factor()).round().max(1.0) as u32;
        let bytes = self.core.borrow().profile_image_bytes();
        let foto = bytes
            .and_then(|b| image::load_from_memory(&b).ok())
            .map(|img| {
                let img = img.resize_to_fill(lato, lato, image::imageops::FilterType::Triangle).to_rgba8();
                let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
                slint::Image::from_rgba8(buf)
            })
            .unwrap_or_default();
        ui.global::<Profilo>().set_foto(foto);
    }

    /// Nome, presentazione, dati di tutto lo storico ed elenco degli eventi.
    fn profilo_intestazione(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let evento = self.profilo.borrow().evento.clone();
        let (head, card) = {
            let core = self.core.borrow();
            (core.profile_head(&evento), core.profile_card().ok())
        };
        let p = ui.global::<Profilo>();
        let card = card.unwrap_or_default();
        p.set_nome(if card.name.trim().is_empty() { tr(lang, "Il tuo profilo", "Your profile") } else { card.name.clone() }.into());
        p.set_bio(card.bio.as_str().into());
        p.set_sotto(head.since.as_str().into());
        p.set_fatti(modello(head.facts.iter().map(|f| FattoP { titolo: didascalia(f.key, lang).into(), valore: f.value.as_str().into(), nota: f.note.as_str().into() }).collect()));
        let voci: Vec<Voce> = head
            .events
            .iter()
            .map(|e| Voce { id: e.id.as_str().into(), testo: e.name.into(), evento: e.id.as_str().into(), attiva: true, scelta: e.id == head.event, ..Default::default() })
            .collect();
        p.set_eventi(modello(voci));
        p.set_evento(head.event.as_str().into());
        p.set_evento_nome(head.events.iter().find(|e| e.id == head.event).map_or("", |e| e.name).into());
        let mut anni = vec![Voce { id: "0".into(), testo: tr(lang, "Ultimi 12 mesi", "Last 12 months").into(), attiva: true, ..Default::default() }];
        anni.extend(head.years.iter().map(|y| Voce { id: y.to_string().into(), testo: y.to_string().into(), attiva: true, ..Default::default() }));
        p.set_att_anni(modello(anni));
        let mut st = self.profilo.borrow_mut();
        st.evento = head.event.clone();
        st.head = Some(head);
    }

    fn profilo_pagine(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let pagina = self.profilo.borrow().pagina.clone();
        let voci = [
            ("summary", "Riepilogo", "Summary", "dashboard"),
            ("records", "Record", "Records", "trophy"),
            ("trend", "Andamento", "Trends", "chart"),
            ("compare", "Confronto", "Comparison", "sort"),
            ("activity", "Attività", "Activity", "calendar"),
        ]
        .iter()
        .map(|(id, it, en, icona)| Voce { id: (*id).into(), testo: tr(lang, it, en).into(), icona: (*icona).into(), attiva: true, scelta: pagina == *id, ..Default::default() })
        .collect();
        let p = ui.global::<Profilo>();
        p.set_pagine(modello(voci));
        p.set_pagina(pagina.as_str().into());
    }

    // -- dati delle pagine ------------------------------------------------------------------------

    /// I dati della pagina aperta, poi i suoi grafici (quelli che hanno già una misura).
    pub(super) fn profilo_carica(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.profilo_pagine();
        let (pagina, evento, gruppo, anno) = {
            let p = self.profilo.borrow();
            (p.pagina.clone(), p.evento.clone(), p.gruppo.clone(), p.anno)
        };
        let inizio = std::time::Instant::now();
        match pagina.as_str() {
            "records" => {
                let v = self.core.borrow().profile_records(&evento);
                self.profilo.borrow_mut().records = Some(v);
                self.profilo_record_scelto();
                self.profilo_tutti();
            }
            "trend" => {
                let v = self.core.borrow().profile_trend(&evento, &gruppo);
                self.profilo_andamento(v);
            }
            "compare" => {
                let (a, b) = {
                    let p = self.profilo.borrow();
                    (p.periodi[0].clone(), p.periodi[1].clone())
                };
                let v = self.core.borrow().profile_compare(&evento, &a, &b);
                match v {
                    Ok(v) => self.profilo_confronto(v),
                    Err(e) => self.avviso(e, None),
                }
            }
            "activity" => {
                let v = self.core.borrow().profile_activity(&evento, anno);
                self.profilo_attivita(v);
            }
            _ => {}
        }
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("profilo {pagina}: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
        let p = ui.global::<Profilo>();
        p.set_giro(p.get_giro().wrapping_add(1));
    }

    fn colori_tile(&self, t: &Tile, valore: Color) -> RiquadroP {
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let titolo = if t.tag.is_empty() { didascalia(t.key, lang) } else { format!("{}  \u{b7}  {}", didascalia(t.key, lang), t.tag) };
        RiquadroP {
            id: t.key.into(),
            titolo: titolo.into(),
            valore: t.value.as_str().into(),
            colore: valore,
            delta: t.delta.as_str().into(),
            colore_delta: match t.good {
                None => colori.attenuato,
                Some(true) => grafici::colore_buono(&colori),
                Some(false) => grafici::colore_cattivo(&colori),
            },
            sotto: t.sub.as_str().into(),
            scelto: false,
        }
    }

    /// Una tabella con la prima colonna larga quanto il suo testo più lungo.
    fn tabella(&self, titolo: String, colonne: Vec<String>, righe: Vec<Vec<CellaP>>, visibili: i32) -> TabellaP {
        let px = self.profilo_px();
        let prima = {
            let mut st = self.profilo.borrow_mut();
            let car = self.profilo_carattere(&mut st);
            let testo = Testo { carattere: car, px };
            let larga = righe.iter().filter_map(|r| r.first()).map(|c| testo.w(c.testo.as_str())).chain(colonne.first().map(|c| testo.w(c))).fold(0.0, f64::max);
            (larga + 12.0 + 6.0).max(60.0)
        };
        TabellaP {
            titolo: titolo.into(),
            colonne: modello(colonne.into_iter().map(Into::into).collect()),
            righe: modello(righe.into_iter().map(|celle| RigaP { celle: modello(celle) }).collect()),
            prima: prima as f32,
            visibili,
        }
    }

    fn profilo_px(&self) -> f32 {
        self.ui.upgrade().map_or(13.33, |ui| ui.global::<crate::Tema>().get_testo_size())
    }

    /// Il carattere dell'interfaccia per misurare le scritte (cercato una volta per famiglia).
    fn profilo_carattere<'a>(&self, st: &'a mut StatoProfilo) -> Option<&'a Carattere> {
        let famiglia = self.ui.upgrade().map(|ui| ui.global::<crate::Tema>().get_font().to_string()).unwrap_or_default();
        if st.carattere.as_ref().is_none_or(|(f, _)| *f != famiglia) {
            st.carattere = Some((famiglia.clone(), Carattere::trova(&famiglia, 400.0)));
        }
        st.carattere.as_ref().and_then(|c| c.1.as_ref())
    }

    /// Riquadri, grafico e tabella del record scelto.
    fn profilo_record_scelto(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let (riquadri, titolo, tabella) = {
            let p = self.profilo.borrow();
            let Some(v) = p.records.as_ref() else { return };
            let mut riquadri: Vec<RiquadroP> = v
                .cards
                .iter()
                .map(|c| RiquadroP {
                    id: c.kind.as_str().into(),
                    titolo: c.label.to_uppercase().into(),
                    valore: c.value.as_str().into(),
                    colore: if c.value == "-" { colori.testo } else { colori.record },
                    delta: c.when.as_str().into(),
                    colore_delta: colori.attenuato,
                    sotto: c.sub.as_str().into(),
                    scelto: c.kind == p.record,
                })
                .collect();
            riquadri.push(self.colori_tile(&v.total, colori.testo));
            let storia = v.histories.iter().find(|h| h.kind == p.record);
            let etichetta = storia.map_or_else(|| p.record.clone(), |h| h.label.clone()).to_uppercase();
            let titolo = if lang == Lang::It { format!("STORICO {etichetta}  \u{b7}  {}", v.event_name.to_uppercase()) } else { format!("{etichetta} HISTORY  \u{b7}  {}", v.event_name.to_uppercase()) };
            let n = storia.map_or(0, |h| h.points.len());
            let titolo_tab = if lang == Lang::It { format!("STORICO {etichetta}: {n} RECORD") } else { format!("{etichetta} HISTORY: {n} RECORDS") };
            let mut righe: Vec<Vec<CellaP>> = storia
                .map(|h| h.rows.iter().map(|r| r.iter().enumerate().map(|(i, t)| cella(t, if i == 1 { colori.record } else { colori.testo }, i == 1)).collect()).collect())
                .unwrap_or_default();
            if righe.is_empty() {
                righe.push(["-", "", "", "", ""].iter().map(|t| cella(t, colori.testo, false)).collect());
            }
            let colonne = [("Data", "Date"), ("Tempo", "Time"), ("Miglioramento", "Improvement"), ("Sessione", "Session"), ("Solve", "Solve")].iter().map(|(it, en)| tr(lang, it, en)).collect();
            (riquadri, titolo, (titolo_tab, colonne, righe))
        };
        let tabella = self.tabella(tabella.0, tabella.1, tabella.2, 11);
        let p = ui.global::<Profilo>();
        p.set_rec_riquadri(modello(riquadri));
        p.set_rec_grafico(titolo.into());
        p.set_rec_storico(tabella);
        self.profilo_disegna(STORICO);
    }

    fn profilo_tutti(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let (colonne, righe) = {
            let p = self.profilo.borrow();
            let Some(v) = p.records.as_ref() else { return };
            let mut colonne = vec![tr(lang, "Evento", "Event"), tr(lang, "Singolo", "Single")];
            colonne.extend(v.kinds.iter().skip(1).cloned());
            colonne.push("Solve".to_owned());
            let righe = v
                .all
                .iter()
                .map(|r| {
                    let mut celle = vec![cella(r.event, colori.testo, false)];
                    celle.extend(r.cells.iter().enumerate().map(|(i, t)| cella(t, colori.testo, i == 0)));
                    celle.push(cella(&r.solves, colori.testo, false));
                    celle
                })
                .collect();
            (colonne, righe)
        };
        let t = self.tabella(tr(lang, "RECORD DI TUTTI GLI EVENTI", "RECORDS FOR ALL EVENTS"), colonne, righe, 0);
        ui.global::<Profilo>().set_rec_tutti(t);
    }

    fn profilo_andamento(&self, v: TrendView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Profilo>();
        let gruppo = self.profilo.borrow().gruppo.clone();
        let gruppi = [("day", "Giorno", "Day"), ("week", "Settimana", "Week"), ("month", "Mese", "Month"), ("year", "Anno", "Year")]
            .iter()
            .map(|(id, it, en)| Voce { id: (*id).into(), testo: tr(lang, it, en).into(), attiva: true, scelta: gruppo == *id, ..Default::default() })
            .collect();
        p.set_and_gruppi(modello(gruppi));
        p.set_and_riquadri(modello(v.tiles.iter().map(|t| self.colori_tile(t, colori.testo)).collect()));
        let (it, en) = match gruppo.as_str() {
            "day" => ("SOLVE PER GIORNO", "SOLVES PER DAY"),
            "week" => ("SOLVE PER SETTIMANA", "SOLVES PER WEEK"),
            "year" => ("SOLVE PER ANNO", "SOLVES PER YEAR"),
            _ => ("SOLVE PER MESE", "SOLVES PER MONTH"),
        };
        p.set_and_conti(tr(lang, it, en).into());
        let (pit, pen) = match gruppo.as_str() {
            "day" => ("GIORNO", "DAY"),
            "week" => ("SETTIMANA", "WEEK"),
            "year" => ("ANNO", "YEAR"),
            _ => ("MESE", "MONTH"),
        };
        let titolo = if lang == Lang::It { format!("DETTAGLIO PER {pit}") } else { format!("DETAILS BY {pen}") };
        let colonne = [
            ("Periodo", "Period"),
            ("Solve", "Solves"),
            ("Media", "Mean"),
            ("\u{394} media", "\u{394} mean"),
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
        let righe = v
            .rows
            .iter()
            .map(|r| {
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
                    .collect()
            })
            .collect();
        let tabella = self.tabella(titolo, colonne, righe, 16);
        p.set_and_tabella(tabella);
        // le solve in fila, nel formato del grafico grande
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
            }
        };
        {
            let mut st = self.profilo.borrow_mut();
            st.rotolo = rotolo;
            st.trend = Some(v);
        }
        for id in [MEDIE, PROGRESSI, CONTI, ISTO_ANNI] {
            self.profilo_disegna(id);
        }
    }

    fn profilo_attivita(&self, v: ActivityView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Profilo>();
        let anno = self.profilo.borrow().anno;
        p.set_att_anno(if anno == 0 { tr(lang, "Ultimi 12 mesi", "Last 12 months") } else { anno.to_string() }.into());
        p.set_att_titolo(format!("{}  \u{b7}  {}", tr(lang, "ATTIVITÀ", "ACTIVITY"), v.heading.to_uppercase()).into());
        p.set_att_giorni(v.streak.days.as_str().into());
        p.set_att_nota_serie(v.streak.notes.join("\n").into());
        p.set_att_riquadri(modello(v.tiles.iter().map(|t| self.colori_tile(t, colori.testo)).collect()));
        let nome = self.eventi.iter().find(|e| e.id == v.perf_event).map_or(v.perf_event.to_owned(), |e| e.corto.clone()).to_uppercase();
        p.set_att_rend_settimana((if lang == Lang::It { format!("RENDIMENTO PER GIORNO  \u{b7}  {nome}") } else { format!("PERFORMANCE BY DAY  \u{b7}  {nome}") }).into());
        p.set_att_rend_ore((if lang == Lang::It { format!("RENDIMENTO PER ORA  \u{b7}  {nome}") } else { format!("PERFORMANCE BY HOUR  \u{b7}  {nome}") }).into());
        p.set_att_rendimento(v.perf_weekdays.is_some());
        self.profilo.borrow_mut().activity = Some(v);
        for id in [CALENDARIO, SETTIMANA, ORE, REND_SETTIMANA, REND_ORE] {
            self.profilo_disegna(id);
        }
    }

    // -- confronto --------------------------------------------------------------------------------

    /// Le scelte rapide di un periodo (`PRESETS`); B ha in più "il periodo prima di A".
    fn scelte_periodo(&self, lato: usize, scelta: &str) -> Vec<Voce> {
        let lang = self.lang.get();
        let mut voci = Vec::new();
        if lato == 1 {
            voci.push(("prev", "Periodo precedente di A (stessa durata)", "Period before A (same duration)"));
        }
        voci.extend([
            ("last7", "Ultimi 7 giorni", "Last 7 days"),
            ("last30", "Ultimi 30 giorni", "Last 30 days"),
            ("last90", "Ultimi 90 giorni", "Last 90 days"),
            ("week", "Questa settimana", "This week"),
            ("prevweek", "Settimana scorsa", "Last week"),
            ("month", "Questo mese", "This month"),
            ("prevmonth", "Mese scorso", "Last month"),
            ("year", "Quest'anno", "This year"),
            ("prevyear", "Anno scorso", "Last year"),
            ("all", "Tutto lo storico", "All history"),
            ("custom", "Personalizzato", "Custom"),
        ]);
        voci.into_iter().map(|(id, it, en)| Voce { id: id.into(), testo: tr(lang, it, en).into(), attiva: true, scelta: id == scelta, ..Default::default() }).collect()
    }

    fn giorno_breve(&self, data: &str) -> String {
        let lang = self.lang.get();
        NaiveDate::parse_from_str(data, "%Y-%m-%d").map_or_else(|_| data.to_owned(), |d| format!("{} {} {}", d.day(), months_short(lang)[d.month0() as usize], d.year()))
    }

    fn profilo_confronto(&self, v: CompareView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let colori = Colori::da(&self.colori.borrow());
        let p = ui.global::<Profilo>();
        let [ca, cb] = colori_confronto(&colori);
        p.set_colore_a(ca);
        p.set_colore_b(cb);
        for (lato, r) in [&v.a, &v.b].into_iter().enumerate() {
            let voci = self.scelte_periodo(lato, &r.preset);
            let testo: SharedString = voci.iter().find(|x| x.scelta).map_or_else(|| r.preset.as_str().into(), |x| x.testo.clone());
            let (dal, al) = (self.giorno_breve(&r.from), self.giorno_breve(&r.to));
            if lato == 0 {
                p.set_cmp_voci_a(modello(voci));
                p.set_cmp_testo_a(testo);
                p.set_cmp_dal_a(dal.into());
                p.set_cmp_al_a(al.into());
            } else {
                p.set_cmp_voci_b(modello(voci));
                p.set_cmp_testo_b(testo);
                p.set_cmp_dal_b(dal.into());
                p.set_cmp_al_b(al.into());
            }
        }
        let riquadri = v
            .tiles
            .iter()
            .map(|t| {
                let (it, en) = match t.key {
                    "mean" => ("MEDIA", "MEAN"),
                    "median" => ("MEDIANA", "MEDIAN"),
                    "best" => ("MIGLIOR SINGOLO", "BEST SINGLE"),
                    "ao5" => ("MIGLIOR AO5", "BEST AO5"),
                    "ao12" => ("MIGLIOR AO12", "BEST AO12"),
                    _ => ("COSTANZA (\u{3c3})", "CONSISTENCY (\u{3c3})"),
                };
                RiquadroP { titolo: tr(lang, it, en).into(), ..self.colori_tile(t, colori.testo) }
            })
            .collect();
        p.set_cmp_riquadri(modello(riquadri));
        let righe = v
            .rows
            .iter()
            .map(|r| {
                let diff = match r.good {
                    Some(true) => grafici::colore_buono(&colori),
                    Some(false) => grafici::colore_cattivo(&colori),
                    None => colori.testo,
                };
                vec![cella(&r.label, colori.testo, false), cella(&r.a, colori.testo, true), cella(&r.b, colori.testo, false), cella(&r.diff, diff, false)]
            })
            .collect();
        let colonne = vec![String::new(), "A".to_owned(), "B".to_owned(), tr(lang, "Differenza", "Difference")];
        p.set_cmp_tabella(self.tabella(tr(lang, "CONFRONTO COMPLETO", "FULL COMPARISON"), colonne, righe, 0));
        p.set_cmp_vuoto(v.empty.as_str().into());
        p.set_cmp_isto(tr(lang, "DISTRIBUZIONE A CONFRONTO (% DELLE SOLVE)", "COMPARING DISTRIBUTIONS (% OF SOLVES)").into());
        self.profilo.borrow_mut().confronto = Some(v);
        self.profilo_disegna(CONFRONTO);
    }

    /// Una scelta rapida per il periodo A o B; "Personalizzato" tiene i giorni di adesso.
    pub fn profilo_cmp_preset(&self, lato: &str, id: &str) {
        let k = usize::from(lato == "b");
        {
            let mut p = self.profilo.borrow_mut();
            let attuale = p.confronto.as_ref().map(|v| if k == 0 { v.a.clone() } else { v.b.clone() });
            let spec = &mut p.periodi[k];
            spec.preset = id.to_owned();
            if let Some(r) = attuale.filter(|_| id == "custom") {
                spec.from = r.from;
                spec.to = r.to;
            }
        }
        self.profilo_carica();
    }

    /// Apre il calendario sul mese del giorno da cambiare (`a0`, `a1`, `b0`, `b1`).
    pub fn profilo_cal_apri(&self, per: &str) {
        let giorno = self.giorno_del_calendario(per);
        {
            let mut p = self.profilo.borrow_mut();
            p.cal_per = per.to_owned();
            p.cal_mese = (giorno.year(), giorno.month());
        }
        self.profilo_calendario();
    }

    fn giorno_del_calendario(&self, per: &str) -> NaiveDate {
        let p = self.profilo.borrow();
        let data = p.confronto.as_ref().map(|v| {
            let r = if per.starts_with('b') { &v.b } else { &v.a };
            if per.ends_with('1') { r.to.clone() } else { r.from.clone() }
        });
        data.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()).unwrap_or_else(|| Local::now().date_naive())
    }

    pub fn profilo_cal_mese(&self, verso: i32) {
        {
            let mut p = self.profilo.borrow_mut();
            let (a, m) = p.cal_mese;
            let n = a * 12 + m as i32 - 1 + verso.signum();
            p.cal_mese = (n.div_euclid(12), n.rem_euclid(12) as u32 + 1);
        }
        self.profilo_calendario();
    }

    /// Sei settimane da lunedì, con i giorni del mese prima e dopo attenuati.
    fn profilo_calendario(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let (per, (anno, mese)) = {
            let p = self.profilo.borrow();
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
        let p = ui.global::<Profilo>();
        p.set_cal_titolo(format!("{} {anno}", months(lang)[mese as usize - 1]).into());
        p.set_cal_intestazione(modello((0..7).map(|g| SharedString::from(weekday_short(g, lang))).collect()));
        p.set_cal_giorni(modello(giorni));
    }

    /// Un giorno scelto nel calendario: il periodo diventa personalizzato; se l'inizio passa la
    /// fine, l'altro estremo lo segue (`PeriodPicker._manual`).
    pub fn profilo_cal_scegli(&self, data: &str) {
        let per = self.profilo.borrow().cal_per.clone();
        let k = usize::from(per.starts_with('b'));
        {
            let mut p = self.profilo.borrow_mut();
            let Some(r) = p.confronto.as_ref().map(|v| if k == 0 { v.a.clone() } else { v.b.clone() }) else { return };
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
            p.periodi[k] = RangeSpec { preset: "custom".into(), from: dal, to: al };
        }
        self.profilo_carica();
    }

    // -- grafici ----------------------------------------------------------------------------------

    /// Un'area di grafico ha (di nuovo) una misura.
    pub fn profilo_misura(&self, id: i32, w: f32, h: f32) {
        let id = id.max(0) as usize;
        {
            let mut st = self.profilo.borrow_mut();
            let Some(m) = st.misure.get_mut(id) else { return };
            if *m == (w as f64, h as f64) {
                return;
            }
            *m = (w as f64, h as f64);
        }
        self.profilo_disegna(id);
    }

    /// L'altezza del calendario per la sua larghezza.
    pub fn profilo_alto_calendario(&self, w: f32) -> f32 {
        let mut st = self.profilo.borrow_mut();
        let Some(v) = st.activity.as_ref() else { return 190.0 };
        let (settimane, giorni) = (v.weeks, v.weekday_labels.clone());
        let px = self.profilo_px() - 1.33;
        let car = self.profilo_carattere(&mut st);
        grafici::geo_calendario(settimane, w as f64, &giorni, &Testo { carattere: car, px }).alto as f32
    }

    fn profilo_disegna(&self, id: usize) {
        let inizio = std::time::Instant::now();
        self.profilo_disegna_ora(id);
        if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
            eprintln!("profilo grafico {id}: {:.1} ms", inizio.elapsed().as_secs_f64() * 1000.0);
        }
    }

    fn profilo_disegna_ora(&self, id: usize) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.profilo_aperto() && ui.global::<Dati>().get_vista() != "timer" {
            return;
        }
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let scala = ui.window().scale_factor() as f64;
        let px = self.profilo_px() - 1.33;
        let nessun = tr(lang, "Nessun dato", "No data");
        let mut st = self.profilo.borrow_mut();
        let (w, h) = st.misure.get(id).copied().unwrap_or_default();
        if w < 20.0 || h < 20.0 || st.grafici.is_none() {
            return;
        }
        st.carattere.get_or_insert_with(|| (String::new(), None));
        let _ = self.profilo_carattere(&mut st);
        let st = &mut *st;
        let car = st.carattere.as_ref().and_then(|c| c.1.as_ref());
        let testo = Testo { carattere: car, px };
        let mut geo = Geo::Niente;
        let mut out: Option<(slint::Image, Vec<Scritta>)> = None;
        let tempo = |serie: Vec<(Color, String, &'static str, i64, f64, Vec<TimePoint>)>, x_end: Option<i64>, robusto: bool, geo: &mut Geo, out: &mut Option<(slint::Image, Vec<Scritta>)>| {
            let s: Vec<SerieT> = serie.iter().map(|(c, e, stile, gap, sp, punti)| SerieT { etichetta: e, colore: *c, stile, gap: *gap, spessore: *sp, punti }).collect();
            if let Some(d) = grafici::tempo(&s, x_end, robusto, w, h, scala, &colori, &testo, lang) {
                *out = Some((slint::Image::from_rgba8(d.immagine.clone()), d.scritte.clone()));
                *geo = Geo::Tempo(d, serie.into_iter().filter(|s| !s.5.is_empty()).map(|(c, e, _, _, _, p)| (c, e, p)).collect());
            }
        };
        match id {
            STORICO => {
                if let Some(v) = st.records.as_ref() {
                    if let Some(h) = v.histories.iter().find(|h| h.kind == st.record).filter(|h| !h.points.is_empty()) {
                        tempo(vec![(colori.record, h.label.clone(), "step", 0, 2.0, h.points.clone())], Some(v.now), false, &mut geo, &mut out);
                    }
                }
            }
            MEDIE => {
                if let Some(v) = st.trend.as_ref() {
                    let mut serie: Vec<_> = v
                        .means
                        .iter()
                        .map(|s| {
                            let spessore = match s.color {
                                "accent" => 2.4,
                                "ao50" => 1.6,
                                _ => 2.0,
                            };
                            (grafici::colore_nome(&colori, s.color), s.label.clone(), s.style, s.gap, spessore, s.points.clone())
                        })
                        .collect();
                    if st.tendenza {
                        if let Some(t) = v.trend.as_ref() {
                            serie.push((colori.tendenza, t.label.clone(), "dash", 0, 2.0, t.points.clone()));
                        }
                    }
                    tempo(serie, None, true, &mut geo, &mut out);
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
                    let d = gg::disegna(&serie, gg::vista_intera(r.vals.len()), w, h, scala, gg::Opzioni::profilo(st.tendenza), &colori, &testo, lang, &fmt);
                    geo = Geo::Rotolo(d.mappa);
                    out = Some((slint::Image::from_rgba8(d.immagine), d.scritte));
                }
            }
            CONTI | SETTIMANA | ORE | REND_SETTIMANA | REND_ORE => {
                let (dati, divergente) = match id {
                    CONTI => (st.trend.as_ref().map(|v| v.counts.clone()), false),
                    SETTIMANA => (st.activity.as_ref().map(|v| v.weekdays.clone()), false),
                    ORE => (st.activity.as_ref().map(|v| v.hours.clone()), false),
                    REND_SETTIMANA => (st.activity.as_ref().and_then(|v| v.perf_weekdays.clone()), true),
                    _ => (st.activity.as_ref().and_then(|v| v.perf_hours.clone()), true),
                };
                if let Some(b) = dati {
                    if let Some(d) = grafici::barre(&b, colori.accento, divergente, if divergente { "%" } else { "" }, w, h, scala, &colori, &testo, lang) {
                        out = Some((slint::Image::from_rgba8(d.immagine.clone()), d.scritte.clone()));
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
                        hv.groups.iter().map(|g| if g.color == "muted" { gg::alfa(colori.attenuato, 0.8) } else { grafici::colore_nome(&colori, g.color) }).collect()
                    };
                    let gruppi: Vec<GruppoIsto> = hv.groups.iter().zip(&colori_g).map(|(g, c)| GruppoIsto { nome: g.label.clone(), colore: *c, valori: g.shares.clone() }).collect();
                    let d = gg::istogramma_gruppi(&gruppi, &hv.ticks, true, &[], w, h, scala, &colori, &testo, lang);
                    if d.classi > 0 {
                        out = Some((slint::Image::from_rgba8(d.immagine), d.scritte));
                        geo = Geo::Isto((d.x, d.y, d.w, d.h, d.classi), hv, colori_g);
                    }
                }
            }
            CALENDARIO => {
                if let Some(v) = st.activity.as_ref() {
                    let g = grafici::geo_calendario(v.weeks, w, &v.weekday_labels, &testo);
                    let caselle: Vec<(u8, bool)> = v.cells.iter().map(|c| (c.level, c.outside)).collect();
                    let (img, sc) = grafici::calendario(&caselle, &v.months, &v.weekday_labels, &tr(lang, "meno", "less"), &tr(lang, "più", "more"), &g, w, scala, &colori, &testo);
                    out = Some((slint::Image::from_rgba8(img), sc));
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

    // -- mouse sopra ------------------------------------------------------------------------------

    pub fn profilo_sopra(&self, id: i32, mx: f32, my: f32) -> Fumetto {
        let (mx, my) = (mx as f64, my as f64);
        let colori = Colori::da(&self.colori.borrow());
        let lang = self.lang.get();
        let st = self.profilo.borrow();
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
                    titolo: format!("Solve {}  \u{b7}  {data}", i + 1).into(),
                    righe: modello(righe),
                    punti: modello(punti),
                    ..Default::default()
                }
            }
            Geo::Niente => Fumetto::default(),
        }
    }

    /// Il Profilo aperto si rinfresca dopo un cambio dei dati (nome, impostazioni).
    #[allow(dead_code)]
    pub fn profilo_rinfresca(&self) {
        if self.profilo_aperto() {
            self.profilo_intestazione();
            self.profilo_carica();
        }
    }
}

#[cfg(test)]
mod test {
    use super::colonne;

    #[test]
    fn colonne_come_responsive_row() {
        // otto riquadri dei record, minimo 205: quattro colonne a 1000 px, due righe piene
        assert_eq!(colonne(8, 4, 205.0, 1000.0), 4);
        // tre colonne ci starebbero, ma 8 % 3 = 2: si scende a 2 (righe pari)
        assert_eq!(colonne(8, 4, 205.0, 700.0), 2);
        // cinque riquadri a quattro colonne lascerebbero uno da solo: si scende a tre
        assert_eq!(colonne(5, 4, 150.0, 2000.0), 3);
        assert_eq!(colonne(2, 2, 425.0, 900.0), 2);
        assert_eq!(colonne(2, 2, 425.0, 800.0), 1);
        assert_eq!(colonne(4, 4, 125.0, 300.0), 2);
    }
}
