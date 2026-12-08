//! L'aspetto scelto nelle impostazioni, tradotto per Slint: colori del tema (con quelli cambiati
//! a mano), caratteri, raggi, opacità dei pannelli e i bagliori dello sfondo. È la stessa
//! traduzione di `app/src/lib/theme.ts`: nessuna scelta grafica qui, solo i valori.

use std::collections::HashMap;

use la_core::settings::Settings;
use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::{AppWindow, Dati, Stile};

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

/// Il rosso delle azioni distruttive e dei DNF, secondo lo sfondo.
pub fn pericolo(colori: &Colori) -> Color {
    if luminanza(colori.get("bg")) > 0.4 { Color::from_rgb_u8(0xd9, 0x36, 0x4a) } else { Color::from_rgb_u8(0xff, 0x5d, 0x6c) }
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

/// Il carattere dell'interfaccia: Manrope (incluso nell'eseguibile, ridisegno del 18 novembre
/// 2026) al posto del predefinito condiviso con le altre app ("Segoe UI Variable Text").
pub fn font_ui(settings: &Settings) -> slint::SharedString {
    match settings.str("ui_font_family").trim() {
        "" | "Segoe UI Variable Text" => "Manrope".into(),
        nome => nome.into(),
    }
}

fn famiglia(settings: &Settings, chiave: &str, predefinita: &str) -> slint::SharedString {
    let nome = settings.str(chiave).trim();
    if nome.is_empty() { predefinita.into() } else { nome.into() }
}

/// Un colore con l'opacità data (`rgba` di `theme.py`).
fn alfa(c: Color, a: f64) -> Color {
    c.with_alpha(a.clamp(0.0, 1.0) as f32)
}

/// Mescola due colori sRGB (`t = 0` → `a`, `t = 1` → `b`), mantenendo l'opacità di `a`.
fn mescola(a: Color, b: Color, t: f64) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| ((x as f64) * (1.0 - t) + (y as f64) * t).round().clamp(0.0, 255.0) as u8;
    Color::from_argb_u8(a.alpha(), ch(a.red(), b.red()), ch(a.green(), b.green()), ch(a.blue(), b.blue()))
}

/// `is_dark` di `theme.py`.
pub fn scuro(c: Color) -> bool {
    0.299 * (c.red() as f64) + 0.587 * (c.green() as f64) + 0.114 * (c.blue() as f64) < 140.0
}

/// Il velo dietro le finestre: nero al 50% sui temi scuri; sui temi chiari il colore del testo
/// al 30% (il nero pieno rendeva grigio sporco tutto quello che sta intorno alla finestra).
fn velo(colori: &Colori) -> Color {
    if luminanza(colori.get("bg")) > 0.4 { alfa(colori.get("text"), 0.3) } else { Color::from_argb_u8(0x80, 0, 0, 0) }
}

/// Scrive i token del tema nella finestra: sfondi, testo, caratteri, raggi e bagliori.
/// `con_foto`: c'è un'immagine di sfondo.
pub fn applica(ui: &AppWindow, settings: &Settings, colori: &Colori, con_foto: bool) {
    // l'opacità scelta, con qualsiasi tema (come `background.py` dell'app Python)
    ui.global::<Dati>().set_opacita_foto((tra(numero(settings, "bg_image_opacity", 35.0), 0.0, 100.0) / 100.0) as f32);
    ui.global::<Dati>().set_bagliori(bagliori(settings, colori));
    stile(ui, settings, colori, con_foto);
}

/// I token dell'app Tauri (`app.css` con i valori di `lib/theme.ts`) per la schermata principale
/// e le impostazioni: globale `Stile` di `ui/casa.slint`.
fn stile(ui: &AppWindow, settings: &Settings, colori: &Colori, con_foto: bool) {
    let t = ui.global::<Stile>();
    let bg = colori.get("bg");
    let chiaro = luminanza(bg) > 0.4;
    let testo = colori.get("text");
    let muto = colori.get("text_muted");
    let accento = colori.get("accent");
    let pannello = colori.get("panel");
    let bordo = colori.get("panel_border");
    let bianco = Color::from_rgb_u8(0xff, 0xff, 0xff);
    // pannelli: pieni senza sfondo, traslucidi sopra bagliori o fotografie; sui temi chiari un
    // leggero fondo alabastro evita che le fotografie scure rendano grigio-fango i riquadri
    let ricco = con_foto || settings.bool("bg_gradient");
    let opacita_base = if ricco { tra(numero(settings, "panel_opacity", 62.0), 20.0, 100.0) / 100.0 } else { 1.0 };
    let opacita = if chiaro && ricco { (opacita_base + (1.0 - opacita_base) * 0.24).min(1.0) } else { opacita_base };
    let quanto = ((opacita_base - 0.2) / 0.8).clamp(0.0, 1.0);
    t.set_bg(bg);
    t.set_superficie(alfa(pannello, opacita));
    t.set_superficie_piena(pannello);
    t.set_superficie2(alfa(colori.get("panel_alt"), 0.85));
    t.set_superficie_modale(alfa(pannello, if chiaro { 0.94 } else { 0.92 }));
    t.set_superficie_vista(alfa(pannello, if chiaro { 0.94 } else { 0.91 }));
    t.set_carta_interna(alfa(testo, if chiaro { 0.042 } else { 0.038 }));
    t.set_divisore(alfa(testo, if chiaro { 0.11 } else { 0.085 }));
    t.set_linea(alfa(bordo, if chiaro { 0.82 } else { 0.78 }));
    // bordo del vetro: sui temi scuri prende un filo di luce (mai grigio spento), sui chiari
    // separa con nitidezza il vetro dallo sfondo fotografico
    let bordo_vetro = if chiaro { mescola(bordo, testo, 0.16) } else { mescola(bordo, bianco, 0.22) };
    t.set_linea_vetro(alfa(bordo_vetro, if chiaro { 0.26 + 0.58 * quanto * quanto } else { 0.24 + 0.56 * quanto * quanto }));
    t.set_linea_forte(bordo);
    // sottile luce speculare interna sul perimetro di vetro, menu e finestre
    t.set_luce_bordo(if chiaro {
        alfa(bianco, if ricco { 0.60 } else { 0.42 })
    } else {
        alfa(bianco, if ricco { 0.065 + 0.025 * quanto } else { 0.05 })
    });
    // ombre calibrate per tema: nere sugli scuri, ardesia leggera sui chiari
    t.set_ombra_modale(if chiaro { Color::from_argb_u8(0x2e, 0x0f, 0x17, 0x2a) } else { Color::from_argb_u8(0x88, 0, 0, 0) });
    t.set_ombra_menu(if chiaro { Color::from_argb_u8(0x24, 0x0f, 0x17, 0x2a) } else { Color::from_argb_u8(0x66, 0, 0, 0) });
    t.set_ombra_controllo(if chiaro { Color::from_argb_u8(0x1a, 0x0f, 0x17, 0x2a) } else { Color::from_argb_u8(0x38, 0, 0, 0) });
    t.set_testo(testo);
    t.set_testo_secondario(mescola(testo, muto, if chiaro { 0.42 } else { 0.40 }));
    t.set_attenuato(muto);
    // più contrasto per i testi secondari: il debole resta leggibile
    t.set_debole(alfa(muto, if chiaro { 0.88 } else { 0.84 }));
    t.set_font_display(font_ui(settings));
    t.set_accento(accento);
    t.set_inchiostro(if luminanza(accento) > 0.45 { Color::from_rgb_u8(0x0c, 0x0d, 0x10) } else { bianco });
    t.set_selezione(alfa(colori.get("selection"), 0.85));
    t.set_bottone(alfa(colori.get("button"), 0.88));
    t.set_bottone_sopra(colori.get("button_hover"));
    t.set_bottone_testo(colori.get("button_text"));
    t.set_campo(alfa(colori.get("input_bg"), if chiaro { 0.88 } else { 0.82 }));
    t.set_campo_linea(colori.get("input_border"));
    t.set_campo_testo(colori.get("input_text"));
    t.set_sopra(alfa(testo, if chiaro { 0.065 } else { 0.075 }));
    t.set_premuto(alfa(testo, if chiaro { 0.12 } else { 0.13 }));
    // grammatica tattile condivisa per selettori, bottoni bordo, penalità e pastiglie
    t.set_controllo_bg(alfa(testo, if chiaro { 0.052 } else { 0.065 }));
    t.set_controllo_sopra(alfa(testo, if chiaro { 0.095 } else { 0.115 }));
    t.set_controllo_bordo(alfa(testo, if chiaro { 0.16 } else { 0.15 }));
    t.set_controllo_bordo_sopra(alfa(testo, if chiaro { 0.32 } else { 0.30 }));
    t.set_controllo_traccia(alfa(testo, if chiaro { 0.07 } else { 0.06 }));
    // sui temi chiari un oro troppo chiaro perde contrasto sopra il vetro: si scurisce appena
    let pb_raw = colori.get("pb");
    let pb = if chiaro && luminanza(pb_raw) > 0.18 { mescola(pb_raw, Color::from_rgb_u8(0x6b, 0x2c, 0x00), 0.20) } else { pb_raw };
    t.set_pb(pb);
    t.set_pb_oro_bg(pb_raw);
    t.set_pb_oro_testo(if luminanza(pb_raw) > 0.35 { Color::from_rgb_u8(0x11, 0x11, 0x11) } else { bianco });
    t.set_pb_tenue_bg(alfa(pb, if chiaro { 0.13 } else { 0.18 }));
    t.set_pb_tenue_bordo(alfa(pb, if chiaro { 0.36 } else { 0.30 }));
    t.set_pericolo(pericolo(colori));
    t.set_ok(if chiaro { Color::from_rgb_u8(0x10, 0x8f, 0x47) } else { Color::from_rgb_u8(0x3d, 0xdc, 0x97) });
    t.set_pronto(colori.get("timer_ready"));
    t.set_velo(velo(colori));
    t.set_font(font_ui(settings));
    t.set_font_mono("Cascadia Mono".into());
    // la base: 10 pt = 14 px; la scala di `app.css` in rem
    let base = tra(numero(settings, "ui_font_size", 10.0), 7.0, 16.0) * 1.4;
    let rem = |k: f64| (base * k) as f32;
    // niente sotto i 12 px (ridisegno del 18 novembre 2026: i testi piccoli erano illeggibili)
    t.set_fs_xs(rem(0.857).max(12.0));
    t.set_fs_sm(rem(0.857).max(12.0));
    t.set_fs_md(rem(0.929));
    t.set_fs_base(rem(1.0));
    t.set_fs_lg(rem(1.143));
    t.set_fs_xl(rem(1.429));
    t.set_fs_2xl(rem(2.0));
    t.set_font_scramble(famiglia(settings, "scramble_font_family", "Cascadia Mono"));
    t.set_peso_scramble(if settings.bool("scramble_bold") { 700 } else { 500 });
    t.set_scramble_max(tra(numero(settings, "scramble_font_max", 26.0), 10.0, 60.0) as f32);
    t.set_scramble_min(tra(numero(settings, "scramble_font_min", 12.0), 8.0, 40.0) as f32);
    t.set_font_tempo(famiglia(settings, "timer_font_family", "Segoe UI Variable Display"));
    t.set_peso_tempo(tra(numero(settings, "timer_font_weight", 600.0), 100.0, 900.0) as i32);
    t.set_scala_tempo((tra(numero(settings, "timer_size", 100.0), 40.0, 200.0) / 100.0) as f32);
    let raggio = tra(numero(settings, "corner_radius", 16.0), 0.0, 28.0);
    t.set_raggio(raggio as f32);
    t.set_raggio_c(tra((raggio * 0.6).round(), 0.0, 10.0) as f32);
    t.set_raggio_p(tra((raggio * 0.4).round(), 0.0, 6.0) as f32);
    let velocita = if settings.bool("animations") { 100.0 / tra(numero(settings, "animation_speed", 100.0), 25.0, 400.0) } else { 0.0 };
    let durata = |ms: f64| (ms * velocita).round() as i64;
    t.set_micro(durata(90.0));
    t.set_veloce(durata(120.0));
    t.set_normale(durata(200.0));
    t.set_lento(durata(280.0));
    t.set_rimbalzo(durata(420.0));
    t.set_scivola(durata(500.0));
}

/// Lo sfondo senza fotografia: il colore di fondo con i due bagliori del tema (curva di Hermite
/// morbida + leggero dithering Bayer 4×4 per eliminare qualsiasi banda sui temi scuri).
fn bagliori(settings: &Settings, colori: &Colori) -> Image {
    const W: u32 = 320;
    const H: u32 = 200;
    const BAYER: [[f64; 4]; 4] = [
        [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
        [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
        [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
        [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
    ];
    let forza = if settings.bool("bg_gradient") { tra(numero(settings, "bg_glow", 100.0), 0.0, 200.0) / 100.0 } else { 0.0 };
    let rgb = |c: Color| [c.red() as f64, c.green() as f64, c.blue() as f64];
    let (bg, g1, g2) = (rgb(colori.get("bg")), rgb(colori.get("glow1")), rgb(colori.get("glow2")));
    // ellisse morbida (Hermite cubico: niente spigolo al bordo dell'alone né picco al centro)
    let alone = |x: f64, y: f64, cx: f64, cy: f64, forza_max: f64| {
        let d = (((x - cx) / 0.76).powi(2) + ((y - cy) / 0.66).powi(2)).sqrt();
        let u = (1.0 - d / 0.78).clamp(0.0, 1.0);
        forza_max * (u * u * (3.0 - 2.0 * u))
    };
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(W, H);
    for (i, px) in buffer.make_mut_slice().iter_mut().enumerate() {
        let ix = i as u32 % W;
        let iy = i as u32 / W;
        let x = (ix as f64 + 0.5) / W as f64;
        let y = (iy as f64 + 0.5) / H as f64;
        let a2 = alone(x, y, 0.92, 1.08, 0.24 * forza).min(1.0);
        let a1 = alone(x, y, 0.12, -0.08, 0.28 * forza).min(1.0);
        let dither = (BAYER[(iy & 3) as usize][(ix & 3) as usize] - 0.5) * 0.85;
        let mut c = bg;
        for k in 0..3 {
            c[k] = c[k] * (1.0 - a2) + g2[k] * a2;
            c[k] = c[k] * (1.0 - a1) + g1[k] * a1;
        }
        *px = Rgba8Pixel {
            r: (c[0] + dither).round().clamp(0.0, 255.0) as u8,
            g: (c[1] + dither).round().clamp(0.0, 255.0) as u8,
            b: (c[2] + dither).round().clamp(0.0, 255.0) as u8,
            a: 255,
        };
    }
    Image::from_rgba8(buffer)
}
