//! I grafici del Profilo (`TimeLineChart` e `BarChart` di `cstimerpro/ui/charts.py`): valori nel
//! tempo (gradini dei record, medie per periodo, retta tratteggiata) e barre per categoria
//! (anche divergenti, verdi e rosse intorno allo zero). Come negli altri grafici l'immagine si
//! disegna una volta con tiny-skia; scritte e riquadro sotto il mouse sono elementi di Slint,
//! calcolati qui dalla geometria salvata (il mouse non ridisegna mai l'immagine).
//! Gli istogrammi usano `grafico_grande::istogramma_gruppi`.

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use la_app::core::profile::{Bars, TimePoint};
use la_core::analysis::months_short;
use la_core::model::Lang;
use slint::{Color, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, LineCap, LineJoin, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

use crate::grafico::{self, Colori, PASSI_TEMPO};
use crate::grafico_grande::{Scritta, Testo, alfa, conto, passi_conto, percorso};

const TRASPARENTE: Color = Color::from_argb_u8(0, 0, 0, 0);

/// Il colore di una serie dal suo nome nel core (`accent`, `pb`, `ao50`...).
pub fn colore_nome(colori: &Colori, nome: &str) -> Color {
    match nome {
        "accent" => colori.accento,
        "pb" => colori.record,
        "trend" => colori.tendenza,
        "muted" => alfa(colori.testo, 0.45),
        "ao5" => colori.tavolozza[0],
        "ao12" => colori.tavolozza[1],
        "ao50" => colori.tavolozza[2],
        "ao100" => colori.tavolozza[3],
        "good" => colore_buono(colori),
        "bad" => colore_cattivo(colori),
        _ => colori.accento,
    }
}

fn scuro(colori: &Colori) -> bool {
    // il testo chiaro vuol dire tema scuro
    (colori.testo.red() as u32 + colori.testo.green() as u32 + colori.testo.blue() as u32) > 384
}

/// `ChartTheme.good` / `bad`.
pub fn colore_buono(colori: &Colori) -> Color {
    crate::tema::colore(if scuro(colori) { "#34d399" } else { "#12a150" }).unwrap_or_default()
}

pub fn colore_cattivo(colori: &Colori) -> Color {
    crate::tema::colore(if scuro(colori) { "#f87171" } else { "#e5484d" }).unwrap_or_default()
}

/// La data di un istante come nel riquadro sotto il mouse (`fmt_date`): `3 set 2026`.
pub fn data_breve(ms: i64, lang: Lang) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(t) => format!("{} {} {}", t.day(), months_short(lang)[t.month0() as usize], t.year()),
        None => String::new(),
    }
}

// -- valori nel tempo ------------------------------------------------------------------------------

/// Una serie: `stile` = `line`, `line+dots`, `dots`, `step`, `dash`; `gap` in millisecondi
/// (0 = la linea non si interrompe mai).
pub struct SerieT<'a> {
    pub etichetta: &'a str,
    pub colore: Color,
    pub stile: &'a str,
    pub gap: i64,
    pub spessore: f64,
    pub punti: &'a [TimePoint],
}

/// Un punto disegnato: serie, indice nella serie, posizione in pixel logici.
#[derive(Clone, Copy, Debug)]
pub struct PuntoT {
    pub serie: usize,
    pub k: usize,
    pub x: f64,
    pub y: f64,
}

/// Il grafico nel tempo disegnato: immagine, scritte, rettangolo dei dati e punti per il mouse.
pub struct DisegnoT {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub scritte: Vec<Scritta>,
    pub area: (f64, f64, f64, f64),
    pub punti: Vec<PuntoT>,
}

fn ms_di(d: NaiveDate) -> i64 {
    la_core::calendar::midnight_ms(&Local, d)
}

/// `_date_ticks`: anni, mesi o giorni secondo l'intervallo, mai più di `max_n` etichette.
pub fn date_asse(x0: i64, x1: i64, max_n: usize, lang: Lang) -> Vec<(i64, String)> {
    let max_n = max_n.max(1);
    let giorno = |ms: i64| Local.timestamp_millis_opt(ms).single().map(|t| t.date_naive()).unwrap_or_default();
    let (d0, d1) = (giorno(x0), giorno(x1));
    let giorni = (x1 - x0) as f64 / 86_400_000.0;
    let mesi_brevi = months_short(lang);
    let mut out: Vec<(i64, String)> = Vec::new();
    if giorni > 365.0 * 2.5 || (giorni > 75.0 && (giorni / 30.4) / 12.0 > max_n as f64) {
        for y in d0.year()..=d1.year() + 1 {
            if let Some(d) = NaiveDate::from_ymd_opt(y, 1, 1) {
                out.push((ms_di(d), y.to_string()));
            }
        }
    } else if giorni > 75.0 || giorni / 14.0 > max_n as f64 {
        let mesi = (d1.year() - d0.year()) * 12 + d1.month() as i32 - d0.month() as i32 + 2;
        let passo = [1, 2, 3, 6, 12].into_iter().find(|s| mesi as f64 / *s as f64 <= max_n as f64).unwrap_or(12);
        let mut m = d0.year() * 12 + d0.month0() as i32;
        m -= m.rem_euclid(passo);
        loop {
            let Some(d) = NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1) else { break };
            let t = ms_di(d);
            if t > x1 {
                break;
            }
            let anno = if d.month() == 1 || passo >= 3 { format!(" {:02}", d.year() % 100) } else { String::new() };
            out.push((t, format!("{}{anno}", mesi_brevi[d.month0() as usize])));
            m += passo;
        }
    } else {
        let passo = [1i64, 2, 7, 14].into_iter().find(|s| giorni / *s as f64 <= max_n as f64).unwrap_or(14);
        let mut d = d0;
        if passo >= 7 {
            d -= Duration::days(d.weekday().num_days_from_monday() as i64);
        }
        while ms_di(d) <= x1 {
            out.push((ms_di(d), format!("{} {}", d.day(), mesi_brevi[d.month0() as usize])));
            d += Duration::days(passo);
        }
    }
    out.retain(|(t, _)| x0 <= *t && *t <= x1);
    if out.len() > max_n {
        let ogni = out.len().div_ceil(max_n);
        out = out.into_iter().step_by(ogni).collect();
    }
    out
}

fn tratto(spessore: f64, tratteggio: bool) -> Stroke {
    Stroke {
        width: spessore as f32,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        dash: if tratteggio { StrokeDash::new(vec![4.0 * spessore as f32, 2.0 * spessore as f32], 0.0) } else { None },
        ..Default::default()
    }
}

/// `TimeLineChart`: `x_end` = fin dove arrivano i gradini (adesso); `robusto` = un valore
/// lontanissimo non schiaccia gli altri. `None` se non c'è niente da disegnare.
#[allow(clippy::too_many_arguments)]
pub fn tempo(serie: &[SerieT], x_end: Option<i64>, robusto: bool, w: f64, h: f64, scala: f64, colori: &Colori, testo: &Testo, lang: Lang) -> Option<DisegnoT> {
    let serie: Vec<&SerieT> = serie.iter().filter(|s| !s.punti.is_empty()).collect();
    let mut ys: Vec<f64> = serie.iter().flat_map(|s| s.punti.iter().filter_map(|p| p.v)).map(|v| v as f64).collect();
    if ys.is_empty() || w < 20.0 || h < 20.0 {
        return None;
    }
    let xs = serie.iter().flat_map(|s| s.punti.iter().map(|p| p.t));
    let (mut x0, mut x1) = xs.fold((i64::MAX, i64::MIN), |(a, b), t| (a.min(t), b.max(t)));
    x1 = x1.max(x_end.unwrap_or(x1));
    let (mut x0f, mut x1f) = (x0 as f64, x1 as f64);
    if x1f - x0f < 86_400_000.0 {
        x0f -= 43_200_000.0;
        x1f += 43_200_000.0;
    }
    let pad_x = (x1f - x0f) * 0.02;
    (x0f, x1f) = (x0f - pad_x, x1f + pad_x);
    (x0, x1) = (x0f as i64, x1f as i64);
    ys.sort_by(f64::total_cmp);
    let (mut lo, mut hi) = (ys[0], ys[ys.len() - 1]);
    if robusto && ys.len() >= 12 {
        hi = hi.min(grafico::percentile(&ys, 97.0) * 1.08);
    }
    let pad = ((hi - lo) * 0.08).max(50.0);
    (lo, hi) = ((lo - pad).max(0.0), hi + pad);
    let (yt, passo) = grafico::righe(lo, hi, 6, &PASSI_TEMPO);
    let ylabels: Vec<String> = yt.iter().map(|v| grafico::scritta_tempo(*v, passo)).collect();
    let fh = testo.h();
    let sinistra = ylabels.iter().map(|t| testo.w(t)).fold(0.0, f64::max) + 10.0;
    let legenda = if serie.len() > 1 { fh + 8.0 } else { 0.0 };
    let (rx, ry) = (sinistra, 10.0 + legenda);
    let (rw, rh) = ((w - sinistra - 10.0).max(10.0), (h - 10.0 - legenda - fh - 12.0).max(10.0));
    let x_di = |t: f64| rx + (t - x0f) / (x1f - x0f) * rw;
    let y_di = |v: f64| ry + rh - (v.min(hi) - lo) / (hi - lo) * rh;

    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph)?;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    let mut scritte = Vec::new();
    // griglia e asse
    for (v, lab) in yt.iter().zip(&ylabels) {
        let y = y_di(*v);
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, 0.07, scala);
        scritte.push(Scritta { x: 0.0, y: y - fh / 2.0, w: (rx - 6.0).max(0.0), h: fh, testo: lab.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 2 });
    }
    let max_n = ((rw / (testo.w("mmm 00") + 18.0)) as usize).max(2);
    for (t, lab) in date_asse(x0, x1, max_n, lang) {
        let x = x_di(t as f64);
        grafico::spezzata(&mut pm, &[f((x, ry)), f((x, ry + rh))], colori.testo, 0.07, scala);
        let lw = testo.w(&lab);
        scritte.push(Scritta { x: (x - lw / 2.0).max(0.0).min(w - lw), y: ry + rh + 5.0, w: lw + 1.0, h: fh, testo: lab, colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    }
    grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.16, scala);
    // legenda
    if serie.len() > 1 {
        let mut lx = rx;
        let cy = 6.0 + fh / 2.0;
        for s in &serie {
            if s.stile == "dots" {
                grafico::pallino(&mut pm, f((lx + 7.0, cy)), 3.4 * scala, 0.0, s.colore, colori.superficie);
            } else if let Some(p) = percorso(&[f((lx, cy)), f((lx + 14.0, cy))]) {
                pm.stroke_path(&p, &grafico::pennello(s.colore, 1.0), &tratto(2.4 * scala, s.stile == "dash"), Transform::identity(), None);
            }
            let lw = testo.w(s.etichetta);
            scritte.push(Scritta { x: lx + 20.0, y: 6.0, w: lw + 1.0, h: fh, testo: s.etichetta.to_owned(), colore: colori.testo, fondo: TRASPARENTE, allinea: 0 });
            lx += 20.0 + lw + 16.0;
        }
    }
    // le serie
    let mut punti = Vec::new();
    for (i, s) in serie.iter().enumerate() {
        let validi: Vec<(usize, &TimePoint)> = s.punti.iter().enumerate().filter(|(_, p)| p.v.is_some()).collect();
        if validi.is_empty() {
            continue;
        }
        let pts: Vec<(f64, f64)> = validi.iter().map(|(_, p)| (x_di(p.t as f64), y_di(p.v.unwrap_or(0) as f64))).collect();
        for ((k, _), (x, y)) in validi.iter().zip(&pts) {
            punti.push(PuntoT { serie: i, k: *k, x: *x, y: *y });
        }
        let pen = grafico::pennello(s.colore, 1.0);
        let st = tratto(s.spessore * scala, s.stile == "dash");
        let anelli = |pm: &mut Pixmap, r: f64, anello: f64| {
            for p in &pts {
                grafico::pallino(pm, f(*p), r * scala, anello * scala, s.colore, colori.superficie);
            }
        };
        match s.stile {
            "step" => {
                let mut pb = PathBuilder::new();
                let p0 = f(pts[0]);
                pb.move_to(p0.0 as f32, p0.1 as f32);
                for ab in pts.windows(2) {
                    let (a, b) = (ab[0], ab[1]);
                    let c = f((b.0, a.1));
                    pb.line_to(c.0 as f32, c.1 as f32);
                    let b = f(b);
                    pb.line_to(b.0 as f32, b.1 as f32);
                }
                let ultimo = pts[pts.len() - 1];
                let fine = x_end.map_or(ultimo.0, |t| x_di(t as f64)).max(ultimo.0);
                let e = f((fine, ultimo.1));
                pb.line_to(e.0 as f32, e.1 as f32);
                if let Some(p) = pb.finish() {
                    pm.stroke_path(&p, &pen, &st, Transform::identity(), None);
                }
                anelli(&mut pm, 3.4, 1.4);
            }
            "dots" => anelli(&mut pm, 3.2, 1.2),
            _ => {
                if pts.len() > 1 {
                    let mut a = 0;
                    for b in 1..=pts.len() {
                        let taglio = b == pts.len() || (s.gap > 0 && validi[b].1.t - validi[b - 1].1.t > s.gap);
                        if taglio {
                            if b - a > 1 {
                                let tratto_pts: Vec<(f64, f64)> = pts[a..b].iter().map(|p| f(*p)).collect();
                                if let Some(p) = percorso(&tratto_pts) {
                                    pm.stroke_path(&p, &pen, &st, Transform::identity(), None);
                                }
                            }
                            a = b;
                        }
                    }
                }
                if s.stile == "line+dots" && (pts.len() as f64) <= rw / 6.0 {
                    anelli(&mut pm, 3.2, 1.2);
                }
            }
        }
    }
    Some(DisegnoT { immagine: grafico::buffer(&pm), scritte, area: (rx, ry, rw, rh), punti })
}

/// `_nearest`: il punto più vicino al mouse (la distanza verticale pesa meno).
pub fn vicino(d: &DisegnoT, mx: f64, my: f64) -> Option<PuntoT> {
    let (rx, ry, rw, rh) = d.area;
    if mx < rx - 6.0 || mx > rx + rw + 6.0 || my < ry - 6.0 || my > ry + rh + 6.0 {
        return None;
    }
    let dist = |p: &PuntoT| (p.x - mx).powi(2) + ((p.y - my) * 0.35).powi(2);
    d.punti.iter().copied().min_by(|a, b| dist(a).total_cmp(&dist(b))).filter(|p| dist(p) < 60.0 * 60.0)
}

// -- barre -----------------------------------------------------------------------------------------

/// Le barre disegnate: immagine, scritte, rettangolo dei dati e quante categorie.
pub struct DisegnoB {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub scritte: Vec<Scritta>,
    pub area: (f64, f64, f64, f64),
    pub n: usize,
}

/// `BarChart`: barre del colore dato da zero in su, oppure (`divergente`) verdi in su e rosse in
/// giù intorno allo zero, con `unita` dopo i numeri dell'asse. `None` se non ci sono valori.
#[allow(clippy::too_many_arguments)]
pub fn barre(dati: &Bars, colore: Color, divergente: bool, unita: &str, w: f64, h: f64, scala: f64, colori: &Colori, testo: &Testo, lang: Lang) -> Option<DisegnoB> {
    let n = dati.values.len();
    let vals: Vec<f64> = dati.values.iter().flatten().copied().collect();
    if n == 0 || vals.is_empty() || w < 20.0 || h < 20.0 {
        return None;
    }
    let (lo, hi, passi) = if divergente {
        let m = vals.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        let m = if m > 0.0 { m } else { 1.0 };
        (-m * 1.1, m * 1.1, vec![0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0])
    } else {
        let m = vals.iter().fold(0.0f64, |a, v| a.max(*v)) * 1.1;
        (0.0, if m > 0.0 { m } else { 1.0 }, passi_conto())
    };
    let (yt, _) = grafico::righe(lo, hi, 4, &passi);
    let ylabels: Vec<String> = yt.iter().map(|v| format!("{}{unita}", conto(*v, lang))).collect();
    let fh = testo.h();
    let sinistra = ylabels.iter().map(|t| testo.w(t)).fold(0.0, f64::max) + 10.0;
    let (rx, ry, rw, rh) = (sinistra, 10.0, (w - sinistra - 8.0).max(10.0), (h - 10.0 - fh - 12.0).max(10.0));
    let y_di = |v: f64| ry + rh - (v - lo) / (hi - lo) * rh;
    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph)?;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    let mut scritte = Vec::new();
    for (v, lab) in yt.iter().zip(&ylabels) {
        let y = y_di(*v);
        let asse = divergente && v.abs() < 1e-9;
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, if asse { 0.16 } else { 0.07 }, scala);
        scritte.push(Scritta { x: 0.0, y: y - fh / 2.0, w: (rx - 6.0).max(0.0), h: fh, testo: lab.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 2 });
    }
    let slot = rw / n as f64;
    let bw = 24.0f64.min((slot - 3.0).max(2.0));
    let base = if divergente { y_di(0.0) } else { ry + rh };
    let (buono, cattivo) = (colore_buono(colori), colore_cattivo(colori));
    for (k, v) in dati.values.iter().enumerate() {
        let Some(v) = v.filter(|v| *v != 0.0) else { continue };
        let cx = rx + slot * (k as f64 + 0.5);
        let c = if divergente { if v > 0.0 { buono } else { cattivo } } else { colore };
        let y = y_di(v);
        let (top, bot) = if y < base { (y, base) } else { (base, y) };
        let alt = (bot - top).max(1.0);
        let rr = 3.0f64.min(bw / 2.0).min(alt / 2.0);
        if let Some(p) = rettangolo_tondo(((cx - bw / 2.0) * scala, top * scala, bw * scala, alt * scala), rr * scala) {
            pm.fill_path(&p, &grafico::pennello(c, 1.0), FillRule::Winding, Transform::identity(), None);
        }
    }
    if !divergente {
        grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.16, scala);
    }
    let larga = dati.labels.iter().map(|t| testo.w(t)).fold(0.0, f64::max);
    let ogni = (((larga + 8.0) / slot).ceil() as usize).max(1);
    for k in (0..n).step_by(ogni) {
        let lab = dati.labels.get(k).cloned().unwrap_or_default();
        let lw = testo.w(&lab);
        scritte.push(Scritta { x: rx + slot * (k as f64 + 0.5) - lw / 2.0, y: ry + rh + 5.0, w: lw + 1.0, h: fh, testo: lab, colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    }
    Some(DisegnoB { immagine: grafico::buffer(&pm), scritte, area: (rx, ry, rw, rh), n })
}

/// Rettangolo con gli angoli arrotondati (`drawRoundedRect`), in pixel fisici.
pub fn rettangolo_tondo((x, y, w, h): (f64, f64, f64, f64), r: f64) -> Option<tiny_skia::Path> {
    let (l, t, rt, b) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0) as f32;
    let mut pb = PathBuilder::new();
    pb.move_to(l + r, t);
    pb.line_to(rt - r, t);
    pb.quad_to(rt, t, rt, t + r);
    pb.line_to(rt, b - r);
    pb.quad_to(rt, b, rt - r, b);
    pb.line_to(l + r, b);
    pb.quad_to(l, b, l, b - r);
    pb.line_to(l, t + r);
    pb.quad_to(l, t, l + r, t);
    pb.close();
    pb.finish()
}

/// La categoria sotto il mouse: indice e centro della barra.
pub fn barra_sotto(d: &DisegnoB, mx: f64, my: f64) -> Option<(usize, f64)> {
    let (rx, ry, rw, rh) = d.area;
    if d.n == 0 || mx < rx || mx > rx + rw || my < ry - 10.0 || my > ry + rh + 20.0 {
        return None;
    }
    let slot = rw / d.n as f64;
    let k = (((mx - rx) / slot).max(0.0) as usize).min(d.n - 1);
    Some((k, rx + slot * (k as f64 + 0.5)))
}

// -- calendario dell'attività ----------------------------------------------------------------------

/// La geometria del calendario (`CalendarHeatmap._geometry`): margine sinistro (nomi dei
/// giorni), margine sopra (nomi dei mesi), lato di una casella con lo spazio, spazio tra le
/// caselle e altezza totale.
#[derive(Clone, Copy, Debug, Default)]
pub struct GeoCalendario {
    pub sinistra: f64,
    pub sopra: f64,
    pub cella: f64,
    pub gap: f64,
    pub alto: f64,
    pub settimane: usize,
}

pub fn geo_calendario(settimane: usize, w: f64, giorni: &[String], testo: &Testo) -> GeoCalendario {
    let fh = testo.h();
    let sinistra = [0, 2, 4].iter().filter_map(|&i| giorni.get(i)).map(|t| testo.w(t)).fold(0.0, f64::max) + 10.0;
    let sopra = fh + 8.0;
    let cella = ((w - sinistra - 6.0) / settimane.max(1) as f64).min(28.0).max(6.0);
    let gap = (cella * 0.16).max(2.0);
    GeoCalendario { sinistra, sopra, cella, gap, alto: (sopra + 7.0 * cella + fh + 18.0).floor(), settimane }
}

/// Il calendario disegnato: una colonna per settimana (lunedì in alto), le caselle colorate
/// secondo il livello (0 = nessuna solve), i mesi sopra, lunedì / mercoledì / venerdì a
/// sinistra e la legenda "meno ... più" sotto a destra. `caselle`: livello e "fuori dal
/// periodo" di ogni giorno, settimana per settimana.
#[allow(clippy::too_many_arguments)]
pub fn calendario(caselle: &[(u8, bool)], mesi: &[(usize, String)], giorni: &[String], meno: &str, piu: &str, g: &GeoCalendario, w: f64, scala: f64, colori: &Colori, testo: &Testo) -> (SharedPixelBuffer<Rgba8Pixel>, Vec<Scritta>) {
    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (g.alto * scala).round().max(2.0) as u32);
    let Some(mut pm) = Pixmap::new(pw, ph) else { return (SharedPixelBuffer::new(1, 1), Vec::new()) };
    let fh = testo.h();
    let vuota = alfa(colori.testo, 0.06);
    let scala_col = [0.30, 0.52, 0.76, 1.0].map(|a| alfa(colori.accento, a));
    let raggio = (g.cella * 0.18).max(1.5);
    let lato = g.cella - g.gap;
    let casella = |pm: &mut Pixmap, x: f64, y: f64, c: Color| {
        if let Some(p) = rettangolo_tondo((x * scala, y * scala, lato * scala, lato * scala), raggio * scala) {
            pm.fill_path(&p, &grafico::pennello(c, 1.0), FillRule::Winding, Transform::identity(), None);
        }
    };
    for (i, (livello, fuori)) in caselle.iter().enumerate() {
        if *fuori {
            continue;
        }
        let (c, r) = ((i / 7) as f64, (i % 7) as f64);
        let colore = if *livello == 0 { vuota } else { scala_col[(*livello as usize - 1).min(3)] };
        casella(&mut pm, g.sinistra + c * g.cella, g.sopra + r * g.cella, colore);
    }
    let mut scritte = Vec::new();
    for (col, nome) in mesi {
        let lw = testo.w(nome);
        scritte.push(Scritta { x: g.sinistra + *col as f64 * g.cella, y: g.sopra - 6.0 - fh, w: lw + 1.0, h: fh, testo: nome.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    }
    for r in [0usize, 2, 4] {
        let Some(nome) = giorni.get(r) else { continue };
        scritte.push(Scritta { x: 0.0, y: g.sopra + r as f64 * g.cella + (lato - fh) / 2.0, w: g.sinistra - 6.0, h: fh, testo: nome.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 2 });
    }
    // legenda
    let y = g.sopra + 7.0 * g.cella + 8.0;
    let mut x = g.sinistra + g.settimane as f64 * g.cella - 5.0 * (lato + 3.0) - testo.w(&format!("{meno}  {piu}")) - 12.0;
    let lw = testo.w(meno);
    scritte.push(Scritta { x, y, w: lw + 1.0, h: fh, testo: meno.to_owned(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    x += lw + 6.0;
    for c in std::iter::once(vuota).chain(scala_col) {
        casella(&mut pm, x, y + 1.0, c);
        x += lato + 3.0;
    }
    scritte.push(Scritta { x: x + 4.0, y, w: testo.w(piu) + 1.0, h: fh, testo: piu.to_owned(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    (grafico::buffer(&pm), scritte)
}

/// La casella sotto il mouse: indice nel calendario e rettangolo (pixel logici).
pub fn casella_sotto(g: &GeoCalendario, n: usize, mx: f64, my: f64) -> Option<(usize, (f64, f64, f64, f64))> {
    if mx < g.sinistra || my < g.sopra || g.cella <= 0.0 {
        return None;
    }
    let (c, r) = (((mx - g.sinistra) / g.cella) as usize, ((my - g.sopra) / g.cella) as usize);
    if c >= g.settimane || r >= 7 || c * 7 + r >= n {
        return None;
    }
    let lato = g.cella - g.gap;
    Some((c * 7 + r, (g.sinistra + c as f64 * g.cella, g.sopra + r as f64 * g.cella, lato, lato)))
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn date_dell_asse() {
        let g = |y, m, d| ms_di(NaiveDate::from_ymd_opt(y, m, d).unwrap());
        // dieci giorni: un'etichetta al giorno
        let t = date_asse(g(2026, 11, 1), g(2026, 11, 10), 20, Lang::It);
        assert_eq!(t.first().map(|x| x.1.as_str()), Some("1 nov"));
        assert_eq!(t.len(), 10);
        // un anno: mesi, con l'anno a gennaio
        let t = date_asse(g(2025, 11, 15), g(2026, 11, 15), 20, Lang::It);
        assert!(t.iter().any(|x| x.1 == "gen 26"), "{t:?}");
        // cinque anni: gli anni
        let t = date_asse(g(2021, 3, 1), g(2026, 3, 1), 20, Lang::It);
        assert_eq!(t.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["2022", "2023", "2024", "2025", "2026"]);
        // mai più di max_n
        assert!(date_asse(g(2026, 1, 1), g(2026, 3, 1), 3, Lang::It).len() <= 3);
    }
}
