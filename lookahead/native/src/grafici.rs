//! I grafici del Profilo (`TimeLineChart` e `BarChart` di `cstimerpro/ui/charts.py`): valori nel
//! tempo (gradini dei record, medie per periodo, retta tratteggiata) e barre per categoria
//! (anche divergenti, verdi e rosse intorno allo zero). Come negli altri grafici l'immagine si
//! disegna una volta con tiny-skia; scritte e riquadro sotto il mouse sono elementi di Slint,
//! calcolati qui dalla geometria salvata (il mouse non ridisegna mai l'immagine).
//! Gli istogrammi usano `grafico_grande::istogramma_gruppi`.

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use la_app::core::profile::{Bars, PeriodPoint, TimePoint};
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
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, 0.055, scala);
        scritte.push(Scritta { x: 0.0, y: y - fh / 2.0, w: (rx - 6.0).max(0.0), h: fh, testo: lab.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 2 });
    }
    let max_n = ((rw / (testo.w("mmm 00") + 18.0)) as usize).max(2);
    for (t, lab) in date_asse(x0, x1, max_n, lang) {
        let x = x_di(t as f64);
        grafico::spezzata(&mut pm, &[f((x, ry)), f((x, ry + rh))], colori.testo, 0.045, scala);
        let lw = testo.w(&lab);
        scritte.push(Scritta { x: (x - lw / 2.0).max(0.0).min(w - lw), y: ry + rh + 5.0, w: lw + 1.0, h: fh, testo: lab, colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    }
    grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.15, scala);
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
                // velo d'area verticale sotto i gradini dei record
                let y_base = ((ry + rh) * scala) as f32;
                let y_top = (pts.iter().map(|p| p.1).fold(ry + rh, f64::min) * scala) as f32;
                let mut area_pb = PathBuilder::new();
                area_pb.move_to(p0.0 as f32, y_base);
                area_pb.line_to(p0.0 as f32, p0.1 as f32);
                for ab in pts.windows(2) {
                    let (a, b) = (ab[0], ab[1]);
                    let c = f((b.0, a.1));
                    area_pb.line_to(c.0 as f32, c.1 as f32);
                    let b = f(b);
                    area_pb.line_to(b.0 as f32, b.1 as f32);
                }
                area_pb.line_to(e.0 as f32, e.1 as f32);
                area_pb.line_to(e.0 as f32, y_base);
                area_pb.close();
                if let Some(area_path) = area_pb.finish() {
                    let area_pen = grafico::gradiente_verticale(y_top, y_base, s.colore, 0.14, 0.0);
                    pm.fill_path(&area_path, &area_pen, FillRule::Winding, Transform::identity(), None);
                }
                if let Some(p) = pb.finish() {
                    pm.stroke_path(&p, &pen, &st, Transform::identity(), None);
                }
                anelli(&mut pm, 3.6, 1.5);
            }
            "dots" => anelli(&mut pm, 3.2, 1.2),
            _ => {
                if pts.len() > 1 {
                    let con_area = serie.len() == 1 && s.stile != "dash";
                    let y_base = ((ry + rh) * scala) as f32;
                    let mut a = 0;
                    for b in 1..=pts.len() {
                        let taglio = b == pts.len() || (s.gap > 0 && validi[b].1.t - validi[b - 1].1.t > s.gap);
                        if taglio {
                            if b - a > 1 {
                                let tratto_pts: Vec<(f64, f64)> = pts[a..b].iter().map(|p| f(*p)).collect();
                                if con_area {
                                    let y_top = tratto_pts.iter().map(|p| p.1).fold(y_base as f64, f64::min) as f32;
                                    let mut ap = PathBuilder::new();
                                    ap.move_to(tratto_pts[0].0 as f32, y_base);
                                    for pt in &tratto_pts {
                                        ap.line_to(pt.0 as f32, pt.1 as f32);
                                    }
                                    ap.line_to(tratto_pts[tratto_pts.len() - 1].0 as f32, y_base);
                                    ap.close();
                                    if let Some(area_path) = ap.finish() {
                                        let area_pen = grafico::gradiente_verticale(y_top, y_base, s.colore, 0.11, 0.0);
                                        pm.fill_path(&area_path, &area_pen, FillRule::Winding, Transform::identity(), None);
                                    }
                                }
                                if let Some(p) = percorso(&tratto_pts) {
                                    pm.stroke_path(&p, &pen, &st, Transform::identity(), None);
                                }
                            }
                            a = b;
                        }
                    }
                }
                if s.stile == "line+dots" && (pts.len() as f64) <= rw / 6.0 {
                    anelli(&mut pm, 3.3, 1.3);
                }
            }
        }
    }
    Some(DisegnoT { immagine: grafico::buffer(&pm), scritte, area: (rx, ry, rw, rh), punti })
}

/// Il grafico della progressione per periodi attivi (senza lunghi buchi vuoti né valori anomali
/// che schiacciano la scala): media, fascia fino al miglior singolo, mediana e tendenza opzionali.
pub struct DisegnoP {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub scritte: Vec<Scritta>,
    pub area: (f64, f64, f64, f64),
    pub xs: Vec<f64>,
    pub mean_ys: Vec<Option<f64>>,
    pub median_ys: Vec<Option<f64>>,
    pub best_ys: Vec<Option<f64>>,
}

/// Disegna la progressione su asse ordinale dei periodi attivi, con scala robusta su entrambi gli
/// estremi (un tempo anomalo da 2 s non schiaccia mai 4 anni di medie a 0) e segni discreti di
/// salto temporale dove mancano più periodi.
#[allow(clippy::too_many_arguments)]
pub fn progressione(
    periodi: &[PeriodPoint],
    mostra_mediana: bool,
    mostra_tendenza: bool,
    w: f64,
    h: f64,
    scala: f64,
    colori: &Colori,
    testo: &Testo,
    lang: Lang,
) -> Option<DisegnoP> {
    let n = periodi.len();
    if n == 0 || w < 20.0 || h < 20.0 {
        return None;
    }
    let mut ys: Vec<f64> = Vec::new();
    for p in periodi {
        if let Some(m) = p.mean_ms {
            ys.push(m as f64);
        }
        if mostra_mediana {
            if let Some(m) = p.median_ms {
                ys.push(m as f64);
            }
        }
        if let Some(b) = p.best_ms {
            ys.push(b as f64);
        }
    }
    if ys.is_empty() {
        return None;
    }
    ys.sort_by(f64::total_cmp);
    let (mut lo, mut hi) = (ys[0], ys[ys.len() - 1]);
    if ys.len() >= 8 {
        let p05 = grafico::percentile(&ys, 5.0);
        let p96 = grafico::percentile(&ys, 96.0);
        if lo < p05 * 0.55 {
            lo = (p05 * 0.90).max(0.0);
        }
        hi = hi.min(p96 * 1.12);
    }
    if hi <= lo {
        hi = lo + 1000.0;
    }
    let pad = ((hi - lo) * 0.10).max(50.0);
    (lo, hi) = ((lo - pad).max(0.0), hi + pad);

    let (yt, passo) = grafico::righe(lo, hi, 5, &PASSI_TEMPO);
    let ylabels: Vec<String> = yt.iter().map(|v| grafico::scritta_tempo(*v, passo)).collect();
    let fh = testo.h();
    let sinistra = ylabels.iter().map(|t| testo.w(t)).fold(0.0, f64::max) + 10.0;
    let (rx, ry) = (sinistra, 12.0);
    let (rw, rh) = ((w - sinistra - 12.0).max(10.0), (h - 12.0 - fh - 14.0).max(10.0));
    let x_di = |i: usize| {
        if n == 1 {
            rx + rw / 2.0
        } else {
            let pad_x = (rw / (n as f64 * 2.0)).clamp(10.0, 26.0);
            rx + pad_x + (i as f64 / (n - 1) as f64) * (rw - 2.0 * pad_x)
        }
    };
    let y_di = |v: f64| ry + rh - (v.clamp(lo, hi) - lo) / (hi - lo) * rh;

    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph)?;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    let mut scritte = Vec::new();

    // griglia orizzontale e asse y
    for (v, lab) in yt.iter().zip(&ylabels) {
        let y = y_di(*v);
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, 0.055, scala);
        scritte.push(Scritta { x: 0.0, y: y - fh / 2.0, w: (rx - 6.0).max(0.0), h: fh, testo: lab.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 2 });
    }
    grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.15, scala);

    let xs: Vec<f64> = (0..n).map(x_di).collect();
    let mean_ys: Vec<Option<f64>> = periodi.iter().map(|p| p.mean_ms.map(|v| y_di(v as f64))).collect();
    let median_ys: Vec<Option<f64>> = periodi.iter().map(|p| p.median_ms.map(|v| y_di(v as f64))).collect();
    let best_ys: Vec<Option<f64>> = periodi.iter().map(|p| p.best_ms.map(|v| y_di(v as f64))).collect();

    // segni discreti di salto temporale dove mancano più periodi
    let dash_gap = Stroke {
        width: (1.0 * scala) as f32,
        dash: StrokeDash::new(vec![(3.0 * scala) as f32, (4.0 * scala) as f32], 0.0),
        ..Default::default()
    };
    let pen_gap = grafico::pennello(colori.testo, 0.14);
    for i in 1..n {
        if periodi[i].gap_before {
            let mx = (xs[i - 1] + xs[i]) / 2.0;
            if let Some(p) = percorso(&[f((mx, ry + 2.0)), f((mx, ry + rh - 2.0))]) {
                pm.stroke_path(&p, &pen_gap, &dash_gap, Transform::identity(), None);
            }
        }
    }

    // fascia morbida sfumata tra media e miglior singolo
    let band_pen = grafico::gradiente_verticale((ry * scala) as f32, ((ry + rh) * scala) as f32, colori.accento, 0.15, 0.03);
    let mut run: Vec<usize> = Vec::new();
    let flush_band = |pm: &mut Pixmap, run: &[usize]| {
        if run.len() < 2 {
            return;
        }
        let mut pb = PathBuilder::new();
        let p0 = f((xs[run[0]], mean_ys[run[0]].unwrap()));
        pb.move_to(p0.0 as f32, p0.1 as f32);
        for &i in &run[1..] {
            let pt = f((xs[i], mean_ys[i].unwrap()));
            pb.line_to(pt.0 as f32, pt.1 as f32);
        }
        for &i in run.iter().rev() {
            let pt = f((xs[i], best_ys[i].unwrap()));
            pb.line_to(pt.0 as f32, pt.1 as f32);
        }
        pb.close();
        if let Some(p) = pb.finish() {
            pm.fill_path(&p, &band_pen, FillRule::Winding, Transform::identity(), None);
        }
    };
    for i in 0..n {
        if periodi[i].gap_before {
            flush_band(&mut pm, &run);
            run.clear();
        }
        if mean_ys[i].is_some() && best_ys[i].is_some() {
            run.push(i);
        } else {
            flush_band(&mut pm, &run);
            run.clear();
        }
    }
    flush_band(&mut pm, &run);

    // retta di tendenza pesata (opzionale)
    if mostra_tendenza {
        let mut sx = 0.0;
        let mut sy = 0.0;
        let mut sxx = 0.0;
        let mut sxy = 0.0;
        let mut sw = 0.0;
        let mut count = 0usize;
        for (i, p) in periodi.iter().enumerate() {
            if let Some(m) = p.mean_ms {
                let x = i as f64;
                let y = m as f64;
                let wt = (p.solves.max(1) as f64).sqrt();
                sx += wt * x;
                sy += wt * y;
                sxx += wt * x * x;
                sxy += wt * x * y;
                sw += wt;
                count += 1;
            }
        }
        let den = sw * sxx - sx * sx;
        if count >= 3 && den.abs() > 1e-9 {
            let slope = (sw * sxy - sx * sy) / den;
            let intercept = (sy - slope * sx) / sw;
            let p0 = f((xs[0], y_di(intercept)));
            let p1 = f((xs[n - 1], y_di(intercept + slope * (n - 1) as f64)));
            if let Some(p) = percorso(&[p0, p1]) {
                pm.stroke_path(&p, &grafico::pennello(colori.tendenza, 0.9), &tratto(1.8 * scala, true), Transform::identity(), None);
            }
        }
    }

    // linea leggera per il miglior singolo + pallini oro
    let best_pen = grafico::pennello(colori.record, 0.42);
    let best_stroke = tratto(1.3 * scala, false);
    let mut prev_b: Option<(f64, f64)> = None;
    for i in 0..n {
        if let Some(by) = best_ys[i] {
            let cur = (xs[i], by);
            if let Some(pb) = prev_b {
                if !periodi[i].gap_before {
                    if let Some(p) = percorso(&[f(pb), f(cur)]) {
                        pm.stroke_path(&p, &best_pen, &best_stroke, Transform::identity(), None);
                    }
                }
            }
            prev_b = Some(cur);
        } else {
            prev_b = None;
        }
    }

    // mediana (opzionale)
    if mostra_mediana {
        let med_pen = grafico::pennello(colori.tavolozza[2], 0.9);
        let med_stroke = tratto(1.8 * scala, false);
        let mut prev_m: Option<(f64, f64)> = None;
        for i in 0..n {
            if let Some(my) = median_ys[i] {
                let cur = (xs[i], my);
                if let Some(pm_pt) = prev_m {
                    if !periodi[i].gap_before {
                        if let Some(p) = percorso(&[f(pm_pt), f(cur)]) {
                            pm.stroke_path(&p, &med_pen, &med_stroke, Transform::identity(), None);
                        }
                    }
                }
                prev_m = Some(cur);
            } else {
                prev_m = None;
            }
        }
    }

    // media: linea piena nei tratti continui, tratteggiata leggera sui salti temporali
    let mean_pen = grafico::pennello(colori.accento, 1.0);
    let mean_gap_pen = grafico::pennello(colori.accento, 0.35);
    let mean_stroke = tratto(2.5 * scala, false);
    let mean_gap_stroke = tratto(1.6 * scala, true);
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..n {
        if let Some(my) = mean_ys[i] {
            let cur = (xs[i], my);
            if let Some(pp) = prev {
                if let Some(p) = percorso(&[f(pp), f(cur)]) {
                    if periodi[i].gap_before {
                        pm.stroke_path(&p, &mean_gap_pen, &mean_gap_stroke, Transform::identity(), None);
                    } else {
                        pm.stroke_path(&p, &mean_pen, &mean_stroke, Transform::identity(), None);
                    }
                }
            }
            prev = Some(cur);
        }
    }

    // pallini (se non troppo fitti)
    let fitti = (n as f64) > rw / 12.0;
    if !fitti {
        for i in 0..n {
            if let Some(by) = best_ys[i] {
                grafico::pallino(&mut pm, f((xs[i], by)), 2.9 * scala, 1.1 * scala, colori.record, colori.superficie);
            }
            if let Some(my) = mean_ys[i] {
                grafico::pallino(&mut pm, f((xs[i], my)), 3.6 * scala, 1.3 * scala, colori.accento, colori.superficie);
            }
        }
    }

    // etichette dell'asse x (ben distanziate)
    let _ = lang;
    let larga = periodi.iter().map(|p| testo.w(&p.short_label)).fold(0.0, f64::max);
    let max_n = ((rw / (larga + 16.0)).floor() as usize).max(2);
    let step = n.div_ceil(max_n).max(1);
    for i in (0..n).step_by(step) {
        let lab = &periodi[i].short_label;
        let lw = testo.w(lab);
        let lx = (xs[i] - lw / 2.0).max(rx).min((w - lw - 2.0).max(0.0));
        scritte.push(Scritta { x: lx, y: ry + rh + 6.0, w: lw + 1.0, h: fh, testo: lab.clone(), colore: colori.attenuato, fondo: TRASPARENTE, allinea: 0 });
    }

    Some(DisegnoP { immagine: grafico::buffer(&pm), scritte, area: (rx, ry, rw, rh), xs, mean_ys, median_ys, best_ys })
}

/// L'indice del periodo più vicino al mouse nel grafico della progressione.
pub fn periodo_sotto(d: &DisegnoP, mx: f64, my: f64) -> Option<usize> {
    let (rx, ry, rw, rh) = d.area;
    if d.xs.is_empty() || mx < rx - 10.0 || mx > rx + rw + 10.0 || my < ry - 10.0 || my > ry + rh + 12.0 {
        return None;
    }
    d.xs.iter().enumerate().min_by(|(_, a), (_, b)| (*a - mx).abs().total_cmp(&(*b - mx).abs())).map(|(i, _)| i)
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
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, if asse { 0.16 } else { 0.055 }, scala);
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
        let su = y < base;
        let (top, bot) = if su { (y, base) } else { (base, y) };
        let alt = (bot - top).max(1.0);
        let rr = 4.0f64.min(bw / 2.0).min(alt);
        if let Some(p) = rettangolo_barra(((cx - bw / 2.0) * scala, top * scala, bw * scala, alt * scala), rr * scala, su) {
            let (a_top, a_bot) = if su { (1.0, 0.72) } else { (0.72, 1.0) };
            let grad = grafico::gradiente_verticale((top * scala) as f32, (bot * scala) as f32, c, a_top, a_bot);
            pm.fill_path(&p, &grad, FillRule::Winding, Transform::identity(), None);
        }
    }
    if !divergente {
        grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.15, scala);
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

/// Rettangolo con angoli arrotondati solo sulla punta libera (ancorato piatto all'asse).
fn rettangolo_barra((x, y, w, h): (f64, f64, f64, f64), r: f64, verso_alto: bool) -> Option<tiny_skia::Path> {
    let (l, t, rt, b) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    let r = r.min(w / 2.0).min(h).max(0.0) as f32;
    let mut pb = PathBuilder::new();
    if verso_alto {
        pb.move_to(l, b);
        pb.line_to(l, t + r);
        pb.quad_to(l, t, l + r, t);
        pb.line_to(rt - r, t);
        pb.quad_to(rt, t, rt, t + r);
        pb.line_to(rt, b);
    } else {
        pb.move_to(l, t);
        pb.line_to(rt, t);
        pb.line_to(rt, b - r);
        pb.quad_to(rt, b, rt - r, b);
        pb.line_to(l + r, b);
        pb.quad_to(l, b, l, b - r);
    }
    pb.close();
    pb.finish()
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
    let bordo_vuota = grafico::pennello(colori.testo, 0.08);
    let tratto_vuota = Stroke { width: (0.7 * scala) as f32, ..Default::default() };
    let scala_col = [0.30, 0.52, 0.76, 1.0].map(|a| alfa(colori.accento, a));
    let raggio = (g.cella * 0.22).clamp(2.0, 4.5);
    let lato = g.cella - g.gap;
    let casella = |pm: &mut Pixmap, x: f64, y: f64, c: Color, contorno: bool| {
        if let Some(p) = rettangolo_tondo((x * scala, y * scala, lato * scala, lato * scala), raggio * scala) {
            pm.fill_path(&p, &grafico::pennello(c, 1.0), FillRule::Winding, Transform::identity(), None);
            if contorno {
                pm.stroke_path(&p, &bordo_vuota, &tratto_vuota, Transform::identity(), None);
            }
        }
    };
    for (i, (livello, fuori)) in caselle.iter().enumerate() {
        if *fuori {
            continue;
        }
        let (c, r) = ((i / 7) as f64, (i % 7) as f64);
        let colore = if *livello == 0 { vuota } else { scala_col[(*livello as usize - 1).min(3)] };
        casella(&mut pm, g.sinistra + c * g.cella, g.sopra + r * g.cella, colore, *livello == 0);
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
    for (k, c) in std::iter::once(vuota).chain(scala_col).enumerate() {
        casella(&mut pm, x, y + 1.0, c, k == 0);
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
