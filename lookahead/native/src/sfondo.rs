//! L'immagine di sfondo: letta, ridotta e sfocata in un thread (un JPEG 4K costa decine di
//! millisecondi), poi passata alla finestra. Il primo disegno non la aspetta.
//!
//! Il vetro dei pannelli è la stessa immagine ridotta a metà e sfocata, che la finestra
//! ingrandisce: sembra una sfocatura di ~22 px, come `backdrop-filter` nell'app Tauri, ma si
//! calcola una volta sola e non a ogni fotogramma. Con un'immagine più piccola (240 px, prima del
//! 18 novembre 2026) l'ingrandimento lasciava vedere i quadretti.

use std::path::{Path, PathBuf};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use slint::ComponentHandle;

use crate::{AppWindow, Dati};

/// Larghezza del vetro e sfocatura (in pixel del vetro: circa la metà di quelli dello schermo).
const VETRO_LARGO: u32 = 960;
const VETRO_SIGMA: f32 = 11.0;

/// Foto ridotta (al massimo 1920 px di larghezza), vetro (ridotto e sfocato) e quanto è chiara.
pub type Immagini = (SharedPixelBuffer<Rgba8Pixel>, SharedPixelBuffer<Rgba8Pixel>, Luce);

/// Quanto è chiara la foto: la luminanza (da 0 a 1, come il contrasto WCAG) del suo quarto più
/// scuro e del suo quarto più chiaro (25° e 75° percentile). Serve a `tema::opacita_foto`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Luce {
    pub scura: f64,
    pub chiara: f64,
}

/// Misura la luce di un'immagine (un pixel su tre basta).
fn luce(img: &image::RgbaImage) -> Luce {
    let lin: [f32; 256] = std::array::from_fn(|v| {
        let c = v as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    let mut l: Vec<f32> = img.pixels().step_by(3).map(|p| 0.2126 * lin[p[0] as usize] + 0.7152 * lin[p[1] as usize] + 0.0722 * lin[p[2] as usize]).collect();
    if l.is_empty() {
        return Luce { scura: 0.0, chiara: 0.0 };
    }
    let n = l.len();
    let mut quantile = |q: f64| *l.select_nth_unstable_by(((n - 1) as f64 * q).round() as usize, f32::total_cmp).1 as f64;
    Luce { scura: quantile(0.25), chiara: quantile(0.75) }
}

/// Legge e prepara l'immagine; lento: fuori dal thread dell'interfaccia.
pub fn prepara(percorso: &Path) -> Option<Immagini> {
    let img = image::open(percorso).ok()?.to_rgba8();
    let largo = 1920u32.min(img.width()).max(1);
    let alto = ((img.height() as u64 * largo as u64 / img.width().max(1) as u64) as u32).max(1);
    let ridotto = image::imageops::resize(&img, largo, alto, image::imageops::FilterType::Triangle);
    let vl = VETRO_LARGO.min(largo);
    let piccolo = image::imageops::resize(&ridotto, vl, ((alto as u64 * vl as u64 / largo as u64) as u32).max(1), image::imageops::FilterType::Triangle);
    // tre passate di media mobile: come una gaussiana, ma in un tempo che non dipende da sigma
    let vetro = image::imageops::fast_blur(&piccolo, VETRO_SIGMA * vl as f32 / VETRO_LARGO as f32);
    let buffer = |i: &image::RgbaImage| SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(i.as_raw(), i.width(), i.height());
    Some((buffer(&ridotto), buffer(&vetro), luce(&piccolo)))
}

pub fn mostra(ui: &AppWindow, foto: SharedPixelBuffer<Rgba8Pixel>, vetro: SharedPixelBuffer<Rgba8Pixel>) {
    ui.global::<Dati>().set_foto(Image::from_rgba8(foto));
    ui.global::<Dati>().set_vetro(Image::from_rgba8(vetro));
}

/// Carica `percorso` in un thread e lo mostra appena è pronto (con l'opacità adatta al tema:
/// `App::foto_pronta`).
pub fn carica(percorso: PathBuf) {
    std::thread::Builder::new()
        .name("sfondo".to_owned())
        .spawn(move || {
            let Some(immagini) = prepara(&percorso) else { return };
            crate::app::sull_app(move |app| {
                app.foto_pronta(immagini);
                la_app::avvio::mark("sfondo");
            });
        })
        .expect("thread dello sfondo");
}
