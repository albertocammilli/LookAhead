//! Le scorciatoie da tastiera sulla schermata del timer (`crate::scorciatoie` per le combinazioni)
//! e la loro registrazione nella pagina delle impostazioni.
//!
//! Valgono solo a timer fermo, fuori dalla gara e con nessuna finestra aperta. In FMC e con
//! l'inserimento manuale i tasti senza Ctrl né Alt servono a scrivere e non fanno da scorciatoia.

use la_core::settings::SHORTCUT_MAX;
use serde_json::{Map, Value};
use slint::{ComponentHandle, Model};

use super::App;
use crate::scorciatoie;
use crate::{Dati, Imp, Parole, Profilo, Trainer};

impl App {
    /// Le scorciatoie salvate (`shortcuts`).
    fn scorciatoie(&self) -> Value {
        self.core.borrow().settings().get("shortcuts").clone()
    }

    /// La combinazione è una di quelle dell'azione?
    pub(super) fn scorciatoia_di(&self, azione: &str, combinazione: &str) -> bool {
        scorciatoie::di(self.core.borrow().settings().get("shortcuts"), azione).iter().any(|c| c == combinazione)
    }

    /// La combinazione farebbe qualcosa sulla schermata del timer?
    pub(super) fn e_scorciatoia(&self, combinazione: &str) -> bool {
        let scrivo = self.fmc_attivo() || self.core.borrow().settings().str("input_method") == "manual";
        !(scrivo && scorciatoie::semplice(combinazione)) && scorciatoie::azione_di(self.core.borrow().settings().get("shortcuts"), combinazione).is_some()
    }

    /// Con il grafico grande, le Statistiche o il Profilo aperti valgono le scorciatoie che portano
    /// a un'altra vista o alle impostazioni; quelle che toccano le solve no, perché non si vedono.
    /// `true` se il tasto è stato usato.
    pub(super) fn scorciatoia_tra_viste(&self, combinazione: &str) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        let ora = ui.global::<Dati>().get_vista();
        if ora == "timer" || !ui.global::<Profilo>().get_modifica().is_empty() {
            return false;
        }
        let tutte = self.scorciatoie();
        let Some(azione) = scorciatoie::azione_di(&tutte, combinazione) else { return false };
        let vista = match azione {
            "chart" => "grafico",
            "stats" => "statistiche",
            "profile" => "profilo",
            "settings" | "help" => "",
            _ => return false,
        };
        if vista == ora.as_str() {
            return true;
        }
        if !vista.is_empty() {
            self.chiudi_grafico();
            self.chiudi_statistiche();
            self.profilo_chiudi();
        }
        self.fai(azione);
        true
    }

    /// Esegue l'azione della combinazione, se ce n'è una: `true` se il tasto è stato usato.
    pub(super) fn scorciatoia(&self, combinazione: &str, ripetuto: bool) -> bool {
        let tutte = self.scorciatoie();
        let Some(azione) = scorciatoie::azione_di(&tutte, combinazione).map(str::to_owned) else { return false };
        let scrivo = self.fmc_attivo() || self.core.borrow().settings().str("input_method") == "manual";
        if scrivo && scorciatoie::semplice(combinazione) {
            return false;
        }
        if ripetuto && !scorciatoie::ripetibile(&azione) {
            // tenendo premuto non si ripete (DNF, Elimina…), ma il tasto resta usato
            return true;
        }
        self.fai(&azione);
        true
    }

    /// Un'azione delle scorciatoie.
    fn fai(&self, azione: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let d = ui.global::<Dati>();
        match azione {
            "pen_ok" => self.penalita(0),
            "pen_plus2" => self.penalita(2000),
            "pen_dnf" => self.penalita(-1),
            "delete" => self.elimina(),
            "show_solve" => self.richiedi("solve"),
            "comment" => {
                if self.riga_del_dettaglio().is_some() {
                    self.richiedi("commento");
                }
            }
            "dnf_no_time" => self.dnf_senza_tempo(),
            "scramble_prev" => self.scramble_prima(),
            "scramble_next" => self.scramble_dopo(),
            "scramble_copy" => self.copia_scramble(&d.get_scramble()),
            "scramble_type" => self.scrivi_scramble(),
            "session_prev" => self.sessione_vicina(-1),
            "session_next" => self.sessione_vicina(1),
            "session_new" => self.azione_sessione("nuova"),
            "event_menu" => self.richiedi("eventi"),
            "avg_ao5" => self.media_attuale("ao5", 5),
            "avg_ao12" => self.media_attuale("ao12", 12),
            "avg_ao100" => self.media_attuale("ao100", 100),
            "avg_mo3" => self.media_attuale("mo3", 3),
            "chart" => self.apri_grafico(),
            "profile" => self.profilo_apri(),
            "stats" => self.apri_statistiche(),
            "settings" => self.apri_impostazioni(),
            "trainer" => {
                if ui.global::<Trainer>().get_ha_set() {
                    self.richiedi("trainer");
                }
            }
            "search" => {
                if self.righe.righe.borrow().is_empty() {
                    return;
                }
                self.richiedi("cerca");
            }
            "input_method" => {
                let manuale = self.core.borrow().settings().str("input_method") == "manual";
                if !self.fmc_attivo() {
                    self.metodo(if manuale { "space" } else { "manual" });
                }
            }
            "fullscreen" => {
                let on = !ui.window().is_fullscreen();
                ui.window().set_fullscreen(on);
            }
            "focus" => self.concentrati(),
            "undo" => self.annulla(),
            "redo" => self.ripeti(),
            "help" => self.apri_impostazioni_su("shortcuts"),
            _ => {
                if let Some(evento) = azione.strip_prefix("event.") {
                    self.scegli_evento(evento);
                }
            }
        }
    }

    /// Chiede all'interfaccia una cosa che solo lei sa fare (mettere a fuoco un campo, aprire un
    /// menu): `richiesta` dice cosa, `richiesta-n` cresce a ogni richiesta. Con la modalità
    /// concentrazione le colonne sono nascoste: niente (un campo nascosto a fuoco terrebbe i
    /// tasti lontani dal timer).
    fn richiedi(&self, cosa: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.core.borrow().settings().bool("focus_mode") {
            return;
        }
        let d = ui.global::<Dati>();
        d.set_richiesta(cosa.into());
        d.set_richiesta_n(d.get_richiesta_n().wrapping_add(1));
    }

    /// La finestra della media attuale (quella che finisce all'ultima solve).
    fn media_attuale(&self, tipo: &str, n: usize) {
        let quante = self.righe.righe.borrow().len();
        if quante >= n {
            self.apri_media(tipo, quante as i32 - 1);
        }
    }

    /// La sessione prima o dopo nel menu delle sessioni (si ferma alla prima e all'ultima).
    fn sessione_vicina(&self, verso: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let voci = ui.global::<Dati>().get_sessioni();
        let ids: Vec<String> = voci.iter().filter(|v| !v.id.is_empty()).map(|v| v.id.to_string()).collect();
        let Some(ora) = voci.iter().filter(|v| !v.id.is_empty()).position(|v| v.scelta) else { return };
        let dopo = ora as i32 + verso;
        if let Some(id) = usize::try_from(dopo).ok().and_then(|i| ids.get(i)) {
            self.scegli_sessione(id);
        }
    }

    /// Le combinazioni nei suggerimenti dei pulsanti ("Statistiche (Ctrl + S)").
    pub(super) fn scorciatoie_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let p = ui.global::<Parole>();
        let lang = self.lang.get();
        let tutte = self.scorciatoie();
        let prima = |azione: &str| -> slint::SharedString {
            scorciatoie::di(&tutte, azione).first().map(|k| scorciatoie::mostra(lang, k)).unwrap_or_default().into()
        };
        p.set_tasti_statistiche(prima("stats"));
        p.set_tasti_profilo(prima("profile"));
        p.set_tasti_impostazioni(prima("settings"));
        p.set_tasti_concentrazione(prima("focus"));
        p.set_tasti_grafico(prima("chart"));
        p.set_tasti_scramble_prima(prima("scramble_prev"));
        p.set_tasti_scramble_dopo(prima("scramble_next"));
        p.set_tasti_scrivi_scramble(prima("scramble_type"));
        p.set_tasti_dnf_senza_tempo(prima("dnf_no_time"));
        p.set_tasti_elimina(prima("delete"));
    }

    // -- impostazioni ---------------------------------------------------------------------------

    /// Un tasto premuto mentre si registra una scorciatoia: `true` se è una combinazione valida
    /// (i modificatori da soli no). La combinazione prende il posto `posto` (0 la prima, 1 la
    /// seconda, oltre = una in più); se un'altra azione la usava, lì si toglie.
    pub fn imp_registra(&self, chiave: &str, posto: i32, testo: &str, ctrl: bool, alt: bool, shift: bool) -> bool {
        let Some(azione) = chiave.strip_prefix("shortcuts.") else { return false };
        let Some(combinazione) = scorciatoie::da_tasto(testo, ctrl, alt, shift) else { return false };
        let mut mappa: Map<String, Value> = self.scorciatoie().as_object().cloned().unwrap_or_default();
        let mut tolta = None;
        for (altra, lista) in mappa.iter_mut() {
            if let Some(l) = lista.as_array_mut() {
                let prima = l.len();
                l.retain(|k| k.as_str() != Some(combinazione.as_str()));
                if l.len() != prima && altra != azione {
                    tolta = Some(altra.clone());
                }
            }
        }
        let mut mie = scorciatoie::di(&Value::Object(mappa.clone()), azione);
        match usize::try_from(posto).ok().filter(|&p| p < mie.len()) {
            Some(p) => mie[p] = combinazione.clone(),
            None => mie.push(combinazione.clone()),
        }
        mie.dedup();
        mie.truncate(SHORTCUT_MAX);
        mappa.insert(azione.to_owned(), Value::from(mie));
        self.imp_nota_scorciatoia(tolta.map(|a| (a, combinazione)));
        self.imposta("shortcuts", Value::Object(mappa));
        true
    }

    /// Toglie la combinazione `posto` di un'azione (la × accanto).
    pub fn imp_togli_scorciatoia(&self, chiave: &str, posto: i32) {
        let Some(azione) = chiave.strip_prefix("shortcuts.") else { return };
        let mut mappa: Map<String, Value> = self.scorciatoie().as_object().cloned().unwrap_or_default();
        let mut mie = scorciatoie::di(&Value::Object(mappa.clone()), azione);
        if let Some(p) = usize::try_from(posto).ok().filter(|&p| p < mie.len()) {
            mie.remove(p);
            mappa.insert(azione.to_owned(), Value::from(mie));
            self.imp_nota_scorciatoia(None);
            self.imposta("shortcuts", Value::Object(mappa));
        }
    }

    /// La riga sopra la pagina dopo una registrazione: "Ctrl + 2 tolta da +2".
    fn imp_nota_scorciatoia(&self, tolta: Option<(String, String)>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let nota = tolta.map(|(azione, combinazione)| {
            crate::testi::t(lang, "{0} non è più di «{1}»", "{0} no longer belongs to “{1}”")
                .replace("{0}", &scorciatoie::mostra(lang, &combinazione))
                .replace("{1}", &scorciatoie::nome(lang, &azione))
        });
        ui.global::<Imp>().set_nota_scorciatoie(nota.unwrap_or_default().into());
    }
}
