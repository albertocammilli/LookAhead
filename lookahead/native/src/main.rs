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
mod fuoco;
mod grafici;
mod grafico;
mod grafico_grande;
mod i18n;
mod pdf;
mod puzzle;
mod scala;
mod scorciatoie;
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
    su!(on_tasto, |a, giu, testo, ripetuto, ctrl, alt, shift| a.tasto(giu, &testo, ripetuto, ctrl, alt, shift));
    su!(on_tastiera_persa, |a| a.tastiera_persa());
    su!(on_scegli, |a, riga| a.scegli(riga.max(0) as usize));
    su!(on_scegli_evento, |a, id| a.scegli_evento(&id));
    su!(on_scegli_sessione, |a, id| a.scegli_sessione(&id));
    su!(on_apri_sessione_pc, |a| a.apri_sessione_pc());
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
    su!(on_fmc_cambia, |a, testo| a.fmc_cambia(&testo));
    su!(on_fmc_salva, |a| a.fmc_salva());
    su!(on_fmc_dnf, |a| a.fmc_dnf());
    su!(on_fmc_orologio_toggle, |a| a.fmc_orologio_toggle());
    su!(on_fmc_orologio_reset, |a| a.fmc_orologio_reset());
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
        gr!(on_misura, |a| a.grande_chiedi());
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
        macro_rules! ob {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Obiettivi>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        ob!(on_apri, |a| a.obiettivi_apri());
        ob!(on_chiudi, |a| a.obiettivi_chiudi());
        ob!(on_vai, |a, pagina| a.obiettivi_vai(&pagina));
        ob!(on_scegli, |a, parte, id| a.obiettivi_scegli(&parte, &id));
        ob!(on_scrivi, |a, parte, testo| a.obiettivi_scrivi(&parte, &testo));
        ob!(on_spunta, |a, parte| a.obiettivi_spunta(&parte));
        ob!(on_crea, |a| a.obiettivi_crea());
        ob!(on_archivia, |a, id| a.obiettivi_archivia(&id));
        ob!(on_riprova, |a, id| a.obiettivi_riprova(&id));
        ob!(on_elimina, |a, id| a.obiettivi_elimina(&id));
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
    su!(on_apri_statistiche, |a| a.apri_statistiche());
    su!(on_apri_profilo, |a| a.profilo_apri());
    {
        macro_rules! pf {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Profilo>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        pf!(on_chiudi, |a| a.profilo_chiudi());
        pf!(on_esporta, |a| a.profilo_esporta());
        pf!(on_apri_wca, |a| a.profilo_apri_wca());
        pf!(on_misura_puzzle, |a, lato| a.profilo_misura_puzzle(lato));
        pf!(on_scegli_icone, |a, icone| a.profilo_scegli_icone(icone));
        pf!(on_record_apri, |a, posto| a.profilo_record_apri(posto.max(0) as usize));
        pf!(on_modifica_apri, |a, tipo| a.profilo_modifica(&tipo));
        pf!(on_modifica_chiudi, |a| a.profilo_modifica_chiudi());
        pf!(on_mod_scegli, |a, id| a.profilo_mod_scegli(&id));
        pf!(on_salva_testi, |a, nome, bio| a.profilo_salva_testi(&nome, &bio));
        pf!(on_salva_wca, |a, testo| a.profilo_salva_wca(&testo));
        pf!(on_salva_principale, |a, cubo| a.profilo_salva_principale(&cubo));
        pf!(on_rec_scegli, |a, parte, id| a.profilo_rec_scegli(&parte, &id));
        pf!(on_rec_salva, |a, cubo| a.profilo_rec_salva(&cubo));
        pf!(on_rec_togli, |a| a.profilo_rec_togli());
        pf!(on_rec_auto, |a| a.profilo_rec_auto());
        pf!(on_alg_spunta, |a, set| a.profilo_alg_spunta(&set));
        pf!(on_alg_scrivi, |a, set, testo| a.profilo_alg_scrivi(&set, &testo));
        pf!(on_alg_salva, |a| a.profilo_alg_salva());
        pf!(on_apri_impostazioni, |a| a.apri_impostazioni_su("profile"));
    }
    {
        macro_rules! pr {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Statistiche>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        pr!(on_colonne, |_a, n, massimo, minimo, largo| app::colonne(n, massimo, minimo, largo));
        pr!(on_alto_calendario, |a, w| a.stat_alto_calendario(w));
        pr!(on_sopra, |a, id, x, y, _giro| a.stat_sopra(id, x, y));
        pr!(on_misura, |a, id, w, h| a.stat_misura(id, w, h));
        pr!(on_scegli_pagina, |a, id| a.stat_pagina(&id));
        pr!(on_scegli_evento, |a, id| a.stat_evento(&id));
        pr!(on_apri_evento_record, |a, id| a.stat_apri_evento_record(&id));
        pr!(on_sum_periodo, |a, id| a.stat_sum_periodo(&id));
        pr!(on_sum_sposta, |a, verso| a.stat_sum_sposta(verso));
        pr!(on_sum_vai_oggi, |a| a.stat_sum_oggi());
        pr!(on_riquadro, |a, id| a.stat_record(&id));
        pr!(on_gruppo, |a, id| a.stat_gruppo(&id));
        pr!(on_anno, |a, id| a.stat_anno(&id));
        pr!(on_cambia_mediana, |a| a.stat_mediana());
        pr!(on_cambia_tendenza, |a| a.stat_tendenza());
        pr!(on_metrica, |a, m| a.stat_metrica(m));
        pr!(on_cmp_cambia_modo, |a, id| a.stat_cmp_modo(&id));
        pr!(on_cmp_sessione, |a, lato, id| a.stat_cmp_sessione(&lato, &id));
        pr!(on_cmp_preset, |a, lato, id| a.stat_cmp_preset(&lato, &id));
        pr!(on_cmp_scambia, |a| a.stat_cmp_scambia());
        pr!(on_cal_apri, |a, per| a.stat_cal_apri(&per));
        pr!(on_cal_mese, |a, verso| a.stat_cal_mese(verso));
        pr!(on_cal_scegli, |a, data| a.stat_cal_scegli(&data));
        pr!(on_chiudi, |a| a.chiudi_statistiche());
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
        im!(on_cambia_scheda, |a, id| a.imp_scheda(&id));
        im!(on_cerca, |a, testo| a.imp_cerca(&testo));
        im!(on_cambia, |a, chiave, valore| a.imp_cambia(&chiave, &valore));
        im!(on_colore, |a, gruppo, chiave, colore| a.imp_colore(&gruppo, &chiave, colore));
        im!(on_tema, |a, nome| a.imp_tema(&nome));
        im!(on_azione, |a, azione| a.imp_azione(&azione));
        im!(on_ripristina_pagina, |a| a.imp_ripristina_pagina());
        im!(on_ripristina_tutto, |a| a.imp_ripristina_tutto());
        im!(on_registra, |a, chiave, posto, testo, ctrl, alt, shift| a.imp_registra(&chiave, posto, &testo, ctrl, alt, shift));
        im!(on_togli_scorciatoia, |a, chiave, posto| a.imp_togli_scorciatoia(&chiave, posto));
        ui.global::<Imp>().on_esadecimale(|c| format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue()).into());
        // un testo che non è un colore lascia quello di prima
        let debole = ui.as_weak();
        ui.global::<Imp>().on_da_esadecimale(move |t| {
            let t = t.trim();
            let t = if t.starts_with('#') { t.to_owned() } else { format!("#{t}") };
            tema::colore(&t).or_else(|| debole.upgrade().map(|ui| ui.global::<Imp>().get_scelta_colore())).unwrap_or_default()
        });
    }
    {
        macro_rules! ac {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Account>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        ac!(on_vai, |a, s| a.account_vai(&s));
        ac!(on_accedi, |a, e, p| a.account_accedi(&e, &p));
        ac!(on_registrati, |a, e, p, p2| a.account_registrati(&e, &p, &p2));
        ac!(on_verifica_codice, |a, c| a.account_verifica_codice(&c));
        ac!(on_reinvia_codice, |a| a.account_reinvia_codice());
        ac!(on_invia_recupero, |a, e| a.account_invia_recupero(&e));
        ac!(on_conferma_recupero, |a, c, p| a.account_conferma_recupero(&c, &p));
        ac!(on_sincronizza, |a| a.account_sincronizza_ora(true));
        ac!(on_esci, |a| a.account_esci());
        ac!(on_elimina_account, |a| a.account_elimina());
        ac!(on_google, |a| a.account_google());
        ac!(on_google_annulla, |a| a.account_google_annulla());
        ac!(on_apri_legale, |a, doc| a.legali_apri(&doc));
    }
    {
        macro_rules! lg {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Legali>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        lg!(on_apri, |a, doc| a.legali_apri(&doc));
        lg!(on_chiudi, |a| a.legali_chiudi());
        lg!(on_apri_github, |a| a.legali_apri_github());
    }
    {
        macro_rules! ag {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Aggiornamenti>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        ag!(on_controlla, |a| a.aggiornamenti_controlla(true));
        ag!(on_installa, |a| a.aggiornamenti_installa());
        ag!(on_apri_pagina, |a| a.aggiornamenti_apri_pagina());
        ag!(on_cambia_auto, |a, si| a.aggiornamenti_cambia_auto(si));
        ag!(on_chiudi_popup, |a| a.aggiornamenti_chiudi_popup());
    }
    {
        macro_rules! bv {
            ($metodo:ident, |$a:ident $(, $arg:ident)*| $corpo:expr) => {{
                let $a = app.clone();
                ui.global::<Benvenuto>().$metodo(move |$($arg),*| $corpo);
            }};
        }
        bv!(on_ripristina, |a| a.benvenuto_ripristina());
        bv!(on_avanti, |a| a.benvenuto_avanti());
        bv!(on_crea_account, |a| a.benvenuto_crea_account());
        bv!(on_chiudi, |a| a.benvenuto_chiudi());
        bv!(on_cambia_lingua, |a, l| a.benvenuto_lingua(&l));
    }
    su!(on_risposta, |a, ok, valore| a.risposta(ok, &valore));
    su!(on_cubo_misura, |a, lato| a.cubo_misura(lato));
    su!(on_tempo_misura, |a, px| a.tempo_misura(px));
    su!(on_cubo_premuto, |a, giu| a.cubo_premuto(giu));
    su!(on_cubo_trascina, |a, dx, dy| a.cubo_trascina(dx, dy));
    su!(on_cubo_doppio, |a| a.cubo_doppio());
    su!(on_cubo_modo, |a, modo| a.cubo_modo(&modo));
    su!(on_fiamma_premuta, |a| a.fiamma_gioca());
    su!(on_solito_riferimento, |a, chiave| a.solito_riferimento(&chiave));
    su!(on_personalizza_spazio, |a| a.personalizza_spazio());
    su!(on_spazio_attivita, |a| a.apri_statistiche_su(Some("activity")));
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
            eprintln!("errore durante l'avvio di LookAhead: {errore}");
            std::process::exit(1);
        }
    };
    let epoca = Instant::now();
    core.sync_clock(0.0);
    if foto.is_none() {
        let _ = core.first_run(&sistema::lingua_sistema());
    }
    let boot = core.boot();
    let eventi = boot.events.iter().map(|e| EventoInfo { id: e.id.to_owned(), nome: e.name.to_owned(), corto: e.short.to_owned(), wca: e.wca }).collect();
    let app = App::new(&ui, core, epoca, eventi, dati);
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(&app));
    app.impostazioni();
    app.sessione(boot.session);
    ui.global::<Dati>().set_tempo(boot.display.text.as_str().into());
    app.colora_tempo(boot.display.tone);
    // uno scramble arrivato prima che ci fosse l'app
    app.scramble_pronti();
    collega(&ui, &app);
    scala::collega(ui.window());
    scala::al_cambio(|| app::sull_app(|a| a.ridisegna_scala()));

    if let Some(foto) = foto {
        if let Some(immagini) = app.foto().and_then(|p| sfondo::prepara(&p)) {
            app.foto_pronta(immagini);
        }
        let risultato = foto.scatta(&ui, &app);
        app.chiudi();
        return risultato;
    }

    // benvenuto del primo avvio (se nessuna solve e non ancora visto) e animazione d'avvio
    // preparata prima del primo disegno così le colonne non lampeggiano prima del velo
    app.benvenuto_imposta(boot.welcome);
    let con_intro = app.intro_prepara();

    // il disegnatore software non avvisa dei fotogrammi: il primo giro del ciclo degli eventi
    // viene subito dopo il primo disegno; qui si conferma la misura all'80% così Slint non la
    // sovrascrive con `preferred-width`/`preferred-height`
    {
        let app = app.clone();
        let finestra = ui.as_weak();
        slint::Timer::single_shot(Duration::ZERO, move || {
            if let Some(ui) = finestra.upgrade() {
                scala::misura_avvio(ui.window());
            }
            avvio::mark("contenuto");
            if con_intro {
                app.intro_avvia();
            }
            slint::Timer::single_shot(Duration::from_millis(50), move || app.dopo_il_primo_disegno());
        });
    }

    ui.run()?;
    app.chiudi();
    Ok(())
}
