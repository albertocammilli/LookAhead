//! Look Ahead con l'interfaccia nativa (Slint, disegnatore software): piano, punto 11 G, passo 6.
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
mod foto;
mod grafici;
mod grafico;
mod grafico_grande;
mod puzzle;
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
        gr!(on_metrica, |a, riga, m| a.grafico_metrica(riga, m));
        gr!(on_scegli_sessione, |a, riga, id| a.grafico_scegli_sessione(riga, &id));
        gr!(on_togli, |a, riga| a.grafico_togli(riga));
        gr!(on_aggiungi, |a| a.grafico_aggiungi());
        gr!(on_schermo, |a| a.grafico_schermo());
        gr!(on_chiudi, |a| a.chiudi_grafico());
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
    su!(on_risposta, |a, ok, valore| a.risposta(ok, &valore));
    su!(on_avviso_premuto, |a| a.avviso_premuto());
    su!(on_cubo_misura, |a, lato| a.cubo_misura(lato));
    su!(on_tempo_misura, |a, px| a.tempo_misura(px));
    su!(on_cubo_premuto, |a, giu| a.cubo_premuto(giu));
    su!(on_cubo_trascina, |a, dx, dy| a.cubo_trascina(dx, dy));
    su!(on_cubo_doppio, |a| a.cubo_doppio());
    su!(on_cubo_modo, |a, modo| a.cubo_modo(&modo));
    su!(on_spazio_carta, |a, chiave| a.spazio_carta(&chiave));
    su!(on_fiamma_premuta, |a| a.fiamma_gioca());
    su!(on_solito_riferimento, |a, chiave| a.solito_riferimento(&chiave));
    su!(on_obiettivo_scegli, |a, id| a.obiettivo_scegli(&id));
    su!(on_obiettivo_chiudi, |a| a.obiettivo_chiudi());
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
