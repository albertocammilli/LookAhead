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
const VETRO_SIGMA: f32 = 15.0;
/// Leggero ravvivamento cromatico del vetro sfocato (effetto vibrancy).
const VETRO_SATURAZIONE: f32 = 1.22;

/// Foto ridotta (al massimo 1920 px di larghezza) e vetro (ridotto e sfocato).
pub type Immagini = (SharedPixelBuffer<Rgba8Pixel>, SharedPixelBuffer<Rgba8Pixel>);

/// Ravviva leggermente la saturazione del vetro sfocato preservando i grigi neutri;
/// gira una volta sola nel thread dello sfondo, costo zero durante l'uso.
fn satura_vetro(img: &mut image::RgbaImage, fattore: f32) {
    for px in img.pixels_mut() {
        let (r, g, b) = (px[0] as f32, px[1] as f32, px[2] as f32);
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        px[0] = (luma + (r - luma) * fattore).round().clamp(0.0, 255.0) as u8;
        px[1] = (luma + (g - luma) * fattore).round().clamp(0.0, 255.0) as u8;
        px[2] = (luma + (b - luma) * fattore).round().clamp(0.0, 255.0) as u8;
    }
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
    let mut vetro = image::imageops::fast_blur(&piccolo, VETRO_SIGMA * vl as f32 / VETRO_LARGO as f32);
    satura_vetro(&mut vetro, VETRO_SATURAZIONE);
    let buffer = |i: &image::RgbaImage| SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(i.as_raw(), i.width(), i.height());
    Some((buffer(&ridotto), buffer(&vetro)))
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

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn saturazione_preserva_grigi_e_limiti() {
        let mut img = image::RgbaImage::from_raw(
            2,
            1,
            vec![128, 128, 128, 255, 240, 80, 40, 255],
        )
        .unwrap();
        satura_vetro(&mut img, VETRO_SATURAZIONE);
        assert_eq!(img.get_pixel(0, 0).0, [128, 128, 128, 255]);
        let p = img.get_pixel(1, 0).0;
        assert!(p[0] >= 240 && p[1] <= 80 && p[2] <= 40 && p[3] == 255);
    }
}
