//! L'aspetto scelto nelle impostazioni, tradotto per Slint: colori del tema (con quelli cambiati
//! a mano), caratteri, raggi, opacità dei pannelli e i bagliori dello sfondo. È la stessa
//! traduzione di `app/src/lib/theme.ts`: nessuna scelta grafica qui, solo i valori.

use std::collections::HashMap;

use la_core::settings::Settings;
use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::sfondo::Luce;
use crate::{AppWindow, Dati, Stile, Tema};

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

/// `mix` di `theme.py`: da `a` a `b` per `t`, arrotondato all'intero come QColor.
fn mescola(a: Color, b: Color, t: f64) -> Color {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    Color::from_rgb_u8(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// Un colore con l'opacità data (`rgba` di `theme.py`).
fn alfa(c: Color, a: f64) -> Color {
    c.with_alpha(a.clamp(0.0, 1.0) as f32)
}

/// `is_dark` di `theme.py`.
pub fn scuro(c: Color) -> bool {
    0.299 * (c.red() as f64) + 0.587 * (c.green() as f64) + 0.114 * (c.blue() as f64) < 140.0
}

/// Saturazione HSV di Qt (0-255).
fn saturazione(c: Color) -> u8 {
    let (r, g, b) = (c.red() as i32, c.green() as i32, c.blue() as i32);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max == 0 { 0 } else { ((max - min) * 255 / max) as u8 }
}

/// Punti tipografici in pixel logici (96 dpi, come Qt su Windows).
fn punti(pt: f64) -> f32 {
    (pt * 96.0 / 72.0) as f32
}

/// Rapporto di contrasto WCAG tra due luminanze (da 1 a 21).
fn contrasto(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// L'opacità della foto di sfondo: quella scelta (`bg_image_opacity`), abbassata quanto serve
/// perché il testo che le sta sopra (scramble, tempo, marchio, titoletti) e il vetro dei pannelli
/// restino leggibili. Sotto la foto c'è il colore di fondo del tema: abbassarne l'opacità è
/// stendere sulla foto un velo di quel colore. Temi chiari: il testo tiene 7:1 sul quarto più
/// scuro della foto (i colori secondari dei temi chiari, attenuato, record e verde, sono pensati
/// per un fondo quasi bianco). Temi scuri: 4,5:1 sul quarto più chiaro, e una foto scura resta
/// com'è. Mai più di un quarto del contrasto che il tema ha senza foto.
pub fn opacita_foto(scelta: f64, colori: &Colori, luce: Option<Luce>) -> f64 {
    let Some(luce) = luce else { return scelta };
    let bg = colori.get("bg");
    let testo = luminanza(colori.get("text"));
    let (foto, minimo) = if luminanza(bg) > 0.4 { (luce.scura, 7.0) } else { (luce.chiara, 4.5) };
    // la foto come un grigio della sua luminanza, sopra il fondo con opacità `o` (Slint fonde
    // in sRGB, canale per canale)
    let grigio = if foto <= 0.00304 { foto * 12.92 } else { 1.055 * foto.powf(1.0 / 2.4) - 0.055 } * 255.0;
    let su_fondo = |o: f64| {
        let m = |c: u8| (c as f64 * (1.0 - o) + grigio * o).round().clamp(0.0, 255.0) as u8;
        contrasto(luminanza(Color::from_rgb_u8(m(bg.red()), m(bg.green()), m(bg.blue()))), testo)
    };
    let minimo = f64::min(minimo, su_fondo(0.0) * 0.75);
    if su_fondo(scelta) >= minimo {
        return scelta;
    }
    // il contrasto cala man mano che la foto copre il fondo: la soglia si cerca a metà
    let (mut basso, mut alto) = (0.0, scelta);
    for _ in 0..16 {
        let o = (basso + alto) / 2.0;
        if su_fondo(o) >= minimo { basso = o } else { alto = o }
    }
    basso
}

/// Il velo dietro le finestre: nero al 50% sui temi scuri; sui temi chiari il colore del testo
/// al 30% (il nero pieno rendeva grigio sporco tutto quello che sta intorno alla finestra).
fn velo(colori: &Colori) -> Color {
    if luminanza(colori.get("bg")) > 0.4 { alfa(colori.get("text"), 0.3) } else { Color::from_argb_u8(0x80, 0, 0, 0) }
}

/// Scrive i token del tema nella finestra: gli stessi valori del foglio di stile dell'app
/// Python (`cstimerpro/ui/theme.py`). `con_foto`: c'è un'immagine di sfondo; `luce`: quanto è
/// chiara (quando è pronta).
pub fn applica(ui: &AppWindow, settings: &Settings, colori: &Colori, con_foto: bool, luce: Option<Luce>) {
    let t = ui.global::<Tema>();
    let bg = colori.get("bg");
    let chiaro = luminanza(bg) > 0.4;
    let testo = colori.get("text");
    let pannello = colori.get("panel");
    let accento = colori.get("accent");
    // pannelli "di vetro" come il QSS: sfumatura verticale con l'opacità scelta, sempre
    let op = tra(numero(settings, "panel_opacity", 55.0), 0.0, 100.0) / 100.0;
    t.set_bg(bg);
    t.set_pannello(alfa(pannello, op));
    t.set_pannello_alto(alfa(mescola(pannello, testo, 0.025), op));
    t.set_pannello_basso(alfa(pannello, op * 0.86));
    t.set_bordo(alfa(colori.get("panel_border"), (op * 0.9).max(0.35)));
    t.set_testo(testo);
    t.set_attenuato(colori.get("text_muted"));
    t.set_accento(accento);
    t.set_accento2(colori.get("accent2"));
    t.set_morbido(alfa(testo, 0.045));
    t.set_sopra(alfa(testo, 0.08));
    t.set_premuto(alfa(testo, 0.13));
    t.set_filo(alfa(testo, 0.08));
    t.set_filo_forte(alfa(testo, 0.14));
    t.set_riga_alterna(alfa(testo, 0.022));
    t.set_riga_scelta(mescola(mescola(bg, pannello, 0.7), accento, 0.28));
    t.set_lettura(alfa(testo, 0.035));
    t.set_lettura_bordo(alfa(testo, 0.05));
    let dialogo = mescola(bg, pannello, 0.55);
    t.set_dialogo(dialogo);
    t.set_bottone(alfa(testo, 0.045));
    t.set_bottone_sopra(alfa(testo, 0.08));
    t.set_bottone_testo(colori.get("button_text"));
    t.set_selezione(colori.get("selection"));
    t.set_pb(colori.get("pb"));
    t.set_timer_hold(colori.get("timer_hold"));
    t.set_pericolo(pericolo(colori));
    t.set_ok(if chiaro { Color::from_rgb_u8(0x12, 0xa1, 0x50) } else { Color::from_rgb_u8(0x3d, 0xdc, 0x97) });
    t.set_pannello_pieno(dialogo);
    t.set_campo(alfa(colori.get("input_bg"), 0.75));
    t.set_campo_bordo(alfa(colori.get("input_border"), 0.9));
    t.set_campo_testo(colori.get("input_text"));
    // il testo sopra l'accento (`accent_text_color`)
    let su_accento = if scuro(accento) || saturazione(accento) > 110 { Color::from_rgb_u8(0xff, 0xff, 0xff) } else { Color::from_rgb_u8(0x10, 0x11, 0x14) };
    t.set_accento_testo(su_accento);
    t.set_velo(velo(colori));

    let raggio = tra(numero(settings, "corner_radius", 16.0), 0.0, 40.0);
    t.set_raggio(raggio as f32);
    // i controlli piccoli: `rs = max(4, r - 6)`
    t.set_raggio_controllo((raggio - 6.0).max(4.0) as f32);
    // caratteri: i punti dell'app Python
    let size = tra(numero(settings, "ui_font_size", 10.0), 7.0, 16.0).round();
    t.set_font(font_ui(settings));
    t.set_testo_size(punti(size));
    t.set_titoletto_size(punti((size - 2.0).max(7.0)));
    t.set_nota_size(punti((size - 1.0).max(7.0)));
    t.set_marchio_size(punti(size + 3.0));
    t.set_chip_size(punti(size + 4.0));
    t.set_chip_valore_size(punti(size + 9.0));
    t.set_dettaglio_size(punti(tra(numero(settings, "detail_font_size", 10.0), 7.0, 20.0).round()));
    t.set_tempo_dettaglio_size(punti(30.0));
    t.set_scramble_min(punti(tra(numero(settings, "scramble_font_min", 12.0), 6.0, 60.0)));
    t.set_font_tempo(famiglia(settings, "timer_font_family", "Segoe UI Variable Display"));
    // come Qt su Windows: 400 o 700 (vedi `tempo::peso_qt`)
    t.set_peso_tempo(if numero(settings, "timer_font_weight", 600.0) >= 550.0 { 700 } else { 400 });
    t.set_scala_tempo((tra(numero(settings, "timer_size", 100.0), 40.0, 200.0) / 100.0) as f32);
    // animazioni: `motion.duration` (velocità in %, niente con le animazioni spente)
    let velocita = if settings.bool("animations") { tra(numero(settings, "animation_speed", 100.0), 40.0, 200.0) / 100.0 } else { 0.0 };
    let durata = |ms: f64| (ms * velocita).round() as i64;
    t.set_svelto(durata(150.0));
    t.set_normale(durata(260.0));
    t.set_lento(durata(460.0));
    t.set_font_scramble(famiglia(settings, "scramble_font_family", "Cascadia Mono"));
    t.set_peso_scramble(if settings.bool("scramble_bold") { 700 } else { 500 });
    t.set_scramble_max(punti(tra(numero(settings, "scramble_font_max", 26.0), 6.0, 60.0)));

    let scelta = tra(numero(settings, "bg_image_opacity", 35.0), 0.0, 100.0) / 100.0;
    ui.global::<Dati>().set_opacita_foto(opacita_foto(scelta, colori, luce) as f32);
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
    // pannelli: pieni senza sfondo, traslucidi sopra bagliori o fotografie
    let ricco = con_foto || settings.bool("bg_gradient");
    let opacita = if ricco { tra(numero(settings, "panel_opacity", 62.0), 20.0, 100.0) / 100.0 } else { 1.0 };
    t.set_bg(bg);
    t.set_superficie(alfa(colori.get("panel"), opacita));
    t.set_superficie_piena(colori.get("panel"));
    t.set_superficie2(alfa(colori.get("panel_alt"), 0.8));
    t.set_linea(alfa(colori.get("panel_border"), 0.75));
    t.set_linea_forte(colori.get("panel_border"));
    t.set_testo(testo);
    t.set_attenuato(muto);
    // più contrasto per i testi secondari: il debole resta leggibile
    t.set_debole(alfa(muto, 0.8));
    t.set_font_display(font_ui(settings));
    t.set_accento(accento);
    t.set_inchiostro(if luminanza(accento) > 0.45 { Color::from_rgb_u8(0x0c, 0x0d, 0x10) } else { Color::from_rgb_u8(0xff, 0xff, 0xff) });
    t.set_selezione(alfa(colori.get("selection"), 0.85));
    t.set_bottone(alfa(colori.get("button"), 0.88));
    t.set_bottone_sopra(colori.get("button_hover"));
    t.set_bottone_testo(colori.get("button_text"));
    t.set_campo(alfa(colori.get("input_bg"), 0.78));
    t.set_campo_linea(colori.get("input_border"));
    t.set_campo_testo(colori.get("input_text"));
    t.set_sopra(alfa(testo, 0.07));
    t.set_premuto(alfa(testo, 0.12));
    t.set_pb(colori.get("pb"));
    t.set_pericolo(pericolo(colori));
    t.set_ok(if chiaro { Color::from_rgb_u8(0x12, 0xa1, 0x50) } else { Color::from_rgb_u8(0x3d, 0xdc, 0x97) });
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
    t.set_veloce(durata(120.0));
    t.set_normale(durata(200.0));
    t.set_lento(durata(280.0));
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

#[cfg(test)]
mod test {
    use super::*;

    fn colori(bg: &str, text: &str) -> Colori {
        Colori(HashMap::from([("bg".to_owned(), colore(bg).unwrap()), ("text".to_owned(), colore(text).unwrap())]))
    }

    /// La foto del bosco dell'utente: quarto più scuro e quarto più chiaro.
    const BOSCO: Luce = Luce { scura: 0.018, chiara: 0.1 };

    #[test]
    fn foto_scura_su_tema_chiaro_si_vela() {
        // tema chiaro: dal 100% scelto a circa un terzo
        let o = opacita_foto(1.0, &colori("#eef1f7", "#171b26"), Some(BOSCO));
        assert!((0.3..0.42).contains(&o), "{o}");
        // csTimer classico: testo nero, un po' di più
        let o = opacita_foto(1.0, &colori("#eeffcc", "#000000"), Some(BOSCO));
        assert!((0.4..0.52).contains(&o), "{o}");
    }

    #[test]
    fn foto_scura_su_tema_scuro_resta_com_e() {
        assert_eq!(opacita_foto(1.0, &colori("#0e0f11", "#ececef"), Some(BOSCO)), 1.0);
        assert_eq!(opacita_foto(1.0, &colori("#0b0d12", "#eef1f7"), Some(BOSCO)), 1.0);
    }

    #[test]
    fn foto_chiara_su_tema_scuro_si_vela() {
        let neve = Luce { scura: 0.5, chiara: 0.8 };
        let o = opacita_foto(1.0, &colori("#0b0d12", "#eef1f7"), Some(neve));
        assert!(o < 0.6, "{o}");
    }

    #[test]
    fn opacita_scelta_bassa_o_foto_non_ancora_letta_restano() {
        assert_eq!(opacita_foto(0.2, &colori("#eef1f7", "#171b26"), Some(BOSCO)), 0.2);
        assert_eq!(opacita_foto(1.0, &colori("#eef1f7", "#171b26"), None), 1.0);
    }

    #[test]
    fn tema_con_poco_contrasto_non_spegne_la_foto() {
        // testo grigio su fondo chiaro (colori cambiati a mano): la foto resta visibile
        let o = opacita_foto(1.0, &colori("#eeeeee", "#888888"), Some(BOSCO));
        assert!(o > 0.15, "{o}");
    }
}
