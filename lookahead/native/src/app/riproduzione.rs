//! La riproduzione di una ricostruzione (`ui/riproduzione.slint`; `ReplayDialog.svelte` dell'app
//! Tauri, `ui/replay.py` dell'app Python): gli stati del puzzle dopo lo scramble e dopo ogni
//! mossa (`Core::recon_frames`), il giro di ogni mossa (`Core::recon_turns`) e una vista 3D tutta
//! sua, che si trascina e non gira da sola.
//!
//! Barra o Riproduci: avanti da solo; frecce: una mossa alla volta (indietro gira al contrario);
//! clic su una mossa: si salta a prima di quella mossa e la si vede girare.
//!
//! A velocità 1× la riproduzione dura quanto la solve (tempo senza penalità), quindi va ai TPS
//! della solve: il tempo si divide tra le mosse secondo il peso del loro giro
//! ([`puzzle::peso_giro`]). Diverso apposta dall'app Tauri, dove 1× era un quarto di giro in
//! 320 ms qualunque fosse la solve; senza tempo (0) si torna a quel passo. I giri di seguito
//! partono dove è finito il precedente, non al fotogramma dopo, così non si accumula ritardo.

use std::time::{Duration, Instant};

use la_app::preview::{Preview, Turn};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, TimerMode};

use super::{App, modello, voce};
use crate::puzzle::{self, Anteprima};
use crate::{MossaR, Ripro, Voce, i18n, tema};

/// Le velocità che si possono scegliere (1 = il passo vero della solve).
const VELOCITA: [f64; 7] = [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0];
/// Un fotogramma del giro (`FRAME_MS` dell'app Python).
const FOTOGRAMMA: Duration = Duration::from_millis(15);
/// Una mossa nell'elenco: alta 21 px, larga almeno 2em (26 px) con 6 px ai lati, 2 px tra l'una
/// e l'altra (`.move` dell'app Tauri).
const MOSSA_ALTA: f32 = 21.0;
const MOSSA_MIN: f32 = 26.0;
const MOSSA_LATI: f32 = 12.0;
const MOSSA_SPAZIO: f32 = 2.0;

/// Il giro in corso, oppure (`anima` falso) l'attesa al posto del giro di una mossa che non ha
/// una geometria che gira.
struct Giro {
    inizio: Instant,
    durata: Duration,
    anima: bool,
    avanti: bool,
    /// Finito il giro la riproduzione va avanti da sola.
    poi: bool,
}

pub struct StatoRiproduzione {
    pub aperta: bool,
    /// Gli stati: dopo lo scramble e dopo ogni mossa.
    stati: Vec<Preview>,
    /// Il giro di ogni mossa: `giri[i]` porta da `stati[i]` a `stati[i + 1]`.
    giri: Vec<Option<Turn>>,
    mosse: Vec<String>,
    /// Le mosse fatte: durante un giro è già la posizione di arrivo.
    passo: usize,
    /// Quello che si vede: lo stato `base` con la sua mossa fatta per la `frazione`.
    base: usize,
    frazione: f64,
    in_corso: bool,
    velocita: f64,
    /// Quanto dura un quarto di giro a 1×: il tempo della solve diviso per i pesi dei giri.
    quarto_ms: Option<f64>,
    giro: Option<Giro>,
    vista: Anteprima,
    /// Lo stato che la vista ha già (non si copia a ogni fotogramma).
    in_vista: Option<usize>,
    /// La misura della vista e, per l'elenco delle mosse, la sua larghezza e quella di una cifra.
    lato: (f32, f32),
    elenco: (f32, f32),
}

impl Default for StatoRiproduzione {
    fn default() -> Self {
        StatoRiproduzione {
            aperta: false,
            stati: Vec::new(),
            giri: Vec::new(),
            mosse: Vec::new(),
            passo: 0,
            base: 0,
            frazione: 0.0,
            in_corso: false,
            velocita: 1.0,
            quarto_ms: None,
            giro: None,
            vista: Anteprima::default(),
            in_vista: None,
            lato: (0.0, 0.0),
            elenco: (0.0, 0.0),
        }
    }
}

impl StatoRiproduzione {
    fn ultimo(&self) -> usize {
        self.stati.len().saturating_sub(1)
    }

    /// Il passo di 1× dal tempo della solve: un quarto di giro dura il tempo diviso per la somma
    /// dei pesi dei giri, così tutti i giri insieme durano quanto la solve.
    fn misura_tempo(&mut self, ms: i64) {
        let pesi: f64 = self.giri.iter().map(|g| puzzle::peso_giro(g.as_ref())).sum();
        self.quarto_ms = (ms > 0 && pesi > 0.0).then(|| ms as f64 / pesi);
    }

    /// Ferma il giro in corso portandolo subito alla fine (`settle`).
    fn ferma(&mut self) {
        self.giro = None;
        self.base = self.passo;
        self.frazione = 0.0;
    }

    /// Una mossa avanti o indietro, girando lo strato; con `poi` alla fine si continua.
    fn gira_verso(&mut self, verso: usize, poi: bool) {
        self.gira_verso_da(verso, poi, Instant::now());
    }

    /// Come [`Self::gira_verso`], con il giro che parte a `inizio`.
    fn gira_verso_da(&mut self, verso: usize, poi: bool, inizio: Instant) {
        self.ferma();
        if verso == self.passo || verso > self.ultimo() {
            return;
        }
        let avanti = verso > self.passo;
        // la mossa che gira: indietro è quella che si disfa
        let indice = if avanti { self.passo } else { verso };
        let giro = self.giri.get(indice).cloned().flatten();
        let durata = puzzle::durata_giro(giro.as_ref(), self.quarto_ms, self.velocita);
        self.passo = verso;
        if giro.is_none() {
            // niente rotazione (Clock): si salta di stato, e riproducendo si aspetta il suo tempo
            self.base = self.passo;
            if poi {
                self.giro = Some(Giro { inizio, durata, anima: false, avanti, poi });
            }
            return;
        }
        self.base = indice;
        self.frazione = if avanti { 0.0 } else { 1.0 };
        self.giro = Some(Giro { inizio, durata, anima: true, avanti, poi });
    }

    /// Porta avanti il giro in corso fino ad adesso.
    fn fotogramma(&mut self) {
        self.fotogramma_a(Instant::now());
    }

    /// Porta avanti la riproduzione fino ad `adesso`: un giro finito fa partire il prossimo
    /// dall'istante in cui è finito, e in un fotogramma ne possono finire più d'uno.
    fn fotogramma_a(&mut self, adesso: Instant) {
        loop {
            let Some(g) = &self.giro else { return };
            let t = adesso.saturating_duration_since(g.inizio).as_secs_f64() / g.durata.as_secs_f64().max(1e-6);
            if t < 1.0 {
                if g.anima {
                    self.frazione = if g.avanti { puzzle::ease_in_out(t) } else { 1.0 - puzzle::ease_in_out(t) };
                }
                return;
            }
            let (poi, fine) = (g.poi, g.inizio + g.durata);
            self.ferma();
            if !poi {
                return;
            }
            self.prossima(fine);
        }
    }

    /// Riproducendo, la mossa dopo, che parte a `inizio`; alla fine ci si ferma.
    fn prossima(&mut self, inizio: Instant) {
        if !self.in_corso {
            return;
        }
        if self.passo >= self.ultimo() {
            self.in_corso = false;
        } else {
            self.gira_verso_da(self.passo + 1, true, inizio);
        }
    }

    /// Riproduci / Pausa; alla fine si riparte dall'inizio.
    fn alterna(&mut self) {
        if self.in_corso {
            self.in_corso = false;
            self.ferma();
            return;
        }
        if self.passo >= self.ultimo() {
            self.salta(0);
        }
        self.in_corso = true;
        self.prossima(Instant::now());
    }

    /// Un passo con il giro della mossa.
    fn vai(&mut self, verso: isize) {
        self.in_corso = false;
        self.gira_verso(verso.clamp(0, self.ultimo() as isize) as usize, false);
    }

    /// Salta a una posizione senza girare niente.
    fn salta(&mut self, verso: usize) {
        self.in_corso = false;
        self.passo = verso.min(self.ultimo());
        self.ferma();
    }

    /// Clic su una mossa: a prima della mossa, poi la si vede girare.
    fn mostra(&mut self, indice: usize) {
        self.salta(indice);
        self.gira_verso((indice + 1).min(self.ultimo()), false);
    }

    /// Le mosse dell'elenco al loro posto, andando a capo; e l'altezza di tutto l'elenco.
    fn disponi(&self) -> (Vec<MossaR>, f32) {
        let (largo, cifra) = self.elenco;
        let (mut x, mut y) = (0.0f32, 0.0f32);
        let mut out = Vec::with_capacity(self.mosse.len());
        for m in &self.mosse {
            let w = (m.chars().count() as f32 * cifra + MOSSA_LATI).max(MOSSA_MIN);
            if x > 0.0 && x + w > largo {
                x = 0.0;
                y += MOSSA_ALTA + MOSSA_SPAZIO;
            }
            out.push(MossaR { testo: m.as_str().into(), x, y, w });
            x += w + MOSSA_SPAZIO;
        }
        let alto = if out.is_empty() { 0.0 } else { y + MOSSA_ALTA };
        (out, alto)
    }
}

/// "1,5×": la velocità con il separatore dei decimali dei tempi.
fn velocita_testo(v: f64, sep: &str) -> String {
    format!("{v}×").replace('.', sep)
}

impl App {
    /// I testi fissi della finestra, nella lingua dell'interfaccia.
    pub(super) fn riproduzione_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let t = |chiave: &str| -> slint::SharedString { i18n::tr(lang, chiave).into() };
        let r = ui.global::<Ripro>();
        r.set_titolo(t("replay"));
        r.set_t_riproduci(t("replayPlay"));
        r.set_t_pausa(t("replayPause"));
        r.set_t_inizio(t("replayStart"));
        r.set_t_fine(t("replayEnd"));
        r.set_t_precedente(t("previous"));
        r.set_t_successivo(t("next"));
        r.set_t_velocita(t("replaySpeed"));
        r.set_t_chiudi(t("close"));
        r.set_t_trascina(t("previewHint"));
        self.riproduzione_ui();
    }

    fn separatore(&self) -> String {
        self.core.borrow().settings().str("decimal_sep").to_owned()
    }

    /// Apre la riproduzione della ricostruzione di una solve della sessione aperta.
    pub fn riproduzione_apri(&self, id: &str) {
        if self.occupato() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        let (info, stati, giri) = {
            let core = self.core.borrow();
            (core.recon_info(id), core.recon_frames(id), core.recon_turns(id))
        };
        let (info, stati) = match (info, stati) {
            (Ok(info), Ok(stati)) if info.error.is_empty() && !info.moves.is_empty() && !stati.is_empty() => (info, stati),
            (_, Err(e)) => return self.errore(e),
            _ => return,
        };
        let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_default();
        let (facce, corpo) = self.colori_puzzle(info.puzzle, &evento, &self.cubo_lettere.borrow());
        let ombra = if tema::scuro(self.colori.borrow().get("bg")) { 110 } else { 45 };
        {
            let mut r = self.riproduzione.borrow_mut();
            let (lato, elenco) = (r.lato, r.elenco);
            *r = StatoRiproduzione { aperta: true, stati, giri: giri.unwrap_or_default(), mosse: info.moves, lato, elenco, ..Default::default() };
            r.misura_tempo(info.ms);
            r.vista.puzzle(info.puzzle);
            r.vista.colori(facce, corpo);
            r.vista.ombra = ombra;
        }
        let lang = self.lang.get();
        let mut sotto = i18n::trf(lang, "reconMoves", &[&info.stm.to_string()]);
        if !info.tps.is_empty() {
            sotto += &format!(" · {} TPS", info.tps);
        }
        let r = ui.global::<Ripro>();
        r.set_sotto(sotto.into());
        self.riproduzione_disponi();
        self.riproduzione_ui();
        self.riproduzione_disegna();
        r.set_aperta(true);
        ui.invoke_apri_riproduzione();
    }

    pub fn riproduzione_chiudi(&self) {
        self.ripro_timer.stop();
        {
            let mut r = self.riproduzione.borrow_mut();
            let (lato, elenco) = (r.lato, r.elenco);
            // gli stati non servono più
            *r = StatoRiproduzione { lato, elenco, ..Default::default() };
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Ripro>().set_aperta(false);
            ui.invoke_riprendi_tasti();
        }
    }

    /// Inizio, indietro, Riproduci / Pausa, avanti, fine (pulsanti e tasti).
    pub fn riproduzione_comando(&self, comando: &str) {
        {
            let mut r = self.riproduzione.borrow_mut();
            if !r.aperta {
                return;
            }
            match comando {
                "inizio" => r.salta(0),
                "fine" => {
                    let ultimo = r.ultimo();
                    r.salta(ultimo);
                }
                "indietro" => {
                    let verso = r.passo as isize - 1;
                    r.vai(verso);
                }
                "avanti" => {
                    let verso = r.passo as isize + 1;
                    r.vai(verso);
                }
                "alterna" => r.alterna(),
                _ => return,
            }
        }
        self.riproduzione_avanza();
    }

    /// La barra della posizione: si salta senza girare.
    pub fn riproduzione_salta(&self, passo: i32) {
        self.riproduzione.borrow_mut().salta(passo.max(0) as usize);
        self.riproduzione_avanza();
    }

    /// Clic su una mossa dell'elenco.
    pub fn riproduzione_mossa(&self, indice: i32) {
        self.riproduzione.borrow_mut().mostra(indice.max(0) as usize);
        self.riproduzione_avanza();
    }

    pub fn riproduzione_velocita(&self, id: &str) {
        let Some(v) = id.parse::<f64>().ok().filter(|v| VELOCITA.contains(v)) else { return };
        self.riproduzione.borrow_mut().velocita = v;
        self.riproduzione_ui();
    }

    /// La misura della vista, in pixel logici.
    pub fn riproduzione_vista(&self, w: f32, h: f32) {
        self.riproduzione.borrow_mut().lato = (w.max(0.0), h.max(0.0));
        self.riproduzione_disegna();
    }

    /// La larghezza dell'elenco delle mosse e quella di una cifra del carattere a larghezza fissa.
    pub fn riproduzione_misura_mosse(&self, largo: f32, cifra: f32) {
        let prima = std::mem::replace(&mut self.riproduzione.borrow_mut().elenco, (largo, cifra));
        if prima != (largo, cifra) {
            self.riproduzione_disponi();
        }
    }

    pub fn riproduzione_trascina(&self, dx: f32, dy: f32) {
        self.riproduzione.borrow_mut().vista.trascina(dx as f64, dy as f64);
        self.riproduzione_disegna();
    }

    pub fn riproduzione_doppio(&self) {
        self.riproduzione.borrow_mut().vista.vista_iniziale(None);
        self.riproduzione_disegna();
    }

    /// Per le prove (`LOOKAHEAD_FOTO_PASSI=...;posa:3,0.5`): ferma la riproduzione con la mossa
    /// `indice` fatta per la frazione `t`, così si può fotografare un giro a metà.
    pub fn riproduzione_posa(&self, indice: usize, t: f64) {
        {
            let mut r = self.riproduzione.borrow_mut();
            r.salta(indice);
            r.frazione = t.clamp(0.0, 1.0);
        }
        self.riproduzione_avanza();
    }

    /// Dopo un comando: numeri e pulsanti, disegno e fotogrammi del giro.
    fn riproduzione_avanza(&self) {
        self.riproduzione_ui();
        self.riproduzione_disegna();
        let gira = self.riproduzione.borrow().giro.is_some();
        if !gira {
            self.ripro_timer.stop();
        } else if !self.ripro_timer.running() {
            let me = self.me.clone();
            self.ripro_timer.start(TimerMode::Repeated, FOTOGRAMMA, move || {
                if let Some(app) = me.upgrade() {
                    app.riproduzione.borrow_mut().fotogramma();
                    app.riproduzione_avanza();
                }
            });
        }
    }

    fn riproduzione_disponi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let (mosse, alto) = self.riproduzione.borrow().disponi();
        let r = ui.global::<Ripro>();
        r.set_mosse(modello(mosse));
        r.set_mosse_alto(alto);
    }

    fn riproduzione_ui(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let sep = self.separatore();
        let stato = self.riproduzione.borrow();
        let r = ui.global::<Ripro>();
        r.set_passo(stato.passo as i32);
        r.set_ultimo(stato.ultimo() as i32);
        r.set_in_corso(stato.in_corso);
        r.set_velocita(velocita_testo(stato.velocita, &sep).into());
        let voci: Vec<Voce> =
            VELOCITA.iter().map(|&v| Voce { scelta: v == stato.velocita, ..voce(&v.to_string(), &velocita_testo(v, &sep)) }).collect();
        r.set_voci_velocita(modello(voci));
    }

    pub(super) fn riproduzione_disegna(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let dpr = ui.window().scale_factor() as f64;
        let immagine = {
            let mut guard = self.riproduzione.borrow_mut();
            let r = &mut *guard;
            let (w, h) = r.lato;
            if !r.aperta || r.stati.is_empty() || w < 2.0 || h < 2.0 {
                return;
            }
            let base = r.base.min(r.ultimo());
            if r.in_vista != Some(base) {
                r.vista.stato(r.stati[base].clone());
                r.in_vista = Some(base);
            }
            let giro = r.giri.get(base).cloned().flatten();
            r.vista.mossa(giro, r.frazione);
            r.vista.disegna(w as f64, h as f64, dpr)
        };
        let immagine = match immagine {
            Some(pm) => slint::Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height())),
            None => slint::Image::default(),
        };
        ui.global::<Ripro>().set_immagine(immagine);
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use la_puzzles::Puzzle;

    /// Una riproduzione del 3x3 con le mosse date, senza finestra.
    fn stato(mosse: &[&str]) -> StatoRiproduzione {
        let mut stati = vec![la_app::preview::preview(Puzzle::Cube3, "")];
        let mut testo = String::new();
        for m in mosse {
            testo = format!("{testo} {m}");
            stati.push(la_app::preview::preview(Puzzle::Cube3, testo.trim()));
        }
        StatoRiproduzione {
            aperta: true,
            stati,
            giri: mosse.iter().map(|m| la_app::preview::turn(Puzzle::Cube3, m)).collect(),
            mosse: mosse.iter().map(|m| m.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn avanti_e_indietro_girano_la_mossa_giusta() {
        let mut r = stato(&["R", "U", "R'"]);
        r.vai(1);
        // il giro parte dallo stato 0 e la posizione è già quella di arrivo
        assert_eq!((r.passo, r.base, r.frazione), (1, 0, 0.0));
        assert!(r.giro.as_ref().is_some_and(|g| g.anima && g.avanti && !g.poi));
        r.ferma();
        assert_eq!((r.passo, r.base), (1, 1));
        // indietro si disfa la stessa mossa: base 0, giro al contrario da 1
        r.vai(0);
        assert_eq!((r.passo, r.base, r.frazione), (0, 0, 1.0));
        assert!(r.giro.as_ref().is_some_and(|g| !g.avanti));
        // oltre i bordi non succede niente
        r.ferma();
        r.vai(-1);
        assert!(r.giro.is_none());
        assert_eq!(r.passo, 0);
    }

    #[test]
    fn riproduci_va_fino_in_fondo_e_poi_riparte() {
        let mut r = stato(&["R", "U"]);
        r.velocita = 1000.0;
        r.alterna();
        assert!(r.in_corso);
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(1));
            r.fotogramma();
            if !r.in_corso {
                break;
            }
        }
        assert!(!r.in_corso && r.giro.is_none());
        assert_eq!((r.passo, r.base), (2, 2));
        // alla fine Riproduci ricomincia dall'inizio
        r.alterna();
        assert!(r.in_corso);
        assert_eq!((r.passo, r.base), (1, 0));
        // pausa: il giro arriva subito in fondo
        r.alterna();
        assert!(!r.in_corso && r.giro.is_none());
        assert_eq!((r.passo, r.base, r.frazione), (1, 1, 0.0));
    }

    #[test]
    fn a_1x_dura_quanto_la_solve() {
        // R, U2, R' in un secondo: pesi 1 + 1,25 + 1 = 3,25
        let mut r = stato(&["R", "U2", "R'"]);
        r.misura_tempo(1000);
        let quarto = r.quarto_ms.unwrap();
        assert!((quarto - 1000.0 / 3.25).abs() < 1e-9);
        r.alterna();
        let t0 = r.giro.as_ref().unwrap().inizio;
        let ms = |m: u64| t0 + Duration::from_millis(m);
        // a metà del primo giro
        r.fotogramma_a(ms(150));
        assert_eq!((r.passo, r.base), (1, 0));
        assert!(r.frazione > 0.0 && r.frazione < 1.0);
        // un fotogramma solo dopo 700 ms: R (308 ms) e U2 (385 ms) sono finiti, R' gira
        r.fotogramma_a(ms(700));
        assert_eq!((r.passo, r.base), (3, 2));
        // e partito dove è finito U2, non a 700 ms
        let g = r.giro.as_ref().unwrap();
        let partito = (g.inizio - t0).as_secs_f64() * 1000.0;
        assert!((partito - quarto * 2.25).abs() < 0.01, "{partito}");
        r.fotogramma_a(ms(999));
        assert!(r.in_corso);
        // tutto in un secondo, come la solve (3 mosse: 3 TPS)
        r.fotogramma_a(ms(1001));
        assert!(!r.in_corso && r.giro.is_none());
        assert_eq!(r.passo, 3);
    }

    #[test]
    fn la_velocita_divide_il_tempo_e_senza_tempo_resta_il_passo_di_prima() {
        let mut r = stato(&["R", "U"]);
        r.misura_tempo(800);
        r.velocita = 2.0;
        r.alterna();
        let t0 = r.giro.as_ref().unwrap().inizio;
        r.fotogramma_a(t0 + Duration::from_millis(399));
        assert!(r.in_corso);
        r.fotogramma_a(t0 + Duration::from_millis(401));
        assert!(!r.in_corso);
        // nessun tempo (0): un quarto di giro in 320 ms
        let mut r = stato(&["R"]);
        r.misura_tempo(0);
        assert_eq!(r.quarto_ms, None);
        r.vai(1);
        assert_eq!(r.giro.as_ref().unwrap().durata, Duration::from_millis(320));
    }

    #[test]
    fn clic_su_una_mossa_la_fa_girare() {
        let mut r = stato(&["R", "U", "F"]);
        r.salta(3);
        r.mostra(1);
        assert_eq!((r.passo, r.base, r.frazione), (2, 1, 0.0));
        assert!(r.giro.is_some());
    }

    #[test]
    fn le_mosse_vanno_a_capo() {
        let mut r = stato(&["R", "U", "R'", "U'", "Rw2"]);
        // 7 px a cifra: "R" largo 26, "Rw2" 33; in 60 px ne stanno due per riga
        r.elenco = (60.0, 7.0);
        let (mosse, alto) = r.disponi();
        let righe: Vec<f32> = mosse.iter().map(|m| m.y).collect();
        assert_eq!(righe, vec![0.0, 0.0, 23.0, 23.0, 46.0]);
        assert_eq!(mosse[1].x, 28.0);
        assert_eq!(mosse[4].w, 33.0);
        assert_eq!(alto, 67.0);
    }

    #[test]
    fn velocita_con_il_separatore() {
        assert_eq!(velocita_testo(1.5, ","), "1,5×");
        assert_eq!(velocita_testo(2.0, ","), "2×");
    }
}
