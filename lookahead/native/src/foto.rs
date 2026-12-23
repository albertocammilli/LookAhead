//! Schermate senza finestra (`LOOKAHEAD_FOTO=<png>`): l'app si disegna con il disegnatore
//! software in un'immagine e si chiude. Non apre niente sullo schermo e non usa mouse e
//! tastiera del PC, quindi si può guardare l'interfaccia mentre il PC è in uso.
//!
//! - `LOOKAHEAD_FOTO_MISURA=<larghezza>x<altezza>` (predefinita 1280x800, in pixel veri);
//! - `LOOKAHEAD_FOTO_SCALA=<fattore>` (predefinito 1): come lo schermo a 125% di Windows, per
//!   confrontare la foto con quelle dell'app Python (`docs/ui-attuale/`, scala 1,25);
//! - `LOOKAHEAD_FOTO_ENTRATA=<ms>` (predefinito 400): quanto lascia entrare le parti che nascono
//!   al primo disegno prima della foto (gli avvisi dei record entrano a mezzo secondo l'uno
//!   dall'altro);
//! - `LOOKAHEAD_FOTO_SOLVE=<ms>`: prima della schermata fa una solve con la barra (tasti mandati
//!   alla finestra come quelli veri) lunga circa tanto;
//! - `LOOKAHEAD_FOTO_PASSI=<passo>;<passo>...`: gesti prima della schermata, in ordine:
//!   `solve:<ms>`, `tasto:<testo>` (premuto e rilasciato), `scegli:<riga>`, `cerca:<testo>`,
//!   `sessione:<azione>` (`nuova`, `rinomina`, `elimina`), `risposta:<testo>` (conferma la
//!   domanda aperta), `penalita:<codice>`, `elimina`, `manuale:<testo>`, `metodo:<space|manual>`,
//!   `copia`, `aspetta:<ms>`, `scatto:<nome>` (salva anche il fotogramma di adesso in
//!   `<foto>-<nome>.png`: un'animazione a metà; i fotogrammi sono lenti da disegnare, quindi
//!   con `SLINT_SLOW_ANIMATIONS=40`, che rallenta tutte le animazioni di 40 volte),
//!   `misura-anima:<ms>` (disegna ogni fotogramma per `ms` e scrive quanto costa: con
//!   `tasto:f;misura-anima:400` lo scivolare della concentrazione), `importa` (dati dell'app Python; si guardano dalla foto dopo),
//!   `evento:<id>` (`333`, `sq1`...), `cubo:<2d|3d>`, `scheda:<times|solve|stats>` (finestra
//!   stretta), `scheda-dx:<stats|space>`, `scorri-dx:<px>` (scorre la colonna destra verso il
//!   basso di `px` pixel logici), `imposta:<chiave>=<valore JSON>`, `mouse:<x>,<y>`, `clic:<x>,<y>` e `clic-lento:<x>,<y>` (pixel logici; il lento per le voci dei menu),
//!   `obiettivo:<GoalForm in JSON>` (resta nei dati; i campi mancanti valgono vuoti);
//!   finestra degli obiettivi: `obiettivi[:<attivi|nuovo|archivio>]` (la apre), `frase:<parte>=<id>`
//!   (`scopo`, `stat`, `evento`, `set`, `caso`, `quando`, `unita`: come una scelta;
//!   `quante`, `bersaglio`, `durata`: come scritto), `frase:<dnf|fila>` (accende o spegne),
//!   `frase:crea`; Algorithm trainer: `set:<pll|...|__timer>`,
//!   `casi` (apre la scelta dei casi), `apri-gruppo:<g0...>`, `gruppo-casi:<g0|g0s1...>`; in `tasto:` anche `sinistra`, `destra`,
//!   `su`, `giu` (le frecce), `invio`, `canc` (indietro), `elimina-avanti` (Canc), `fine`, `f1`, `f11`,
//!   `ctrl`, `alt`, `shift`; `giu:<tasto>` e `su:<tasto>` premono o rilasciano soltanto
//!   (`giu:ctrl;tasto:g;su:ctrl` = Ctrl+G)
//!   `prova:<nome>` preme una volta la scorciatoia F e scrive se è arrivata (`prova:<nome>,ctrl` =
//!   Ctrl+S); `finestra:<persa|attiva>` = la finestra perde la tastiera o la ritrova;
//!   (`giu:spazio;aspetta:600` = barra tenuta, pronto; poi `su:spazio` = solve in corso);
//!   grafico grande: `grafico` (lo apre), `confronta` (aggiunge una sessione), `ultime:<n>`,
//!   `tendenza` (accende o spegne la retta), `metrica:<riga>,<serie>` (0 = tempi, 1 = ao5...),
//!   `rotella:<x>,<delta>` (zoom intorno a x; 120 = uno scatto verso di sé), `grafico-trascina:<x0>,<x1>`
//!   (40 movimenti in mezzo secondo, lasciato andare in corsa: parte l'inerzia),
//!   `misura-trascina:<x0>,<x1>` (lo stesso disegnando ogni fotogramma, e scrive quanto durano).
//!   Statistiche: `statistiche` (le apre), `pagina:<records|trend|compare|activity|summary>`,
//!   `record:<single|ao5...>`, `gruppo:<day|week|month|year>`, `anno:<0|2025...>`,
//!   `periodo:<a|b|t>,<last30|prev...>` (`t` = Andamento), `giorno:<a0|a1|b0|b1|t0|t1>,<AAAA-MM-GG>`,
//!   `riquadro-periodo:<a|b|t>` (apre il riquadro delle scelte sotto la pillola), `calendario:<a0|...|t1>`
//!   (nel riquadro aperto, il calendario di quella data).
//!   Profilo: `profilo` (lo apre), `profilo-dati:<ProfileDoc in JSON>` (nome, bio, wca,
//!   main_event, showcase, algs: resta nei dati), `modifica:<foto|nome|principale|wca|record:<n>|alg>`
//!   (apre il riquadro accanto al centro della finestra), `giorno-sopra:<indice>` (il riquadro
//!   del giorno dell'attività).
//!   Riproduzione: `ricostruzione:<mosse>` (scrive la ricostruzione della solve del dettaglio;
//!   `inversa` = lo scramble disfatto, che risolve), `riproduci` (la apre), `posa:<mossa>,<t>`
//!   (ferma con la mossa fatta per la frazione `t`: un giro a metà), `velocita:<0.5|1...>`.
//!   Impostazioni: `impostazioni[:<pagina>]` (le apre: `timer`, `theme`, `about`...),
//!   `cerca-imp:<testo>`, `imp:<chiave>=<valore come lo manda la finestra>`, `tema:<dark|light...>`.
//!   Gara: `gara` (apre la preparazione), `gara-evento:<id>`, `gara-campo:<chiave>=<testo>`
//!   (`cutoff`, `limit`, `target`, `name`...), `gara-dettagli`, `gara-inizia`,
//!   `gara-penalita:<0|2000|-1>`, `gara-conferma`, `gara-riserva` (poi `risposta:`),
//!   `gara-abbandona`, `gara-storico`, `gara-foglio:<riga dello storico>`; un tentativo con il
//!   timer: `giu:spazio;su:spazio` (ispezione), `giu:spazio;aspetta:700;su:spazio` (parte),
//!   `tasto:spazio` (ferma), oppure `metodo:manual;manuale:12.34`.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel};

use crate::AppWindow;
use crate::app::App;

struct Piattaforma {
    finestra: Rc<MinimalSoftwareWindow>,
    inizio: Instant,
}

impl Platform for Piattaforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.finestra.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.inizio.elapsed()
    }
}

pub struct Foto {
    finestra: Rc<MinimalSoftwareWindow>,
    misura: PhysicalSize,
    scala: f32,
    percorso: String,
}

/// Se è chiesta una schermata, prepara la finestra invisibile (prima di creare `AppWindow`).
pub fn chiesta() -> Option<Foto> {
    let percorso = std::env::var("LOOKAHEAD_FOTO").ok().filter(|p| !p.is_empty())?;
    let misura = std::env::var("LOOKAHEAD_FOTO_MISURA")
        .ok()
        .and_then(|m| {
            let (w, h) = m.split_once('x')?;
            Some(PhysicalSize::new(w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or(PhysicalSize::new(1280, 800));
    let scala = std::env::var("LOOKAHEAD_FOTO_SCALA").ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|s| *s > 0.0).unwrap_or(1.0);
    // `LOOKAHEAD_FOTO_PARZIALE=1`: come la finestra vera, si ridisegna solo ciò che cambia
    // (serve alle misure di `misura-trascina`)
    let parziale = std::env::var_os("LOOKAHEAD_FOTO_PARZIALE").is_some();
    let finestra = MinimalSoftwareWindow::new(if parziale { RepaintBufferType::ReusedBuffer } else { RepaintBufferType::NewBuffer });
    slint::platform::set_platform(Box::new(Piattaforma { finestra: finestra.clone(), inizio: Instant::now() })).ok()?;
    Some(Foto { finestra, misura, scala, percorso })
}

impl Foto {
    /// Lascia scorrere il tempo: timer e animazioni dell'interfaccia girano come nel ciclo vero;
    /// gli scramble pronti nei thread arrivano (qui non c'è il ciclo degli eventi che li porta).
    fn aspetta(&self, app: &App, ms: u64) {
        let fine = Instant::now() + Duration::from_millis(ms);
        loop {
            slint::platform::update_timers_and_animations();
            app.scramble_pronti();
            app.fiamma_dipingi();
            if Instant::now() >= fine {
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn tasto(&self, ui: &AppWindow, testo: &str, giu: bool) {
        // come la finestra vera (`fuoco::evento`)
        if giu {
            crate::fuoco::prima_del_tasto(ui);
        }
        let text = testo.into();
        ui.window().dispatch_event(if giu { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } });
    }

    fn solve(&self, ui: &AppWindow, app: &App, ms: u64) {
        self.tasto(ui, " ", true);
        self.aspetta(app, 700);
        self.tasto(ui, " ", false);
        self.aspetta(app, ms);
        self.tasto(ui, " ", true);
        self.aspetta(app, 30);
        self.tasto(ui, " ", false);
        self.aspetta(app, 300);
    }

    /// Trascina il grafico grande da `a` a `b` (pixel logici) in 40 movimenti, uno ogni 12 ms, e
    /// lo lascia andare ancora in movimento (l'inerzia continua). Con `misura` ogni fotogramma
    /// si disegna davvero (gesto, passo dell'animazione e disegno di Slint) e alla fine si
    /// scrivono i tempi.
    fn trascina(&self, app: &App, a: f32, b: f32, misura: bool) {
        let (w, h) = (self.misura.width as usize, self.misura.height as usize);
        let mut pixel = vec![Rgb8Pixel::new(0, 0, 0); if misura { w * h } else { 0 }];
        let parziale = std::env::var_os("LOOKAHEAD_FOTO_PARZIALE").is_some();
        let (mut tempi, mut slint) = (Vec::new(), Vec::new());
        if misura {
            // un primo disegno intero: da qui in poi (con `LOOKAHEAD_FOTO_PARZIALE`) solo ciò che cambia
            self.finestra.request_redraw();
            self.finestra.draw_if_needed(|r| {
                r.render(&mut pixel, w);
            });
        }
        app.grafico_premi(a);
        let passi = 40;
        for k in 1..=passi {
            let inizio = Instant::now();
            app.grafico_muovi(a + (b - a) * k as f32 / passi as f32);
            slint::platform::update_timers_and_animations();
            if misura {
                let disegno = Instant::now();
                if !parziale {
                    self.finestra.request_redraw();
                }
                self.finestra.draw_if_needed(|r| {
                    let zona = r.render(&mut pixel, w);
                    if std::env::var_os("LOOKAHEAD_MISURE").is_some() {
                        let rettangoli: Vec<String> = zona.iter().map(|(o, s)| format!("{}x{} in {},{}", s.width, s.height, o.x, o.y)).collect();
                        eprintln!("ridisegnato in {:.1} ms: {}", disegno.elapsed().as_secs_f64() * 1000.0, rettangoli.join(", "));
                    }
                });
                slint.push(disegno.elapsed().as_secs_f64() * 1000.0);
                tempi.push(inizio.elapsed().as_secs_f64() * 1000.0);
            }
            std::thread::sleep(Duration::from_millis(12).saturating_sub(inizio.elapsed()));
        }
        app.grafico_rilascia(b, 200.0);
        if misura {
            let mediana = |v: &mut Vec<f64>| {
                v.sort_by(f64::total_cmp);
                (v[v.len() / 2], v[v.len() - 1])
            };
            let ((m, p), (ms, ps)) = (mediana(&mut tempi), mediana(&mut slint));
            eprintln!("trascinamento: fotogramma mediano {m:.1} ms (peggiore {p:.1}), di cui disegno di Slint {ms:.1} ms (peggiore {ps:.1}), {} fotogrammi", tempi.len());
        }
    }

    /// Una scorciatoia premuta una volta sola: scrive se è arrivata. `<nome>` per F (modalità
    /// concentrazione), `<nome>,ctrl` per Ctrl+S (Statistiche; vale anche in FMC e con
    /// l'inserimento manuale). Se è arrivata rimette com'era senza passare dalla tastiera.
    fn prova(&self, ui: &AppWindow, app: &App, arg: &str) {
        let (nome, ctrl) = arg.strip_suffix(",ctrl").map_or((arg, false), |n| (n, true));
        let stato = || if ctrl { ui.global::<crate::Dati>().get_vista() == "statistiche" } else { ui.global::<crate::Dati>().get_concentrazione() };
        let prima = stato();
        if ctrl {
            self.tasto(ui, "\u{11}", true);
        }
        let testo = if ctrl { "s" } else { "f" };
        self.tasto(ui, testo, true);
        self.aspetta(app, 30);
        self.tasto(ui, testo, false);
        if ctrl {
            self.tasto(ui, "\u{11}", false);
        }
        let arrivata = stato() != prima;
        eprintln!("prova {nome}: {}", if arrivata { "arrivata" } else { "PERSA" });
        if arrivata && ctrl {
            app.chiudi_statistiche();
        } else if arrivata {
            app.concentrati();
        }
    }

    fn passo(&self, ui: &AppWindow, app: &App, passo: &str) {
        let (nome, arg) = passo.split_once(':').unwrap_or((passo, ""));
        match nome.trim() {
            "solve" => self.solve(ui, app, arg.parse().unwrap_or(1500)),
            "tasto" => {
                let testo = nome_tasto(arg);
                self.tasto(ui, testo, true);
                self.aspetta(app, 30);
                self.tasto(ui, testo, false);
            }
            // tasto solo premuto o solo rilasciato (la barra tenuta: alone di "pronto", solve
            // in corso; `giu:ctrl;tasto:g;su:ctrl` = Ctrl+G)
            "giu" | "su" => self.tasto(ui, if arg.is_empty() { " " } else { nome_tasto(arg) }, nome == "giu"),
            // la finestra che perde la tastiera e la ritrova (Alt+Tab, ridotta a icona)
            "finestra" => ui.window().dispatch_event(WindowEvent::WindowActiveChanged(arg != "persa")),
            "prova" => self.prova(ui, app, arg),
            "scegli" => app.scegli(arg.parse().unwrap_or(0)),
            "cerca" => app.cerca(arg),
            "sessione" => app.azione_sessione(arg),
            "risposta" => app.risposta(true, arg),
            "penalita" => app.penalita(arg.parse().unwrap_or(2000)),
            "elimina" => app.elimina(),
            "manuale" => app.manuale(arg),
            "metodo" => app.metodo(arg),
            "copia" => app.scramble_cliccato(),
            "evento" => app.scegli_evento(arg),
            // Algorithm trainer: `set:<pll|oll...|__timer>`, `casi` (apre la scelta dei casi),
            // `gruppo-casi:<g0|g1s2...>` (apre un gruppo di un set grande o lo sceglie tutto)
            "set" => app.scegli_set(arg),
            "casi" => app.casi_apri(),
            "apri-gruppo" => app.casi_apri_sezione(arg),
            "gruppo-casi" => app.casi_sezione(arg),
            "imposta" => {
                let (chiave, valore) = arg.split_once('=').unwrap_or((arg, "null"));
                let valore = serde_json::from_str(valore).unwrap_or_else(|_| serde_json::Value::from(valore));
                app.imposta(chiave, valore);
            }
            "cubo" => app.cubo_modo(arg),
            // schede: a sinistra (finestra stretta: times / solve / stats), a destra stats / space
            "scheda" => ui.set_scheda_sx(arg.into()),
            "scheda-dx" => ui.set_scheda_dx(arg.into()),
            "scorri-dx" => ui.set_scorri_dx(-arg.trim().parse::<f32>().unwrap_or(0.0).abs()),
            // il mouse fermo in un punto (pixel logici): tooltip e passaggio del mouse
            "mouse" => {
                if let Some((x, y)) = arg.split_once(',').and_then(|(x, y)| Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))) {
                    ui.window().dispatch_event(WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
                }
            }
            // `clic-lento`: tra pressione e rilascio passano 200 ms, come con un mouse vero. Serve
            // dentro un `Flickable` (le voci dei menu): trattiene la pressione per capire se è un
            // trascinamento, e con il clic istantaneo la voce non riceve niente
            "clic" | "clic-lento" => {
                if let Some((x, y)) = arg.split_once(',').and_then(|(x, y)| Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))) {
                    let position = slint::LogicalPosition::new(x, y);
                    let button = slint::platform::PointerEventButton::Left;
                    ui.window().dispatch_event(WindowEvent::PointerMoved { position });
                    crate::fuoco::prima_del_clic(ui, x, y);
                    ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
                    if nome == "clic-lento" {
                        self.aspetta(app, 200);
                    }
                    ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
                }
            }
            // un trascinamento con il tasto sinistro da (x1, y1) a (x2, y2), in dieci passi
            "trascina" => {
                let n: Vec<f32> = arg.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                if let [x1, y1, x2, y2] = n[..] {
                    let button = slint::platform::PointerEventButton::Left;
                    let punto = |t: f32| slint::LogicalPosition::new(x1 + (x2 - x1) * t, y1 + (y2 - y1) * t);
                    ui.window().dispatch_event(WindowEvent::PointerMoved { position: punto(0.0) });
                    ui.window().dispatch_event(WindowEvent::PointerPressed { position: punto(0.0), button });
                    for i in 1..=10 {
                        ui.window().dispatch_event(WindowEvent::PointerMoved { position: punto(i as f32 / 10.0) });
                    }
                    ui.window().dispatch_event(WindowEvent::PointerReleased { position: punto(1.0), button });
                }
            }
            // un obiettivo nuovo: i campi di `GoalForm` in JSON
            // (`{"aim":"under","target":"12","stat":"ao5","count":1,"event":"333","when":"within","unit":"week","span":2}`)
            "obiettivo" => match serde_json::from_str(arg).map_err(|e| e.to_string()).and_then(|f| app.core.borrow_mut().add_goal(&f)) {
                Ok(_) => app.impostazioni(),
                Err(e) => eprintln!("obiettivo non creato: {e}"),
            },
            // dati dell'app Python (`LOOKAHEAD_LEGACY_DIR`): l'aspetto importato vale dal
            // prossimo avvio, quindi si importa con una foto e si guarda con la successiva
            "importa" => match app.core.borrow_mut().import_legacy() {
                Ok(i) => eprintln!("importate {} sessioni, {} solve", i.sessions, i.solves),
                Err(e) => eprintln!("import non riuscito: {e}"),
            },
            "ricostruzione" => {
                let d = ui.global::<crate::Dati>().get_dettaglio();
                let testo = if arg == "inversa" { inversa(&d.scramble) } else { arg.to_owned() };
                app.ricostruzione(&d.id, &testo);
            }
            "riproduci" => {
                let id = ui.global::<crate::Dati>().get_dettaglio().id;
                app.riproduzione_apri(&id);
            }
            "posa" => {
                let (i, t) = arg.split_once(',').unwrap_or((arg, "0.5"));
                app.riproduzione_posa(i.trim().parse().unwrap_or(0), t.trim().parse().unwrap_or(0.5));
            }
            "velocita" => app.riproduzione_velocita(arg),
            "obiettivi" => app.obiettivi_vai(if arg.is_empty() { "attivi" } else { arg }),
            "frase" => match arg.split_once('=') {
                Some((parte @ ("quante" | "bersaglio" | "durata"), testo)) => app.obiettivi_scrivi(parte, testo),
                Some((parte, id)) => app.obiettivi_scegli(parte, id),
                None if arg == "crea" => app.obiettivi_crea(),
                None => app.obiettivi_spunta(arg),
            },
            "grafico" => app.apri_grafico(),
            "impostazioni" => {
                app.apri_impostazioni();
                if !arg.is_empty() {
                    app.imp_pagina(arg);
                }
            }
            "cerca-imp" => app.imp_cerca(arg),
            "tema" => app.imp_tema(arg),
            "imp" => {
                let (chiave, valore) = arg.split_once('=').unwrap_or((arg, ""));
                app.imp_cambia(chiave, valore);
            }
            "rotella" => {
                let (x, d) = arg.split_once(',').unwrap_or((arg, "120"));
                app.grafico_rotella(x.trim().parse().unwrap_or(400.0), d.trim().parse().unwrap_or(120.0));
            }
            "grafico-trascina" | "misura-trascina" => {
                let (a, b) = arg.split_once(',').unwrap_or(("600", "300"));
                let (a, b): (f32, f32) = (a.trim().parse().unwrap_or(600.0), b.trim().parse().unwrap_or(300.0));
                self.trascina(app, a, b, nome == "misura-trascina");
            }
            "confronta" => app.grafico_aggiungi(),
            "ultime" => app.grafico_ultime(arg.parse().unwrap_or(100)),
            "tendenza" => app.grafico_tendenza(),
            "metrica" => {
                if let Some((r, m)) = arg.split_once(',').and_then(|(r, m)| Some((r.trim().parse().ok()?, m.trim().parse().ok()?))) {
                    app.grafico_metrica(r, m);
                }
            }
            "statistiche" => app.apri_statistiche(),
            "profilo" => app.profilo_apri(),
            "profilo-dati" => match serde_json::from_str::<serde_json::Value>(arg) {
                Ok(v) => {
                    let doc = la_app::core::ProfileDoc::from_value(&v);
                    let mut core = app.core.borrow_mut();
                    let esito = core
                        .set_profile_card(&doc.name, &doc.bio)
                        .map(|_| ())
                        .and_then(|()| core.set_profile_wca(&doc.wca))
                        .and_then(|()| core.set_profile_main_event(&doc.main_event))
                        .and_then(|()| core.set_profile_main_cube(&doc.main_cube))
                        .and_then(|()| core.set_profile_showcase(doc.showcase.clone()))
                        .and_then(|()| core.set_profile_showcase_icons(doc.showcase_icons))
                        .and_then(|()| core.set_profile_algs(doc.algs.clone()));
                    drop(core);
                    if let Err(e) = esito {
                        eprintln!("profilo non scritto: {e}");
                    }
                    app.profilo_rinfresca();
                }
                Err(e) => eprintln!("profilo-dati: {e}"),
            },
            "modifica" => {
                let p = ui.global::<crate::Profilo>();
                let dim = ui.window().size().to_logical(ui.window().scale_factor());
                let (w, h) = (dim.width, dim.height);
                p.set_mod_x(w / 2.0);
                p.set_mod_y(h / 3.0);
                p.set_mod_w(28.0);
                p.set_mod_h(28.0);
                app.profilo_modifica(arg);
            }
            "giorno-sopra" => {
                let p = ui.global::<crate::Profilo>();
                let dim = ui.window().size().to_logical(ui.window().scale_factor());
                p.set_giorno_x(dim.width / 2.0);
                p.set_giorno_y(dim.height / 2.0);
                p.set_giorno_lato(12.0);
                p.set_giorno(arg.parse().unwrap_or(0));
            }
            "pagina" => app.stat_pagina(arg),
            "sum-periodo" => app.stat_sum_periodo(arg),
            "sum-sposta" => app.stat_sum_sposta(arg.parse().unwrap_or(-1)),
            "record" => app.stat_record(arg),
            "gruppo" => app.stat_gruppo(arg),
            "mediana" => app.stat_mediana(),
            "anno" => app.stat_anno(arg),
            "confronto-modo" => app.stat_cmp_modo(arg),
            "periodo" => {
                let (lato, id) = arg.split_once(',').unwrap_or(("a", arg));
                app.stat_cmp_preset(lato, id);
            }
            "riquadro-periodo" => ui.global::<crate::Statistiche>().set_cmp_aperto(arg.into()),
            "calendario" => app.stat_cal_apri(arg),
            "giorno" => {
                let (per, data) = arg.split_once(',').unwrap_or(("a0", arg));
                app.stat_cal_apri(per);
                app.stat_cal_scegli(data);
            }
            "gara" => app.gara_apri(),
            "gara-evento" => app.gara_scegli_evento(arg),
            "gara-campo" => {
                let (chiave, testo) = arg.split_once('=').unwrap_or((arg, ""));
                app.gara_campo(chiave, testo);
                app.gara_modulo();
            }
            "gara-dettagli" => app.gara_dettagli(),
            "gara-inizia" => app.gara_inizia(),
            "gara-penalita" => app.gara_penalita(arg),
            "gara-conferma" => app.gara_conferma(),
            "gara-riserva" => app.gara_riserva(),
            "gara-abbandona" => app.gara_abbandona(),
            "gara-storico" => app.gara_storico(),
            "gara-foglio" => {
                use slint::Model;
                let riga = ui.global::<crate::Gara>().get_storico().row_data(arg.parse().unwrap_or(0));
                if let Some(r) = riga {
                    app.gara_apri_foglio(&r.id);
                }
            }
            "account" => app.foto_account(arg),
            "intro" => app.intro_posa(arg.parse().unwrap_or(0.3)),
            "benvenuto" => app.benvenuto_apri_subito(arg),
            "aggiornamento" => app.aggiornamenti_foto_popup(arg),
            "fmc" => {
                let testo = if arg == "inversa" { inversa(&ui.global::<crate::Dati>().get_scramble()) } else { arg.to_owned() };
                app.fmc_cambia(&testo);
            }
            "fmc-salva" => app.fmc_salva(),
            "fmc-dnf" => app.fmc_dnf(),
            "fmc-orologio" => app.fmc_orologio_toggle(),
            "aspetta" => {}
            // un fotogramma in mezzo ai gesti, accanto alla foto (`<foto>-<nome>.png`): per
            // guardare un'animazione a metà (`imp:animation_speed=25` la fa durare 4 volte tanto)
            "scatto" => {
                let base = self.percorso.strip_suffix(".png").unwrap_or(&self.percorso);
                // l'orologio delle animazioni va avanti solo così: il fotogramma è quello di adesso
                slint::platform::update_timers_and_animations();
                if let Err(e) = self.salva(&format!("{base}-{arg}.png")) {
                    eprintln!("scatto non salvato: {e}");
                }
                // senza attesa: lo scatto dopo viene a distanza di `aspetta`
                return;
            }
            // per `<ms>` disegna ogni fotogramma come la finestra vera (con
            // `LOOKAHEAD_FOTO_PARZIALE` solo ciò che cambia) e scrive quanto dura il disegno:
            // il costo di un'animazione appena partita (`tasto:f;misura-anima:400`)
            "misura-anima" => {
                let fine = Instant::now() + Duration::from_millis(arg.parse().unwrap_or(400));
                let (w, h) = (self.misura.width as usize, self.misura.height as usize);
                let mut pixel = vec![Rgb8Pixel::new(0, 0, 0); w * h];
                let parziale = std::env::var_os("LOOKAHEAD_FOTO_PARZIALE").is_some();
                let mut tempi = Vec::new();
                while Instant::now() < fine {
                    let inizio = Instant::now();
                    slint::platform::update_timers_and_animations();
                    if !parziale {
                        self.finestra.request_redraw();
                    }
                    let mut disegnato = false;
                    self.finestra.draw_if_needed(|r| {
                        r.render(&mut pixel, w);
                        disegnato = true;
                    });
                    if disegnato {
                        tempi.push(inizio.elapsed().as_secs_f64() * 1000.0);
                    }
                    std::thread::sleep(Duration::from_millis(8).saturating_sub(inizio.elapsed()));
                }
                if tempi.is_empty() {
                    eprintln!("misura-anima: niente da ridisegnare");
                } else {
                    let mut ordinati = tempi.clone();
                    ordinati.sort_by(f64::total_cmp);
                    eprintln!(
                        "misura-anima: {} fotogrammi, mediano {:.1} ms, peggiore {:.1} ms ({w}x{h})",
                        tempi.len(),
                        ordinati[ordinati.len() / 2],
                        ordinati[ordinati.len() - 1]
                    );
                }
                return;
            }
            altro => eprintln!("passo sconosciuto: {altro}"),
        }
        self.aspetta(app, if nome == "aspetta" { arg.parse().unwrap_or(100) } else { 60 });
    }

    /// Disegna la finestra (dopo i gesti chiesti) e salva il PNG.
    pub fn scatta(self, ui: &AppWindow, app: &App) -> Result<(), PlatformError> {
        ui.show()?;
        // fattore della foto × `ui_scale`, e un `imp:ui_scale=...` più avanti vale subito
        crate::scala::monitor(ui.window(), self.scala);
        self.finestra.set_size(self.misura);
        self.aspetta(app, 50);
        // ora le aree hanno una misura: il grafico si può disegnare
        app.grafico();
        if let Some(ms) = std::env::var("LOOKAHEAD_FOTO_SOLVE").ok().and_then(|v| v.parse::<u64>().ok()) {
            self.solve(ui, app, ms);
        }
        for passo in std::env::var("LOOKAHEAD_FOTO_PASSI").unwrap_or_default().split(';').filter(|p| !p.trim().is_empty()) {
            self.passo(ui, app, passo);
        }
        // le parti che compaiono con un `if` nascono solo quando si disegnano, e la loro
        // animazione d'entrata parte allora: un primo disegno, il tempo dell'entrata, poi la foto
        self.disegna();
        let entrata = std::env::var("LOOKAHEAD_FOTO_ENTRATA").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
        self.aspetta(app, entrata);
        self.salva(&self.percorso)?;
        ui.hide()
    }

    /// Disegna la finestra adesso (le animazioni partono quando un valore si ridisegna).
    fn disegna(&self) -> Vec<Rgb8Pixel> {
        let (w, h) = (self.misura.width as usize, self.misura.height as usize);
        let mut pixel = vec![Rgb8Pixel::new(0, 0, 0); w * h];
        self.finestra.request_redraw();
        self.finestra.draw_if_needed(|r| {
            r.render(&mut pixel, w);
        });
        pixel
    }

    /// Disegna la finestra e la salva in PNG.
    fn salva(&self, percorso: &str) -> Result<(), PlatformError> {
        let pixel = self.disegna();
        let byte: Vec<u8> = pixel.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(percorso, &byte, self.misura.width, self.misura.height, image::ColorType::Rgb8).map_err(|e| PlatformError::Other(e.to_string()))
    }
}

/// Le mosse che disfano uno scramble (al contrario e girate): una ricostruzione che risolve.
fn inversa(scramble: &str) -> String {
    let girata = |m: &str| {
        // Square-1: "(3,-1)" → "(-3,1)", "/" resta
        if let Some((a, b)) = m.strip_prefix('(').and_then(|m| m.strip_suffix(')')).and_then(|m| m.split_once(',')) {
            let n = |v: &str| -v.trim().parse::<i32>().unwrap_or(0);
            return format!("({},{})", n(a), n(b));
        }
        match m.strip_suffix('\'') {
            Some(base) => base.to_owned(),
            None if m.ends_with('2') || m == "/" => m.to_owned(),
            None => format!("{m}'"),
        }
    };
    scramble.split_whitespace().rev().map(girata).collect::<Vec<_>>().join(" ")
}

/// Il testo di un tasto dei passi: i nomi (`spazio`, `ctrl`, `f11`…) o il testo stesso.
fn nome_tasto(arg: &str) -> &str {
    match arg {
        "spazio" => " ",
        "esc" => "\u{1b}",
        "sinistra" => "\u{F702}",
        "destra" => "\u{F703}",
        "su" => "\u{F700}",
        "giu" => "\u{F701}",
        "invio" => "\n",
        "canc" => "\u{8}",
        "elimina-avanti" => "\u{7f}",
        "fine" => "\u{F72B}",
        "f1" => "\u{F704}",
        "f11" => "\u{F70E}",
        "shift" => "\u{10}",
        "ctrl" => "\u{11}",
        "alt" => "\u{12}",
        _ => arg,
    }
}
