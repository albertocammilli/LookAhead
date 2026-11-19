//! Look Ahead con l'interfaccia nativa (Slint, disegnatore software): vedi `docs/ARCHITETTURA.md`.
//!
//! Lo stato dell'app è quello di `la-app` ([`Core`]), chiamato direttamente sul thread
//! dell'interfaccia (`app.rs`): niente IPC, niente serializzazione. Il core si apre in un thread
//! mentre nasce la finestra; il lavoro che non serve al primo disegno (scorta degli scramble,
//! tabelle dei risolutori, Stackmat, foto di sfondo) parte dopo il primo giro del ciclo degli
//! eventi.
//!
//! Variabili d'ambiente:
//! - `LOOKAHEAD_DATA_DIR`: cartella dei dati (prove: una COPIA), altrimenti quella dell'app;
//! - `LOOKAHEAD_LEGACY_DIR`: cartella dell'app Python (si legge soltanto);
//! - `LOOKAHEAD_AVVIO=<file>`: tappe dell'avvio (le legge `tools/misure/misura_avvio.ps1`);
//! - `LOOKAHEAD_FOTO=<png>`: schermata senza finestra, poi esce (vedi `foto.rs`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod app;
mod casi;
mod compatto;
mod foglio;
mod foto;
mod grafici;
mod grafico;
mod grafico_grande;
mod i18n;
mod pdf;
mod puzzle;
mod scala;
mod sfondo;
mod sistema;
mod tema;
mod tempo;
mod testi;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use la_app::avvio;
use la_app::core::Core;
use slint::ComponentHandle;

use app::{APP, App, EventoInfo, SCRAMBLE_PRONTI, sull_app};

/// La cartella dei dati: `LOOKAHEAD_DATA_DIR`, oppure la stessa dell'app Tauri
/// (`%APPDATA%\it.lookahead.app`), così le due app leggono lo stesso database.
fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("LOOKAHEAD_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("it.lookahead.app")
}

/// La cartella dell'app Python, che si legge soltanto: `%APPDATA%\LookAhead`, o
/// `LOOKAHEAD_LEGACY_DIR`.
fn legacy_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("LOOKAHEAD_LEGACY_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("APPDATA")?).join("LookAhead"),
    };
    dir.is_dir().then_some(dir)
}

/// Collega i callback della finestra ai metodi dell'app.
fn collega(ui: &AppWindow, app: &Rc<App>) {
    macro_rules! su {
        ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
            let $a = app.clone();
            ui.global::<Dati>().$metodo(move |$($arg),*| $corpo);
        }};
    }
    su!(on_tasto, |a, giu, testo, ripetuto, ctrl| a.tasto(giu, &testo, ripetuto, ctrl));
    su!(on_tastiera_persa, |a| a.tastiera_persa());
    su!(on_scegli, |a, riga| a.scegli(riga.max(0) as usize));
    su!(on_scegli_evento, |a, id| a.scegli_evento(&id));
    su!(on_scegli_sessione, |a, id| a.scegli_sessione(&id));
    su!(on_azione_sessione, |a, id| a.azione_sessione(&id));
    su!(on_metodo, |a, id| a.metodo(&id));
    su!(on_penalita, |a, codice| a.penalita(codice as i64));
    su!(on_elimina, |a| a.elimina());
    su!(on_scramble_prima, |a| a.scramble_prima());
    su!(on_scramble_dopo, |a| a.scramble_dopo());
    su!(on_scramble_cliccato, |a| a.scramble_cliccato());
    su!(on_togli_record, |a| a.togli_record());
    su!(on_concentrati, |a| a.concentrati());
    su!(on_dnf_senza_tempo, |a| a.dnf_senza_tempo());
    su!(on_manuale_invio, |a, testo| a.manuale(&testo));
    su!(on_commento, |a, id, testo| a.commento(&id, &testo));
    su!(on_ricostruzione, |a, id, testo| a.ricostruzione(&id, &testo));
    su!(on_non_ancora, |a, cosa| a.non_ancora(&cosa));
    su!(on_cerca, |a, testo| a.cerca(&testo));
    su!(on_grafico_misura, |a| a.grafico());
    su!(on_mostra_solve, |a, i| a.mostra_solve(i.max(0) as usize));
    {
        let a = app.clone();
        ui.global::<Dati>().on_grafico_punto(move |i| a.grafico_punto(i));
    }
    su!(on_apri_grafico, |a| a.apri_grafico());
    {
        macro_rules! gr {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Grande>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        gr!(on_misura, |a| a.grande_disegna());
        gr!(on_isto_misura, |a| a.grande_isto_disegna());
        gr!(on_sopra, |a, x, y, _giro| a.grafico_sopra(x, y));
        gr!(on_isto_sopra, |a, x, y, _giro| a.grafico_isto_sopra(x, y));
        gr!(on_rotella, |a, x, delta| a.grafico_rotella(x, delta));
        gr!(on_premi, |a, x, _y| a.grafico_premi(x));
        gr!(on_muovi, |a, x, _y| a.grafico_muovi(x));
        gr!(on_rilascia, |a, x, y| a.grafico_rilascia(x, y));
        gr!(on_doppio, |a| a.grafico_tutto());
        gr!(on_tutto, |a| a.grafico_tutto());
        gr!(on_ultime, |a, k| a.grafico_ultime(k));
        gr!(on_cambia_tendenza, |a| a.grafico_tendenza());
        gr!(on_cambia_pb, |a| a.grafico_segni(true));
        gr!(on_cambia_dnf, |a| a.grafico_segni(false));
        gr!(on_metrica, |a, riga, m| a.grafico_metrica(riga, m));
        gr!(on_scegli_sessione, |a, riga, id| a.grafico_scegli_sessione(riga, &id));
        gr!(on_togli, |a, riga| a.grafico_togli(riga));
        gr!(on_aggiungi, |a| a.grafico_aggiungi());
        gr!(on_schermo, |a| a.grafico_schermo());
        gr!(on_chiudi, |a| a.chiudi_grafico());
    }
    {
        macro_rules! tr {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Trainer>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        tr!(on_scegli_set, |a, id| a.scegli_set(&id));
        tr!(on_apri, |a| a.casi_apri());
        tr!(on_chiudi, |a| a.casi_chiudi());
        tr!(on_conferma, |a| a.casi_conferma());
        tr!(on_tutti, |a, tutti| a.casi_tutti(tutti));
        tr!(on_sezione, |a, chiave| a.casi_sezione(&chiave));
        tr!(on_tessera, |a, id| a.casi_tessera(&id));
        tr!(on_apri_sezione, |a, chiave| a.casi_apri_sezione(&chiave));
        tr!(on_opzione, |a, chiave, valore| a.casi_opzione(&chiave, &valore));
    }
    {
        macro_rules! rp {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Ripro>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        rp!(on_apri, |a, id| a.riproduzione_apri(&id));
        rp!(on_chiudi, |a| a.riproduzione_chiudi());
        rp!(on_vista, |a, w, h| a.riproduzione_vista(w, h));
        rp!(on_misura_mosse, |a, w, cifra| a.riproduzione_misura_mosse(w, cifra));
        rp!(on_trascina, |a, dx, dy| a.riproduzione_trascina(dx, dy));
        rp!(on_doppio, |a| a.riproduzione_doppio());
        rp!(on_comando, |a, comando| a.riproduzione_comando(&comando));
        rp!(on_salta, |a, passo| a.riproduzione_salta(passo));
        rp!(on_mostra, |a, i| a.riproduzione_mossa(i));
        rp!(on_scegli_velocita, |a, id| a.riproduzione_velocita(&id));
    }
    {
        macro_rules! ga {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Gara>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        ga!(on_apri, |a| a.gara_apri());
        ga!(on_chiudi, |a| a.gara_chiudi());
        ga!(on_evento, |a, id| a.gara_scegli_evento(&id));
        ga!(on_campo, |a, chiave, testo| a.gara_campo(&chiave, &testo));
        ga!(on_dettagli, |a| a.gara_dettagli());
        ga!(on_inizia, |a| a.gara_inizia());
        ga!(on_penalita, |a, codice| a.gara_penalita(&codice));
        ga!(on_conferma, |a| a.gara_conferma());
        ga!(on_riserva, |a| a.gara_riserva());
        ga!(on_abbandona, |a| a.gara_abbandona());
        ga!(on_apri_storico, |a| a.gara_storico());
        ga!(on_foglio, |a, id| a.gara_apri_foglio(&id));
        ga!(on_elimina, |a, id| a.gara_elimina(&id));
        ga!(on_copia, |a| a.gara_copia());
        ga!(on_salva, |a, formato| a.gara_salva(&formato));
        ga!(on_indietro, |a| a.gara_indietro());
    }
    su!(on_apri_profilo, |a| a.apri_profilo());
    {
        macro_rules! pr {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Profilo>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        pr!(on_colonne, |_a, n, massimo, minimo, largo| app::colonne(n, massimo, minimo, largo));
        pr!(on_alto_calendario, |a, w| a.profilo_alto_calendario(w));
        pr!(on_sopra, |a, id, x, y, _giro| a.profilo_sopra(id, x, y));
        pr!(on_misura, |a, id, w, h| a.profilo_misura(id, w, h));
        pr!(on_scegli_pagina, |a, id| a.profilo_pagina(&id));
        pr!(on_scegli_evento, |a, id| a.profilo_evento(&id));
        pr!(on_riquadro, |a, id| a.profilo_record(&id));
        pr!(on_gruppo, |a, id| a.profilo_gruppo(&id));
        pr!(on_anno, |a, id| a.profilo_anno(&id));
        pr!(on_cambia_tendenza, |a| a.profilo_tendenza());
        pr!(on_metrica, |a, m| a.profilo_metrica(m));
        pr!(on_cmp_preset, |a, lato, id| a.profilo_cmp_preset(&lato, &id));
        pr!(on_cal_apri, |a, per| a.profilo_cal_apri(&per));
        pr!(on_cal_mese, |a, verso| a.profilo_cal_mese(verso));
        pr!(on_cal_scegli, |a, data| a.profilo_cal_scegli(&data));
        pr!(on_modifica, |a| a.non_ancora("profilo"));
        pr!(on_schermo, |a| a.profilo_schermo());
        pr!(on_chiudi, |a| a.chiudi_profilo());
    }
    {
        macro_rules! im {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Imp>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        im!(on_apri, |a| a.apri_impostazioni());
        im!(on_chiudi, |a| a.chiudi_impostazioni());
        im!(on_pagina, |a, id| a.imp_pagina(&id));
        im!(on_cerca, |a, testo| a.imp_cerca(&testo));
        im!(on_cambia, |a, chiave, valore| a.imp_cambia(&chiave, &valore));
        im!(on_colore, |a, gruppo, chiave, colore| a.imp_colore(&gruppo, &chiave, colore));
        im!(on_tema, |a, nome| a.imp_tema(&nome));
        im!(on_azione, |a, azione| a.imp_azione(&azione));
        im!(on_ripristina_pagina, |a| a.imp_ripristina_pagina());
        im!(on_ripristina_tutto, |a| a.imp_ripristina_tutto());
        ui.global::<Imp>().on_esadecimale(|c| format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue()).into());
        // un testo che non è un colore lascia quello di prima
        let debole = ui.as_weak();
        ui.global::<Imp>().on_da_esadecimale(move |t| {
            let t = t.trim();
            let t = if t.starts_with('#') { t.to_owned() } else { format!("#{t}") };
            tema::colore(&t).or_else(|| debole.upgrade().map(|ui| ui.global::<Imp>().get_scelta_colore())).unwrap_or_default()
        });
    }
    su!(on_risposta, |a, ok, valore| a.risposta(ok, &valore));
    su!(on_avviso_premuto, |a| a.avviso_premuto());
    su!(on_cubo_misura, |a, lato| a.cubo_misura(lato));
    su!(on_tempo_misura, |a, px| a.tempo_misura(px));
    su!(on_cubo_premuto, |a, giu| a.cubo_premuto(giu));
    su!(on_cubo_trascina, |a, dx, dy| a.cubo_trascina(dx, dy));
    su!(on_cubo_doppio, |a| a.cubo_doppio());
    su!(on_cubo_modo, |a, modo| a.cubo_modo(&modo));
    su!(on_fiamma_premuta, |a| a.fiamma_gioca());
    su!(on_solito_riferimento, |a, chiave| a.solito_riferimento(&chiave));
    su!(on_gestisci_obiettivi, |a| a.gestisci_obiettivi());
    su!(on_obiettivo_fatto, |a, id, fatto| a.obiettivo_fatto(&id, fatto));
    su!(on_personalizza_spazio, |a| a.personalizza_spazio());
    su!(on_spazio_attivita, |a| a.apri_profilo_su(Some("activity")));
    su!(on_salva_larghezze, |a, sx, dx| a.salva_larghezze(sx, dx));
    su!(on_annulla, |a| a.annulla());
    su!(on_ripeti, |a| a.ripeti());
    su!(on_aggiungi_media, |a| a.aggiungi_media());
    su!(on_togli_media, |a, tipo| a.togli_media(&tipo));
    su!(on_apri_media, |a, tipo, fine| a.apri_media(&tipo, fine));
    su!(on_media_solve, |a, id| a.media_solve(&id));
    su!(on_media_copia, |a| a.media_copia());
    su!(on_media_chiudi, |a| a.media_chiudi());
    su!(on_scrivi_scramble, |a| a.scrivi_scramble());
    su!(on_ultima_penalita, |a, codice| a.ultima_penalita(codice as i64));
    su!(on_ultima_elimina, |a| a.ultima_elimina());
    su!(on_torna_ultima, |a| a.torna_ultima());
    su!(on_copia_scramble, |a, testo| a.copia_scramble(&testo));
    ui.global::<Dati>().on_a_capo(|testo, quota| {
        let righe: Vec<slint::SharedString> = testi::a_capo(&testo, quota).into_iter().map(Into::into).collect();
        slint::ModelRc::new(slint::VecModel::from(righe))
    });
}

fn main() -> Result<(), slint::PlatformError> {
    avvio::mark("main");
    let foto = foto::chiesta();
    let dati = data_dir();
    // il core si apre mentre nasce la finestra
    let percorso = dati.join("lookahead.db");
    let apertura = std::thread::Builder::new()
        .name("apertura".to_owned())
        .spawn(move || {
            avvio::mark("core_inizio");
            let pronto: la_app::scrambles::Listener = Arc::new(|canale: &str| {
                SCRAMBLE_PRONTI.lock().unwrap_or_else(|p| p.into_inner()).push(canale.to_owned());
                sull_app(App::scramble_pronti);
            });
            let core = Core::open_with(&percorso, legacy_dir(), Some(pronto));
            avvio::mark("core_fine");
            core
        })
        .expect("thread di apertura");

    let ui = AppWindow::new()?;
    avvio::mark("setup");
    let mut core = match apertura.join().expect("apertura dei dati") {
        Ok(core) => core,
        Err(errore) => {
            eprintln!("errore durante l'avvio di Look Ahead: {errore}");
            std::process::exit(1);
        }
    };
    let epoca = Instant::now();
    core.sync_clock(0.0);
    let boot = core.boot();
    let eventi = boot.events.iter().map(|e| EventoInfo { id: e.id.to_owned(), nome: e.name.to_owned(), corto: e.short.to_owned(), wca: e.wca }).collect();
    let app = App::new(&ui, core, epoca, eventi, dati);
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(&app));
    app.impostazioni();
    app.sessione(boot.session);
    ui.global::<Dati>().set_tempo(boot.display.text.as_str().into());
    ui.global::<Dati>().set_colore_tempo(app.colori.borrow().get(boot.display.tone));
    // uno scramble arrivato prima che ci fosse l'app
    app.scramble_pronti();
    collega(&ui, &app);
    scala::collega(ui.window());
    scala::al_cambio(|| app::sull_app(|a| a.ridisegna_scala()));

    if let Some(foto) = foto {
        if let Some(immagini) = app.foto().and_then(|p| sfondo::prepara(&p)) {
            app.foto_subito(immagini);
        }
        let risultato = foto.scatta(&ui, &app);
        app.chiudi();
        return risultato;
    }

    // il disegnatore software non avvisa dei fotogrammi: il primo giro del ciclo degli eventi
    // viene subito dopo il primo disegno
    {
        let app = app.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            avvio::mark("contenuto");
            slint::Timer::single_shot(Duration::from_millis(50), move || app.dopo_il_primo_disegno());
        });
    }

    ui.run()?;
    app.chiudi();
    Ok(())
}
