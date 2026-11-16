//! Il grafico dei tempi disegnato in un'immagine, una colonnina per pixel (decimazione M4: per
//! ogni colonna il minimo e il massimo dei punti che ci cadono). Costa lo stesso con 1.000 o
//! 100.000 solve visibili; il mouse sopra non lo ridisegna.

use la_core::Val;
use la_core::timefmt::format_ms;
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// L'intervallo di solve visibile, in posizioni (anche a metà).
#[derive(Clone, Copy, Debug)]
pub struct Vista {
    pub da: f64,
    pub a: f64,
}

impl Vista {
    pub fn tutto(n: usize) -> Vista {
        Vista { da: 0.0, a: n.max(1) as f64 }
    }

    pub fn ampiezza(&self) -> f64 {
        self.a - self.da
    }

    /// Spostata di `quanto` posizioni, senza uscire da 0..n.
    pub fn spostata(&self, quanto: f64, n: usize) -> Vista {
        let n = n.max(1) as f64;
        let w = self.ampiezza().min(n);
        let da = (self.da + quanto).clamp(0.0, n - w);
        Vista { da, a: da + w }
    }

    /// Ingrandita (fattore < 1) o rimpicciolita attorno alla frazione `dove` (0 = sinistra).
    pub fn zoom(&self, fattore: f64, dove: f64, n: usize) -> Vista {
        let n = n.max(1) as f64;
        let w = (self.ampiezza() * fattore).clamp(10f64.min(n), n);
        let centro = self.da + self.ampiezza() * dove;
        let da = (centro - w * dove).clamp(0.0, n - w);
        Vista { da, a: da + w }
    }
}

pub struct Disegno {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    /// Righe della griglia: posizione in pixel fisici dall'alto e testo.
    pub etichette: Vec<(f32, String)>,
}

const SINGOLI: Rgba8Pixel = Rgba8Pixel { r: 0xa8, g: 0xb0, b: 0xc2, a: 0x90 };
const AO12: Rgba8Pixel = Rgba8Pixel { r: 0x6c, g: 0x8c, b: 0xff, a: 0xff };
const RECORD: Rgba8Pixel = Rgba8Pixel { r: 0xff, g: 0xb5, b: 0x47, a: 0xff };
const GRIGLIA: Rgba8Pixel = Rgba8Pixel { r: 0xff, g: 0xff, b: 0xff, a: 0x14 };

struct Tela {
    w: usize,
    h: usize,
    px: SharedPixelBuffer<Rgba8Pixel>,
}

impl Tela {
    fn punto(&mut self, x: usize, y: usize, c: Rgba8Pixel) {
        if x < self.w && y < self.h {
            self.px.make_mut_slice()[y * self.w + x] = c;
        }
    }

    fn colonna(&mut self, x: usize, y0: f64, y1: f64, c: Rgba8Pixel, spessore: usize) {
        let (a, b) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        let (a, b) = (a.floor().max(0.0) as usize, (b.ceil() as usize).min(self.h.saturating_sub(1)));
        let slice = self.px.make_mut_slice();
        for y in a..=b {
            for dx in 0..spessore {
                if x + dx < self.w {
                    slice[y * self.w + x + dx] = c;
                }
            }
        }
    }
}

/// Primo e ultimo centile dei tempi visibili: un tempo fuori dal comune non schiaccia gli altri.
fn scala(valori: &[i64]) -> (f64, f64) {
    if valori.is_empty() {
        return (0.0, 1.0);
    }
    let mut v = valori.to_vec();
    let lo_i = v.len() / 100;
    let hi_i = (v.len() - 1) - v.len() / 100;
    let lo = *v.select_nth_unstable(lo_i).1 as f64;
    let hi = *v.select_nth_unstable(hi_i).1 as f64;
    let margine = ((hi - lo) * 0.08).max(500.0);
    (lo - margine, hi + margine)
}

/// Il grafico di `vista` su una tela di `w` × `h` pixel fisici.
pub fn disegna(valori: &[Val], ao12: &[Val], pb: &[bool], vista: Vista, w: u32, h: u32) -> Disegno {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let mut tela = Tela { w, h, px: SharedPixelBuffer::new(w as u32, h as u32) };
    let n = valori.len();
    let (i0, i1) = (vista.da.floor().max(0.0) as usize, (vista.a.ceil() as usize).min(n));
    let visibili: Vec<i64> = valori[i0.min(i1)..i1].iter().filter_map(|v| v.ms()).collect();
    let (lo, hi) = scala(&visibili);
    let y_di = |ms: i64| (hi - ms as f64) / (hi - lo) * (h - 1) as f64;

    // griglia: un passo "tondo" che dia 4-6 righe
    let mut etichette = Vec::new();
    let passo = [500, 1000, 2000, 5000, 10_000, 20_000, 30_000, 60_000].into_iter().find(|p| (hi - lo) / (*p as f64) <= 6.0).unwrap_or(120_000);
    let mut g = ((lo / passo as f64).ceil() as i64) * passo;
    while (g as f64) < hi {
        let y = y_di(g);
        for x in 0..w {
            tela.punto(x, y as usize, GRIGLIA);
        }
        etichette.push((y as f32, format_ms(g, false, ".", false)));
        g += passo;
    }

    let colonne = |serie: &[Val], tela: &mut Tela, colore: Rgba8Pixel, spessore: usize| {
        let mut prima: Option<f64> = None;
        for x in 0..w {
            let a = vista.da + vista.ampiezza() * x as f64 / w as f64;
            let b = vista.da + vista.ampiezza() * (x + 1) as f64 / w as f64;
            let (a, b) = (a.floor().max(0.0) as usize, (b.ceil() as usize).min(n));
            let (mut min, mut max, mut primo, mut ultimo) = (f64::MAX, f64::MIN, None, None);
            for v in serie[a.min(b)..b].iter().filter_map(|v| v.ms()) {
                let y = y_di(v);
                min = min.min(y);
                max = max.max(y);
                primo.get_or_insert(y);
                ultimo = Some(y);
            }
            let (Some(primo), Some(ultimo)) = (primo, ultimo) else { continue };
            if let Some(p) = prima {
                tela.colonna(x, p, primo, colore, spessore);
            }
            tela.colonna(x, min, max, colore, spessore);
            prima = Some(ultimo);
        }
    };
    // singoli a punti, come nell'app: uno per solve (fuori scala non si disegnano)
    for (i, v) in valori.iter().enumerate().take(i1).skip(i0) {
        if let Some(ms) = v.ms() {
            let y = y_di(ms);
            if (0.0..h as f64).contains(&y) {
                let x = ((i as f64 + 0.5 - vista.da) / vista.ampiezza() * w as f64) as usize;
                tela.punto(x, y as usize, SINGOLI);
                tela.punto(x + 1, y as usize, SINGOLI);
                tela.punto(x, y as usize + 1, SINGOLI);
                tela.punto(x + 1, y as usize + 1, SINGOLI);
            }
        }
    }
    colonne(ao12, &mut tela, AO12, 2);

    // record: un quadratino giallo (pochi, si disegnano uno per uno)
    for (i, _) in pb.iter().enumerate().skip(i0).take(i1.saturating_sub(i0)).filter(|(_, p)| **p) {
        if let Some(ms) = valori[i].ms() {
            let x = ((i as f64 + 0.5 - vista.da) / vista.ampiezza() * w as f64) as usize;
            let y = y_di(ms) as usize;
            for dy in 0..4 {
                for dx in 0..4 {
                    tela.punto((x + dx).saturating_sub(2), (y + dy).saturating_sub(2), RECORD);
                }
            }
        }
    }
    Disegno { immagine: tela.px, etichette }
}

/// Il testo del riquadro sotto il mouse: la solve in quella colonna. Niente ridisegno.
pub fn sopra(valori: &[Val], vista: Vista, frazione: f64) -> String {
    let i = (vista.da + vista.ampiezza() * frazione.clamp(0.0, 1.0)) as usize;
    match valori.get(i) {
        Some(v) if v.is_dnf() => format!("#{} DNF", i + 1),
        Some(v) => v.ms().map(|ms| format!("#{} {}", i + 1, format_ms(ms, false, ".", false))).unwrap_or_default(),
        None => String::new(),
    }
}
