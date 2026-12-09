//! "Il tuo spazio" come nel ridisegno del 18 novembre 2026: rispetto al solito (segno e
//! percentuale), attività (streak con la fiamma animata e le ultime settimane) e obiettivi
//! dell'evento aperto. Il disegno è in `ui/spazio.slint`; qui i numeri, i testi e le animazioni.
//! La fiamma a fotogrammi della pagina Attività del Profilo sta qui anche lei.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate};
use la_core::model::Lang;
use serde_json::Value;
use slint::{Color, ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, TimerMode, VecModel};

use super::obiettivi::riga_obiettivo;
use super::{App, sull_app};
use crate::{Dati, Giorno, Obiettivo, Voce, tema};

/// I riquadri che si possono mostrare, nell'ordine predefinito.
const NOMI: [&str; 4] = ["streak", "improvement", "activity", "goal"];
/// Settimane della carta dell'attività (`ACTIVITY_WEEKS` dell'app Tauri): la carta ne mostra
/// quante ne entrano, le più recenti.
const SETTIMANE: usize = 17;
/// La fiamma del Profilo: 90 fotogrammi a 30 al secondo, 10 per riga.
const FOTOGRAMMI: i32 = 90;
const PASSO_FIAMMA: Duration = Duration::from_millis(33);
/// I riferimenti di "rispetto al solito", nell'ordine del menu (`IMPROVEMENT_REFS`).
const RIFERIMENTI: [&str; 5] = ["prev_day", "week", "month", "year", "all"];

/// La fiamma della streak (`streak-flame.svg` del ridisegno): quattro pose per contorno, con la
/// stessa sequenza di comandi; l'esterno cambia in 1,7 s, l'interno in 1,1 s e sfasato di 0,4 s.
const FUORI: [&str; 4] = [
    "M12 22.5C7.6 22.5 4.6 19.4 4.6 15.4C4.6 12 6.6 10 8.2 8C8.6 9.6 9.4 10.4 10.4 10.8C10.2 7.6 11 4.6 13.2 2C13.6 5 15.4 7.4 17 9.2C18.6 11 19.4 13 19.4 15.4C19.4 19.4 16.4 22.5 12 22.5Z",
    "M12 22.5C7.6 22.5 4.6 19.4 4.6 15.4C4.6 12.4 6.4 10.6 7.6 8.8C8.2 10 9.2 10.8 10.4 11.4C9.8 8 10.2 5 11.4 3C12.4 5.4 14.6 6.8 16.4 8.6C18.4 10.6 19.4 13 19.4 15.4C19.4 19.4 16.4 22.5 12 22.5Z",
    "M12 22.5C7.6 22.5 4.6 19.4 4.6 15.4C4.6 11.8 6.8 9.6 8.6 6.8C8.8 8.8 9.6 10 10.6 10.4C10.6 7.4 11.8 4 14.2 1.2C14.4 4.6 15.8 7.6 17.4 9.6C18.8 11.4 19.4 13.2 19.4 15.4C19.4 19.4 16.4 22.5 12 22.5Z",
    "M12 22.5C7.6 22.5 4.6 19.4 4.6 15.4C4.6 12 6.6 10 8.2 8C8.6 9.6 9.4 10.4 10.4 10.8C10.2 7.6 11 4.6 13.2 2C13.6 5 15.4 7.4 17 9.2C18.6 11 19.4 13 19.4 15.4C19.4 19.4 16.4 22.5 12 22.5Z",
];
const DENTRO: [&str; 4] = [
    "M12 21C9.6 21 8.2 19.4 8.2 17.4C8.2 15.6 9.4 14.6 10.2 13.4C10.8 14.2 11.2 14.6 11.8 14.8C11.7 13.4 12.2 12.2 13 11C13.2 12.6 14.2 13.8 15 14.8C15.6 15.6 15.8 16.4 15.8 17.4C15.8 19.4 14.4 21 12 21Z",
    "M12 21C9.6 21 8.2 19.4 8.2 17.4C8.2 15.4 9.2 14.2 9.8 12.8C10.6 13.8 11.2 14.4 11.8 14.8C11.4 13 11.6 11.4 12.2 9.8C12.8 11.8 14 13.2 14.8 14.4C15.5 15.4 15.8 16.4 15.8 17.4C15.8 19.4 14.4 21 12 21Z",
    "M12 21C9.6 21 8.2 19.4 8.2 17.4C8.2 15.8 9.6 15 10.4 14C10.9 14.6 11.3 15 11.8 15.2C11.9 14 12.4 13.2 13.2 12.4C13.3 13.6 14.2 14.4 15 15.2C15.6 15.8 15.8 16.5 15.8 17.4C15.8 19.4 14.4 21 12 21Z",
    "M12 21C9.6 21 8.2 19.4 8.2 17.4C8.2 15.6 9.4 14.6 10.2 13.4C10.8 14.2 11.2 14.6 11.8 14.8C11.7 13.4 12.2 12.2 13 11C13.2 12.6 14.2 13.8 15 14.8C15.6 15.6 15.8 16.4 15.8 17.4C15.8 19.4 14.4 21 12 21Z",
];
/// Fotogrammi al secondo della fiamma della streak.
const PASSO_STREAK: Duration = Duration::from_millis(33);

/// La striscia della fiamma decodificata (una volta sola, in un thread a parte).
static FIAMMA: OnceLock<image::RgbaImage> = OnceLock::new();
/// Quando è partita la fiamma della streak (la fase dipende solo dal tempo).
static PARTENZA: OnceLock<Instant> = OnceLock::new();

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

/// La scritta sotto la percentuale: "vs ultimi 30 giorni".
fn contro_riferimento(lang: Lang, chiave: &str) -> String {
    match chiave {
        "prev_day" => t(lang, "rispetto al giorno prima", "vs the day before"),
        "week" => t(lang, "rispetto agli ultimi 7 giorni", "vs last 7 days"),
        "year" => t(lang, "rispetto agli ultimi 365 giorni", "vs last 365 days"),
        "all" => t(lang, "rispetto a tutte le solve", "vs all time"),
        _ => t(lang, "rispetto agli ultimi 30 giorni", "vs last 30 days"),
    }
}

/// "17 nov" / "17 Nov" da `AAAA-MM-GG`.
fn giorno_breve(lang: Lang, data: &str) -> String {
    const IT: [&str; 12] = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let Ok(d) = NaiveDate::parse_from_str(data, "%Y-%m-%d") else { return data.to_owned() };
    let mesi = if lang == Lang::It { IT } else { EN };
    format!("{} {}", d.day(), mesi[d.month0() as usize])
}

/// Il suggerimento di una casella dell'attività: "17 nov: 3 solve" / "17 Nov: 1 solve".
fn titolo_giorno(lang: Lang, data: &str, solve: usize) -> String {
    let parola = if lang == Lang::It || solve == 1 { "solve" } else { "solves" };
    format!("{}: {solve} {parola}", giorno_breve(lang, data))
}

/// Il giorno più pieno da ogni settimana dell'attività in poi (`solve` = le solve di ogni
/// giorno, da lunedì; la prima voce vale per tutte le settimane).
fn massimi_da(solve: &[usize]) -> Vec<i32> {
    let settimane: Vec<i32> = solve.chunks(7).map(|s| s.iter().copied().max().unwrap_or(0).min(i32::MAX as usize) as i32).collect();
    let mut massimi = vec![0; settimane.len()];
    let mut finora = 0;
    for (i, n) in settimane.iter().enumerate().rev() {
        finora = finora.max(*n);
        massimi[i] = finora;
    }
    massimi
}

/// Le carte di "Il tuo spazio" nella disposizione verticale (`carte`) e larga (`affiancate`).
/// "Rispetto al solito" si nasconde quando oggi non ci sono solve dell'evento aperto oppure
/// durante l'Algorithm trainer (allenare casi non si confronta con le solve normali dell'evento).
fn carte_spazio(chiavi: &[String], oggi_solve: usize, allenamento: bool) -> (Vec<String>, Vec<String>) {
    let nascondi_solito = allenamento || oggi_solve == 0;
    let mut carte: Vec<String> = Vec::new();
    for k in chiavi {
        if nascondi_solito && k == "improvement" {
            continue;
        }
        let carta = if k == "streak" { "activity" } else { k.as_str() };
        if !carte.iter().any(|c| c == carta) {
            carte.push(carta.to_owned());
        }
    }
    // con la colonna larga "rispetto al solito" e attività stanno in una riga ("pair"), al
    // posto della prima delle due (ridisegno del 18 novembre)
    let coppia = carte.iter().any(|c| c == "improvement") && carte.iter().any(|c| c == "activity");
    let mut affiancate: Vec<String> = Vec::new();
    for c in &carte {
        let voce = if coppia && (c == "improvement" || c == "activity") { "pair" } else { c.as_str() };
        if !affiancate.iter().any(|a| a == voce) {
            affiancate.push(voce.to_owned());
        }
    }
    (carte, affiancate)
}

/// Lo scarto senza segno: il segno lo disegna l'icona (meno = più veloce).
fn senza_segno(delta: &str) -> String {
    delta.trim_start_matches(['+', '-', '\u{2212}']).trim().to_owned()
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

// -- fiamma della streak ------------------------------------------------------------------------

/// Un pezzo di un percorso SVG: un comando o un numero.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pezzo {
    Comando(char),
    Numero(f32),
}

fn pezzi(d: &str) -> Vec<Pezzo> {
    let mut out = Vec::new();
    let mut numero = String::new();
    let chiudi = |numero: &mut String, out: &mut Vec<Pezzo>| {
        if !numero.is_empty() {
            out.push(Pezzo::Numero(numero.parse().unwrap_or(0.0)));
            numero.clear();
        }
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            chiudi(&mut numero, &mut out);
            out.push(Pezzo::Comando(c));
        } else if c == '-' && !numero.is_empty() {
            chiudi(&mut numero, &mut out);
            numero.push(c);
        } else if c.is_ascii_digit() || c == '.' || c == '-' {
            numero.push(c);
        } else {
            chiudi(&mut numero, &mut out);
        }
    }
    chiudi(&mut numero, &mut out);
    out
}

/// `keySplines=".45 0 .55 1"`: la curva di Bézier da 0 a 1 risolta in x.
fn morbido(u: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.45f32, 0.0f32, 0.55f32, 1.0f32);
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < u { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, y1, y2)
}

/// Il contorno alla fase `fase` (0..1) del giro: tra due pose, con la curva dello SVG.
fn posa(pose: &[&str; 4], fase: f32) -> String {
    let fase = fase.rem_euclid(1.0) * 3.0;
    let k = (fase.floor() as usize).min(2);
    let u = morbido(fase - k as f32);
    let (a, b) = (pezzi(pose[k]), pezzi(pose[k + 1]));
    let mut out = String::with_capacity(pose[k].len() + 32);
    for (pa, pb) in a.iter().zip(b.iter()) {
        match (pa, pb) {
            (Pezzo::Comando(c), _) => out.push(*c),
            (Pezzo::Numero(x), Pezzo::Numero(y)) => {
                if !out.ends_with(|c: char| c.is_ascii_alphabetic()) {
                    out.push(' ');
                }
                out.push_str(&format!("{:.2}", x + (y - x) * u));
            }
            (Pezzo::Numero(x), _) => out.push_str(&format!(" {x}")),
        }
    }
    out
}

impl App {
    fn oggi() -> i32 {
        Local::now().date_naive().num_days_from_ce()
    }

    /// Ridisegna tutto il riquadro: disposizione, confronto, streak, attività, obiettivi.
    pub(super) fn spazio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let lang = self.lang.get();
        let oggi = Self::oggi();
        let (mostra, chiavi, animazioni, riferimento, media_oggi, media_periodo) = {
            let core = self.core.borrow();
            let s = core.settings();
            let mut chiavi: Vec<String> = Vec::new();
            for k in s.get("dashboard_widgets").as_array().into_iter().flatten().filter_map(Value::as_str) {
                if NOMI.contains(&k) && !chiavi.iter().any(|c| c == k) {
                    chiavi.push(k.to_owned());
                }
            }
            if chiavi.is_empty() && s.get("dashboard_widgets").as_array().is_none() {
                chiavi = NOMI.iter().map(|k| (*k).to_owned()).collect();
            }
            let rif = s.str("improvement_ref");
            let rif = if RIFERIMENTI.contains(&rif) { rif.to_owned() } else { "month".to_owned() };
            (s.bool("dashboard_show"), chiavi, s.bool("streak_animation"), rif, s.bool("dashboard_day_mean"), s.bool("dashboard_period_mean"))
        };
        d.set_spazio_mostra(mostra);
        if !mostra {
            self.fiamma_ferma();
            self.fiamma_spazio.stop();
            self.spazio_timer.stop();
            return;
        }
        let (spazio, allenamento) = {
            let core = self.core.borrow();
            (core.space_weeks(oggi, SETTIMANE), core.open_session_info().kind == "training")
        };

        // streak e attività stanno nella stessa carta, al posto della prima delle due. "Rispetto
        // al solito" si toglie senza solve di oggi dell'evento e durante l'Algorithm trainer
        // (l'attività resta da sola, larga)
        let (carte_s, affiancate_s) = carte_spazio(&chiavi, spazio.improvement.today_count, allenamento);
        let carte: Vec<slint::SharedString> = carte_s.into_iter().map(Into::into).collect();
        let affiancate: Vec<slint::SharedString> = affiancate_s.into_iter().map(Into::into).collect();
        d.set_spazio_affiancate(ModelRc::new(VecModel::from(affiancate)));
        d.set_spazio_widget(ModelRc::new(VecModel::from(carte)));
        d.set_spazio_streak(chiavi.iter().any(|k| k == "streak"));
        d.set_spazio_griglia(chiavi.iter().any(|k| k == "activity"));

        // streak: la fiamma prende il colore della lunghezza, grigia senza serie; si muove con
        // la streak accesa oggi (e le animazioni della streak attive)
        let streak = &spazio.streak;
        d.set_streak_n(streak.length.to_string().into());
        d.set_streak_giorni(if streak.length == 1 { t(lang, "giorno", "day") } else { t(lang, "giorni", "days") }.into());
        let titolo = match streak.length {
            0 => t(lang, "Nessuna serie in corso", "No streak going"),
            1 => t(lang, "1 giorno di fila", "1 day in a row"),
            n => format!("{n} {}", t(lang, "giorni di fila", "days in a row")),
        };
        let sotto = if streak.active {
            t(lang, "oggi hai già cubato", "you already cubed today")
        } else if streak.length > 0 {
            t(lang, "fai una solve oggi per tenerla viva", "do a solve today to keep it alive")
        } else {
            t(lang, "fai una solve oggi per cominciarne una", "do a solve today to start one")
        };
        let lunga = if streak.longest > 1 { format!(" · {} {}", t(lang, "la più lunga:", "longest:"), streak.longest) } else { String::new() };
        d.set_streak_nota(format!("{titolo}: {sotto}{lunga}").into());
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
        self.fiamma_streak(streak.active && animazioni);
        let (prima, giorno) = self.spazio_oggi.replace((spazio.today_count, oggi));
        if giorno == oggi && prima == 0 && spazio.today_count > 0 {
            self.fiamma_gioca();
        }

        // rispetto al solito: il segno (meno = più veloce) e la percentuale
        let r = &spazio.improvement;
        d.set_solito_rif(contro_riferimento(lang, &riferimento).into());
        let voci: Vec<Voce> = RIFERIMENTI
            .iter()
            .map(|k| Voce { id: (*k).into(), testo: nome_riferimento(lang, k).into(), scelta: *k == riferimento, attiva: true, ..Default::default() })
            .collect();
        d.set_solito_voci(ModelRc::new(VecModel::from(voci)));
        if r.today_count == 0 {
            d.set_solito_stato(0);
            d.set_solito_parola(t(lang, "Oggi non ci sono ancora solve di questo evento.", "No solves of this event today yet.").into());
        } else if r.usual_count == 0 || r.faster.is_none() {
            d.set_solito_stato(1);
            d.set_solito_parola(t(lang, "Non ci sono solve con cui confrontare la giornata.", "There are no solves to compare the day with.").into());
        } else {
            d.set_solito_stato(2);
            d.set_solito_veloce(r.faster == Some(true));
            d.set_solito_valore(senza_segno(&r.delta).into());
            d.set_solito_nota(
                if lang == Lang::It {
                    format!("Oggi {} su {} solve · di solito {} su {}", r.today, r.today_count, r.usual, r.usual_count)
                } else {
                    format!("Today {} over {} solves · usually {} over {}", r.today, r.today_count, r.usual, r.usual_count)
                }
                .into(),
            );
            let stile = ui.global::<crate::Stile>();
            d.set_solito_colore(if r.faster == Some(true) { stile.get_ok() } else { stile.get_pericolo() });
        }

        // dentro "rispetto al solito", se scelte: la media di oggi e quella del periodo del
        // confronto, con quante solve
        let solve_n = |n: usize| if lang == Lang::It || n == 1 { format!("{n} solve") } else { format!("{n} solves") };
        d.set_media_oggi_on(media_oggi);
        d.set_media_periodo_on(media_periodo);
        d.set_media_oggi_nome(t(lang, "Oggi", "Today").into());
        d.set_media_periodo_nome(nome_riferimento(lang, &riferimento).into());
        let valore = |testo: &str, n: usize| if n == 0 || testo.is_empty() || testo == "-" { "–".to_owned() } else { testo.to_owned() };
        d.set_media_oggi(valore(&r.today, r.today_count).into());
        d.set_media_oggi_n(solve_n(r.today_count).into());
        d.set_media_periodo(valore(&r.usual, r.usual_count).into());
        d.set_media_periodo_n(solve_n(r.usual_count).into());

        // attività: settimane intere da lunedì a domenica (come nell'app Tauri); la carta ne
        // mostra quante ne entrano e le accende rispetto al giorno più pieno di quelle
        let giorni: Vec<Giorno> = spazio
            .activity
            .iter()
            .map(|g| Giorno {
                titolo: if g.future { Default::default() } else { titolo_giorno(lang, &g.date, g.count).into() },
                solve: g.count.min(i32::MAX as usize) as i32,
                futuro: g.future,
            })
            .collect();
        let solve: Vec<usize> = spazio.activity.iter().map(|g| g.count).collect();
        d.set_attivita_massimi(ModelRc::new(VecModel::from(massimi_da(&solve))));
        d.set_attivita(ModelRc::new(VecModel::from(giorni)));
        d.set_attivita_oggi(format!("{} {}", spazio.today_count, t(lang, "oggi", "today")).into());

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

    /// Gli obiettivi della sessione aperta: in corso, raggiunti e non raggiunti (finché non si
    /// archiviano).
    pub(super) fn spazio_obiettivi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        let lang = self.lang.get();
        let righe: Vec<Obiettivo> = self.core.borrow().space_goals().iter().map(|g| riga_obiettivo(g, lang)).collect();
        self.spazio_righe.set_vec(righe);
        d.set_obiettivi(ModelRc::from(self.spazio_righe.clone()));
        d.set_obiettivo_vuoto(t(lang, "Nessun obiettivo per questa sessione.", "No goals for this session.").into());
    }

    /// Ogni secondo: il tempo che resta degli obiettivi in corso; a giorno nuovo, o quando un
    /// obiettivo finisce, si rifà tutto.
    fn spazio_tick(&self) {
        if self.spazio_oggi.get().1 != Self::oggi() {
            self.spazio();
            self.obiettivi_elenchi();
            return;
        }
        let righe = &self.spazio_righe;
        let mut finito = false;
        for i in 0..righe.row_count() {
            let Some(mut r) = righe.row_data(i) else { continue };
            if r.stato != 0 {
                continue;
            }
            let Some(resto) = self.core.borrow().goal_countdown(&r.id) else { continue };
            if resto.is_empty() && !r.resto.is_empty() {
                finito = true;
                break;
            }
            if r.resto != resto.as_str() {
                r.resto = resto.into();
                righe.set_row_data(i, r);
            }
        }
        if self.obiettivi_tick() || finito {
            self.spazio_obiettivi();
            self.obiettivi_elenchi();
        }
    }

    // -- fiamma della streak --------------------------------------------------------------------

    /// Muove la fiamma della streak (`viva`) o la lascia ferma nella prima posa.
    pub(super) fn fiamma_streak(&self, viva: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !viva {
            self.fiamma_spazio.stop();
            let d = ui.global::<Dati>();
            d.set_fiamma_fuori(FUORI[0].into());
            d.set_fiamma_dentro(DENTRO[0].into());
            return;
        }
        if self.fiamma_spazio.running() {
            return;
        }
        let partenza = *PARTENZA.get_or_init(Instant::now);
        let me = self.me.clone();
        self.fiamma_spazio.start(TimerMode::Repeated, PASSO_STREAK, move || {
            let Some(app) = me.upgrade() else { return };
            // durante ispezione e solve il thread dell'interfaccia resta libero
            if app.occupato() {
                return;
            }
            let Some(ui) = app.ui.upgrade() else { return };
            let s = partenza.elapsed().as_secs_f32();
            let d = ui.global::<Dati>();
            d.set_fiamma_fuori(posa(&FUORI, s / 1.7).into());
            d.set_fiamma_dentro(posa(&DENTRO, (s + 0.4) / 1.1).into());
        });
    }

    // -- fiamma del Profilo ---------------------------------------------------------------------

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

    /// "Personalizza": la pagina delle impostazioni di "Il tuo spazio".
    pub fn personalizza_spazio(&self) {
        self.apri_impostazioni_su("stats");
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
    fn riferimenti() {
        assert_eq!(nome_riferimento(Lang::En, "boh"), "Last 30 days");
        assert_eq!(contro_riferimento(Lang::En, "week"), "vs last 7 days");
        assert_eq!(senza_segno("+4.2%"), "4.2%");
        assert_eq!(senza_segno("\u{2212}3%"), "3%");
        assert_eq!(giorno_breve(Lang::It, "2026-11-17"), "17 nov");
    }

    #[test]
    fn caselle_dell_attivita() {
        // tre settimane: la più piena è la prima
        let solve = [40, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 9, 0, 3, 0, 0, 0, 0, 0];
        assert_eq!(massimi_da(&solve), vec![40, 9, 3]);
        assert!(massimi_da(&[]).is_empty());
        assert_eq!(titolo_giorno(Lang::En, "2026-11-17", 1), "17 Nov: 1 solve");
        assert_eq!(titolo_giorno(Lang::En, "2026-11-17", 3), "17 Nov: 3 solves");
        assert_eq!(titolo_giorno(Lang::It, "2026-11-17", 3), "17 nov: 3 solve");
    }

    #[test]
    fn le_pose_della_fiamma_si_fondono() {
        // tutte le pose hanno la stessa sequenza di comandi
        for pose in [&FUORI, &DENTRO] {
            let comandi = |d: &str| pezzi(d).iter().map(|p| matches!(p, Pezzo::Comando(_))).collect::<Vec<_>>();
            for p in pose.iter() {
                assert_eq!(comandi(p), comandi(pose[0]));
            }
        }
        // agli estremi la curva vale 0 e 1, a metà circa 0,5
        assert!(morbido(0.0).abs() < 1e-3 && (morbido(1.0) - 1.0).abs() < 1e-3);
        assert!((morbido(0.5) - 0.5).abs() < 1e-3);
        // la fase 0 è la prima posa
        let zero = posa(&FUORI, 0.0);
        let numeri = |d: &str| pezzi(d).into_iter().filter_map(|p| if let Pezzo::Numero(x) = p { Some(x) } else { None }).collect::<Vec<_>>();
        for (a, b) in numeri(&zero).iter().zip(numeri(FUORI[0]).iter()) {
            assert!((a - b).abs() < 0.01);
        }
        assert!(zero.starts_with("M12.00 22.50C"));
    }

    #[test]
    fn rispetto_al_solito_nascosto_in_trainer_o_senza_solve() {
        let chiavi: Vec<String> = NOMI.iter().map(|s| (*s).to_owned()).collect();
        // sessione normale con solve oggi: rispetto al solito compare (affiancato all'attività)
        let (carte, affiancate) = carte_spazio(&chiavi, 5, false);
        assert_eq!(carte, vec!["activity", "improvement", "goal"]);
        assert_eq!(affiancate, vec!["pair", "goal"]);

        // sessione normale senza solve oggi: rispetto al solito nascosto, attività larga da sola
        let (carte, affiancate) = carte_spazio(&chiavi, 0, false);
        assert_eq!(carte, vec!["activity", "goal"]);
        assert_eq!(affiancate, vec!["activity", "goal"]);

        // Algorithm trainer: anche con solve 3x3 fatte oggi, rispetto al solito resta nascosto
        let (carte, affiancate) = carte_spazio(&chiavi, 12, true);
        assert_eq!(carte, vec!["activity", "goal"]);
        assert_eq!(affiancate, vec!["activity", "goal"]);
    }
}
