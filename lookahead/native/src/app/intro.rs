//! Animazione d'avvio (come `cstimerpro/ui/intro.py` e `_columns_enter` dell'app Python):
//! il logo compare al centro con un'onda di luce e il nome dell'app, poi vola nell'intestazione
//! della colonna sinistra mentre lo sfondo si apre e le tre colonne salgono una dopo l'altra.
//!
//! Regola del timer: appena si preme un tasto per partire (o si apre una vista/finestra) l'intro
//! si ferma subito e porta tutto allo stato finale, così il thread dell'interfaccia resta libero.

use std::time::{Duration, Instant};

use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, TimerMode};

use super::App;
use crate::Intro;

/// Durata dell'animazione del logo a velocità 100% (ms), come `DURATION` in `intro.py`.
const DURATA_MS: f64 = 1700.0;
/// Lato del logo al centro (px), come `LOGO` in `intro.py`.
const LOGO: f64 = 176.0;
/// Punto di `t` in cui comincia l'entrata sfalsata delle colonne (`t >= 0.58` in `intro.py`).
const COLONNE_APRI: f64 = 0.58;
/// Durata e passo dell'entrata delle tre colonne (`SLOW + 80` e `90 * i` in `main_window.py`).
const COLONNA_MS: f64 = 540.0;
const COLONNA_PASSO_MS: f64 = 90.0;
const COLONNA_DY: f64 = 18.0;

#[derive(Default)]
pub(super) struct StatoIntro {
    attiva: bool,
    inizio: Option<Instant>,
    scala: f64,
    timer: slint::Timer,
}

/// I valori di un fotogramma dell'animazione, calcolati in modo puro dal tempo trascorso.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fotogramma {
    cover: f32,
    onda_raggio: f32,
    onda_opacita: f32,
    anello_raggio: f32,
    anello_opacita: f32,
    logo_lato: f32,
    logo_opacita: f32,
    logo_volo: f32,
    titolo_opacita: f32,
    titolo_dy: f32,
    col_op: [f32; 3],
    col_dy: [f32; 3],
}

/// Avanzamento 0..1 della fase tra `a` e `b`.
fn seg(t: f64, a: f64, b: f64) -> f64 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// `QEasingCurve::OutCubic`.
fn out_cubic(x: f64) -> f64 {
    let u = 1.0 - x;
    1.0 - u * u * u
}

/// `QEasingCurve::InOutCubic`.
fn in_out_cubic(x: f64) -> f64 {
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

/// `QEasingCurve::OutBack` (overshoot predefinito di Qt: 1,70158).
fn out_back(x: f64) -> f64 {
    const S: f64 = 1.70158;
    let u = x - 1.0;
    u * u * ((S + 1.0) * u + S) + 1.0
}

/// Durata totale in millisecondi (logo + ultima colonna) a scala `scala`.
fn durata_totale_ms(scala: f64) -> f64 {
    let fine_colonne = DURATA_MS * COLONNE_APRI + 2.0 * COLONNA_PASSO_MS + COLONNA_MS;
    fine_colonne.max(DURATA_MS) * scala
}

fn fotogramma(ms: f64, scala: f64) -> Fotogramma {
    let scala = scala.max(0.001);
    let t = (ms / (DURATA_MS * scala)).clamp(0.0, 1.0);
    let cover = 1.0 - out_cubic(seg(t, 0.6, 0.95));

    let wave = seg(t, 0.08, 0.6);
    let (onda_raggio, onda_opacita, anello_raggio, anello_opacita) = if wave > 0.0 && wave < 1.0 {
        let w = out_cubic(wave);
        (LOGO * (0.6 + 1.6 * w), 0.38 * (1.0 - wave), LOGO * (0.55 + 0.9 * w), 0.5 * (1.0 - wave))
    } else {
        (0.0, 0.0, 0.0, 0.0)
    };

    let appear = seg(t, 0.0, 0.3);
    let logo_lato = LOGO * (0.55 + 0.45 * out_back(appear));
    let logo_opacita = (appear * 1.6).min(1.0);
    let logo_volo = in_out_cubic(seg(t, 0.55, 0.9));

    let text_in = out_cubic(seg(t, 0.14, 0.4));
    let text_out = 1.0 - seg(t, 0.52, 0.64);
    let titolo_opacita = text_in * text_out;
    let titolo_dy = 14.0 * (1.0 - text_in);

    let mut col_op = [0.0f32; 3];
    let mut col_dy = [COLONNA_DY as f32; 3];
    for i in 0..3 {
        let inizio = (DURATA_MS * COLONNE_APRI + i as f64 * COLONNA_PASSO_MS) * scala;
        let p = ((ms - inizio) / (COLONNA_MS * scala)).clamp(0.0, 1.0);
        let e = out_cubic(p);
        col_op[i] = e as f32;
        col_dy[i] = (COLONNA_DY * (1.0 - e)) as f32;
    }

    Fotogramma {
        cover: cover as f32,
        onda_raggio: onda_raggio as f32,
        onda_opacita: onda_opacita as f32,
        anello_raggio: anello_raggio as f32,
        anello_opacita: anello_opacita as f32,
        logo_lato: logo_lato as f32,
        logo_opacita: logo_opacita as f32,
        logo_volo: logo_volo as f32,
        titolo_opacita: titolo_opacita as f32,
        titolo_dy: titolo_dy as f32,
        col_op,
        col_dy,
    }
}

/// Gradiente radiale dell'onda dietro al logo: dal colore `accento` al centro a `accento2`
/// trasparente sul bordo. Si calcola una sola volta all'avvio dell'intro.
fn onda_immagine(accento: Color, accento2: Color) -> Image {
    const N: u32 = 128;
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(N, N);
    let centro = (N as f64 - 1.0) / 2.0;
    let r_max = N as f64 / 2.0;
    let rgb = |c: Color| [c.red() as f64, c.green() as f64, c.blue() as f64];
    let (a1, a2) = (rgb(accento), rgb(accento2));
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let x = (i as u32 % N) as f64 - centro;
        let y = (i as u32 / N) as f64 - centro;
        let d = ((x * x + y * y).sqrt() / r_max).clamp(0.0, 1.0);
        let a = 1.0 - d;
        let mix = |k: usize| (a1[k] * (1.0 - d) + a2[k] * d).round().clamp(0.0, 255.0) as u8;
        *px = Rgba8Pixel { r: mix(0), g: mix(1), b: mix(2), a: (a * 255.0).round().clamp(0.0, 255.0) as u8 };
    }
    Image::from_rgba8(buf)
}

fn applica(g: &Intro<'_>, f: Fotogramma) {
    g.set_cover(f.cover);
    g.set_onda_raggio(f.onda_raggio);
    g.set_onda_opacita(f.onda_opacita);
    g.set_anello_raggio(f.anello_raggio);
    g.set_anello_opacita(f.anello_opacita);
    g.set_logo_lato(f.logo_lato);
    g.set_logo_opacita(f.logo_opacita);
    g.set_logo_volo(f.logo_volo);
    g.set_titolo_opacita(f.titolo_opacita);
    g.set_titolo_dy(f.titolo_dy);
    g.set_col_sx_op(f.col_op[0]);
    g.set_col_sx_dy(f.col_dy[0]);
    g.set_col_ce_op(f.col_op[1]);
    g.set_col_ce_dy(f.col_dy[1]);
    g.set_col_dx_op(f.col_op[2]);
    g.set_col_dx_dy(f.col_dy[2]);
}

impl App {
    /// Prepara lo stato iniziale dell'animazione d'avvio prima del primo fotogramma (così le
    /// colonne non lampeggiano prima del velo). Ritorna `true` se l'animazione va riprodotta.
    pub fn intro_prepara(&self) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        let (attiva, scala) = {
            let core = self.core.borrow();
            let s = core.settings();
            let ok = s.bool("startup_animation") && s.bool("animations");
            let vel = s.get("animation_speed").as_f64().filter(|v| v.is_finite()).unwrap_or(100.0).clamp(25.0, 400.0);
            (ok, 100.0 / vel)
        };
        if !attiva {
            return false;
        }
        let colori = self.colori.borrow();
        let onda = onda_immagine(colori.get("accent"), colori.get("accent2"));
        drop(colori);
        let g = ui.global::<Intro>();
        g.set_onda_immagine(onda);
        applica(&g, fotogramma(0.0, scala));
        g.set_attiva(true);
        let mut st = self.intro.borrow_mut();
        st.attiva = true;
        st.scala = scala;
        st.inizio = None;
        true
    }

    /// Avvia il timer a ~60 fps dell'animazione d'avvio (chiamato al primo giro del ciclo eventi).
    pub fn intro_avvia(&self) {
        let mut st = self.intro.borrow_mut();
        if !st.attiva {
            return;
        }
        st.inizio = Some(Instant::now());
        let me = self.me.clone();
        st.timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            if let Some(app) = me.upgrade() {
                app.intro_tick();
            }
        });
    }

    fn intro_tick(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let (ms, scala) = {
            let st = self.intro.borrow();
            if !st.attiva {
                return;
            }
            let Some(inizio) = st.inizio else { return };
            (inizio.elapsed().as_secs_f64() * 1000.0, st.scala)
        };
        let totale = durata_totale_ms(scala);
        if ms >= totale {
            self.intro_finisci(true);
            return;
        }
        applica(&ui.global::<Intro>(), fotogramma(ms, scala));
    }

    /// Porta subito l'animazione d'avvio allo stato finale (`naturale`: arrivata in fondo da sé).
    pub fn intro_finisci(&self, naturale: bool) {
        let era_attiva = {
            let mut st = self.intro.borrow_mut();
            st.timer.stop();
            st.inizio = None;
            std::mem::replace(&mut st.attiva, false)
        };
        if let Some(ui) = self.ui.upgrade() {
            let g = ui.global::<Intro>();
            g.set_attiva(false);
            g.set_cover(0.0);
            g.set_onda_opacita(0.0);
            g.set_anello_opacita(0.0);
            g.set_logo_opacita(0.0);
            g.set_titolo_opacita(0.0);
            g.set_col_sx_op(1.0);
            g.set_col_sx_dy(0.0);
            g.set_col_ce_op(1.0);
            g.set_col_ce_dy(0.0);
            g.set_col_dx_op(1.0);
            g.set_col_dx_dy(0.0);
        }
        if era_attiva {
            if naturale {
                self.benvenuto_programma(true);
            }
            self.aggiornamenti_programma_popup(220);
        }
    }

    pub fn intro_attiva(&self) -> bool {
        self.intro.borrow().attiva
    }

    /// Per le schermate senza finestra (`foto.rs`): ferma l'intro alla frazione `t` (0..1).
    pub fn intro_posa(&self, t: f64) {
        let Some(ui) = self.ui.upgrade() else { return };
        let colori = self.colori.borrow();
        let onda = onda_immagine(colori.get("accent"), colori.get("accent2"));
        drop(colori);
        let g = ui.global::<Intro>();
        g.set_onda_immagine(onda);
        applica(&g, fotogramma(t.clamp(0.0, 1.0) * DURATA_MS, 1.0));
        g.set_attiva(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stato_iniziale_e_finale_coerenti() {
        let f0 = fotogramma(0.0, 1.0);
        assert!((f0.cover - 1.0).abs() < 1e-4);
        assert_eq!(f0.logo_volo, 0.0);
        assert_eq!(f0.col_op, [0.0, 0.0, 0.0]);
        assert_eq!(f0.col_dy, [18.0, 18.0, 18.0]);

        let fine = fotogramma(durata_totale_ms(1.0), 1.0);
        assert!(fine.cover < 1e-4);
        assert!((fine.logo_volo - 1.0).abs() < 1e-4);
        assert_eq!(fine.titolo_opacita, 0.0);
        for i in 0..3 {
            assert!((fine.col_op[i] - 1.0).abs() < 1e-4);
            assert!(fine.col_dy[i].abs() < 1e-4);
        }
    }

    #[test]
    fn onda_e_titolo_visibili_al_centro_poi_colonne_sfalsate() {
        let centro = fotogramma(DURATA_MS * 0.30, 1.0);
        assert!(centro.onda_opacita > 0.1);
        assert!(centro.anello_opacita > 0.1);
        assert!(centro.titolo_opacita > 0.5);
        assert!(centro.logo_lato > 160.0);
        assert_eq!(centro.logo_volo, 0.0);

        // subito dopo l'apertura (t = 0.65): sinistra già partita, destra più indietro
        let apri = fotogramma(DURATA_MS * 0.65, 1.0);
        assert!(apri.cover > 0.0 && apri.cover < 1.0);
        assert!(apri.logo_volo > 0.0 && apri.logo_volo < 1.0);
        assert!(apri.col_op[0] > apri.col_op[1]);
        assert!(apri.col_op[1] >= apri.col_op[2]);
    }
}
