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
use crate::{Dati, Giorno, Obiettivo, Voce, tema};

/// I riquadri che si possono mostrare, nell'ordine predefinito.
const NOMI: [&str; 4] = ["streak", "improvement", "activity", "goal"];
/// Settimane dell'attività (`SpacePanel.svelte`).
const SETTIMANE: usize = 17;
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

/// Nome del riferimento nel menu di "Rispetto al solito" (`usualRef_*`).
fn nome_riferimento(lang: Lang, chiave: &str) -> String {
    match chiave {
        "prev_day" => t(lang, "Il giorno prima", "The day before"),
        "week" => t(lang, "Ultimi 7 giorni", "Last 7 days"),
        "year" => t(lang, "Ultimi 365 giorni", "Last 365 days"),
        "all" => t(lang, "Sempre", "All time"),
        _ => t(lang, "Ultimi 30 giorni", "Last 30 days"),
    }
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
        d.set_spazio_widget(ModelRc::new(VecModel::from(if chiavi.is_empty() {
            NOMI.iter().map(|k| slint::SharedString::from(*k)).collect::<Vec<_>>()
        } else {
            chiavi.iter().map(|k| k.as_str().into()).collect()
        })));

        let spazio = self.core.borrow().space_weeks(oggi, SETTIMANE);

        // streak (`SpacePanel.svelte`): la fiamma prende il colore della lunghezza, grigia senza
        // serie; la fiamma animata del Profilo usa lo stesso colore
        let streak = &spazio.streak;
        d.set_streak_titolo(
            match streak.length {
                0 => t(lang, "Nessuna serie in corso", "No streak going"),
                1 => t(lang, "1 giorno di fila", "1 day in a row"),
                n => format!("{n} {}", t(lang, "giorni di fila", "days in a row")),
            }
            .into(),
        );
        d.set_streak_sotto(
            if streak.active {
                t(lang, "Oggi hai già cubato", "You already cubed today")
            } else if streak.length > 0 {
                t(lang, "Fai una solve oggi per tenerla viva", "Do a solve today to keep it alive")
            } else {
                t(lang, "Fai una solve oggi per cominciarne una", "Do a solve today to start one")
            }
            .into(),
        );
        d.set_streak_lunga(
            if streak.longest > 1 { format!("{} {}", t(lang, "La più lunga:", "Longest:"), streak.longest) } else { String::new() }.into(),
        );
        self.fiamma_attiva.set(streak.active && animazioni);
        d.set_fiamma_attiva(streak.active);
        if !self.fiamma_attiva.get() {
            self.fiamma_ferma();
        }
        let colore = tema::colore(streak.color).unwrap_or(Color::from_rgb_u8(0x85, 0x89, 0x91));
        d.set_streak_colore(colore);
        d.set_streak_freddo(streak.length == 0);
        self.fiamma_colore.set(colore);
        self.fiamma_dipingi();
        let (prima, giorno) = self.spazio_oggi.replace((spazio.today_count, oggi));
        if giorno == oggi && prima == 0 && spazio.today_count > 0 {
            self.fiamma_gioca();
        }

        // rispetto al solito: oggi, di solito e lo scarto
        let r = &spazio.improvement;
        d.set_solito_rif(nome_riferimento(lang, &riferimento).into());
        let voci: Vec<Voce> = RIFERIMENTI
            .iter()
            .map(|k| Voce { id: (*k).into(), testo: nome_riferimento(lang, k).into(), scelta: *k == riferimento, attiva: true, ..Default::default() })
            .collect();
        d.set_solito_voci(ModelRc::new(VecModel::from(voci)));
        if r.today_count == 0 {
            d.set_solito_stato(0);
            d.set_solito_parola(t(lang, "Oggi non ci sono ancora solve di questo evento.", "No solves of this event today yet.").into());
        } else if r.usual_count == 0 {
            d.set_solito_stato(1);
            d.set_solito_parola(t(lang, "Non ci sono solve con cui confrontare la giornata.", "There are no solves to compare the day with.").into());
        } else {
            d.set_solito_stato(2);
            d.set_solito_oggi_et(format!("{} · {}", t(lang, "Oggi", "Today"), r.today_count).into());
            d.set_solito_oggi(r.today.as_str().into());
            d.set_solito_base_et(format!("{} · {}", t(lang, "Di solito", "Usually"), r.usual_count).into());
            d.set_solito_base(r.usual.as_str().into());
            d.set_solito_parola(if r.faster == Some(true) { t(lang, "più veloce", "faster") } else { t(lang, "più lento", "slower") }.into());
            d.set_solito_delta(r.delta.as_str().into());
            let stile = ui.global::<crate::Stile>();
            d.set_solito_colore(match r.faster {
                Some(true) => stile.get_ok(),
                Some(false) => stile.get_pericolo(),
                None => stile.get_attenuato(),
            });
        }

        // attività: 17 settimane da lunedì, i giorni futuri restano vuoti
        let picco = spazio.busiest;
        let celle: Vec<Giorno> = spazio
            .activity
            .iter()
            .enumerate()
            .map(|(i, g)| Giorno {
                settimana: (i / 7) as i32,
                giorno: (i % 7) as i32,
                livello: if g.count > 0 && picco > 0 { 0.25 + 0.75 * (g.count as f32 / picco as f32).min(1.0) } else { 0.0 },
                futuro: g.future,
            })
            .collect();
        d.set_attivita_settimane(spazio.activity.len().div_ceil(7) as i32);
        d.set_attivita(ModelRc::new(VecModel::from(celle)));
        d.set_attivita_oggi(format!("{} {}", spazio.today_count, t(lang, "solve oggi", "solves today")).into());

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
        self.spazio_righe.set_vec(righe);
        d.set_obiettivi(ModelRc::from(self.spazio_righe.clone()));
        d.set_obiettivo_vuoto(t(lang, "Nessun obiettivo in corso. Creane uno dalla scheda Nuovo.", "No goals in progress. Create one from the New tab.").into());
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

    pub fn solito_riferimento(&self, chiave: &str) {
        if self.occupato() {
            return;
        }
        self.imposta("improvement_ref", Value::from(chiave));
        self.spazio();
    }

    /// "Gestisci" degli obiettivi: la finestra non c'è ancora.
    pub fn gestisci_obiettivi(&self) {
        if !self.occupato() {
            self.non_ancora("obiettivi");
        }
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
        assert_eq!(nome_riferimento(Lang::En, "boh"), "Last 30 days");
    }
}
