//! L'immagine di sfondo: letta, ridotta e sfocata in un thread (un JPEG 4K costa decine di
//! millisecondi), poi passata alla finestra. Il primo disegno non la aspetta.
//!
//! Il vetro dei pannelli è la stessa immagine piccola e sfocata, che la finestra ingrandisce:
//! sembra una sfocatura di ~18 px, come `backdrop-filter` nell'app Tauri, ma si calcola una
//! volta sola e non a ogni fotogramma.

use std::path::{Path, PathBuf};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use slint::ComponentHandle;

use crate::{AppWindow, Dati};

/// Foto ridotta (al massimo 1920 px di larghezza) e vetro (piccolo e sfocato).
pub type Immagini = (SharedPixelBuffer<Rgba8Pixel>, SharedPixelBuffer<Rgba8Pixel>);

/// Legge e prepara l'immagine; lento: fuori dal thread dell'interfaccia.
pub fn prepara(percorso: &Path) -> Option<Immagini> {
    let img = image::open(percorso).ok()?.to_rgba8();
    let largo = 1920u32.min(img.width()).max(1);
    let alto = ((img.height() as u64 * largo as u64 / img.width().max(1) as u64) as u32).max(1);
    let ridotto = image::imageops::resize(&img, largo, alto, image::imageops::FilterType::Triangle);
    let piccolo = image::imageops::resize(&ridotto, 240, ((alto as u64 * 240 / largo as u64) as u32).max(1), image::imageops::FilterType::Triangle);
    let vetro = image::imageops::blur(&piccolo, 3.0);
    let buffer = |i: &image::RgbaImage| SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(i.as_raw(), i.width(), i.height());
    Some((buffer(&ridotto), buffer(&vetro)))
}

pub fn mostra(ui: &AppWindow, (foto, vetro): Immagini) {
    ui.global::<Dati>().set_foto(Image::from_rgba8(foto));
    ui.global::<Dati>().set_vetro(Image::from_rgba8(vetro));
}

/// Carica `percorso` in un thread e lo mostra appena è pronto.
pub fn carica(percorso: PathBuf, ui: slint::Weak<AppWindow>) {
    std::thread::Builder::new()
        .name("sfondo".to_owned())
        .spawn(move || {
            let Some(immagini) = prepara(&percorso) else { return };
            let _ = ui.upgrade_in_event_loop(move |ui| {
                mostra(&ui, immagini);
                la_app::avvio::mark("sfondo");
            });
        })
        .expect("thread dello sfondo");
}
