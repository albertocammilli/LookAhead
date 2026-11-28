//! Modalità FMC (`333fm`, 3x3 Fewest Moves): inserimento della soluzione completa con verifica
//! OBTM in diretta, anteprima 3D/2D del cubo aggiornata a ogni mossa e conto alla rovescia
//! opzionale di 60 minuti.

use std::time::{Duration, Instant};

use la_core::events::{EventScoring, get_event};
use slint::{ComponentHandle, TimerMode};

use super::App;
use crate::{Dati, testi};

/// Durata regolamentare WCA di un tentativo FMC (60 minuti, in millisecondi).
const LIMITE_MS: u64 = 60 * 60 * 1000;

pub(super) struct StatoFmc {
    pub(super) testo: String,
    restante_ms: u64,
    in_corso: bool,
    ultimo: Instant,
}

impl Default for StatoFmc {
    fn default() -> Self {
        StatoFmc { testo: String::new(), restante_ms: LIMITE_MS, in_corso: false, ultimo: Instant::now() }
    }
}

fn formatta_orologio(ms: u64) -> String {
    let sec = ms.div_ceil(1000);
    format!("{:02}:{:02}", sec / 60, sec % 60)
}

impl App {
    /// Vero se la sessione aperta è una sessione normale di un evento a mosse (FMC).
    pub(super) fn fmc_attivo(&self) -> bool {
        self.info.borrow().as_ref().is_some_and(|i| i.kind == "normal" && get_event(&i.event).scoring == EventScoring::Moves)
    }

    /// Allinea il globale `Dati` allo stato FMC della sessione aperta (e ferma l'orologio se si
    /// esce dall'FMC).
    pub(super) fn fmc_sincronizza(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let attivo = self.fmc_attivo();
        let d = ui.global::<Dati>();
        let cambiato = d.get_fmc() != attivo;
        d.set_fmc(attivo);
        if !attivo {
            self.fmc_ferma_orologio();
        }
        if cambiato || attivo {
            self.fmc_aggiorna_orologio();
            let testo = self.fmc.borrow().testo.clone();
            if attivo && !testo.is_empty() {
                self.fmc_cambia(&testo);
            } else {
                self.fmc_pulisci_stato();
            }
        }
    }

    /// Pulisce la bozza e ripristina l'orologio (quando cambia lo scramble o si registra una solve).
    pub(super) fn fmc_nuovo_scramble(&self) {
        self.fmc_ferma_orologio();
        {
            let mut f = self.fmc.borrow_mut();
            f.testo.clear();
            f.restante_ms = LIMITE_MS;
        }
        self.fmc_pulisci_stato();
        self.fmc_aggiorna_orologio();
    }

    fn fmc_pulisci_stato(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        d.set_fmc_testo(Default::default());
        d.set_fmc_stato(Default::default());
        d.set_fmc_tono(0);
        d.set_fmc_valido(false);
    }

    /// Chiamato a ogni modifica del testo nella casella FMC: conta le mosse OBTM, controlla se
    /// risolve lo scramble e aggiorna in diretta il cubo 3D/2D accanto.
    pub fn fmc_cambia(&self, testo: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.fmc.borrow_mut().testo = testo.to_owned();
        let d = ui.global::<Dati>();
        if d.get_fmc_testo().as_str() != testo {
            d.set_fmc_testo(testo.into());
        }
        if !self.fmc_attivo() {
            return;
        }
        let esito = self.core.borrow().fmc_check(testo);
        let lang = self.lang.get();
        let mosse = |n: usize| match (lang, n) {
            (la_core::model::Lang::It, 1) => "1 mossa".to_owned(),
            (la_core::model::Lang::It, n) => format!("{n} mosse"),
            (_, 1) => "1 move".to_owned(),
            (_, n) => format!("{n} moves"),
        };
        let (stato, tono, valido) = if !esito.error.is_empty() {
            (esito.error, 2, false)
        } else if esito.empty {
            (String::new(), 0, false)
        } else if esito.over_limit {
            (
                format!("{} · {}", mosse(esito.moves), testi::t(lang, "oltre il limite di 80", "over 80-move limit")),
                2,
                false,
            )
        } else if esito.solved {
            (format!("{} · {}", mosse(esito.moves), testi::t(lang, "risolto", "solved")), 1, true)
        } else {
            (format!("{} · {}", mosse(esito.moves), testi::t(lang, "non risolto", "not solved")), 0, false)
        };
        d.set_fmc_stato(stato.into());
        d.set_fmc_tono(tono);
        d.set_fmc_valido(valido);
        if let Some(preview) = esito.preview {
            self.anteprima.borrow_mut().stato(preview);
            self.cubo_disegna();
        }
    }

    /// Salva la soluzione FMC verificata (mosse OBTM in `raw`, testo completo in `recon`).
    pub fn fmc_salva(&self) {
        if self.occupato() || !self.fmc_attivo() {
            return;
        }
        let testo = self.fmc.borrow().testo.clone();
        let esito = self.core.borrow_mut().submit_fmc(&testo);
        self.prova(esito, |patch| {
            self.fmc_nuovo_scramble();
            *self.righe.scelta.borrow_mut() = None;
            self.patch(patch);
            self.cubo_dopo_solve();
        });
    }

    /// Registra il tentativo FMC come DNF conservando l'eventuale bozza in `recon`.
    pub fn fmc_dnf(&self) {
        if self.occupato() || !self.fmc_attivo() {
            return;
        }
        let testo = self.fmc.borrow().testo.clone();
        let esito = self.core.borrow_mut().submit_fmc_dnf(&testo);
        self.prova(esito, |patch| {
            self.fmc_nuovo_scramble();
            *self.righe.scelta.borrow_mut() = None;
            self.patch(patch);
            self.cubo_dopo_solve();
        });
    }

    // -- conto alla rovescia opzionale da 60 minuti ---------------------------------------------

    pub fn fmc_orologio_toggle(&self) {
        let avvia = {
            let mut f = self.fmc.borrow_mut();
            if f.in_corso {
                let dt = f.ultimo.elapsed().as_millis() as u64;
                f.restante_ms = f.restante_ms.saturating_sub(dt);
                f.in_corso = false;
                false
            } else {
                if f.restante_ms == 0 {
                    f.restante_ms = LIMITE_MS;
                }
                f.ultimo = Instant::now();
                f.in_corso = true;
                true
            }
        };
        if avvia {
            let me = self.me.clone();
            self.fmc_timer.start(TimerMode::Repeated, Duration::from_millis(200), move || {
                if let Some(app) = me.upgrade() {
                    app.fmc_passo_orologio();
                }
            });
        } else {
            self.fmc_timer.stop();
        }
        self.fmc_aggiorna_orologio();
    }

    pub fn fmc_orologio_reset(&self) {
        self.fmc_ferma_orologio();
        self.fmc.borrow_mut().restante_ms = LIMITE_MS;
        self.fmc_aggiorna_orologio();
    }

    fn fmc_ferma_orologio(&self) {
        self.fmc_timer.stop();
        self.fmc.borrow_mut().in_corso = false;
    }

    fn fmc_passo_orologio(&self) {
        let finito = {
            let mut f = self.fmc.borrow_mut();
            if !f.in_corso {
                return;
            }
            let dt = f.ultimo.elapsed().as_millis() as u64;
            f.ultimo = Instant::now();
            f.restante_ms = f.restante_ms.saturating_sub(dt);
            if f.restante_ms == 0 {
                f.in_corso = false;
                true
            } else {
                false
            }
        };
        if finito {
            self.fmc_timer.stop();
        }
        self.fmc_aggiorna_orologio();
    }

    fn fmc_aggiorna_orologio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let f = self.fmc.borrow();
        let d = ui.global::<Dati>();
        d.set_fmc_orologio(formatta_orologio(f.restante_ms).into());
        d.set_fmc_in_corso(f.in_corso);
        d.set_fmc_scaduto(f.restante_ms == 0);
    }
}
