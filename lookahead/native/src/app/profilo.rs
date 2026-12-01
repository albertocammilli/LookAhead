//! Il Profilo della persona (`ui/profilo.slint`): si apre con l'icona in alto a destra (o con
//! Ctrl+P) e prende il posto delle colonne, come le Statistiche. I numeri li prepara
//! `Core::profile_page`; qui si scrivono i testi, si disegnano i puzzle che girano (uno per
//! record in vetrina) e si gestiscono i riquadri che aprono le matite: foto, nome e
//! presentazione, evento principale, profilo WCA, record in vetrina, set di algoritmi.
//! "Esporta" salva la schermata del Profilo, senza i comandi, in un PNG.

use std::time::{Duration, Instant};

use base64::Engine;
use chrono::{Datelike, NaiveDate};
use la_app::core::{AlgItem, ProfileDay, ProfilePage, ShowcaseItem};
use la_core::analysis::{PB_KINDS, kind_label, months_short};
use la_core::model::Lang;
use slint::{ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer, SharedString, TimerMode};

use super::{App, modello, sull_app, voce};
use crate::i18n::trf;
use crate::puzzle::Anteprima;
use crate::{AlgP, Dati, GiornoP, MeseP, Profilo, RecordP, SetP, TrofeoP, Voce, sistema, tema, testi};

/// I posti dei record in vetrina.
const POSTI: usize = 4;
/// Un passo della rotazione dei puzzle.
const PASSO: Duration = Duration::from_millis(40);
/// Il lato della foto nella colonna (pixel logici).
const LATO_FOTO: f32 = 112.0;

fn tr(lang: Lang, it: &str, en: &str) -> SharedString {
    if lang == Lang::It { it } else { en }.into()
}

/// Lo stato del Profilo aperto.
#[derive(Default)]
pub(super) struct StatoProfilo {
    pagina: Option<ProfilePage>,
    era_intero: bool,
    /// Un'anteprima per ogni record in vetrina, con il suo evento.
    puzzle: Vec<(String, Anteprima)>,
    /// Il lato dei puzzle in pixel logici (0 finché la vista non l'ha detto).
    lato: f32,
    timer: slint::Timer,
    ultimo: Option<Instant>,
    /// Il record che si sta modificando: posto e bozza.
    rec: Option<(usize, ShowcaseItem)>,
    /// Le righe del riquadro degli algoritmi: set, mostrato, casi scritti.
    alg: Vec<(String, bool, String)>,
    /// L'evento scelto nel riquadro dell'evento principale (vuoto = il più usato), da salvare.
    pri: String,
    file_aperto: bool,
}

/// Le iniziali del nome (al massimo due), per il cerchio senza foto.
fn iniziali(nome: &str) -> String {
    nome.split_whitespace().filter_map(|p| p.chars().next()).take(2).flat_map(char::to_uppercase).collect()
}

/// "4.104 solve", "4,104 solves": la nota degli eventi nei menu.
fn quante_solve(lang: Lang, n: usize) -> String {
    let parola = if lang == Lang::It || n == 1 { "solve" } else { "solves" };
    format!("{} {parola}", testi::migliaia(lang, n))
}

/// Quanto è acceso un giorno: i quartili dei giorni con solve, come GitHub.
fn livelli(giorni: &[ProfileDay]) -> impl Fn(usize) -> f32 + use<> {
    let mut conti: Vec<usize> = giorni.iter().filter(|d| d.count > 0).map(|d| d.count).collect();
    conti.sort_unstable();
    let q = |f: f32| conti.get(((conti.len() as f32 - 1.0) * f).round().max(0.0) as usize).copied().unwrap_or(0);
    let (q1, q2, q3) = (q(0.25), q(0.5), q(0.75));
    move |n| match n {
        0 => 0.0,
        n if n <= q1 => 0.3,
        n if n <= q2 => 0.5,
        n if n <= q3 => 0.75,
        _ => 1.0,
    }
}

/// I mesi sopra le colonne dell'attività: alla prima settimana il cui lunedì sta nel mese
/// nuovo; la prima colonna perde il suo nome se il mese dopo comincia troppo vicino.
fn mesi(giorni: &[ProfileDay], lang: Lang) -> Vec<MeseP> {
    let nomi = months_short(lang);
    let mut out: Vec<(usize, u32)> = Vec::new();
    for (w, settimana) in giorni.chunks(7).enumerate() {
        let Some(lunedi) = settimana.first().and_then(|d| NaiveDate::parse_from_str(&d.date, "%Y-%m-%d").ok()) else { continue };
        if out.last().is_none_or(|&(_, m)| m != lunedi.month0()) {
            out.push((w, lunedi.month0()));
        }
    }
    if out.len() > 1 && out[1].0 < 3 {
        out.remove(0);
    }
    out.into_iter().map(|(w, m)| MeseP { colonna: w as i32, testo: nomi[m as usize].into() }).collect()
}

impl App {
    pub(super) fn profilo_aperto(&self) -> bool {
        self.ui.upgrade().is_some_and(|ui| ui.global::<Dati>().get_vista() == "profilo")
    }

    /// Apre il Profilo al posto delle colonne, solo a timer fermo.
    pub fn profilo_apri(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        if self.occupato() || d.get_vista() != "timer" {
            return;
        }
        let intero = self.core.borrow().settings().bool("large_view_fullscreen");
        self.profilo.borrow_mut().era_intero = ui.window().is_fullscreen();
        let p = ui.global::<Profilo>();
        p.set_modifica(SharedString::new());
        p.set_mod_chi(SharedString::new());
        p.set_giorno(-1);
        p.set_in_foto(false);
        self.profilo_testi();
        self.profilo_foto();
        self.profilo_carica();
        d.set_vista("profilo".into());
        if intero && !ui.window().is_fullscreen() {
            ui.window().set_fullscreen(true);
        }
        // lo stesso aspetto con ogni schermo e ogni scala (`scala.rs`)
        crate::scala::profilo(ui.window(), true);
    }

    /// Torna al timer: la finestra torna com'era prima.
    pub fn profilo_chiudi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.profilo_aperto() {
            return;
        }
        let era = {
            let mut s = self.profilo.borrow_mut();
            s.timer.stop();
            s.puzzle.clear();
            s.pagina = None;
            s.rec = None;
            s.alg.clear();
            s.lato = 0.0;
            s.era_intero
        };
        if ui.window().is_fullscreen() != era {
            ui.window().set_fullscreen(era);
        }
        let p = ui.global::<Profilo>();
        p.set_modifica(SharedString::new());
        p.set_mod_chi(SharedString::new());
        p.set_giorno(-1);
        p.set_record(modello(Vec::new()));
        p.set_attivita(modello(Vec::new()));
        ui.global::<Dati>().set_vista("timer".into());
        crate::scala::profilo(ui.window(), false);
        // la fiamma della streak torna come la vuole "Il tuo spazio"
        self.spazio();
        ui.invoke_riprendi_tasti();
    }

    pub fn profilo_schermo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let on = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(on);
    }

    /// I tasti con il Profilo aperto: Esc chiude il riquadro aperto (o torna al timer), F11
    /// schermo intero; gli altri non arrivano al timer.
    pub(super) fn profilo_tasto(&self, giu: bool, testo: &str) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        if !self.profilo_aperto() {
            return false;
        }
        if giu && testo == "\u{1b}" {
            if ui.global::<Profilo>().get_modifica().is_empty() {
                self.profilo_chiudi();
            } else {
                self.profilo_modifica_chiudi();
            }
        } else if giu && testo == SharedString::from(slint::platform::Key::F11).as_str() {
            self.profilo_schermo();
        }
        true
    }

    /// Dopo un cambio che il Profilo mostra (obiettivi, impostazioni): lo rilegge se è aperto.
    pub fn profilo_rinfresca(&self) {
        if self.profilo_aperto() {
            self.profilo_testi();
            self.profilo_foto();
            self.profilo_carica();
        }
    }

    fn profilo_testi(&self) {
        if let Some(ui) = self.ui.upgrade() {
            testi::profilo(&ui, self.lang.get());
        }
    }

    /// L'immagine del profilo, ritagliata al quadrato e rimpicciolita una volta sola (il cerchio
    /// lo fa il riquadro arrotondato).
    pub(super) fn profilo_foto(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lato = (LATO_FOTO * ui.window().scale_factor()).round().max(1.0) as u32;
        let bytes = self.core.borrow().profile_image_bytes();
        let foto = bytes.and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
            let img = img.resize_to_fill(lato, lato, image::imageops::FilterType::Triangle).to_rgba8();
            let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
            Image::from_rgba8(buf)
        });
        let p = ui.global::<Profilo>();
        p.set_ha_foto(foto.is_some());
        p.set_foto(foto.unwrap_or_default());
    }

    /// Rilegge il Profilo dal core e lo scrive tutto.
    fn profilo_carica(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let esito = self.core.borrow().profile_page();
        let pagina = match esito {
            Ok(p) => p,
            Err(e) => return self.errore(e),
        };
        let p = ui.global::<Profilo>();
        let o_trattino = |s: &str| SharedString::from(if s.is_empty() { "\u{2014}" } else { s });

        // la persona
        p.set_nome(pagina.name.as_str().into());
        p.set_bio(pagina.bio.as_str().into());
        p.set_iniziali(iniziali(&pagina.name).into());
        p.set_dal(o_trattino(&pagina.since));
        p.set_solve(pagina.solves.as_str().into());
        p.set_tempo(pagina.time.as_str().into());
        p.set_principale(o_trattino(&pagina.main_event_name));
        p.set_principale_id(pagina.main_event.as_str().into());
        p.set_principale_auto(pagina.main_auto);
        p.set_principale_cubo(pagina.main_cube.as_str().into());
        p.set_wca(pagina.wca.as_str().into());

        // attività
        let livello = livelli(&pagina.activity);
        let giorni: Vec<GiornoP> = pagina
            .activity
            .iter()
            .map(|d| GiornoP {
                titolo: d.title.as_str().into(),
                dettaglio: d.detail.as_str().into(),
                eventi: d.events.as_str().into(),
                solve: d.count as i32,
                futuro: d.future,
                livello: livello(d.count),
            })
            .collect();
        p.set_attivita(modello(giorni));
        p.set_mesi(modello(mesi(&pagina.activity, lang)));
        p.set_attivita_totale(pagina.activity_total.as_str().into());

        // la serie: il colore della fiamma come in "Il tuo spazio"
        let s = &pagina.streak;
        let giorni_di = |n: usize| if n == 1 { tr(lang, "giorno", "day") } else { tr(lang, "giorni", "days") };
        p.set_serie_n(s.length.to_string().into());
        p.set_serie_giorni(giorni_di(s.length));
        p.set_serie_max(format!("{} {}", s.longest, if s.longest == 1 { tr(lang, "giorno", "day") } else { tr(lang, "giorni", "days") }).into());
        p.set_serie_nota(if s.active {
            tr(lang, "Oggi hai già cubato", "You already cubed today")
        } else if s.length > 0 {
            tr(lang, "Fai una solve oggi per tenerla viva", "Do a solve today to keep it alive")
        } else {
            tr(lang, "Fai una solve oggi per cominciarne una", "Do a solve today to start one")
        });
        p.set_serie_colore(tema::colore(s.color).unwrap_or(slint::Color::from_rgb_u8(0x85, 0x89, 0x91)));
        p.set_serie_fredda(s.length == 0);
        let animazioni = self.core.borrow().settings().bool("streak_animation");
        self.fiamma_streak(s.active && animazioni);

        // obiettivi raggiunti
        let trofei: Vec<TrofeoP> = pagina
            .goals
            .iter()
            .map(|g| TrofeoP {
                titolo: g.title.as_str().into(),
                sotto: g.scope.as_str().into(),
                quando: if g.archive.is_empty() { g.completed.map(testi::data_breve).unwrap_or_default() } else { g.archive.clone() }.into(),
            })
            .collect();
        p.set_trofei(modello(trofei));
        p.set_trofei_vuoto(if pagina.goals_total == 0 {
            tr(lang, "Ancora nessun obiettivo", "No goals yet")
        } else {
            tr(lang, "Nessun obiettivo raggiunto, per ora", "No goals completed yet")
        });

        // algoritmi
        let alg: Vec<AlgP> = pagina
            .algs
            .iter()
            .map(|a| AlgP {
                nome: a.name.into(),
                testo: format!("{}/{}", a.known, a.total).into(),
                frazione: if a.total == 0 { 0.0 } else { a.known as f32 / a.total as f32 },
                completo: a.total > 0 && a.known >= a.total,
                nota: if a.trained == 0 {
                    SharedString::new()
                } else {
                    match lang {
                        Lang::It => format!("Allenati nell'Algorithm trainer: {} casi", a.trained),
                        Lang::En => format!("Trained in the Algorithm trainer: {} cases", a.trained),
                    }
                    .into()
                },
            })
            .collect();
        p.set_alg(modello(alg));
        p.set_alg_vuoto(tr(lang, "Nessun set di algoritmi", "No algorithm sets yet"));

        self.profilo.borrow_mut().pagina = Some(pagina);
        self.profilo_record();
    }

    /// I quattro posti della vetrina e i loro puzzle.
    fn profilo_record(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let Some((records, auto)) = self.profilo.borrow().pagina.as_ref().map(|p| (p.records.clone(), p.records_auto)) else { return };
        let mut posti: Vec<RecordP> = records
            .iter()
            .map(|r| RecordP {
                tipo: 0,
                nome: format!("{} \u{b7} {}", r.event_name, r.stat_label).into(),
                corto: format!(
                    "{} \u{b7} {}",
                    self.eventi.iter().find(|e| e.id == r.event && !e.corto.is_empty()).map_or(r.event_name, |e| e.corto.as_str()),
                    r.stat_label
                )
                .into(),
                valore: r.value.as_str().into(),
                oro: r.value != "-",
                data: if r.date.is_empty() {
                    tr(lang, "Ancora nessun record", "No record yet")
                } else {
                    format!("{} {}", tr(lang, "Fatto il", "Set on"), r.date).into()
                },
                cubo: r.cube.as_str().into(),
                evento: r.event.as_str().into(),
                immagine: Image::default(),
            })
            .collect();
        while posti.len() < POSTI {
            let tipo = if posti.iter().any(|r| r.tipo == 1) { 2 } else { 1 };
            posti.push(RecordP { tipo, ..Default::default() });
        }
        let p = ui.global::<Profilo>();
        p.set_record(modello(posti));
        p.set_record_auto(auto);
        p.set_icone_wca(self.profilo_icone());

        // le anteprime: nuove solo se cambiano gli eventi
        let eventi: Vec<&str> = records.iter().map(|r| r.event.as_str()).collect();
        let uguali = self.profilo.borrow().puzzle.iter().map(|(e, _)| e.as_str()).eq(eventi.iter().copied());
        if !uguali {
            let ombra = if tema::scuro(self.colori.borrow().get("bg")) { 110 } else { 45 };
            let puzzle = records
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let mut a = Anteprima::default();
                    a.puzzle(r.puzzle);
                    a.scramble("");
                    let (facce, corpo) = self.colori_puzzle(r.puzzle, &r.event, "");
                    a.colori(facce, corpo);
                    a.ombra = ombra;
                    // ognuno parte girato in modo diverso
                    a.gira(i as f64 * 37.0, 1.0);
                    (r.event.clone(), a)
                })
                .collect();
            self.profilo.borrow_mut().puzzle = puzzle;
        }
        self.profilo_disegna_puzzle();
        self.profilo_gira();
    }

    /// Il lato dei puzzle scelto dalla vista (cresce con la finestra).
    pub fn profilo_misura_puzzle(&self, lato: f32) {
        if (self.profilo.borrow().lato - lato).abs() < 0.5 {
            return;
        }
        self.profilo.borrow_mut().lato = lato;
        self.profilo_disegna_puzzle();
        self.profilo_gira();
    }

    /// La vetrina mostra le icone WCA invece dei puzzle.
    fn profilo_icone(&self) -> bool {
        self.profilo.borrow().pagina.as_ref().is_some_and(|p| p.showcase_icons)
    }

    /// Il tasto 3D / WCA sopra la vetrina: la scelta resta nel profilo.
    pub fn profilo_scegli_icone(&self, icone: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        let esito = self.core.borrow_mut().set_profile_showcase_icons(icone);
        if let Err(e) = esito {
            return self.errore(e);
        }
        if let Some(p) = self.profilo.borrow_mut().pagina.as_mut() {
            p.showcase_icons = icone;
        }
        ui.global::<Profilo>().set_icone_wca(icone);
        self.profilo_disegna_puzzle();
        self.profilo_gira();
    }

    /// I puzzle della vetrina in pixel veri (anche dopo un cambio di fattore della finestra).
    pub(super) fn profilo_disegna_puzzle(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.profilo_icone() {
            return;
        }
        let s = self.profilo.borrow();
        let lato = s.lato as f64;
        if lato <= 0.0 {
            return;
        }
        let dpr = ui.window().scale_factor() as f64;
        let righe = ui.global::<Profilo>().get_record();
        for (i, (_, a)) in s.puzzle.iter().enumerate() {
            let Some(mut r) = righe.row_data(i) else { continue };
            r.immagine = a
                .disegna(lato, lato, dpr)
                .map(|pm| Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height())))
                .unwrap_or_default();
            righe.set_row_data(i, r);
        }
    }

    /// I puzzle girano finché il Profilo è aperto (non con le animazioni spente).
    fn profilo_gira(&self) {
        let animazioni = self.core.borrow().settings().bool("animations");
        let icone = self.profilo_icone();
        let mut s = self.profilo.borrow_mut();
        let serve = animazioni && !icone && s.lato > 0.0 && s.puzzle.iter().any(|(_, a)| a.in_3d());
        if !serve {
            s.timer.stop();
            return;
        }
        if s.timer.running() {
            return;
        }
        s.ultimo = Some(Instant::now());
        let me = self.me.clone();
        s.timer.start(TimerMode::Repeated, PASSO, move || {
            if let Some(app) = me.upgrade() {
                app.profilo_passo();
            }
        });
    }

    fn profilo_passo(&self) {
        if !self.profilo_aperto() || self.occupato() {
            self.profilo.borrow().timer.stop();
            return;
        }
        let velocita = self.core.borrow().settings().f64("preview_spin_speed").clamp(1.0, 30.0);
        {
            let mut s = self.profilo.borrow_mut();
            let ora = Instant::now();
            let secondi = s.ultimo.map_or(0.0, |u| ora.duration_since(u).as_secs_f64().min(0.1));
            s.ultimo = Some(ora);
            for (_, a) in s.puzzle.iter_mut() {
                a.gira(secondi, velocita);
            }
        }
        self.profilo_disegna_puzzle();
    }

    /// Un clic su un record: le Statistiche su quell'evento, pagina Record.
    pub fn profilo_record_apri(&self, posto: usize) {
        let scelto = self.profilo.borrow().pagina.as_ref().and_then(|p| p.records.get(posto)).map(|r| (r.event.clone(), r.stat.clone()));
        let Some((evento, stat)) = scelto else { return };
        self.profilo_chiudi();
        self.apri_statistiche_su(Some("records"));
        self.stat_evento(&evento);
        self.stat_record(&stat);
    }

    pub fn profilo_apri_wca(&self) {
        let url = self.profilo.borrow().pagina.as_ref().map(|p| p.wca_url.clone()).unwrap_or_default();
        if url.starts_with("https://www.worldcubeassociation.org/") {
            let _ = std::thread::Builder::new().name("link".into()).spawn(move || sistema::apri_link(&url));
        }
    }

    // -- riquadri di modifica ---------------------------------------------------------------------

    /// Apre il riquadro di `tipo` (`foto`, `nome`, `principale`, `wca`, `record:<posto>`, `alg`).
    pub fn profilo_modifica(&self, tipo: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let Some(pagina) = self.profilo.borrow().pagina.clone() else { return };
        let p = ui.global::<Profilo>();
        p.set_mod_errore(SharedString::new());
        let (base, posto) = tipo.split_once(':').map_or((tipo, None), |(a, b)| (a, b.parse::<usize>().ok()));
        match base {
            "foto" => {
                let mut voci = vec![Voce { icona: "image".into(), ..voce("scegli", &tr(lang, "Scegli un'immagine\u{2026}", "Choose an image\u{2026}")) }];
                if p.get_ha_foto() {
                    voci.push(Voce { icona: "trash".into(), pericolo: true, ..voce("togli", &tr(lang, "Togli l'immagine", "Remove the image")) });
                }
                p.set_mod_voci(modello(voci));
            }
            "principale" => {
                // l'evento si sceglie nel riquadro e si scrive con "Salva", insieme al cubo
                let scelto = if pagina.main_auto { String::new() } else { pagina.main_event.clone() };
                self.profilo.borrow_mut().pri = scelto;
                p.set_pri_cubo(pagina.main_cube.as_str().into());
                self.profilo_pri_mostra();
            }
            "nome" => {
                p.set_bozza_nome(pagina.name.as_str().into());
                p.set_bozza_bio(pagina.bio.as_str().into());
            }
            "wca" => p.set_bozza_wca(pagina.wca.as_str().into()),
            "record" => {
                let posto = posto.unwrap_or(0).min(pagina.records.len());
                let item = match pagina.records.get(posto) {
                    Some(r) => ShowcaseItem { event: r.event.clone(), stat: r.stat.clone(), cube: r.cube.clone() },
                    // un posto nuovo: l'evento più usato che non è già in vetrina
                    None => ShowcaseItem {
                        event: pagina
                            .events
                            .iter()
                            .map(|e| e.id.clone())
                            .find(|id| !pagina.records.iter().any(|r| r.event == *id))
                            .unwrap_or_else(|| "333".to_owned()),
                        stat: "single".to_owned(),
                        cube: String::new(),
                    },
                };
                p.set_rec_nuovo(posto >= pagina.records.len());
                p.set_rec_cubo(item.cube.as_str().into());
                self.profilo.borrow_mut().rec = Some((posto, item));
                self.profilo_rec_mostra();
            }
            "alg" => {
                let righe = pagina
                    .sets
                    .iter()
                    .map(|set| {
                        let scelto = pagina.algs.iter().find(|a| a.set == set.set);
                        let testo = match scelto {
                            Some(a) => a.known.to_string(),
                            None if set.trained > 0 => set.trained.to_string(),
                            None => String::new(),
                        };
                        (set.set.clone(), scelto.is_some(), testo)
                    })
                    .collect();
                self.profilo.borrow_mut().alg = righe;
                self.profilo_alg_mostra();
            }
            _ => return,
        }
        p.set_mod_chi(tipo.into());
        p.set_modifica(base.into());
    }

    pub fn profilo_modifica_chiudi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let p = ui.global::<Profilo>();
        p.set_modifica(SharedString::new());
        p.set_mod_chi(SharedString::new());
        p.set_mod_errore(SharedString::new());
        self.profilo.borrow_mut().rec = None;
        ui.invoke_riprendi_tasti();
    }

    /// Una voce dei menu della foto e dell'evento principale.
    /// Il menu degli eventi del riquadro dell'evento principale, con la scelta di adesso.
    fn profilo_pri_mostra(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let s = self.profilo.borrow();
        let Some(pagina) = s.pagina.as_ref() else { return };
        let auto = tr(lang, "Il più usato", "Most played");
        let mut voci = vec![Voce {
            scelta: s.pri.is_empty(),
            nota: pagina.events.first().map(|e| e.short).unwrap_or_default().into(),
            ..voce("", &auto)
        }];
        if !pagina.events.is_empty() {
            voci.push(Voce { separatore: true, ..Default::default() });
        }
        voci.extend(pagina.events.iter().map(|e| Voce { scelta: e.id == s.pri, nota: quante_solve(lang, e.count).into(), ..voce(&e.id, e.name) }));
        let testo = pagina.events.iter().find(|e| e.id == s.pri).map_or(auto, |e| e.name.into());
        let p = ui.global::<Profilo>();
        p.set_mod_voci(modello(voci));
        p.set_pri_evento(testo);
    }

    /// "Salva" nel riquadro dell'evento principale: evento e cubo.
    pub fn profilo_salva_principale(&self, cubo: &str) {
        let evento = self.profilo.borrow().pri.clone();
        let esito = {
            let mut core = self.core.borrow_mut();
            core.set_profile_main_event(&evento).and_then(|()| core.set_profile_main_cube(cubo))
        };
        match esito {
            Ok(()) => {
                self.profilo_modifica_chiudi();
                self.profilo_carica();
            }
            Err(e) => self.errore(e),
        }
    }

    pub fn profilo_mod_scegli(&self, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let tipo = ui.global::<Profilo>().get_modifica();
        if tipo == "principale" {
            self.profilo.borrow_mut().pri = id.to_owned();
            return self.profilo_pri_mostra();
        }
        self.profilo_modifica_chiudi();
        match (tipo.as_str(), id) {
            ("foto", "scegli") => self.profilo_scegli_foto(),
            ("foto", "togli") => {
                let esito = self.core.borrow_mut().set_profile_image("");
                self.prova(esito, |_| {
                    self.profilo_foto();
                    self.imp_aggiorna();
                });
            }
            _ => {}
        }
    }

    pub(super) fn profilo_scegli_foto(&self) {
        if std::mem::replace(&mut self.profilo.borrow_mut().file_aperto, true) {
            return;
        }
        let lang = self.lang.get();
        let titolo = tr(lang, "Immagine del profilo", "Profile image").to_string();
        let filtro = tr(lang, "Immagini", "Images").to_string();
        let _ = std::thread::Builder::new().name("file".into()).spawn(move || {
            let scelto = sistema::scegli_file(&titolo, &[(filtro.as_str(), "*.png;*.jpg;*.jpeg;*.webp")], None);
            sull_app(move |app| {
                app.profilo.borrow_mut().file_aperto = false;
                if let Some(percorso) = scelto {
                    app.profilo_foto_scelta(&percorso);
                }
            });
        });
    }

    fn profilo_foto_scelta(&self, percorso: &std::path::Path) {
        let byte = match std::fs::read(percorso) {
            Ok(b) => b,
            Err(e) => return self.errore(e.to_string()),
        };
        let tipo = match percorso.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            _ => "image/jpeg",
        };
        let url = format!("data:{tipo};base64,{}", base64::engine::general_purpose::STANDARD.encode(byte));
        let esito = self.core.borrow_mut().set_profile_image(&url);
        self.prova(esito, |_| {
            self.profilo_foto();
            self.imp_aggiorna();
        });
    }

    pub fn profilo_salva_testi(&self, nome: &str, bio: &str) {
        let esito = self.core.borrow_mut().set_profile_card(nome, bio);
        self.prova(esito, |_| {
            self.profilo_modifica_chiudi();
            self.profilo_carica();
        });
    }

    pub fn profilo_salva_wca(&self, testo: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let esito = self.core.borrow_mut().set_profile_wca(testo);
        match esito {
            Ok(()) => {
                self.profilo_modifica_chiudi();
                self.profilo_carica();
            }
            Err(e) => ui.global::<Profilo>().set_mod_errore(e.into()),
        }
    }

    /// Titolo, evento e statistica del record che si modifica, con i loro menu.
    fn profilo_rec_mostra(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let s = self.profilo.borrow();
        let (Some((_, item)), Some(pagina)) = (s.rec.as_ref(), s.pagina.as_ref()) else { return };
        let p = ui.global::<Profilo>();
        p.set_rec_titolo(if p.get_rec_nuovo() { tr(lang, "Aggiungi un record", "Add a record") } else { tr(lang, "Record in vetrina", "Showcase record") });
        // prima gli eventi con solve (dal più usato), poi tutti gli altri
        let mut eventi: Vec<Voce> = pagina
            .events
            .iter()
            .map(|e| Voce { scelta: e.id == item.event, nota: quante_solve(lang, e.count).into(), ..voce(&e.id, e.name) })
            .collect();
        let altri: Vec<Voce> = self
            .eventi
            .iter()
            .filter(|e| !pagina.events.iter().any(|c| c.id == e.id))
            .map(|e| Voce { scelta: e.id == item.event, ..voce(&e.id, &e.nome) })
            .collect();
        if !eventi.is_empty() && !altri.is_empty() {
            eventi.push(Voce { separatore: true, ..Default::default() });
        }
        eventi.extend(altri);
        let nome_evento = self.eventi.iter().find(|e| e.id == item.event).map_or_else(|| item.event.clone(), |e| e.nome.clone());
        p.set_rec_evento(nome_evento.into());
        p.set_rec_eventi(modello(eventi));
        let kind = item.stat.parse().unwrap_or(PB_KINDS[0]);
        p.set_rec_stat(kind_label(kind, lang).into());
        let stat: Vec<Voce> = PB_KINDS
            .iter()
            .map(|k| Voce { scelta: k.to_string() == item.stat, ..voce(&k.to_string(), &kind_label(*k, lang)) })
            .collect();
        p.set_rec_stat_voci(modello(stat));
    }

    pub fn profilo_rec_scegli(&self, parte: &str, id: &str) {
        {
            let mut s = self.profilo.borrow_mut();
            let Some((_, item)) = s.rec.as_mut() else { return };
            match parte {
                "evento" => item.event = id.to_owned(),
                "stat" => item.stat = id.to_owned(),
                _ => return,
            }
        }
        self.profilo_rec_mostra();
    }

    /// I record in vetrina di adesso, come si salvano.
    fn profilo_vetrina(&self) -> Vec<ShowcaseItem> {
        let s = self.profilo.borrow();
        s.pagina
            .as_ref()
            .map(|p| p.records.iter().map(|r| ShowcaseItem { event: r.event.clone(), stat: r.stat.clone(), cube: r.cube.clone() }).collect())
            .unwrap_or_default()
    }

    fn profilo_salva_vetrina(&self, vetrina: Option<Vec<ShowcaseItem>>) {
        let esito = self.core.borrow_mut().set_profile_showcase(vetrina);
        self.prova(esito, |_| {
            self.profilo_modifica_chiudi();
            self.profilo_carica();
        });
    }

    pub fn profilo_rec_salva(&self, cubo: &str) {
        let Some((posto, mut item)) = self.profilo.borrow().rec.clone() else { return };
        item.cube = cubo.to_owned();
        let mut vetrina = self.profilo_vetrina();
        if posto < vetrina.len() {
            vetrina[posto] = item;
        } else {
            vetrina.push(item);
        }
        self.profilo_salva_vetrina(Some(vetrina));
    }

    pub fn profilo_rec_togli(&self) {
        let Some((posto, _)) = self.profilo.borrow().rec.clone() else { return };
        let mut vetrina = self.profilo_vetrina();
        if posto < vetrina.len() {
            vetrina.remove(posto);
        }
        self.profilo_salva_vetrina(Some(vetrina));
    }

    pub fn profilo_rec_auto(&self) {
        self.profilo_salva_vetrina(None);
    }

    fn profilo_alg_mostra(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let s = self.profilo.borrow();
        let Some(pagina) = s.pagina.as_ref() else { return };
        let righe: Vec<SetP> = s
            .alg
            .iter()
            .filter_map(|(set, scelto, testo)| {
                let v = pagina.sets.iter().find(|v| v.set == *set)?;
                Some(SetP {
                    set: set.as_str().into(),
                    nome: v.name.into(),
                    totale: format!("/ {}", v.total).into(),
                    nota: if v.trained == 0 {
                        SharedString::new()
                    } else {
                        match lang {
                            Lang::It => format!("{} allenati nel trainer", v.trained),
                            Lang::En => format!("{} trained in the trainer", v.trained),
                        }
                        .into()
                    },
                    scelto: *scelto,
                    conosciuti: testo.as_str().into(),
                })
            })
            .collect();
        ui.global::<Profilo>().set_bozza_alg(modello(righe));
    }

    pub fn profilo_alg_spunta(&self, set: &str) {
        {
            let mut s = self.profilo.borrow_mut();
            let Some(riga) = s.alg.iter_mut().find(|(id, _, _)| id == set) else { return };
            riga.1 = !riga.1;
        }
        self.profilo_alg_mostra();
    }

    /// Un numero scritto in una riga spenta la accende.
    pub fn profilo_alg_scrivi(&self, set: &str, testo: &str) {
        let accesa = {
            let mut s = self.profilo.borrow_mut();
            let Some(riga) = s.alg.iter_mut().find(|(id, _, _)| id == set) else { return };
            riga.2 = testo.to_owned();
            let accendi = !riga.1 && !testo.trim().is_empty();
            riga.1 |= accendi;
            accendi
        };
        if accesa {
            self.profilo_alg_mostra();
        }
    }

    /// Salva i set scelti: quelli che c'erano restano al loro posto, i nuovi vanno in fondo.
    pub fn profilo_alg_salva(&self) {
        let algs = {
            let s = self.profilo.borrow();
            let prima: Vec<String> = s.pagina.as_ref().map(|p| p.algs.iter().map(|a| a.set.clone()).collect()).unwrap_or_default();
            let mut scelti: Vec<&(String, bool, String)> = s.alg.iter().filter(|r| r.1).collect();
            scelti.sort_by_key(|(set, _, _)| prima.iter().position(|p| p == set).unwrap_or(usize::MAX));
            scelti.iter().map(|(set, _, testo)| AlgItem { set: set.clone(), known: testo.trim().parse().unwrap_or(0) }).collect::<Vec<_>>()
        };
        let esito = self.core.borrow_mut().set_profile_algs(algs);
        self.prova(esito, |_| {
            self.profilo_modifica_chiudi();
            self.profilo_carica();
        });
    }

    // -- esporta ----------------------------------------------------------------------------------

    /// Salva la schermata del Profilo, senza i comandi, in un PNG.
    pub fn profilo_esporta(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.profilo.borrow().file_aperto {
            return;
        }
        let lang = self.lang.get();
        let p = ui.global::<Profilo>();
        p.set_modifica(SharedString::new());
        p.set_mod_chi(SharedString::new());
        p.set_giorno(-1);
        p.set_in_foto(true);
        let foto = ui.window().take_snapshot();
        p.set_in_foto(false);
        let foto = match foto {
            Ok(f) => f,
            Err(e) => return self.errore(e.to_string()),
        };
        let Some(img) = image::RgbaImage::from_raw(foto.width(), foto.height(), foto.as_bytes().to_vec()) else { return };
        let mut png = Vec::new();
        if let Err(e) = image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png) {
            return self.errore(e.to_string());
        }
        let nome = p.get_nome();
        let nome: String = nome.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').collect();
        let nome = match (nome.trim(), lang) {
            ("", Lang::It) => "Profilo Look Ahead.png".to_owned(),
            ("", Lang::En) => "Look Ahead profile.png".to_owned(),
            (n, _) => format!("{n} - Look Ahead.png"),
        };
        let titolo = tr(lang, "Esporta il profilo", "Export the profile").to_string();
        self.profilo.borrow_mut().file_aperto = true;
        let _ = std::thread::Builder::new().name("file".into()).spawn(move || {
            let scelto = sistema::scegli_file(&titolo, &[("PNG", "*.png")], Some(&nome));
            let esito = scelto.map(|p| std::fs::write(&p, &png).map(|()| p).map_err(|e| e.to_string()));
            sull_app(move |app| {
                app.profilo.borrow_mut().file_aperto = false;
                match esito {
                    Some(Ok(p)) => app.avviso(trf(app.lang.get(), "savedTo", &[&p.display().to_string()]), None),
                    Some(Err(e)) => app.errore(e),
                    None => {}
                }
            });
        });
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn giorno(date: &str, count: usize) -> ProfileDay {
        ProfileDay { date: date.into(), count, future: false, title: String::new(), detail: String::new(), events: String::new() }
    }

    #[test]
    fn iniziali_del_nome() {
        assert_eq!(iniziali("anna maria rossi"), "AM");
        assert_eq!(iniziali("  Luca "), "L");
        assert_eq!(iniziali(""), "");
    }

    #[test]
    fn i_giorni_si_accendono_per_quartili() {
        let giorni: Vec<ProfileDay> = [0, 1, 2, 3, 4, 100].iter().map(|&n| giorno("2026-11-16", n)).collect();
        let l = livelli(&giorni);
        assert_eq!(l(0), 0.0);
        assert_eq!(l(1), 0.3);
        assert_eq!(l(100), 1.0);
        assert!(l(3) > l(2) || l(3) == 0.75);
    }

    #[test]
    fn i_mesi_cadono_sul_primo_lunedi() {
        // tre settimane: due di ottobre, una che comincia il 3 novembre
        let mut giorni = Vec::new();
        for lunedi in ["2026-10-19", "2026-10-26", "2026-11-02", "2026-11-09"] {
            let d = NaiveDate::parse_from_str(lunedi, "%Y-%m-%d").unwrap();
            for i in 0..7 {
                giorni.push(giorno(&(d + chrono::Days::new(i)).to_string(), 0));
            }
        }
        let m = mesi(&giorni, Lang::It);
        // ottobre alla colonna 0 sparisce: novembre comincia due colonne dopo
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].colonna, m[0].testo.as_str()), (2, "nov"));
    }
}
