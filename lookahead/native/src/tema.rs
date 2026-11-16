//! L'aspetto scelto nelle impostazioni, tradotto per Slint: colori del tema (con quelli cambiati
//! a mano), caratteri, raggi, opacità dei pannelli e i bagliori dello sfondo. È la stessa
//! traduzione di `app/src/lib/theme.ts`: nessuna scelta grafica qui, solo i valori.

use std::collections::HashMap;

use la_core::settings::Settings;
use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::{AppWindow, Tema};

/// I colori del tema scelto, con sopra quelli cambiati a mano (`colors`).
pub struct Colori(HashMap<String, Color>);

/// `#rgb`, `#rrggbb` o `#rrggbbaa`.
pub fn colore(testo: &str) -> Option<Color> {
    let hex = testo.strip_prefix('#')?;
    let pieno: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_owned() };
    let byte = |i: usize| u8::from_str_radix(pieno.get(i..i + 2)?, 16).ok();
    match pieno.len() {
        6 => Some(Color::from_rgb_u8(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Color::from_argb_u8(byte(6)?, byte(0)?, byte(2)?, byte(4)?)),
        _ => None,
    }
}

impl Colori {
    pub fn da(settings: &Settings) -> Colori {
        let mut mappa = HashMap::new();
        let tema = Settings::theme(settings.str("theme")).or_else(|| Settings::theme("dark"));
        for (chiave, valore) in tema.into_iter().flatten().chain(settings.get("colors").as_object().into_iter().flatten()) {
            if let Some(c) = valore.as_str().and_then(colore) {
                mappa.insert(chiave.clone(), c);
            }
        }
        Colori(mappa)
    }

    /// Un colore del tema per nome (`bg`, `timer_ready`...); nero se manca.
    pub fn get(&self, nome: &str) -> Color {
        self.0.get(nome).copied().unwrap_or_else(|| Color::from_rgb_u8(0x80, 0x80, 0x80))
    }
}

/// Luminanza percepita, da 0 (nero) a 1 (bianco).
fn luminanza(c: Color) -> f64 {
    let lin = |v: u8| {
        let c = v as f64 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.red()) + 0.7152 * lin(c.green()) + 0.0722 * lin(c.blue())
}

fn tra(v: f64, basso: f64, alto: f64) -> f64 {
    v.clamp(basso, alto)
}

fn numero(settings: &Settings, chiave: &str, predefinito: f64) -> f64 {
    settings.get(chiave).as_f64().filter(|v| v.is_finite()).unwrap_or(predefinito)
}

fn famiglia(settings: &Settings, chiave: &str, predefinita: &str) -> slint::SharedString {
    let nome = settings.str(chiave).trim();
    if nome.is_empty() { predefinita.into() } else { nome.into() }
}

/// Scrive i token del tema nella finestra. `con_foto`: c'è un'immagine di sfondo.
pub fn applica(ui: &AppWindow, settings: &Settings, colori: &Colori, con_foto: bool) {
    let t = ui.global::<Tema>();
    let bg = colori.get("bg");
    let chiaro = luminanza(bg) > 0.4;
    // pannelli: pieni senza sfondo, traslucidi sopra bagliori o fotografie
    let ricco = con_foto || settings.bool("bg_gradient");
    let opacita = if ricco { tra(numero(settings, "panel_opacity", 62.0), 20.0, 100.0) / 100.0 } else { 1.0 };
    t.set_bg(bg);
    t.set_pannello(colori.get("panel").with_alpha(opacita as f32));
    t.set_bordo(colori.get("panel_border"));
    t.set_testo(colori.get("text"));
    t.set_attenuato(colori.get("text_muted"));
    t.set_accento(colori.get("accent"));
    t.set_bottone(colori.get("button"));
    t.set_bottone_sopra(colori.get("button_hover"));
    t.set_bottone_testo(colori.get("button_text"));
    t.set_selezione(colori.get("selection"));
    t.set_pb(colori.get("pb"));
    t.set_pericolo(if chiaro { Color::from_rgb_u8(0xd9, 0x36, 0x4a) } else { Color::from_rgb_u8(0xff, 0x5d, 0x6c) });

    let raggio = tra(numero(settings, "corner_radius", 16.0), 0.0, 28.0);
    t.set_raggio(raggio as f32);
    t.set_raggio_controllo(tra((raggio * 0.6).round(), 0.0, 10.0) as f32);
    // caratteri: i punti dell'app Python (10 pt = 14 px a schermo)
    t.set_font(famiglia(settings, "ui_font_family", "Segoe UI Variable Text"));
    t.set_testo_size((tra(numero(settings, "ui_font_size", 10.0), 7.0, 16.0) * 1.4) as f32);
    t.set_font_tempo(famiglia(settings, "timer_font_family", "Segoe UI Variable Display"));
    t.set_peso_tempo(tra(numero(settings, "timer_font_weight", 600.0), 100.0, 900.0) as i32);
    t.set_scala_tempo((tra(numero(settings, "timer_size", 100.0), 40.0, 200.0) / 100.0) as f32);
    t.set_font_scramble(famiglia(settings, "scramble_font_family", "Cascadia Mono"));
    t.set_peso_scramble(if settings.bool("scramble_bold") { 700 } else { 500 });
    t.set_scramble_max(tra(numero(settings, "scramble_font_max", 26.0), 10.0, 60.0) as f32);

    ui.set_opacita_foto((tra(numero(settings, "bg_image_opacity", 35.0), 0.0, 100.0) / 100.0) as f32);
    ui.set_bagliori(bagliori(settings, colori));
}

/// Lo sfondo senza fotografia: il colore di fondo con i due bagliori del tema (le stesse ellissi
/// di `.backdrop` in `app.css`). Le sfumature sono lisce: basta un'immagine piccola, che la
/// finestra stira alla sua misura.
fn bagliori(settings: &Settings, colori: &Colori) -> Image {
    const W: u32 = 320;
    const H: u32 = 200;
    let forza = if settings.bool("bg_gradient") { tra(numero(settings, "bg_glow", 100.0), 0.0, 200.0) / 100.0 } else { 0.0 };
    let rgb = |c: Color| [c.red() as f64, c.green() as f64, c.blue() as f64];
    let (bg, g1, g2) = (rgb(colori.get("bg")), rgb(colori.get("glow1")), rgb(colori.get("glow2")));
    // ellisse 70% × 60% centrata in (cx, cy), opaca al centro e trasparente al 70% del raggio
    let alone = |x: f64, y: f64, cx: f64, cy: f64, forza_max: f64| {
        let d = (((x - cx) / 0.7).powi(2) + ((y - cy) / 0.6).powi(2)).sqrt();
        forza_max * (1.0 - d / 0.7).max(0.0)
    };
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(W, H);
    for (i, px) in buffer.make_mut_slice().iter_mut().enumerate() {
        let x = ((i as u32 % W) as f64 + 0.5) / W as f64;
        let y = ((i as u32 / W) as f64 + 0.5) / H as f64;
        let a2 = alone(x, y, 0.92, 1.08, 0.22 * forza).min(1.0);
        let a1 = alone(x, y, 0.12, -0.08, 0.26 * forza).min(1.0);
        let mut c = bg;
        for k in 0..3 {
            c[k] = c[k] * (1.0 - a2) + g2[k] * a2;
            c[k] = c[k] * (1.0 - a1) + g1[k] * a1;
        }
        *px = Rgba8Pixel { r: c[0].round() as u8, g: c[1].round() as u8, b: c[2].round() as u8, a: 255 };
    }
    Image::from_rgba8(buffer)
}
