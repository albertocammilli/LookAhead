//! "Il tuo spazio" (`Dashboard` di `cstimerpro/ui/personal.py`): streak con la fiamma, media di
//! oggi rispetto al solito, attività delle ultime settimane e obiettivi dell'evento aperto. Il
//! disegno è in `ui/spazio.slint`; qui i numeri, i testi e le animazioni.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local};
use la_app::core::GoalView;
use la_core::model::Lang;
use serde_json::Value;
use slint::{Color, ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, TimerMode, VecModel};

use super::{App, sull_app};
use crate::{Blocco, Giorno, Dati, Obiettivo, Voce, tema};

/// I riquadri che si possono mostrare; streak e "rispetto al solito" stanno affiancati.
const NOMI: [&str; 4] = ["streak", "improvement", "activity", "goal"];
const COPPIA: [&str; 2] = ["streak", "improvement"];
/// Settimane dell'attività: quante ne stanno, fino a un anno (`MiniActivity`).
const SETTIMANE: usize = 53;
/// La fiamma: 90 fotogrammi a 30 al secondo, 10 per riga.
const FOTOGRAMMI: i32 = 90;
const PASSO_FIAMMA: Duration = Duration::from_millis(33);
/// I riferimenti di "rispetto al solito", nell'ordine del menu (`IMPROVEMENT_REFS`).
const RIFERIMENTI: [&str; 5] = ["prev_day", "week", "month", "year", "all"];

/// La striscia della fiamma decodificata (una volta sola, in un thread a parte).
static FIAMMA: OnceLock<image::RgbaImage> = OnceLock::new();

fn t(lang: Lang, it: &str, en: &str) -> String {
    if lang == Lang::It { it.to_owned() } else { en.to_owned() }
}

/// Nome del riferimento come nelle righe piccole: "ultimi 30 giorni", "sempre"...
fn nome_riferimento(lang: Lang, chiave: &str) -> String {
    match chiave {
        "prev_day" => t(lang, "giorno precedente", "previous day"),
        "week" => t(lang, "ultimi 7 giorni", "last 7 days"),
        "year" => t(lang, "ultimi 12 mesi", "last 12 months"),
        "all" => t(lang, "sempre", "all time"),
        _ => t(lang, "ultimi 30 giorni", "last 30 days"),
    }
}

/// Prima lettera maiuscola (`str.capitalize` per le voci del menu).
fn maiuscola(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |p| p.to_uppercase().collect::<String>() + c.as_str())
}

/// `mix` di `ui/theme.py`: da `a` a `b` in proporzione `t`.
fn mescola(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::from_rgb_u8(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// La striscia colorata come in Qt: `Multiply` con il colore pieno, poi `DestinationIn` con lo
/// sprite. Il colore viene `c · (s·α + 1 − α)`, la trasparenza resta quella dello sprite.
fn fiamma_colorata(sprite: &image::RgbaImage, colore: Color) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = sprite.dimensions();
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let c = [colore.red() as f32, colore.green() as f32, colore.blue() as f32];
    for (dst, src) in buffer.make_mut_slice().iter_mut().zip(sprite.pixels()) {
        let a = src[3] as f32 / 255.0;
        let canale = |i: usize| (c[i] * ((src[i] as f32 / 255.0) * a + 1.0 - a)).round().clamp(0.0, 255.0) as u8;
        *dst = Rgba8Pixel { r: canale(0), g: canale(1), b: canale(2), a: src[3] };
    }
    buffer
}

impl App {
    fn oggi() -> i32 {
        Local::now().date_naive().num_days_from_ce()
    }

    /// Ridisegna tutto il riquadro: disposizione, streak, confronto, attività, obiettivi.
    /// `festa`: la prima solve della giornata accende la fiamma.
    pub(super) fn spazio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let lang = self.lang.get();
        let oggi = Self::oggi();
        let (mostra, chiavi, animazioni, riferimento) = {
            let core = self.core.borrow();
            let s = core.settings();
            let mut chiavi: Vec<String> = Vec::new();
            for k in s.get("dashboard_widgets").as_array().into_iter().flatten().filter_map(Value::as_str) {
                if NOMI.contains(&k) && !chiavi.iter().any(|c| c == k) {
                    chiavi.push(k.to_owned());
                }
            }
            let rif = s.str("improvement_ref");
            let rif = if RIFERIMENTI.contains(&rif) { rif.to_owned() } else { "month".to_owned() };
            (s.bool("dashboard_show"), chiavi, s.bool("streak_animation"), rif)
        };
        d.set_spazio_mostra(mostra);
        if !mostra {
            self.fiamma_ferma();
            self.spazio_timer.stop();
            return;
        }
        // righe di riquadri: la coppia streak / confronto nel posto della prima delle due
        let mut blocchi: Vec<Blocco> = Vec::new();
        for k in &chiavi {
            if COPPIA.contains(&k.as_str()) {
                if blocchi.iter().any(|b| COPPIA.contains(&b.a.as_str())) {
                    continue;
                }
                let coppia: Vec<&String> = chiavi.iter().filter(|c| COPPIA.contains(&c.as_str())).collect();
                blocchi.push(Blocco { a: coppia[0].into(), b: coppia.get(1).map_or_else(Default::default, |c| c.as_str().into()) });
            } else {
                blocchi.push(Blocco { a: k.into(), b: "".into() });
            }
        }
        d.set_spazio_blocchi(ModelRc::new(VecModel::from(blocchi)));

        let spazio = self.core.borrow().space_weeks(oggi, SETTIMANE);

        // streak: la fiamma prende il colore della lunghezza (grigia se oggi non si è cubato)
        let streak = &spazio.streak;
        d.set_streak_testo(format!("{} {}", streak.length, if streak.length == 1 { t(lang, "giorno", "day") } else { t(lang, "giorni", "days") }).into());
        self.fiamma_attiva.set(streak.active && animazioni);
        d.set_fiamma_attiva(streak.active);
        if !self.fiamma_attiva.get() {
            self.fiamma_ferma();
        }
        let colore = tema::colore(streak.color).unwrap_or(Color::from_rgb_u8(0x85, 0x89, 0x91));
        self.fiamma_colore.set(colore);
        self.fiamma_dipingi();
        let (prima, giorno) = self.spazio_oggi.replace((spazio.today_count, oggi));
        if giorno == oggi && prima == 0 && spazio.today_count > 0 {
            self.fiamma_gioca();
        }

        // rispetto al solito
        let r = &spazio.improvement;
        let nome = nome_riferimento(lang, &riferimento);
        let (titolo, pct, parola, colore, righe) = if r.today_count == 0 {
            (t(lang, "Nessuna solve oggi", "No solves today"), String::new(), String::new(), Color::default(), format!("{}{nome}", t(lang, "confronto con: ", "compared with: ")))
        } else if r.usual_count == 0 {
            let righe = format!("{}{}\n{}{nome}", t(lang, "media di oggi ", "today's mean "), r.today, t(lang, "nessuna solve: ", "no solves: "));
            (t(lang, "Storico insufficiente", "Not enough history"), String::new(), String::new(), Color::default(), righe)
        } else {
            let delta = r.delta_value.unwrap_or(0.0);
            let scuro = tema::scuro(self.colori.borrow().get("bg"));
            let (parola, colore) = if delta.abs() < 0.05 {
                (t(lang, "in linea", "on par"), self.colori.borrow().get("text"))
            } else if delta > 0.0 {
                (t(lang, "più veloce", "faster"), if scuro { Color::from_rgb_u8(0x34, 0xd3, 0x99) } else { Color::from_rgb_u8(0x12, 0xa1, 0x50) })
            } else {
                (t(lang, "più lento", "slower"), if scuro { Color::from_rgb_u8(0xf8, 0x71, 0x71) } else { Color::from_rgb_u8(0xe5, 0x48, 0x4d) })
            };
            let decimali = if self.core.borrow().settings().bool("pct_decimals") { 2 } else { 0 };
            let pct = la_core::timefmt::format_pct(Some(delta.abs()), false, true, decimali);
            let frase = match riferimento.as_str() {
                "prev_day" if !r.usual_day.is_empty() => {
                    let giorno = chrono::NaiveDate::parse_from_str(&r.usual_day, "%Y-%m-%d").ok();
                    let breve = giorno.map_or_else(String::new, |g| if lang == Lang::It { g.format("%d/%m").to_string() } else { g.format("%d %b").to_string() });
                    t(lang, "media del ", "mean on ") + &breve
                }
                "prev_day" => t(lang, "media del giorno precedente", "previous active day's mean"),
                "week" => t(lang, "media ultimi 7 giorni", "last 7 days' mean"),
                "year" => t(lang, "media ultimi 12 mesi", "last 12 months' mean"),
                "all" => t(lang, "media di sempre", "all-time mean"),
                _ => t(lang, "media ultimi 30 giorni", "last 30 days' mean"),
            };
            let righe = format!("{} {} · {frase} {}", t(lang, "oggi", "today"), r.today, r.usual);
            (String::new(), pct, parola, colore, righe)
        };
        d.set_solito_titolo(titolo.into());
        d.set_solito_pct(pct.into());
        d.set_solito_parola(parola.into());
        d.set_solito_colore(colore);
        d.set_solito_righe(righe.into());
        let mut voci = Vec::new();
        for (i, k) in RIFERIMENTI.iter().enumerate() {
            let testo = if *k == "prev_day" { t(lang, "Giorno precedente con solve", "Previous day with solves") } else { maiuscola(&nome_riferimento(lang, k)) };
            voci.push(Voce {
                id: (*k).into(),
                testo: testo.into(),
                gruppo: if i == 0 { t(lang, "Confronta la media di oggi con", "Compare today's mean with").into() } else { "".into() },
                scelta: *k == riferimento,
                attiva: true,
                ..Default::default()
            });
        }
        d.set_solito_voci(ModelRc::new(VecModel::from(voci)));

        // attività: 53 settimane, i giorni futuri restano vuoti
        let picco = spazio.busiest_ever.max(1) as f32;
        let celle: Vec<Giorno> = spazio
            .activity
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.future)
            .map(|(i, g)| Giorno {
                settimana: (i / 7) as i32,
                giorno: (i % 7) as i32,
                livello: if g.count == 0 { 0.10 } else { 0.3 + 0.7 * (g.count as f32 / picco).sqrt().min(1.0) },
            })
            .collect();
        d.set_attivita(ModelRc::new(VecModel::from(celle)));

        self.spazio_obiettivi();
        if !self.spazio_timer.running() {
            let me = self.me.clone();
            self.spazio_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
                if let Some(app) = me.upgrade() {
                    app.spazio_tick();
                }
            });
        }
    }

    /// Gli obiettivi dell'evento (e della sessione) aperti: quelli in corso e i non raggiunti.
    fn spazio_obiettivi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let lang = self.lang.get();
        let obiettivi: Vec<GoalView> = self.core.borrow().space_goals();
        let (accento, pronto) = {
            let c = self.colori.borrow();
            (c.get("accent"), c.get("timer_ready"))
        };
        let scelto = {
            let mut id = self.spazio_scelto.borrow_mut();
            let i = obiettivi.iter().position(|g| g.id == *id).unwrap_or(0);
            *id = obiettivi.get(i).map(|g| g.id.clone()).unwrap_or_default();
            i
        };
        let righe: Vec<Obiettivo> = obiettivi
            .iter()
            .map(|g| {
                let mancato = g.place == "missed";
                let frazione = g.fraction.unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                Obiettivo {
                    id: g.id.as_str().into(),
                    titolo: g.title.as_str().into(),
                    mancato,
                    misurabile: g.fraction.is_some(),
                    frazione,
                    colore: mescola(accento, pronto, frazione),
                    progresso: g.progress.as_str().into(),
                    resto: if mancato { t(lang, "Obiettivo non raggiunto", "Goal not reached").into() } else { g.countdown.as_str().into() },
                }
            })
            .collect();
        let voci: Vec<Voce> = obiettivi
            .iter()
            .enumerate()
            .map(|(i, g)| Voce { id: g.id.as_str().into(), testo: g.title.as_str().into(), nota: "".into(), scelta: i == scelto, attiva: true, ..Default::default() })
            .collect();
        self.spazio_righe.set_vec(righe);
        d.set_obiettivi(ModelRc::from(self.spazio_righe.clone()));
        d.set_obiettivi_voci(ModelRc::new(VecModel::from(voci)));
        d.set_obiettivo_scelto(scelto as i32);
        let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_default();
        let nome = self.eventi.iter().find(|e| e.id == evento).map_or(evento, |e| e.nome.clone());
        d.set_obiettivo_vuoto(
            if lang == Lang::It {
                format!("Nessun obiettivo per {nome}.\nClic qui per crearne uno: un tempo da battere, una media, tot solve al giorno…")
            } else {
                format!("No goals for {nome}.\nClick here to create one: a time to beat, an average, so many solves a day…")
            }
            .into(),
        );
    }

    /// Ogni secondo: il conto alla rovescia; a giorno nuovo si rifà tutto.
    fn spazio_tick(&self) {
        if self.spazio_oggi.get().1 != Self::oggi() {
            self.spazio();
            return;
        }
        let righe = &self.spazio_righe;
        for i in 0..righe.row_count() {
            let Some(mut r) = righe.row_data(i) else { continue };
            if r.mancato {
                continue;
            }
            let Some(resto) = self.core.borrow().goal_countdown(&r.id) else { continue };
            if r.resto != resto.as_str() {
                r.resto = resto.into();
                righe.set_row_data(i, r);
            }
        }
    }

    // -- fiamma ---------------------------------------------------------------------------------

    /// La striscia colorata con il colore della streak (rifatta solo se il colore cambia). La
    /// prima volta il PNG si decodifica in un thread: il riquadro si colora quando è pronto.
    pub fn fiamma_dipingi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let colore = self.fiamma_colore.get();
        let Some(sprite) = FIAMMA.get() else {
            if !self.fiamma_carica.replace(true) {
                std::thread::spawn(|| {
                    let png = include_bytes!("../../ui/immagini/fiamma.png");
                    if let Ok(img) = image::load_from_memory(png) {
                        let _ = FIAMMA.set(img.to_rgba8());
                        sull_app(|app| app.fiamma_dipingi());
                    }
                });
            }
            return;
        };
        if self.fiamma_dipinta.get() == Some(colore) {
            return;
        }
        self.fiamma_dipinta.set(Some(colore));
        let d = ui.global::<Dati>();
        d.set_fiamma_cella((sprite.width() / 10) as i32);
        d.set_fiamma(slint::Image::from_rgba8(fiamma_colorata(sprite, colore)));
    }

    /// Fa partire l'animazione (clic sulla fiamma, prima solve del giorno): solo con la streak
    /// accesa e le animazioni della streak attive.
    pub fn fiamma_gioca(&self) {
        if !self.fiamma_attiva.get() {
            return;
        }
        self.fiamma_inizio.set(Instant::now());
        let me = self.me.clone();
        self.fiamma_timer.start(TimerMode::Repeated, PASSO_FIAMMA, move || {
            let Some(app) = me.upgrade() else { return };
            let Some(ui) = app.ui.upgrade() else { return };
            let n = (app.fiamma_inizio.get().elapsed().as_secs_f64() * 30.0) as i32;
            if n >= FOTOGRAMMI - 1 {
                app.fiamma_ferma();
            } else {
                ui.global::<Dati>().set_fiamma_fotogramma(n);
            }
        });
    }

    fn fiamma_ferma(&self) {
        self.fiamma_timer.stop();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Dati>().set_fiamma_fotogramma(0);
        }
    }

    // -- gesti ----------------------------------------------------------------------------------

    /// Un clic su un riquadro apre la sua vista completa, come in `personal.py`: attività e
    /// streak il Profilo su Attività; "Rispetto al solito" (nell'app Python il Riepilogo di
    /// oggi, pagina ancora vuota) e gli obiettivi non sono ancora pronti.
    pub fn spazio_carta(&self, chiave: &str) {
        if self.occupato() {
            return;
        }
        match chiave {
            "activity" | "streak" => self.apri_profilo_su(Some("activity")),
            _ => self.non_ancora("spazio"),
        }
    }

    pub fn solito_riferimento(&self, chiave: &str) {
        if self.occupato() {
            return;
        }
        self.imposta("improvement_ref", Value::from(chiave));
        self.spazio();
    }

    pub fn obiettivo_scegli(&self, id: &str) {
        *self.spazio_scelto.borrow_mut() = id.to_owned();
        self.spazio_obiettivi();
    }

    /// La × dell'obiettivo non raggiunto: va nell'archivio.
    pub fn obiettivo_chiudi(&self) {
        if self.occupato() {
            return;
        }
        let id = self.spazio_scelto.borrow().clone();
        let esito = self.core.borrow_mut().archive_goal(&id).map(|_| ()).map_err(|e| e.to_string());
        self.prova(esito, |_| self.spazio_obiettivi());
    }
}

/// Il modello delle righe degli obiettivi: lo stesso per tutta la vita dell'app, così il conto
/// alla rovescia cambia una riga sola.
pub(super) fn righe_obiettivi() -> Rc<VecModel<Obiettivo>> {
    Rc::new(VecModel::default())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn la_fiamma_si_colora_come_in_qt() {
        // bianco pieno → il colore; trasparente → colore pieno con trasparenza 0; metà → a metà
        let sprite = image::RgbaImage::from_raw(3, 1, vec![255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 128]).unwrap();
        let rosso = Color::from_rgb_u8(200, 40, 20);
        let b = fiamma_colorata(&sprite, rosso);
        let p = b.as_slice();
        assert_eq!((p[0].r, p[0].g, p[0].b, p[0].a), (200, 40, 20, 255));
        assert_eq!(p[1].a, 0);
        assert_eq!((p[2].r, p[2].a), (100, 128));
    }

    #[test]
    fn colore_della_barra_e_riferimenti() {
        let a = Color::from_rgb_u8(0, 0, 0);
        let b = Color::from_rgb_u8(200, 100, 50);
        assert_eq!(mescola(a, b, 0.5), Color::from_rgb_u8(100, 50, 25));
        assert_eq!(mescola(a, b, 3.0), b);
        assert_eq!(maiuscola("ultimi 7 giorni"), "Ultimi 7 giorni");
        assert_eq!(nome_riferimento(Lang::En, "boh"), "last 30 days");
    }
}
